use mod_api::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{LazyLock, Mutex, OnceLock},
};

const COLORS: [&str; 16] = [
    "black",
    "blue",
    "brown",
    "cyan",
    "gray",
    "green",
    "light_blue",
    "light_gray",
    "lime",
    "magenta",
    "orange",
    "pink",
    "purple",
    "red",
    "white",
    "yellow",
];
const PROPERTY: &str = "lunar_power";
const LEVELS: [&str; 16] = [
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15",
];
const LUNAR_LEVELS: [usize; 8] = [15, 13, 8, 3, 1, 3, 8, 13];
const RADIUS: f64 = 15.0;
const FACES: [[i32; 3]; 6] = [
    [0, 1, 0],
    [1, 0, 0],
    [0, 0, 1],
    [-1, 0, 0],
    [0, 0, -1],
    [0, -1, 0],
];
type Pos = [i32; 3];
type ColumnPos = [i32; 2];

static BLOCKS: OnceLock<[BlockKey; 16]> = OnceLock::new();
static DUST: OnceLock<ParticleKey> = OnceLock::new();
static FIELD: LazyLock<Mutex<BTreeMap<String, Field>>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct Field {
    lunar: Option<usize>,
    blocks: BTreeMap<ColumnPos, BTreeSet<Pos>>,
    active: BTreeMap<ColumnPos, BTreeSet<Pos>>,
    scan: BTreeMap<ColumnPos, bool>,
    relight: BTreeSet<ColumnPos>,
    dirty: BTreeSet<Pos>,
    calmed: BTreeSet<u32>,
}

fn column([x, _, z]: Pos) -> ColumnPos {
    [x >> 4, z >> 4]
}

fn moonstone(block: BlockKey) -> bool {
    BLOCKS.get().is_some_and(|blocks| blocks.contains(&block))
}

fn lunar_level(time: i64) -> usize {
    if (13000..23000).contains(&time.rem_euclid(24000)) {
        LUNAR_LEVELS[time.div_euclid(24000).rem_euclid(8) as usize]
    } else {
        0
    }
}

fn near(active: &BTreeMap<ColumnPos, BTreeSet<Pos>>, position: [f64; 3]) -> bool {
    let lo = column(position.map(|p| (p - RADIUS).floor() as i32));
    let hi = column(position.map(|p| (p + RADIUS).floor() as i32));
    (lo[0]..=hi[0]).any(|x| {
        (lo[1]..=hi[1]).any(|z| {
            active.get(&[x, z]).is_some_and(|blocks| {
                blocks.iter().any(|pos| {
                    (0..3)
                        .map(|i| (f64::from(pos[i]) + 0.5 - position[i]).powi(2))
                        .sum::<f64>()
                        <= RADIUS * RADIUS
                })
            })
        })
    })
}

/// Supplies the same authoritative field to the narrow pre-fuse mixin.
pub fn with_calm_field(dimension: &str, check: impl FnOnce(&dyn Fn([f64; 3]) -> bool)) {
    let fields = FIELD.lock().unwrap();
    if let Some(field) = fields
        .get(dimension)
        .filter(|field| !field.active.is_empty())
    {
        check(&|position| near(&field.active, position));
    }
}

fn remove(blocks: &mut BTreeMap<ColumnPos, BTreeSet<Pos>>, pos: Pos) {
    let chunk = column(pos);
    if let Some(positions) = blocks.get_mut(&chunk) {
        positions.remove(&pos);
        if positions.is_empty() {
            blocks.remove(&chunk);
        }
    }
}

struct RedstoneInput;

#[mod_api::sunrise_part]
impl BlockPart for RedstoneInput {
    fn neighbor_changed(&self, _: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        FIELD
            .lock()
            .unwrap()
            .entry(event.dimension.key().id().to_string())
            .or_default()
            .dirty
            .insert([event.pos.x, event.pos.y, event.pos.z]);
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    let blocks = COLORS.map(|color| {
        let key = registrar.block_key(&format!("strangely_charming:moonstone_{color}"));
        registrar.block_part(key, RedstoneInput);
        key
    });
    let _ = BLOCKS.set(blocks);
    let _ = DUST.set(registrar.particle_key("strangely_charming:moonstone_dust"));
}

pub fn reset() {
    FIELD.lock().unwrap().clear();
}

pub fn load(event: &ChunkLoadEvent<'_>) {
    FIELD
        .lock()
        .unwrap()
        .entry(event.dimension.to_owned())
        .or_default()
        .scan
        .insert(event.chunk, event.new);
}

pub fn unload(event: &ChunkUnloadEvent<'_>) {
    if let Some(field) = FIELD.lock().unwrap().get_mut(event.dimension) {
        field.scan.remove(&event.chunk);
        field.relight.remove(&event.chunk);
        field.blocks.remove(&event.chunk);
        field.active.remove(&event.chunk);
    }
}

pub fn changed(event: &BlockChangedEvent) {
    let old = event.old.block();
    let new = event.new.block();
    if old == new || !(moonstone(old) || moonstone(new)) {
        return;
    }
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let mut fields = FIELD.lock().unwrap();
    let field = fields
        .entry(event.dimension.key().id().to_string())
        .or_default();
    remove(&mut field.active, pos);
    if moonstone(new) {
        field.blocks.entry(column(pos)).or_default().insert(pos);
        field.dirty.insert(pos);
    } else {
        remove(&mut field.blocks, pos);
        field.dirty.remove(&pos);
    }
}

fn scan_column(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: ColumnPos,
    dirty: &mut BTreeSet<Pos>,
) -> bool {
    let (Some(blocks), Some(chunk)) = (BLOCKS.get(), level.chunk_ref(host, pos)) else {
        return false;
    };
    let sections: BTreeSet<i32> = blocks
        .iter()
        .filter_map(|&block| chunk.sections_with_block(host, block))
        .flatten()
        .collect();
    let mut found_moonstone = false;
    for y in sections {
        for dx in 0..16 {
            for dz in 0..16 {
                for dy in 0..16 {
                    let at = [pos[0] * 16 + dx, y * 16 + dy, pos[1] * 16 + dz];
                    if level.block(host, at).is_some_and(moonstone) {
                        dirty.insert(at);
                        found_moonstone = true;
                    }
                }
            }
        }
    }
    found_moonstone
}

fn update_blocks(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(time) = level.day_time(host) else {
        return;
    };
    let lunar = lunar_level(time);
    let dimension = level.dimension_id();
    let (to_scan, mut dirty) = {
        let mut fields = FIELD.lock().unwrap();
        let Some(field) = fields.get_mut(dimension) else {
            return;
        };
        let mut dirty = std::mem::take(&mut field.dirty);
        if field.lunar != Some(lunar) {
            field.lunar = Some(lunar);
            dirty.extend(field.blocks.values().flatten().copied());
        }
        let to_scan: Vec<_> = (0..16).map_while(|_| field.scan.pop_first()).collect();
        (to_scan, dirty)
    };
    let mut relight = Vec::new();
    for (chunk, new) in to_scan {
        if scan_column(host, level, chunk, &mut dirty) && !new {
            relight.push(chunk);
        }
    }
    for pos in dirty {
        let Some(state) = level
            .block_state(host, pos)
            .filter(|state| moonstone(state.block()))
        else {
            let mut fields = FIELD.lock().unwrap();
            if let Some(field) = fields.get_mut(dimension) {
                remove(&mut field.blocks, pos);
                remove(&mut field.active, pos);
            }
            continue;
        };
        let power = if level.has_neighbor_signal(host, pos) {
            15
        } else {
            lunar
        };
        let value = LEVELS[power];
        let states = host.block_states();
        let Ok(next) = state.with(&states, PROPERTY, value) else {
            continue;
        };
        if state != next {
            level.set_block(host, pos, next, BlockUpdateFlags::CLIENTS);
        }
        let mut fields = FIELD.lock().unwrap();
        let field = fields.entry(dimension.to_owned()).or_default();
        field.blocks.entry(column(pos)).or_default().insert(pos);
        if power == 15 {
            field.active.entry(column(pos)).or_default().insert(pos);
        } else {
            remove(&mut field.active, pos);
        }
    }
    let relight = {
        let mut fields = FIELD.lock().unwrap();
        let field = fields.entry(dimension.to_owned()).or_default();
        field.relight.extend(relight);
        (0..16)
            .map_while(|_| field.relight.pop_first())
            .collect::<Vec<_>>()
    };
    // An older save can have the new default state beside light from the
    // original constant glow. Rebuild the loaded columns from their emitters.
    if !relight.is_empty() && level.relight_chunks(host, &relight).is_err() {
        FIELD
            .lock()
            .unwrap()
            .entry(dimension.to_owned())
            .or_default()
            .relight
            .extend(relight);
    }
}

fn eligible(host: &dyn Host, entity: EntityRef) -> bool {
    entity.kind(host).is_some_and(|key| {
        !matches!(
            key.id(host).owned_id().as_str(),
            "minecraft:ender_dragon" | "minecraft:wither"
        )
    })
}

fn calm_mobs(host: &mut dyn ServerHost, level: LevelRef) {
    let dimension = level.dimension_id();
    let boxes: Vec<_> = {
        let fields = FIELD.lock().unwrap();
        let Some(field) = fields.get(dimension) else {
            return;
        };
        field
            .active
            .values()
            .map(|positions| {
                let mut min = [f64::INFINITY; 3];
                let mut max = [f64::NEG_INFINITY; 3];
                for pos in positions {
                    for i in 0..3 {
                        let center = f64::from(pos[i]) + 0.5;
                        min[i] = min[i].min(center - RADIUS);
                        max[i] = max[i].max(center + RADIUS);
                    }
                }
                (min, max)
            })
            .collect()
    };
    let entities = boxes
        .into_iter()
        .filter_map(|(min, max)| level.entities_in(host, min, max))
        .flatten();
    let mut calmed = BTreeSet::new();
    let mut targets = Vec::new();
    with_calm_field(dimension, |contains| {
        for entity in entities {
            if calmed.contains(&entity.id()) {
                continue;
            }
            if let Some(mob) = host.mob(entity)
                && eligible(host, entity)
                && entity.position(host).is_some_and(contains)
            {
                calmed.insert(entity.id());
                if mob.target(host).is_some() {
                    targets.push(mob);
                }
            }
        }
    });
    if let Some(field) = FIELD.lock().unwrap().get_mut(dimension) {
        field.calmed = calmed;
    }
    for mob in targets {
        if !mob.set_brain_target(host, None) {
            mob.set_target(host, None);
        }
    }
}

pub fn tick(host: &mut dyn ServerHost, level: LevelRef) {
    update_blocks(host, level);
    calm_mobs(host, level);
}

pub fn change_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) {
    if event.new_target.is_none() {
        return;
    }
    let entity = event.mob.entity();
    let (Some(level), Some(position)) = (entity.level(host), entity.position(host)) else {
        return;
    };
    let mut fields = FIELD.lock().unwrap();
    if let Some(field) = fields.get_mut(level.dimension_id())
        && near(&field.active, position)
        && eligible(host, entity)
    {
        *event.new_target = None;
        field.calmed.insert(entity.id());
    }
}

pub fn cancel_contact(event: &LivingIncomingDamageEvent<'_>) -> bool {
    let source = event.source;
    source.causing > 0
        && source.causing == source.direct
        && FIELD
            .lock()
            .unwrap()
            .values()
            .any(|field| field.calmed.contains(&(source.causing as u32)))
}

#[derive(Default)]
struct Motes {
    dimension: String,
    origin: Pos,
    cursor: usize,
    ticks: u64,
    candidates: BTreeSet<Pos>,
}

static MOTES: LazyLock<Mutex<Motes>> = LazyLock::new(Mutex::default);
static OFFSETS: LazyLock<Vec<Pos>> = LazyLock::new(|| {
    let mut offsets: Vec<_> = (-16..=16)
        .flat_map(|x| (-16..=16).flat_map(move |y| (-16..=16).map(move |z| [x, y, z])))
        .filter(|pos: &Pos| pos.iter().map(|n| n * n).sum::<i32>() <= 16 * 16)
        .collect();
    offsets.sort_unstable_by_key(|pos| pos.iter().map(|n| n * n).sum::<i32>());
    offsets
});

pub fn client_tick(host: &mut dyn ClientHost) {
    let mut motes = MOTES.lock().unwrap();
    let (Some(camera), Some(&dust)) = (host.camera(), DUST.get()) else {
        *motes = Motes::default();
        return;
    };
    if host.is_paused() {
        return;
    }
    let Some(level) = host.level(&camera.dimension) else {
        return;
    };
    let center = camera.position.map(|p| p.floor() as i32);
    if motes.dimension != camera.dimension
        || (0..3).any(|i| (center[i] - motes.origin[i]).abs() > 3)
    {
        if motes.dimension != camera.dimension {
            motes.candidates.clear();
        }
        motes.dimension = camera.dimension;
        motes.origin = center;
        motes.cursor = 0;
    }
    let states = host.block_states();
    let active = |pos| {
        level.block_state(host, pos).is_some_and(|state| {
            moonstone(state.block())
                && state.property(&states, PROPERTY).ok().flatten() == Some("15")
        })
    };
    let end = (motes.cursor + 256).min(OFFSETS.len());
    for offset in &OFFSETS[motes.cursor..end] {
        let pos = std::array::from_fn(|i| motes.origin[i] + offset[i]);
        if active(pos) {
            motes.candidates.insert(pos);
        } else {
            motes.candidates.remove(&pos);
        }
    }
    motes.cursor = end % OFFSETS.len();
    motes.ticks = motes.ticks.wrapping_add(1);
    if motes.ticks % 10 != 0 {
        return;
    }
    motes
        .candidates
        .retain(|pos| (0..3).map(|i| (pos[i] - center[i]).pow(2)).sum::<i32>() <= 16 * 16);
    let ticket = motes.ticks.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let count = motes.candidates.len();
    if count == 0 {
        return;
    }
    let pos = *motes
        .candidates
        .iter()
        .nth(((ticket >> 32) as usize) % count)
        .unwrap();
    if !active(pos) {
        motes.candidates.remove(&pos);
        return;
    }
    let face = FACES
        .into_iter()
        .cycle()
        .skip((ticket as usize) % FACES.len())
        .take(FACES.len())
        .find(|face| {
            let other = std::array::from_fn(|i| pos[i] + face[i]);
            level.block_state(host, other).is_some_and(|state| {
                !moonstone(state.block()) && states.is_solid_render(state) == Some(false)
            })
        });
    if let Some(face) = face {
        let at = std::array::from_fn(|i| {
            let jitter = ((ticket >> (i * 8)) & 255) as f64 / 255.0 - 0.5;
            f64::from(pos[i])
                + 0.5
                + f64::from(face[i]) * 0.54
                + if face[i] == 0 { jitter * 0.75 } else { 0.0 }
        });
        host.add_particle(&ParticleOptions::simple(dust), at, [0.0; 3]);
    }
}

use crate::dev_compat::{OwnedResourceId as _, EntitySnapshot as _};

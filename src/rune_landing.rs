//! Resolve a safe live landing without changing the rune's saved destination.
use crate::{
    dev_compat::OwnedResourceId as _,
    progression::{self as p, Place},
};
use mod_api::*;
use std::{
    collections::HashMap,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
    thread::JoinHandle,
};

type Pos = [i32; 3];
type Column = [i32; 2];
const END: &str = "minecraft:the_end";
const NETHER: &str = "minecraft:the_nether";
const ROOF: i32 = 124;
const LOAD_LIMIT: u64 = 160;
const SEARCH_LIMIT: u64 = 100;
const MAX_WORKERS: usize = 2;
static WORKERS: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Natural,
    TestBuild,
    TestReserved,
}

#[derive(Clone, Copy)]
pub enum Arrival {
    Natural,
    Built,
    Reserved,
}

pub enum Step {
    Wait,
    Move(Column),
    Arrive(Pos, Arrival),
}

struct Probe {
    done: Option<JoinHandle<Option<Column>>>,
    cancelled: Arc<AtomicBool>,
    began: u64,
}
impl Drop for Probe {
    fn drop(&mut self) {
        self.cancelled.store(true, Relaxed);
    }
}

enum Stage {
    Nearby,
    Probe(Probe),
    CheckWider,
    Build,
    Reserved { slot: u32 },
}

pub struct Search {
    target: Column,
    mode: Mode,
    stage: Stage,
}

impl Search {
    pub fn new(to: &Place, mode: Mode) -> Option<Self> {
        if !matches!(to.dimension.as_str(), END | NETHER) {
            return None;
        }
        Some(Self {
            target: [to.pos[0], to.pos[2]],
            mode,
            stage: match mode {
                Mode::Natural => Stage::Nearby,
                Mode::TestBuild => Stage::Build,
                Mode::TestReserved => Stage::Reserved { slot: 0 },
            },
        })
    }

    pub fn simulate(&self) -> bool {
        self.mode != Mode::Natural
    }

    pub fn step(
        &mut self,
        h: &mut dyn ServerHost,
        level: LevelRef,
        at: Column,
        tick: u64,
        age: u64,
    ) -> Step {
        let nether = level.dimension_id() == NETHER;
        if !level.is_loaded(h, [at[0], 64, at[1]]) {
            return if age <= LOAD_LIMIT {
                Step::Wait
            } else {
                self.next_reserved(h, level, at)
            };
        }
        match &mut self.stage {
            Stage::Nearby => {
                if let Some(pos) = natural(h, level, at, nether) {
                    return Step::Arrive(pos, Arrival::Natural);
                }
                // Existing travel tickets already cover the nearby columns.
                // Wider terrain is sampled off-thread before ticketing one landing.
                if let Some(probe) = launch(h, level, at, nether, tick) {
                    self.stage = Stage::Probe(probe);
                } else {
                    self.stage = Stage::Build;
                }
                Step::Wait
            }
            Stage::Probe(probe) => {
                let done = probe.done.as_ref().is_some_and(JoinHandle::is_finished);
                if !done && tick.saturating_sub(probe.began) <= SEARCH_LIMIT {
                    return Step::Wait;
                }
                let result = if done {
                    probe
                        .done
                        .take()
                        .and_then(|task| task.join().ok().flatten())
                } else {
                    None
                };
                self.stage = if result.is_some() {
                    Stage::CheckWider
                } else {
                    Stage::Build
                };
                result.map_or(Step::Wait, Step::Move)
            }
            Stage::CheckWider => {
                if let Some(pos) = natural(h, level, at, nether) {
                    return Step::Arrive(pos, Arrival::Natural);
                }
                self.stage = Stage::Build;
                Step::Move(self.target)
            }
            Stage::Build => {
                if let Some(pos) = construct(h, level, at, nether) {
                    return Step::Arrive(pos, Arrival::Built);
                }
                self.next_reserved(h, level, at)
            }
            Stage::Reserved { slot } => {
                let anchor = reserved_anchor(h, level, nether, *slot);
                if at != anchor {
                    return Step::Move(anchor);
                }
                if let Some(pos) =
                    natural(h, level, at, nether).or_else(|| construct(h, level, at, nether))
                {
                    return Step::Arrive(pos, Arrival::Reserved);
                }
                self.next_reserved(h, level, at)
            }
        }
    }

    fn next_reserved(&mut self, h: &dyn Host, level: LevelRef, at: Column) -> Step {
        let mut slot = match self.stage {
            Stage::Reserved { slot } => slot.saturating_add(1),
            _ => 0,
        };
        let nether = level.dimension_id() == NETHER;
        let mut next = reserved_anchor(h, level, nether, slot);
        if next == at {
            slot = slot.saturating_add(1);
            next = reserved_anchor(h, level, nether, slot);
        }
        self.stage = Stage::Reserved { slot };
        Step::Move(next)
    }
}

pub fn test_target(mode: &str) -> Option<(Place, Mode)> {
    let (dimension, at, mode) = match mode {
        "end" => (END, [512, -1, 512], Mode::TestBuild),
        "nether" => (NETHER, [336, -1, -352], Mode::TestBuild),
        "end-reserved" => (END, [512, -1, 512], Mode::TestReserved),
        "nether-reserved" => (NETHER, [336, -1, -352], Mode::TestReserved),
        _ => return None,
    };
    Some((
        Place {
            dimension: dimension.into(),
            pos: at,
            ..Default::default()
        },
        mode,
    ))
}

pub fn report_test(
    h: &mut dyn ServerHost,
    player: PlayerRef,
    dimension: &str,
    pos: Pos,
    result: Arrival,
) {
    let description = match result {
        Arrival::Natural => "safe terrain",
        Arrival::Built if dimension == END => "End stone islet",
        Arrival::Built => "netherrack pillar",
        Arrival::Reserved => "reserved landing",
    };
    let [x, y, z] = pos;
    p::msg(
        h,
        player,
        &format!("Rune landing test: {description} at {x}, {y}, {z}."),
    );
    eprintln!("SC rune landing test: {dimension} {description} [{x}, {y}, {z}]");
}

fn in_border(border: Option<[f64; 4]>, [x, z]: Column, margin: i32) -> bool {
    x.abs().max(z.abs()) < 29_999_984 - margin
        && border.is_none_or(|[a, b, c, d]| {
            f64::from(x - margin) + 0.5 > a
                && f64::from(x + margin) + 0.5 < c
                && f64::from(z - margin) + 0.5 > b
                && f64::from(z + margin) + 0.5 < d
        })
}

fn offsets(radius: i32, stride: usize, outside: i32) -> Vec<Column> {
    let mut values = (-radius..=radius)
        .step_by(stride)
        .flat_map(|dx| (-radius..=radius).step_by(stride).map(move |dz| [dx, dz]))
        .filter(|&[dx, dz]| dx.abs().max(dz.abs()) > outside)
        .collect::<Vec<_>>();
    values.sort_unstable_by_key(|&[dx, dz]| (dx * dx + dz * dz, dx, dz));
    values
}

fn reserved_anchor(h: &dyn Host, level: LevelRef, nether: bool, slot: u32) -> Column {
    // End's reserve starts outside the dragon island. Additional slots let
    // a blocked or unavailable reserve move without clearing player blocks.
    let [a, b, c, d] =
        level
            .world_border(h)
            .unwrap_or([-29_999_984., -29_999_984., 29_999_984., 29_999_984.]);
    let middle = |lo: f64, hi: f64| ((lo + hi) / 2.).floor() as i32;
    let border_axis = |value: i32, lo: f64, hi: f64| {
        let lo_inner = lo.ceil() as i32 + 4;
        let hi_inner = hi.floor() as i32 - 4;
        if lo_inner <= hi_inner {
            value.clamp(lo_inner, hi_inner)
        } else {
            middle(lo, hi)
        }
    };
    // Enumerate nearby chunk centers by increasing square ring.
    let mut remaining = slot;
    let mut radius = 0_i32;
    while remaining >= if radius == 0 { 1 } else { radius as u32 * 8 } {
        remaining -= if radius == 0 { 1 } else { radius as u32 * 8 };
        radius += 1;
    }
    let [dx, dz] = if radius == 0 {
        [0, 0]
    } else {
        let side = (remaining as i32) / (2 * radius);
        let along = (remaining as i32) % (2 * radius);
        match side {
            0 => [-radius + along, -radius],
            1 => [radius, -radius + along],
            2 => [radius - along, radius],
            _ => [-radius, radius - along],
        }
    };
    let origin = if nether { 8 } else { 1544 };
    [
        border_axis(origin + dx * 16, a, c),
        border_axis(origin + dz * 16, b, d),
    ]
}

fn air_id(id: &str) -> bool {
    matches!(
        id,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    )
}

fn id(h: &dyn Host, level: LevelRef, at: Pos) -> Option<String> {
    Some(level.block(h, at)?.id(h).owned_id().to_string())
}

fn dry_air(h: &dyn Host, level: LevelRef, at: Pos) -> bool {
    id(h, level, at).is_some_and(|name| air_id(&name))
}

fn hazard(name: &str) -> bool {
    name == "minecraft:bedrock"
        || name.contains("lava")
        || name.contains("fire")
        || name == "minecraft:magma_block"
        || name.ends_with("cactus")
        || name.contains("briar")
}

pub(crate) fn safe(h: &dyn Host, level: LevelRef, [x, y, z]: Pos, nether: bool) -> bool {
    (!nether || y <= ROOF)
        && id(h, level, [x, y - 1, z]).is_some_and(|name| !air_id(&name) && !hazard(&name))
        && dry_air(h, level, [x, y, z])
        && dry_air(h, level, [x, y + 1, z])
        && level
            .fluid_state(h, [x, y - 1, z])
            .is_none_or(|state| state.amount == 0)
        && level.block_face_sturdy(h, [x, y - 1, z], BlockFace::Up, SupportType::Full) == Some(true)
}

fn natural(h: &dyn Host, level: LevelRef, at: Column, nether: bool) -> Option<Pos> {
    static NEAR: OnceLock<Vec<Column>> = OnceLock::new();
    let (min, height) = level.height(h)?;
    let border = level.world_border(h);
    let targets = std::iter::once([0, 0])
        .chain(NEAR.get_or_init(|| offsets(7, 1, 0)).iter().copied())
        .map(|[dx, dz]| (at[0] + dx, at[1] + dz))
        .filter(|&(x, z)| in_border(border, [x, z], 0))
        .collect::<Vec<_>>();
    let mut answer = None;
    let _ =
        level.visit_surface_heights(h, &targets, Heightmap::WorldSurface, &mut |(x, z), top| {
            let Some(top) = top else {
                return std::ops::ControlFlow::Continue(());
            };
            let ceiling = (top + 1)
                .min(min + height - 1)
                .min(if nether { ROOF } else { i32::MAX });
            for feet in (min + 1..=ceiling).rev() {
                // Checking headroom first avoids block support calls inside solid terrain.
                if !dry_air(h, level, [x, feet, z]) {
                    continue;
                }
                if safe(h, level, [x, feet, z], nether) {
                    answer = Some([x, feet, z]);
                    return std::ops::ControlFlow::Break(());
                }
            }
            std::ops::ControlFlow::Continue(())
        });
    answer
}

fn launch(h: &dyn Host, level: LevelRef, at: Column, nether: bool, tick: u64) -> Option<Probe> {
    let generator = level.detached_generator(h)?;
    let border = level.world_border(h);
    WORKERS
        .try_update(Relaxed, Relaxed, |n| (n < MAX_WORKERS).then_some(n + 1))
        .ok()?;
    let keys = [
        "minecraft:air",
        "minecraft:cave_air",
        "minecraft:void_air",
        "minecraft:lava",
        "minecraft:water",
        "minecraft:bedrock",
        "minecraft:fire",
        "minecraft:soul_fire",
    ]
    .map(|id| h.block_key(id));
    let cancelled = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&cancelled);
    let done = std::thread::Builder::new()
        .name("SC rune landing".into())
        .spawn(move || {
            struct Slot;
            impl Drop for Slot {
                fn drop(&mut self) {
                    WORKERS.fetch_sub(1, Relaxed);
                }
            }
            let _slot = Slot;
            wider(&generator, at, nether, border, &keys, &stop)
        });
    match done {
        Ok(done) => Some(Probe {
            done: Some(done),
            cancelled,
            began: tick,
        }),
        Err(_) => {
            WORKERS.fetch_sub(1, Relaxed);
            None
        }
    }
}

fn wider(
    generator: &DetachedChunkGenerator,
    at: Column,
    nether: bool,
    border: Option<[f64; 4]>,
    keys: &[Option<BlockKey>; 8],
    stop: &AtomicBool,
) -> Option<Column> {
    static WIDE: OnceLock<Vec<Column>> = OnceLock::new();
    let candidates = WIDE
        .get_or_init(|| offsets(128, 8, 7))
        .iter()
        .map(|&[dx, dz]| [at[0] + dx, at[1] + dz])
        .filter(|&p| in_border(border, p, 0))
        .collect::<Vec<_>>();
    if !nether {
        let columns = candidates.iter().map(|&[x, z]| (x, z)).collect::<Vec<_>>();
        return generator
            .sample_surface_columns(&columns)
            .ok()?
            .into_iter()
            .zip(candidates)
            .find_map(|(column, at)| column.filter(|surface| surface.water.is_none()).map(|_| at));
    }
    let (air, excluded) = keys.split_at(3);
    let mut chunks = HashMap::new();
    for [x, z] in candidates {
        if stop.load(Relaxed) {
            return None;
        }
        let chunk = chunks.entry([x >> 4, z >> 4]).or_insert_with(|| {
            generator
                .generate_chunk([x >> 4, z >> 4], GenerationStage::Carvers)
                .ok()
        });
        let Some(chunk) = chunk.as_ref() else {
            continue;
        };
        let (x_local, z_local) = ((x & 15) as u8, (z & 15) as u8);
        let block = |y| {
            chunk
                .block_state(x_local, y, z_local)
                .map(|state| state.block())
        };
        let is_air = |y| block(y).is_some_and(|key| air.iter().any(|entry| *entry == Some(key)));
        for y in (chunk.min_y()..ROOF.min(chunk.min_y() + chunk.height() - 2)).rev() {
            if is_air(y + 1)
                && is_air(y + 2)
                && block(y)
                    .is_some_and(|key| !air.iter().chain(excluded).any(|entry| *entry == Some(key)))
            {
                return Some([x, z]);
            }
        }
    }
    None
}

fn construct(h: &mut dyn ServerHost, level: LevelRef, at: Column, nether: bool) -> Option<Pos> {
    let (min, height) = level.height(h)?;
    let border = level.world_border(h);
    let material = if nether {
        "minecraft:netherrack"
    } else {
        "minecraft:end_stone"
    };
    let block = h.block_state_id(material)?;
    let preferred = if nether { 34 } else { 60 };
    let max = (min + height - 3).min(if nether { ROOF - 2 } else { i32::MAX });
    let mut floors = (min + 4..=max).collect::<Vec<_>>();
    floors.sort_unstable_by_key(|&y| ((y - preferred).abs(), y));
    // Keep the construction near the aim, in already ticketed chunks.
    for [dx, dz] in [[0, 0], [8, 0], [-8, 0], [0, 8], [0, -8]] {
        let [x, z] = [at[0] + dx, at[1] + dz];
        if !in_border(border, [x, z], 2) {
            continue;
        }
        for &y in &floors {
            let Some(cells) = footprint(h, level, [x, y, z], nether, min) else {
                continue;
            };
            let feet = [x, y + 1, z];
            // Use exact observed block filters, including the three air variants
            // and lava in the stem. Each write is checked again on the server.
            let mut edit = BlockEdit {
                palette: vec![block.clone()],
                filters: vec![],
                runs: vec![],
            };
            for ([x, y, z], expected) in cells {
                let key = h.block_key(&expected)?;
                let filter = StatePredicate::block(key, &[]).ok()?;
                let index = edit
                    .filters
                    .iter()
                    .position(|other| *other == filter)
                    .unwrap_or_else(|| {
                        edit.filters.push(filter);
                        edit.filters.len() - 1
                    });
                edit.runs.push(BlockRun {
                    x,
                    z,
                    y,
                    height: 1,
                    surface: None,
                    block: 0,
                    only: Some(index as u32),
                });
            }
            if level.edit_blocks(h, &edit).ok() == Some(edit.runs.len() as u64)
                && safe(h, level, feet, nether)
            {
                return Some(feet);
            }
        }
    }
    None
}

fn footprint(
    h: &dyn Host,
    level: LevelRef,
    [x, y, z]: Pos,
    nether: bool,
    min: i32,
) -> Option<Vec<(Pos, String)>> {
    let width = if nether { 0 } else { 2 };
    let mut cells = Vec::new();
    // A clearance buffer keeps lava outside the Nether pad's headroom.
    for dx in -2..=2 {
        for dz in -2..=2 {
            if !dry_air(h, level, [x + dx, y + 1, z + dz])
                || !dry_air(h, level, [x + dx, y + 2, z + dz])
            {
                return None;
            }
            if dx.abs().max(dz.abs()) <= width {
                let at = [x + dx, y, z + dz];
                let name = id(h, level, at)?;
                if !air_id(&name) {
                    return None;
                }
                cells.push((at, name));
            }
        }
    }
    if nether {
        for base in (min..y).rev() {
            let at = [x, base, z];
            let name = id(h, level, at)?;
            if air_id(&name) || name == "minecraft:lava" {
                cells.push((at, name));
            } else if !name.contains("fire")
                && level
                    .fluid_state(h, at)
                    .is_none_or(|state| state.amount == 0)
                && level.block_face_sturdy(h, at, BlockFace::Up, SupportType::Full) == Some(true)
            {
                return Some(cells);
            } else {
                return None;
            }
        }
        None
    } else {
        for dx in -1..=1 {
            for dz in -1..=1 {
                let at = [x + dx, y - 1, z + dz];
                let name = id(h, level, at)?;
                if !air_id(&name) {
                    return None;
                }
                cells.push((at, name));
            }
        }
        Some(cells)
    }
}

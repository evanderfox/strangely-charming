//! Placement and removal of multipart stone statues.
use crate::harp_statue_parts::{PARTS_1, PARTS_2, WIZARD_PARTS_1, WIZARD_PARTS_2};
use mod_api::*;
use crate::dev_compat::{EntitySnapshot as _, OwnedResourceId as _};
use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex, OnceLock},
};

type Pos = [i32; 3];
const IDS: [&str; 4] = [
    "strangely_charming:harpist_statue",
    "strangely_charming:grand_harpist_statue",
    "strangely_charming:moonhollow_wizard_statue",
    "strangely_charming:grand_moonhollow_wizard_statue",
];
const FACING: [&str; 4] = ["north", "east", "south", "west"];
const UPDATE: BlockUpdateFlags = BlockUpdateFlags::CLIENTS;
static KEYS: OnceLock<[BlockKey; 4]> = OnceLock::new();
static CLEANUP: LazyLock<Mutex<HashSet<(String, Statue)>>> = LazyLock::new(Mutex::default);

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct Statue {
    origin: Pos,
    size: usize,
    facing: usize,
}

impl Statue {
    fn layout(size: usize) -> &'static [(Pos, &'static str)] {
        [PARTS_1, PARTS_2, WIZARD_PARTS_1, WIZARD_PARTS_2][size]
    }

    fn offset(pos: Pos, facing: usize) -> Pos {
        let [x, y, z] = pos;
        match facing {
            0 => [x, y, z],
            1 => [-z, y, x],
            2 => [-x, y, -z],
            _ => [z, y, -x],
        }
    }

    fn from_state(
        state: BlockState,
        at: Pos,
        describe: impl FnOnce(BlockState) -> Option<String>,
    ) -> Option<Self> {
        let size = KEYS.get()?.iter().position(|&k| k == state.block())?;
        let text = describe(state)?;
        let props = text.split_once('[')?.1.strip_suffix(']')?;
        let prop = |name| {
            props
                .split(',')
                .filter_map(|p| p.split_once('='))
                .find_map(|(k, v)| (k == name).then_some(v))
        };
        let facing = FACING.iter().position(|&f| Some(f) == prop("facing"))?;
        let part = prop("part")?;
        let (offset, _) = Self::layout(size).iter().find(|(_, p)| *p == part)?;
        let [x, y, z] = Self::offset(*offset, facing);
        Some(Self {
            origin: [at[0] - x, at[1] - y, at[2] - z],
            size,
            facing,
        })
    }

    fn cells(self, h: &dyn Host) -> Option<Vec<(Pos, BlockState)>> {
        Self::layout(self.size)
            .iter()
            .map(|&(offset, part)| {
                let [x, y, z] = Self::offset(offset, self.facing);
                let [a, b, c] = self.origin;
                let state = h.block_state_id(&format!(
                    "{}[facing={},part={part}]",
                    IDS[self.size], FACING[self.facing]
                ))?;
                Some(([a + x, b + y, c + z], state))
            })
            .collect()
    }
}

pub fn register(r: &mut dyn Registrar) {
    KEYS.get_or_init(|| IDS.map(|id| r.block_key(id)));
    for (size, id) in IDS.into_iter().enumerate() {
        let item = r.item_key(id);
        r.item_part(item, Placement(size));
        let block = r.block_key(id);
        r.block_part(block, Cleanup);
    }
}

#[derive(Clone, Copy)]
struct Placement(usize);

#[mod_api::sunrise_part]
impl ItemPart for Placement {
    fn use_on(&self, side: HostSide<'_>, e: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(h) = side else {
            return Some(InteractionResult::SuccessServer);
        };
        let p = h.player(e.player)?;
        let mode = p.game_mode(h)?;
        if !matches!(mode, GameMode::Survival | GameMode::Creative) {
            return Some(InteractionResult::Fail);
        }
        let level = p.level(h)?;
        let [px, _, pz] = p.entity().position(h)?;
        let [x, y, z] = e.pos;
        let (dx, dz) = (px - f64::from(x) - 0.5, pz - f64::from(z) - 0.5);
        let facing = if dx.abs() > dz.abs() {
            if dx > 0. { 1 } else { 3 }
        } else if dz < 0. {
            0
        } else {
            2
        };
        let statue = Statue {
            origin: [x, y + 1, z],
            size: self.0,
            facing,
        };
        if e.face != [0, 1, 0]
            || !place(
                h,
                level,
                p,
                statue,
                e.hand,
                e.stack,
                mode == GameMode::Creative,
            )
        {
            let _ = p.action_bar(
                h,
                Text::literal("The statue needs a clear space on a solid floor."),
            );
            return Some(InteractionResult::Fail);
        }
        Some(InteractionResult::SuccessServer)
    }
}

fn place(
    h: &mut dyn ServerHost,
    level: LevelRef,
    p: PlayerRef,
    statue: Statue,
    hand: Hand,
    stack: &ItemStack,
    creative: bool,
) -> bool {
    let Some(cells) = statue.cells(h) else {
        return false;
    };
    let Some(living) = h.living(p.entity()) else {
        return false;
    };
    let Some(border) = level.world_border(h) else {
        return false;
    };
    let old: Option<Vec<_>> = cells
        .iter()
        .map(|&(at @ [x, y, z], _)| {
            if f64::from(x) < border[0]
                || f64::from(z) < border[1]
                || (x + 1) as f64 > border[2]
                || (z + 1) as f64 > border[3]
            {
                return None;
            }
            if y == statue.origin[1]
                && level.block_face_sturdy(h, [x, y - 1, z], BlockFace::Up, SupportType::Full)
                    != Some(true)
            {
                return None;
            }
            let state = level.block_state(h, at)?;
            match state.block().id(h).owned_id().as_str() {
                "minecraft:air" | "minecraft:cave_air" => Some(state),
                _ => None,
            }
        })
        .collect();
    let Some(old) = old else { return false };
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for (at, _) in &cells {
        for i in 0..3 {
            min[i] = min[i].min(f64::from(at[i]));
            max[i] = max[i].max(f64::from(at[i] + 1));
        }
    }
    if level
        .entities_in(h, min, max)
        .is_none_or(|list| list.iter().any(|&e| h.living(e).is_some()))
    {
        return false;
    }

    let mut written = 0;
    for &(at, state) in &cells {
        if level.set_block(h, at, state, UPDATE) != Ok(true) {
            break;
        }
        written += 1;
    }
    let consumed = written == cells.len()
        && (creative || living.set_hand_item(h, hand, stack.clone().shrink(1)) == Ok(true));
    if !consumed {
        for (&(at, _), &state) in cells.iter().zip(&old).take(written) {
            let _ = level.set_block(h, at, state, UPDATE);
        }
        return false;
    }
    let [x, y, z] = statue.origin.map(f64::from);
    level.play_sound(
        h,
        "minecraft:block.stone.place",
        [x + 0.5, y, z + 0.5],
        SoundSource::Blocks,
        1.0,
        0.9,
        None,
    );
    true
}

pub(crate) fn is_wizard(id: &str) -> bool {
    IDS[2..].contains(&id)
}

pub fn shatter_wizard(h: &mut dyn ServerHost, level: LevelRef, at: Pos) {
    let Some(statue) = level.block_state(h, at)
        .and_then(|state| Statue::from_state(state, at, |s| h.block_state_string(s)))
        .filter(|statue| statue.size >= 2)
    else { return };
    let Some(cells) = statue.cells(h) else { return };
    if cells.iter().all(|&(pos, _)| level.is_loaded(h, pos)) && clear(h, level, &cells, None) {
        level.play_sound(h, "minecraft:block.stone.break", at.map(|v| f64::from(v) + 0.5),
            SoundSource::Blocks, 1.0, 0.8, None);
    }
}

/// Take out every other matching cell before the normal mining path awards one item.
pub fn break_at(h: &mut dyn ServerHost, level: LevelRef, at: Pos) -> Flow {
    let Some(statue) = level
        .block_state(h, at)
        .and_then(|s| Statue::from_state(s, at, |s| h.block_state_string(s)))
    else {
        return Flow::Continue;
    };
    if statue.size >= 2 { return Flow::Cancel; }
    let Some(cells) = statue.cells(h) else {
        return Flow::Cancel;
    };
    if cells.iter().any(|&(p, _)| !level.is_loaded(h, p)) {
        return Flow::Cancel;
    }
    clear(h, level, &cells, Some(at));
    Flow::Continue
}

/// Only one cell from a given sculpture may contribute vanilla explosion loot.
pub fn explosion(h: &dyn ServerHost, e: &mut ExplosionDetonateEvent<'_>) {
    let Some(level) = h.level(&e.dimension.to_string()) else {
        return;
    };
    let mut hit = HashSet::new();
    e.blocks.retain(|&at| {
        level
            .block_state(h, at)
            .and_then(|s| Statue::from_state(s, at, |s| h.block_state_string(s)))
            .is_none_or(|statue| statue.size < 2 && hit.insert(statue))
    });
}

#[derive(Clone, Copy)]
struct Cleanup;

#[mod_api::sunrise_part]
impl BlockPart for Cleanup {
    fn on_block_state_change(&self, level: LevelSide<'_>, e: &mut OnBlockStateChangeEvent) {
        let LevelSide::Server(h) = level else { return };
        if e.old.block() == e.new.block() || e.state != e.old {
            return;
        }
        let at = [e.pos.x, e.pos.y, e.pos.z];
        if let Some(statue) = Statue::from_state(e.old, at, |s| h.state_string(s)) {
            CLEANUP
                .lock()
                .unwrap()
                .insert((e.dimension.key().id().to_owned(), statue));
        }
    }
}

fn clear(
    h: &mut dyn ServerHost,
    level: LevelRef,
    cells: &[(Pos, BlockState)],
    except: Option<Pos>,
) -> bool {
    let Some(air) = h.block_state_id("minecraft:air") else {
        return false;
    };
    let mut complete = true;
    for &(at, expected) in cells {
        if Some(at) == except {
            continue;
        }
        match level.block_state(h, at) {
            Some(current) if current == expected => {
                complete &= level.set_block(h, at, air, UPDATE) == Ok(true);
            }
            None => complete = false,
            _ => {}
        }
    }
    complete
}

pub fn tick(h: &mut dyn ServerHost) {
    let pending = std::mem::take(&mut *CLEANUP.lock().unwrap());
    for (dimension, statue) in pending {
        let Some(level) = h.level(&dimension) else {
            continue;
        };
        let Some(cells) = statue.cells(h) else {
            continue;
        };
        // A new complete sculpture may have been placed at this origin since
        // the old one was removed. Preserve it.
        if cells
            .iter()
            .all(|&(at, s)| level.block_state(h, at) == Some(s))
        {
            continue;
        }
        if !clear(h, level, &cells, None) {
            CLEANUP.lock().unwrap().insert((dimension, statue));
        }
    }
}

pub fn reset() {
    CLEANUP.lock().unwrap().clear();
}

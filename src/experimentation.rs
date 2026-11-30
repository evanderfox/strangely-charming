//! Pearl research and natural-ring generation for the three vanilla dimensions.
use crate::progression::{self as p, Place};
use mod_api::*;
use std::{
    collections::BTreeMap,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
static NEW: Mutex<Vec<(String, [i32; 2])>> = Mutex::new(Vec::new());
static SERIAL: AtomicU64 = AtomicU64::new(0);
static WARN: LazyLock<Mutex<BTreeMap<u128, u64>>> = LazyLock::new(|| Mutex::new(BTreeMap::new()));
pub fn generated(e: &ChunkLoadEvent<'_>) {
    if !crate::showcase::in_workshop()
        && crate::config::game().rune_circle_frequency > 0
        && e.new
        && matches!(
            e.dimension,
            "minecraft:overworld" | "minecraft:the_nether" | "minecraft:the_end"
        )
        && e.chunk[0].rem_euclid(48) == 0
        && e.chunk[1].rem_euclid(48) == 0
    {
        NEW.lock().unwrap().push((e.dimension.into(), e.chunk));
    }
}
pub fn tick(h: &mut dyn ServerHost) {
    let mut v = NEW.lock().unwrap();
    if crate::showcase::in_workshop() {
        v.clear();
        return;
    }
    let mut done = vec![];
    for (i, (dim, c)) in v.iter().enumerate().take(8) {
        let Some(l) = h.level(dim) else { continue };
        let x = c[0] * 16 + 7;
        let z = c[1] * 16 + 7;
        if !l.is_loaded(h, [x, 64, z]) {
            continue;
        }
        let Some((min, height)) = l.height(h) else {
            continue;
        };
        let mut y = None;
        let ceiling = if dim == "minecraft:the_nether" {
            (min + height - 5).min(116)
        } else {
            min + height - 5
        };
        for yy in (min..ceiling).rev() {
            if !(1..=4).all(|dy| {
                l.block(h, [x, yy + dy, z]).is_some_and(|b| {
                    matches!(b.id(h).owned_id().as_str(), "minecraft:air" | "minecraft:cave_air")
                })
            }) {
                continue;
            }
            if l.block(h, [x, yy, z]).is_some_and(|b| {
                !matches!(
                    b.id(h).owned_id().as_str(),
                    "minecraft:air"
                        | "minecraft:cave_air"
                        | "minecraft:water"
                        | "minecraft:lava"
                        | "minecraft:bedrock"
                )
            }) {
                y = Some(yy);
                break;
            }
        }
        let Some(y) = y else {
            done.push(i);
            continue;
        };
        // Generation must never destroy protected terrain or somebody's container.
        let blocked = crate::terrain::RING.iter().any(|&(dx, dz)| {
            (0..=3).any(|dy| {
                l.block(h, [x + dx, y + dy, z + dz]).is_none_or(|b| {
                    let id = b.id(h).owned_id();
                    id == "minecraft:bedrock"
                        || id.contains("chest")
                        || id.contains("barrel")
                        || id.contains("shulker")
                        || id.contains("end_portal")
                        || id.contains("respawn_anchor")
                        || id.ends_with("_bed")
                })
            })
        });
        if blocked {
            done.push(i);
            continue;
        }
        let seed = l.seed(h).unwrap_or(0);
        let k = crate::regions::hash(seed, c[0], c[1]);
        if (k >> 32) % 100 >= crate::config::game().rune_circle_frequency as u64 {
            done.push(i);
            continue;
        }
        for (n, (dx, dz)) in crate::terrain::RING.iter().enumerate() {
            let g = ((k % 26) as usize + 7 * n) % 26;
            let q = [x + dx, y + 3, z + dz];
            if let Some(block) = h.block_state_id(&format!(
                "strangely_charming:runic_capstone_{g}[facing={}]",
                crate::runic_sites::facing(*dx, *dz)
            )) {
                for dy in 0..3 {
                    if let Some(s) = h.block_state_id("minecraft:stone_bricks") {
                        let _ = l.set_block(h, [q[0], y + dy, q[2]], s, BlockUpdateFlags::CLIENTS);
                    }
                }
                let _ = l.set_block(h, q, block, BlockUpdateFlags::CLIENTS);
            }
        }
        done.push(i);
    }
    for i in done.into_iter().rev() {
        v.remove(i);
    }
}
/// Show the nearest loaded circle with at least one surviving rune.
pub fn locate(h: &mut dyn ServerHost, player: PlayerRef) {
    let Some(level) = player.level(h) else { return };
    let Some([x, _, z]) = player.entity().position(h) else { return };
    let Some((min, height)) = level.height(h) else { return };
    let center_x = (x as i32 - 7).div_euclid(768);
    let center_z = (z as i32 - 7).div_euclid(768);
    let mut candidates = Vec::new();
    if p::valid_dim(level.dimension_id()) && level.dimension_id() != crate::LEVEL {
        for cx in center_x - 1..=center_x + 1 {
            for cz in center_z - 1..=center_z + 1 {
                let [rx, rz] = [cx * 768 + 7, cz * 768 + 7];
                if level.is_loaded(h, [rx, min, rz]) {
                    let distance = (x - rx as f64).powi(2) + (z - rz as f64).powi(2);
                    candidates.push((distance, rx, rz));
                }
            }
        }
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, x, z) in candidates {
        for y in (min..min + height).rev() {
            if crate::terrain::RING.iter().any(|&(dx, dz)| {
                level.block(h, [x + dx, y, z + dz]).is_some_and(|block| {
                    block.id(h).owned_id().starts_with("strangely_charming:runestone_")
                })
            }) {
                p::msg(h, player, &format!("Rune circle near X {x}, Y {}, Z {z}.", y - 2));
                return;
            }
        }
    }
    p::msg(h, player, "There is no rune circle in the currently loaded vanilla terrain.");
}

pub const NEED_BREAKER: &str = "I need a runebreaker to break this";

pub fn warn(h: &mut dyn ServerHost, player: PlayerRef) {
    let now = player.level(h).and_then(|l| l.game_time(h)).unwrap_or(0) as u64;
    let mut w = WARN.lock().unwrap();
    if w.get(&player.uuid()).is_none_or(|t| now >= *t) {
        p::msg(h, player, NEED_BREAKER);
        w.insert(player.uuid(), now + 200);
    }
}
pub fn preview(h: &dyn ServerHost, player: PlayerRef, at: [i32; 3], g: u8) -> Option<Place> {
    let l = player.level(h)?;
    if let Some(saved) = crate::destinations::existing(h, l.dimension_id(), at, g) {
        return Some(saved);
    }
    projected(h, l, at, g)
}
fn projected(h: &dyn ServerHost, l: LevelRef, at: [i32; 3], g: u8) -> Option<Place> {
    let seed = l.seed(h)?;
    if l.dimension_id() == crate::LEVEL {
        let (x, y, z, k) = crate::terrain::circle(seed, at[0], at[2]);
        if y + 3 == at[1] {
            if let Some(n) = crate::terrain::RING.iter()
                .position(|(a,b)| x+a == at[0] && z+b == at[2])
            {
                if (((k % 26) as usize + 7 * n) % 26) as u8 == g {
                    let site = crate::landmarks::destination(crate::landmarks::ROUTES[n], seed, x, z)?;
                    return Some(Place {
                        dimension: crate::LEVEL.into(), pos: site.landing(),
                        name: site.kind.name().into(), ..Default::default()
                    });
                }
            }
        }
    }
    crate::rune_routes::preview(h, l, at, g)
}
pub fn start_jump(h: &mut dyn ServerHost, player: PlayerRef, to: Place, g: u8, outcome: u8,
    route: Option<crate::loremaster::tracking::TripOrigin>,
) {
    if crate::gateway::queue_capstone(h, player, to, Some(g), outcome >= 3, outcome == 4, route,
        crate::onboarding::CapstoneArrival::Destination)
        && outcome == 2
        && p::read(h, player).is_some_and(|data| data.known != p::ALL)
    {
        p::msg(h, player, "that worked, but I didn't learn anything");
    }
}
pub fn circle_glyph(id: &str) -> Option<u8> {
    if id.starts_with("strangely_charming:runic_capstone_") {
        return p::glyph(id);
    }
    if !id.starts_with("strangely_charming:runestone_")
        || id.starts_with("strangely_charming:runestone_amethyst_")
    {
        return None;
    }
    p::glyph(id)
}
pub fn use_pearl(
    h: &mut dyn ServerHost,
    player: PlayerRef,
    at: [i32; 3],
    rune_pearl: bool,
) -> bool {
    if !crate::config::game().pearl_research {
        return false;
    }
    let Some(l) = player.level(h) else {
        return false;
    };
    let Some(g) = l.block(h, at).and_then(|b| circle_glyph(&b.id(h).owned_id())) else {
        return false;
    };
    let Some(data) = p::read(h, player) else {
        return true;
    };
    crate::onboarding::attempt(h, player);
    let now = l.game_time(h).unwrap_or(0);
    let n = crate::regions::hash(
        l.seed(h).unwrap_or(0) ^ now ^ (SERIAL.fetch_add(1, Ordering::Relaxed) as i64),
        player.uuid() as i32,
        at[0],
    );
    let roll = n % 100;
    let known = p::learned(&data, g);
    let outcome = outcome(known, rune_pearl, roll as u8);
    let outcome = if !crate::config::game().mishaps && matches!(outcome, 1 | 5..=8) {
        0
    } else {
        outcome
    };
    match outcome {
        0 => p::msg(h, player, "it had no effect"),
        1 => {
            let mut to = Place { dimension: l.dimension_id().into(), ..Default::default() };
            to.pos = [
                at[0] + (n % 801) as i32 - 400,
                0,
                at[2] + ((n >> 20) % 801) as i32 - 400,
            ];
            crate::gateway::queue_capstone(h, player, to, None, false, false, None,
                crate::onboarding::CapstoneArrival::Misdirection);
            p::msg(h, player, "that didn't go according to plan!");
        }
        2..=4 => {
            let Some(to) = preview(h, player, at, g) else { return false };
            let route = crate::loremaster::tracking::circle_route(h, player, at, rune_pearl);
            if to.rune_arrival.is_some() || !to.name.is_empty()
                || crate::destinations::existing(h, l.dimension_id(), at, g).is_some()
            {
                if let Some(to) = crate::destinations::bind(h, l.dimension_id(), at, g, || Some(to)) {
                    start_jump(h, player, to, g, outcome, route);
                } else {
                    p::msg(h, player, "Could not save this rune's destination. Try again.");
                }
            } else if !crate::route_worker::push(h, l, crate::route_worker::Jump {
                player: player.uuid(), at, glyph: g, outcome, route, to,
            }) {
                p::msg(h, player, "The rune is busy. Try again in a moment.");
            }
        }
        _ => {
            let Some(name) = player.name(h).map(str::to_owned) else {
                return true;
            };
            if let Some(living) = h.living(player.entity()) {
                let applied = match outcome {
                    5 | 6 => {
                        let health =
                            living
                                .health(h)
                                .unwrap_or(20.)
                                .min(if outcome == 5 { 2. } else { 4. });
                        let mut applied = living.set_health(h, health);
                        for _ in 0..if outcome == 5 { 2 } else { 1 } {
                            if let Some(pos) = player.entity().position(h) {
                                applied |= h.commands().run_command(&format!("execute in {} run summon {} {} {} {} {{Tags:[\"sc_rune_mishap\"]}}",l.dimension_id(),if outcome==5{"minecraft:creeper"}else{"minecraft:zombie"},pos[0]+3.,pos[1],pos[2]));
                            }
                        }
                        p::msg(h, player, if outcome == 5 { "Ahhh!!" } else { "oh no!" });
                        applied
                    }
                    7 => {
                        let applied = h.commands().run_command(&format!(
                            "execute at {name} run summon minecraft:tnt ~ ~ ~ {{fuse:1s}}"
                        ));
                        p::msg(h, player, "ouch");
                        applied
                    }
                    _ => {
                        let applied = player.entity().position(h)
                            .is_some_and(|pos| l.strike_lightning(h, pos, false));
                        p::msg(h, player, "ouch");
                        applied
                    }
                };
                if applied { crate::onboarding::mishap(h, player); }
            }
        }
    }
    true
}

pub fn reset() {
    NEW.lock().unwrap().clear();
    WARN.lock().unwrap().clear();
}

/// Exact mutually exclusive weights; known glyphs never teach more knowledge.
pub fn outcome(known: bool, rune: bool, roll: u8) -> u8 {
    let roll = roll.min(99);
    if known {
        return if !rune && roll < 25 { 0 } else { 2 };
    }
    if rune {
        return if roll < 80 {
            3
        } else if roll < 98 {
            2
        } else {
            4
        };
    }
    match roll {
        0..=24 => 0,
        25..=34 => 1,
        35..=59 => 2,
        60..=74 => 3,
        75..=79 => 5,
        80..=84 => 6,
        85..=94 => 7,
        _ => 8,
    }
}

static NEXT_RUNE_SOUND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct RuneSounds(SoundEventKey);

#[mod_api::sunrise_part]
impl BlockPart for RuneSounds {
    fn sound_type(&self, _: LevelSide<'_>, event: &mut SoundTypeEvent<'_>) {
        if event.cause == BlockSoundCause::Break {
            // The server chooses the sound using the actual breaker and hand.
            event.sound.break_sound = self.0.clone();
        }
    }

    fn on_destroyed_by_player(
        &self, h: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        if let Some(level) = h.player(event.player).and_then(|p| p.level(h)) {
            let sound = if event.tool.is_some_and(|tool| {
                tool.item().id(h).owned_id() == "strangely_charming:runebreaker"
            }) {
                if NEXT_RUNE_SOUND.fetch_xor(true, std::sync::atomic::Ordering::Relaxed) {
                    "strangely_charming:block.rune_break2"
                } else {
                    "strangely_charming:block.rune_break"
                }
            } else {
                "minecraft:block.glass.break"
            };
            level.play_sound(
                h, sound, event.pos.map(|v| f64::from(v) + 0.5),
                SoundSource::Blocks, 0.8, 1.0, None,
            );
        }
        None
    }
}

pub fn register_rune_sounds(r: &mut dyn Registrar) {
    for material in ["", "amethyst_", "ashlar_", "calcite_", "stone_", "terracotta_", "tuff_"] {
        for rune in 0..26 {
            let key = r.block_key(&format!("strangely_charming:runestone_{material}{rune}"));
            r.block_part(key, RuneSounds(SoundEventKey::parse("strangely_charming:block.rune_break_silent").unwrap()));
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _};

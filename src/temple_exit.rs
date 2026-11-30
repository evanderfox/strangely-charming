//! An ashlar temple exit uses the player's own respawn point and keeps their state.
use mod_api::*;
use std::{
    collections::BTreeMap,
    sync::{Mutex, OnceLock},
};

pub const DIMENSION: &str = "strangely_charming:outerlands";
pub const PORTAL: &str = "strangely_charming:temple_exit";
const OVERWORLD: &str = "minecraft:overworld";
static TICKET: OnceLock<TicketController> = OnceLock::new();
static PENDING: Mutex<BTreeMap<u128, Departure>> = Mutex::new(BTreeMap::new());

struct Departure {
    dimension: String,
    pos: [i32; 3],
    facing: [f32; 2],
    check_anchor: bool,
    world_spawn: bool,
    since: u64,
    requested: bool,
}

pub fn register(registrar: &mut dyn Registrar) {
    TICKET.get_or_init(|| registrar.register_ticket_controller("temple_exit", None));
}

pub fn reset() {
    PENDING.lock().unwrap().clear();
}

fn point(pos: BlockPos) -> [i32; 3] {
    [pos.x, pos.y, pos.z]
}

fn temple_block(host: &dyn ServerHost, player: PlayerRef) -> Option<LevelRef> {
    let level = player.level(host)?;
    let pos = player.entity().block_position(host)?;
    (level.dimension_id() == DIMENSION
        && level
            .block(host, pos)
            .is_some_and(|block| block.id(host).owned_id() == PORTAL)
        && player.game_mode(host) != Some(GameMode::Spectator)
        && host
            .living(player.entity())
            .is_some_and(|living| living.alive(host) == Some(true)))
    .then_some(level)
}

fn target(host: &dyn ServerHost, player: PlayerRef, now: u64, fallback: bool) -> Departure {
    if !fallback
        && let Some(Some(spawn)) = player.respawn_config(host)
        && spawn.position.dimension().to_string() != DIMENSION
    {
        return Departure {
            dimension: spawn.position.dimension().to_string(),
            pos: point(spawn.position.pos()),
            facing: [spawn.yaw, 0.],
            check_anchor: !spawn.forced,
            world_spawn: false,
            since: now,
            requested: false,
        };
    }
    if let Some(spawn) = host
        .level(OVERWORLD)
        .and_then(|world| world.respawn_data(host))
    {
        return Departure {
            dimension: OVERWORLD.into(),
            pos: point(spawn.position.pos()),
            facing: [spawn.yaw, spawn.pitch],
            check_anchor: false,
            world_spawn: true,
            since: now,
            requested: false,
        };
    }
    Departure {
        dimension: OVERWORLD.into(),
        pos: [0, 64, 0],
        facing: [0.; 2],
        check_anchor: false,
        world_spawn: true,
        since: now,
        requested: false,
    }
}

fn ticket(host: &mut dyn ServerHost, who: u128, trip: &Departure, force: bool) {
    if let (Some(level), Some(controller)) = (host.level(&trip.dimension), TICKET.get()) {
        let [x, _, z] = trip.pos;
        // The safe landing can cross a chunk edge.
        for (x, z) in [
            (x - 6, z - 6),
            (x + 6, z - 6),
            (x - 6, z + 6),
            (x + 6, z + 6),
        ]
        .map(|(x, z)| (x.div_euclid(16), z.div_euclid(16)))
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>()
        {
            if let Some(chunk) = level.chunk_ref(host, [x, z]) {
                chunk.set_mod_forced(host, *controller, TicketOwner::Entity(who), force, false);
            }
        }
    }
}

fn load(host: &mut dyn ServerHost, who: u128, trip: &Departure) {
    if host.level(&trip.dimension).is_none() {
        host.commands().run_command(&format!(
            "execute in {} run forceload query",
            trip.dimension
        ));
    }
    ticket(host, who, trip, true);
}

fn safe(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<[f64; 3]> {
    let [x, y, z] = pos;
    let [cx, cy, cz] = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
    let floor = [x, y - 1, z];
    let bounds = [cx - 0.3, cy, cz - 0.3, cx + 0.3, cy + 1.8, cz + 0.3];
    if !level.is_loaded(host, pos)
        || level
            .world_border(host)
            .is_some_and(|[left, front, right, back]| {
                cx - 0.3 < left || cx + 0.3 >= right || cz - 0.3 < front || cz + 0.3 >= back
            })
        || level.block_face_sturdy(host, floor, BlockFace::Up, SupportType::Full) != Some(true)
        || level.block(host, floor).is_none_or(|b| {
            matches!(
                b.id(host).owned_id().as_str(),
                "minecraft:magma_block"
                    | "minecraft:cactus"
                    | "minecraft:campfire"
                    | "minecraft:soul_campfire"
                    | "minecraft:pointed_dripstone"
                    | "minecraft:sweet_berry_bush"
                    | "minecraft:powder_snow"
            )
        })
        || ![pos, [x, y + 1, z]].into_iter().all(|at| {
            level.block(host, at).is_some_and(|b| {
                matches!(
                    b.id(host).owned_id().as_str(),
                    "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                )
            })
        })
        || level.has_collisions(host, bounds) == Some(true)
    {
        return None;
    }
    Some([cx, cy, cz])
}

fn landing(host: &dyn ServerHost, level: LevelRef, trip: &Departure) -> Option<[f64; 3]> {
    if trip.check_anchor {
        let block = level.block(host, trip.pos)?;
        let id = block.id(host).owned_id();
        let anchor = id == "minecraft:respawn_anchor"
            && (1..=4).any(|n| {
                host.block_state_id(&format!("minecraft:respawn_anchor[charges={n}]"))
                    == level.block_state(host, trip.pos)
            });
        if !id.ends_with("_bed") && !anchor {
            return None;
        }
    }
    let [x, y, z] = trip.pos;
    static OFFSETS: OnceLock<Vec<[i32; 3]>> = OnceLock::new();
    let offsets = OFFSETS.get_or_init(|| {
        let mut result = Vec::new();
        for dx in -6..=6 {
            for dz in -6..=6 {
                for dy in -3..=3 {
                    result.push([dx, dy, dz]);
                }
            }
        }
        result.sort_by_key(|&[dx, dy, dz]| dx * dx + dy * dy + dz * dz);
        result
    });
    offsets
        .iter()
        .find_map(|[a, b, c]| safe(host, level, [x + a, y + b, z + c]))
        .or_else(|| {
            if !trip.world_spawn {
                return None;
            }
            let (low, height) = level.height(host)?;
            (low + 1..low + height - 1)
                .rev()
                .find_map(|y| safe(host, level, [x, y, z]))
        })
}

pub fn command_return(host: &mut dyn ServerHost, player: PlayerRef) -> bool {
    let Some(level) = player.level(host).filter(|level| level.dimension_id() == DIMENSION) else {
        return false;
    };
    let who = player.uuid();
    let now = level.game_time(host).unwrap_or(0).max(0) as u64;
    let mut trip = target(host, player, now, false);
    trip.requested = true;
    load(host, who, &trip);
    if let Some(previous) = PENDING.lock().unwrap().insert(who, trip) {
        ticket(host, who, &previous, false);
    }
    true
}

pub fn tick(host: &mut dyn ServerHost, now: u64) {
    if now % 4 != 0 {
        return;
    }
    let mut pending = std::mem::take(&mut *PENDING.lock().unwrap());
    for player in host.players().server_players() {
        let who = player.uuid();
        let Some(_) = temple_block(host, player) else {
            continue;
        };
        if !pending.contains_key(&who) {
            let trip = target(host, player, now, false);
            load(host, who, &trip);
            pending.insert(who, trip);
        }
    }
    pending.retain(|&who, trip| {
        let Some(player) = host
            .player(who)
            .filter(|&p| if trip.requested {
                p.level(host).is_some_and(|level| level.dimension_id() == DIMENSION)
            } else { temple_block(host, p).is_some() })
        else {
            ticket(host, who, trip, false);
            return false;
        };
        if let Some(level) = host.level(&trip.dimension)
            && level.is_loaded(host, trip.pos)
            && let Some(to) = landing(host, level, trip)
        {
            let moved =
                player
                    .entity()
                    .teleport_to_level(host, &trip.dimension, to, Some(trip.facing));
            if moved {
                ticket(host, who, trip, false);
            }
            return !moved;
        }
        if now.saturating_sub(trip.since) >= 100 {
            ticket(host, who, trip, false);
            if !trip.world_spawn {
                let requested = trip.requested;
                *trip = target(host, player, now, true);
                trip.requested = requested;
                load(host, who, trip);
            } else {
                let _ =
                    player.action_bar(host, Text::literal("No safe return point is available."));
                trip.since = now;
                load(host, who, trip);
            }
        }
        true
    });
    *PENDING.lock().unwrap() = pending;
}

pub fn frame(c: &mut dyn ChunkAccess, [x, y, z]: [i32; 3], bricks: BlockState, portal: BlockState) {
    // Terrain generation owns columns, including a frame that straddles a chunk boundary.
    let chunk = c.pos();
    if z.div_euclid(16) != chunk.z {
        return;
    }
    for dx in -2..=2 {
        if (x + dx).div_euclid(16) != chunk.x {
            continue;
        }
        for dy in 0..=4 {
            c.set_block(
                [x + dx, y + dy, z],
                if dx.abs() == 2 || dy == 0 || dy == 4 {
                    bricks
                } else {
                    portal
                },
            );
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _};

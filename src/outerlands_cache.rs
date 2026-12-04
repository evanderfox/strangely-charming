//! Worldgen marks fixture locations. The server installs their block entities
//! after the chunk loads, when the November SDK permits changing the world.
use mod_api::*;
use std::{
    collections::BTreeSet,
    sync::{Mutex, OnceLock},
};

pub type Pos = [i32; 3];
pub const CHEST: &str = "minecraft:chest";
pub const SPAWNER: &str = "minecraft:spawner";
const CACHE_MARKER: &str = "strangely_charming:outerlands_cache_marker";
const GUARD_MARKER: &str = "strangely_charming:outerlands_guard_marker";
const ROOM_LIGHT: &str = ",custom_spawn_rules:{block_light_limit:{min_inclusive:0,max_inclusive:15},sky_light_limit:{min_inclusive:0,max_inclusive:15}}";
static MARKERS: OnceLock<[BlockKey; 2]> = OnceLock::new();
static PENDING: Mutex<BTreeSet<[i32; 2]>> = Mutex::new(BTreeSet::new());

pub fn register(r: &mut dyn Registrar) {
    MARKERS.get_or_init(|| [CACHE_MARKER, GUARD_MARKER].map(|id| r.block_key(id)));
}

pub fn reset() {
    PENDING.lock().unwrap().clear();
}

pub fn load(event: &ChunkLoadEvent<'_>) {
    if event.dimension == crate::LEVEL {
        PENDING.lock().unwrap().insert(event.chunk);
    }
}

pub fn unload(event: &ChunkUnloadEvent<'_>) {
    if event.dimension == crate::LEVEL {
        PENDING.lock().unwrap().remove(&event.chunk);
    }
}

/// An independent, deterministic allocation roll for each structure family.
pub fn selected(seed: i64, [x, _, z]: Pos, salt: i64, percent: u64) -> bool {
    crate::regions::hash(seed ^ salt, x, z) % 100 < percent
}

pub fn chest(chunk: &mut dyn ChunkAccess, at: Pos, chest: BlockState, biome: usize) -> bool {
    let Some(&[key, _]) = MARKERS.get() else {
        return false;
    };
    let property = |name| chunk.metadata().property(chest, name).ok().flatten();
    let state = chunk.state_with(
        key,
        &[
            ("region", crate::regions::NAMES[biome]),
            ("facing", property("facing").unwrap_or("north")),
            ("wet", property("waterlogged").unwrap_or("false")),
        ],
    );
    chunk.set_block(at, state)
}

pub fn spawner(chunk: &mut dyn ChunkAccess, at: Pos, mob: &str, lit: bool) {
    let Some(&[_, key]) = MARKERS.get() else {
        return;
    };
    let state = chunk.state_with(
        key,
        &[
            ("guard", mob.strip_prefix("minecraft:").unwrap_or(mob)),
            ("lit_room", if lit { "true" } else { "false" }),
        ],
    );
    chunk.set_block(at, state);
}

pub fn tick(host: &mut dyn ServerHost) {
    let (Some(&markers), Some(level)) = (MARKERS.get(), host.level(crate::LEVEL)) else {
        return;
    };
    let Some(seed) = level.seed(host) else { return };
    let pending: Vec<_> = {
        let mut pending = PENDING.lock().unwrap();
        (0..48).map_while(|_| pending.pop_first()).collect()
    };
    for column in pending {
        let Some(chunk) = level.chunk_ref(host, column) else {
            continue;
        };
        let sections: BTreeSet<_> = markers
            .into_iter()
            .filter_map(|key| chunk.sections_with_block(host, key))
            .flatten()
            .collect();
        if sections.is_empty() {
            continue;
        }
        let Some(snapshot) = chunk.snapshot(host) else {
            continue;
        };
        let mut fixtures = Vec::new();
        for section in sections {
            for lx in 0..16 {
                for lz in 0..16 {
                    for y in section * 16..(section + 1) * 16 {
                        let Some(state) = snapshot.block_state(lx, y, lz) else {
                            continue;
                        };
                        if markers.contains(&state.block()) {
                            fixtures.push((
                                [
                                    column[0] * 16 + i32::from(lx),
                                    y,
                                    column[1] * 16 + i32::from(lz),
                                ],
                                state,
                            ));
                        }
                    }
                }
            }
        }
        drop(snapshot);
        for (at, state) in fixtures {
            if level.block_state(host, at) != Some(state) {
                continue;
            }
            let property = |name| level.block_property(host, at, name);
            if state.block() == markers[0] {
                let Some(region) = property("region") else {
                    continue;
                };
                let Some(biome) = crate::regions::NAMES
                    .iter()
                    .position(|name| *name == region)
                else {
                    continue;
                };
                let Some(facing) = property("facing") else {
                    continue;
                };
                let Some(wet) = property("wet") else { continue };
                let table = crate::treasure::exploration_table(biome);
                let [x, y, z] = at;
                let loot_seed = crate::regions::hash(seed ^ i64::from(y), x, z) as i64;
                let chest = format!(
                    r#"{CHEST}[facing={facing},waterlogged={wet}]{{LootTable:"{table}",LootTableSeed:{loot_seed}L}}"#
                );
                install(host, level, at, &chest);
            } else {
                let Some(guard) = property("guard") else {
                    continue;
                };
                let lit = property("lit_room").as_deref() == Some("true");
                let mob = format!("minecraft:{guard}");
                install_spawner(host, level, at, &mob, lit, 18, 4);
            }
        }
    }
}

fn install(host: &mut dyn ServerHost, level: LevelRef, [x, y, z]: Pos, block: &str) {
    let dimension = level.dimension_id();
    let _ = host.commands().run_command(&format!(
        "execute in {dimension} run setblock {x} {y} {z} {block}"
    ));
}

fn install_spawner(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: Pos,
    mob: &str,
    lit: bool,
    player_range: u8,
    spawn_range: u8,
) {
    let light = if lit { ROOM_LIGHT } else { "" };
    install(
        host,
        level,
        at,
        &format!(
            r#"{SPAWNER}{{SpawnData:{{entity:{{id:"{mob}"}}{light}}},Delay:50s,MinSpawnDelay:170s,MaxSpawnDelay:310s,SpawnCount:2s,MaxNearbyEntities:4s,RequiredPlayerRange:{player_range}s,SpawnRange:{spawn_range}s}}"#
        ),
    );
}

/// Install a guard in an authored room after all its tiles have been placed.
pub fn room_spawner(host: &mut dyn ServerHost, level: LevelRef, at: Pos, mob: &str) -> bool {
    use crate::dev_compat::OwnedResourceId;
    let Some(block) = level.block(host, at) else {
        return false;
    };
    match block.id(host).owned_id().as_str() {
        SPAWNER => return true,
        "minecraft:air" | "minecraft:cave_air" => {}
        _ => return false,
    }
    install_spawner(host, level, at, mob, true, 16, 3);
    level
        .block(host, at)
        .is_some_and(|block| block.id(host).owned_id() == SPAWNER)
}

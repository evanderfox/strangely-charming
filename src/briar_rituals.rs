//! Briar Fields ritual retinues and vault spawner configuration.
use crate::landmarks::{self, Kind, Pos, Site, add};
use mod_api::*;

pub const RETINUE_SEAL: &str = "strangely_charming:ritual_retinue_seal";
pub const BONE_SUMMON: &str = "sc_ritual_bone_summon";
const TEMPLE_STONE: &str = "strangely_charming:temple_ashlar_bricks";

pub fn seal(site: Site) -> Pos {
    add(site.center, [0, -1, 0])
}

pub fn monsters_enabled(h: &dyn Host, level: LevelRef) -> bool {
    level.difficulty(h).as_deref() != Some("peaceful")
        && ["spawn_mobs", "spawn_monsters"].into_iter().all(|rule| {
            !matches!(
                level.game_rule(h, rule),
                Ok(Some(GameRuleValue::Bool(false)))
            )
        })
}

pub fn tick(h: &mut dyn ServerHost, tick: u64) {
    if tick % 40 != 0 || !crate::config::game().biome_wildlife {
        return;
    }
    let Some(level) = h.level(crate::LEVEL) else {
        return;
    };
    if !monsters_enabled(h, level) {
        return;
    }
    let Some(seed) = level.seed(h) else {
        return;
    };
    for player in h.players().server_players() {
        if player.level(h) != Some(level)
            || player.game_mode(h) == Some(GameMode::Spectator)
            || h.living(player.entity())
                .is_none_or(|p| p.alive(h) != Some(true))
        {
            continue;
        }
        let Some([x, y, z]) = player.entity().block_position(h) else {
            continue;
        };
        if crate::regions::at(seed, x, z) != 0 {
            continue;
        }
        for kind in [Kind::Shrine, Kind::Cairn] {
            let Some(site) = landmarks::destination(kind, seed, x, z) else {
                continue;
            };
            let [a, b, c] = site.center;
            if (a - x).abs() > 52 || (b - y).abs() > 28 || (c - z).abs() > 52 {
                continue;
            }
            if level
                .block(h, seal(site))
                .is_some_and(|v| v.id(h).owned_id() == RETINUE_SEAL)
            {
                muster(h, level, site);
            }
        }
    }
}

fn muster(h: &mut dyn ServerHost, level: LevelRef, site: Site) {
    let Some(stone) = h.block_state_id(TEMPLE_STONE) else {
        return;
    };
    let leader = if site.kind == Kind::Shrine {
        "ritual_priest"
    } else {
        "blood_shaman"
    };
    // Keep the leader and both escort roles together on the structure.
    let mut line = vec![
        (leader, [0, -4]),
        ("ritual_guard", [-4, -1]),
        ("cyclops", [0, 5]),
    ];
    if site.kind == Kind::Shrine {
        line.push(("ritual_guard", [4, -1]));
    }
    let mut slots = Vec::new();
    for (mob, [x, z]) in line {
        let Some(pos) = muster_position(h, level, site, [x, z], mob == "cyclops", &slots) else {
            return;
        };
        slots.push((mob, pos));
    }
    let mut made = Vec::new();
    for (mob, [x, y, z]) in slots {
        let Some(entity) = level.spawn_mob(
            h,
            vanilla_retinue(mob),
            [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5],
            SpawnReason::Structure,
        ) else {
            for entity in made {
                EntityRef::discard(entity, h);
            }
            return;
        };
        entity.add_tag(h, "sc_briar_retinue");
        if let Some(mob) = h.mob(entity) {
            mob.set_persistence_required(h);
            mob.restrict_to(h, site.center, 20);
        }
        made.push(entity);
    }
    if level
        .set_block(h, seal(site), stone, BlockUpdateFlags::CLIENTS)
        .is_err()
    {
        for entity in made {
            entity.discard(h);
        }
    }
}

fn muster_position(
    h: &dyn Host,
    level: LevelRef,
    site: Site,
    [x, z]: [i32; 2],
    wide: bool,
    occupied: &[(&str, Pos)],
) -> Option<Pos> {
    let mut offsets: Vec<_> = (-5_i32..=5)
        .flat_map(|dx| (-5_i32..=5).map(move |dz| (dx, dz)))
        .collect();
    offsets.sort_by_key(|&(a, b)| a * a + b * b);
    for (dx, dz) in offsets {
        for dy in [1, 2, 0, 3, -1, 4, 5] {
            let p = add(site.center, [x + dx, dy, z + dz]);
            if occupied
                .iter()
                .any(|(_, other)| (p[0] - other[0]).abs().max((p[2] - other[2]).abs()) < 2)
            {
                continue;
            }
            let clear = |offset| {
                level.block(h, add(p, offset)).is_some_and(|v| {
                    matches!(
                        v.id(h).owned_id().as_str(),
                        "minecraft:air" | "minecraft:short_grass" | "minecraft:leaf_litter"
                    )
                })
            };
            let suitable = level.block(h, add(p, [0, -1, 0])).is_some_and(|v| {
                let id = v.id(h).owned_id();
                id.starts_with("strangely_charming:temple_ashlar_")
                    || matches!(
                        id.as_str(),
                        "minecraft:podzol" | "minecraft:grass_block" | "minecraft:coarse_dirt"
                    )
            });
            let width = if wide { 1 } else { 0 };
            let height = if wide { 4 } else { 3 };
            if suitable
                && (-width..=width)
                    .all(|a| (-width..=width).all(|b| (0..height).all(|y| clear([a, y, b]))))
            {
                return Some(p);
            }
        }
    }
    None
}

pub fn vault_cages(h: &mut dyn ServerHost, level: LevelRef, site: Site, seed: i64) {
    let roster = [
        (["acolyte", "bone_harvester"], 2, 4, 120),
        (["ritual_guard", "bone_harvester"], 1, 3, 160),
        (["bone_caller", "blood_archivist"], 1, 2, 200),
    ];
    let roll = crate::regions::hash(seed, site.center[0], site.center[2]);
    for (i, (offset, (choices, count, cap, delay))) in
        landmarks::GUARDS.iter().zip(roster).enumerate()
    {
        let seal = add(site.center, *offset);
        if level
            .block(h, seal)
            .is_none_or(|v| v.id(h).owned_id() != "strangely_charming:sentinel_seal")
        {
            continue;
        }
        let [x, y, z] = add(seal, [0, 1, 0]);
        let Some(block) = level.block(h, [x, y, z]) else {
            continue;
        };
        if block.id(h).owned_id() == "minecraft:air" {
            let creature = vanilla_retinue(choices[((roll >> i) & 1) as usize]);
            let first = 60 + 35 * i;
            let rest = delay + 100;
            h.commands().run_command(&format!(
                r#"execute in {} run setblock {x} {y} {z} minecraft:spawner{{Delay:{first}s,MinSpawnDelay:{delay}s,MaxSpawnDelay:{rest}s,SpawnCount:{count}s,MaxNearbyEntities:{cap}s,RequiredPlayerRange:14s,SpawnRange:3s,SpawnData:{{entity:{{id:"{creature}"}},custom_spawn_rules:{{block_light_limit:{{min_inclusive:0,max_inclusive:10}},sky_light_limit:{{min_inclusive:0,max_inclusive:0}}}}}}}}"#,
                level.dimension_id()
            ));
        }
        if level
            .block(h, [x, y, z])
            .is_some_and(|v| v.id(h).owned_id() == "minecraft:spawner")
            && let Some(floor) = h.block_state_id("minecraft:stone_bricks")
        {
            let _ = level.set_block(h, seal, floor, BlockUpdateFlags::CLIENTS);
        }
    }
}

fn vanilla_retinue(role: &str) -> &'static str {
    match role {
        "ritual_priest" | "blood_shaman" | "bone_caller" => "minecraft:evoker",
        "ritual_guard" | "bone_harvester" => "minecraft:vindicator",
        "cyclops" => "minecraft:ravager",
        _ => "minecraft:pillager",
    }
}

use crate::dev_compat::{OwnedResourceId as _};

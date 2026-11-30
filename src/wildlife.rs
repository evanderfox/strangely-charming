//! Explicit new biome residents, respecting peaceful, spawning rules and local caps.
use crate::{LEVEL, briar_rituals, regions, world};
use mod_api::*;
pub fn allowed(h: &dyn Host, e: EntityRef, kind: &str) -> bool {
    let Some(l) = e.level(h) else { return false };
    let Some([x, _, z]) = e.block_position(h) else {
        return false;
    };
    let seed = l.seed(h).unwrap_or(0);
    match kind {
        "minecraft:husk" => regions::at(seed, x, z) == 2,
        "minecraft:wither_skeleton" => regions::at(seed, x, z) == 0,
        _ => false,
    }
}
const RITUAL: &str = "strangely_charming:ritual_test_";

pub fn tick(h: &mut dyn ServerHost, t: u64) {
    if !crate::config::game().biome_wildlife || t % 100 != 0 {
        return;
    }
    for p in h.players().server_players() {
        let (Some(l), Some(at)) = (p.level(h), p.entity().position(h)) else {
            continue;
        };
        if l.dimension_id() != LEVEL
            || !briar_rituals::monsters_enabled(h, l)
            || p.game_mode(h) == Some(GameMode::Spectator)
            || h.living(p.entity())
                .is_none_or(|p| p.alive(h) != Some(true))
        {
            continue;
        }
        let seed = l.seed(h).unwrap_or(0);
        let [x, _, z] = at.map(|v| v.floor() as i32);
        let roll = regions::hash(seed ^ t as i64, x, z);
        match regions::at(seed, x, z) {
            0 => patrol(h, l, seed, at, roll),
            2 if t % 200 == 0 && roll % 4 == 0 => husk(h, l, seed, at, roll),
            _ => {}
        }
    }
}

fn residents(h: &dyn Host, level: LevelRef, [x, y, z]: [f64; 3], prefix: &str, up: f64) -> usize {
    level
        .entities_in(h, [x - 64., y - up, z - 64.], [x + 64., y + up, z + 64.])
        .unwrap_or_default()
        .into_iter()
        .filter(|&m| {
            m.kind(h).is_some_and(|k| k.id(h).owned_id().starts_with(prefix))
                && h.living(m).is_some_and(|e| e.alive(h) == Some(true))
        })
        .count()
}

fn patrol(h: &mut dyn ServerHost, level: LevelRef, seed: i64, at: [f64; 3], roll: u64) {
    let cap = 7;
    let present = residents(h, level, at, RITUAL, 28.);
    if present >= cap - 1 {
        return;
    }
    let players: Vec<_> = h
        .players()
        .server_players()
        .into_iter()
        .filter(|p| p.level(h) == Some(level))
        .filter_map(|p| p.entity().position(h))
        .collect();
    let origin = at.map(|v| v.floor() as i32);
    let angle = (roll % 6283) as f64 / 1000.;
    let roster = [
        ["acolyte", "acolyte", "ritual_guard"],
        ["bone_harvester", "acolyte", "acolyte"],
        ["blood_archivist", "ritual_guard", "acolyte"],
        ["bone_caller", "acolyte", "bone_harvester"],
    ];
    let roster = roster[((roll >> 16) & 3) as usize];
    let target_count = (2 + (roll >> 24) as usize % 2).min(cap - present);
    let mut slots = Vec::new();
    for step in 0..8 {
        let a = angle + f64::from(step) * std::f64::consts::FRAC_PI_4;
        let radius = 27. + f64::from((step * 5) % 21);
        let x = origin[0] + (a.cos() * radius) as i32;
        let z = origin[2] + (a.sin() * radius) as i32;
        if regions::at(seed, x, z) != 0 {
            continue;
        }
        for [ox, oz] in [[0, 0], [2, -2], [-3, 1], [3, 2], [0, -4], [-2, -3]] {
            let (x, z) = (x + ox, z + oz);
            if players
                .iter()
                .any(|p| (p[0] - f64::from(x)).hypot(p[2] - f64::from(z)) < 23.)
            {
                continue;
            }
            if let Some(y) = patrol_floor(h, level, seed, x, z, origin[1])
                && slots
                    .first()
                    .is_none_or(|p: &[i32; 3]| (p[1] - y).abs() <= 3)
            {
                slots.push([x, y, z]);
            }
            if slots.len() == target_count {
                break;
            }
        }
        if slots.len() >= 2 {
            break;
        }
        slots.clear();
    }
    for (mob, [x, y, z]) in roster.into_iter().zip(slots) {
        level.spawn_mob(
            h,
            &format!("{RITUAL}{mob}"),
            [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5],
            SpawnReason::Natural,
        );
    }
}

fn patrol_floor(
    h: &dyn Host,
    level: LevelRef,
    seed: i64,
    x: i32,
    z: i32,
    near_y: i32,
) -> Option<i32> {
    let ground = world::ground(seed, x, z);
    if !level.is_loaded(h, [x, ground, z]) {
        return None;
    }
    let center = if near_y < ground + 22 {
        ground + 1
    } else {
        near_y
    };
    (center - 7..=center + 7).rev().find(|&y| {
        (y - near_y).abs() <= 24
            && level.block(h, [x, y - 1, z]).is_some_and(|b| {
                matches!(
                    b.id(h).owned_id().as_str(),
                    "minecraft:grass_block"
                        | "minecraft:podzol"
                        | "strangely_charming:temple_ashlar_bricks"
                        | "minecraft:coarse_dirt"
                )
            })
            && (0..2).all(|dy| {
                level.block(h, [x, y + dy, z]).is_some_and(|b| {
                    matches!(
                        b.id(h).owned_id().as_str(),
                        "minecraft:air" | "minecraft:short_grass" | "minecraft:leaf_litter"
                    )
                })
            })
    })
}

fn husk(h: &mut dyn ServerHost, level: LevelRef, seed: i64, at: [f64; 3], roll: u64) {
    let angle = (roll % 6283) as f64 / 1000.;
    let x = at[0] as i32 + (angle.cos() * 38.) as i32;
    let z = at[2] as i32 + (angle.sin() * 38.) as i32;
    let y = world::ground(seed, x, z) + 1;
    let point = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
    if regions::at(seed, x, z) == 2
        && level.is_loaded(h, [x, y, z])
        && level
            .block(h, [x, y, z])
            .is_some_and(|b| b.id(h).owned_id() == "minecraft:air")
        && !h.players().server_players().iter().any(|p| {
            p.level(h) == Some(level)
                && p.entity()
                    .position(h)
                    .is_some_and(|a| (a[0] - point[0]).hypot(a[2] - point[2]) < 24.)
        })
        && residents(h, level, point, "minecraft:husk", 256.) < 4
    {
        level.spawn_mob(h, "minecraft:husk", point, SpawnReason::Natural);
    }
}
pub fn defend(h: &mut dyn ServerHost) {
    for p in h.players().server_players() {
        let (Some(l), Some(at)) = (p.level(h), p.entity().position(h)) else {
            continue;
        };
        if l.dimension_id() != LEVEL {
            continue;
        }
        let mobs = l
            .entities_in(
                h,
                [at[0] - 80., at[1] - 32., at[2] - 80.],
                [at[0] + 80., at[1] + 32., at[2] + 80.],
            )
            .unwrap_or_default();
        for &e in &mobs {
            if !e
                .kind(h)
                .is_some_and(|k| k.id(h).owned_id().starts_with("strangely_charming:kobold_"))
            {
                continue;
            }
            let Some(m) = h.mob(e) else { continue };
            if m.target(h).is_some() {
                continue;
            }
            let Some(pos) = e.position(h) else { continue };
            let enemy = mobs
                .iter()
                .filter(|&&foe| {
                    foe != e
                        && foe.classification(h) == Some(MobCategory::Monster)
                        && !foe
                            .kind(h)
                            .is_some_and(|k| k.id(h).owned_id().starts_with("strangely_charming:kobold_"))
                })
                .filter_map(|&foe| {
                    let q = foe.position(h)?;
                    let d =
                        (q[0] - pos[0]).powi(2) + (q[1] - pos[1]).powi(2) + (q[2] - pos[2]).powi(2);
                    (d < 20. * 20.).then_some((foe, d))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .and_then(|(e, _)| h.living(e).filter(|a| a.alive(h) == Some(true)));
            if let Some(target) = enemy {
                m.set_target(h, Some(target));
                m.set_aggressive(h, true);
            }
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _, EntitySnapshot as _};

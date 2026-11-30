//! Ambient encounters. The city plot/roof elevation follows the existing generator;
//! placement also checks live blocks, so demolished roofs cannot spawn jumpers.
use crate::{LEVEL, regions, world};
use mod_api::*;
pub const ROOF: &str = "minecraft:zombie_villager";
pub const RIVAL: &str = "minecraft:zombie_villager";
const TYPES: [&str; 7] = [
    "plains", "desert", "jungle", "savanna", "snow", "swamp", "taiga",
];
const JOBS: [&str; 15] = [
    "none",
    "armorer",
    "butcher",
    "cartographer",
    "cleric",
    "farmer",
    "fisherman",
    "fletcher",
    "leatherworker",
    "librarian",
    "mason",
    "nitwit",
    "shepherd",
    "toolsmith",
    "weaponsmith",
];
pub fn spawn(h: &mut dyn ServerHost, t: u64) {
    // Triple the former 13 passes per 500 ticks, without changing the city cadence.
    const ROSE_PASSES: u64 = 39;
    const ROSE_CAP: usize = 39;
    let rose_tick = t * ROSE_PASSES / 500 != t.saturating_sub(1) * ROSE_PASSES / 500;
    if t % 50 != 0 && !rose_tick {
        return;
    }
    let players = h.players().server_players();
    for p in &players {
        let (Some(l), Some([px, py, pz])) = (p.level(&*h), p.entity().block_position(&*h)) else {
            continue;
        };
        if l.dimension_id() != LEVEL
            || p.game_mode(&*h) == Some(GameMode::Spectator)
            || l.difficulty(&*h) == Some("peaceful")
            || ["spawn_mobs", "spawn_monsters"]
                .iter()
                .any(|r| matches!(l.game_rule(&*h, r), Ok(Some(GameRuleValue::Bool(false)))))
            || l.spawn_flags(&*h).is_some_and(|f| !f.monsters)
        {
            continue;
        }
        let seed = l.seed(&*h).unwrap_or(0);
        let in_roseveil = regions::at(seed, px, pz) == 4;
        let near_surface = py >= world::ground(seed, px, pz) - 4;
        if if in_roseveil {
            !rose_tick || !near_surface
        } else {
            t % 50 != 0
        } {
            continue;
        }
        let nearby = l
            .entities_in(
                &*h,
                [(px - 70) as f64, 0., (pz - 70) as f64],
                [(px + 70) as f64, 255., (pz + 70) as f64],
            )
            .unwrap_or_default();
        let roof_count = nearby
            .iter()
            .filter(|m| m.tags(h).is_some_and(|tags| tags.contains(crate::roof_jumper::MARKER)))
            .count();
        let rose_count = nearby.iter().filter(|m| {
            m.kind(h).is_some_and(|kind| {
                matches!(kind.id(h).owned_id().as_str(), "minecraft:bogged" | "minecraft:breeze")
            }) && m.block_position(h).is_some_and(|[x, y, z]| y >= world::ground(seed, x, z) - 4)
        }).count();
        let attempts = if in_roseveil {
            18
        } else {
            14
        };
        for n in 0..attempts {
            // Separate Roseveil passes need fresh candidates even within a city spawn interval.
            let pass = if in_roseveil { t * ROSE_PASSES / 500 } else { t / 50 };
            let roll = regions::hash(seed ^ pass as i64 ^ (n * 731), px, pz);
            let x = px + (roll % 91) as i32 - 45;
            let z = pz + ((roll >> 10) % 91) as i32 - 45;
            if players.iter().any(|q| {
                q.level(&*h) == Some(l)
                    && q.entity()
                        .position(&*h)
                        .is_some_and(|v| (v[0] - x as f64).hypot(v[2] - z as f64) < 24.)
            }) {
                continue;
            }
            let kind = regions::at(seed, x, z);
            if (kind == 3 && (t % 100 != 0 || roof_count >= 5))
                || (kind == 4 && (!rose_tick || !near_surface || rose_count >= ROSE_CAP))
                || !matches!(kind, 3 | 4)
                || !l.is_loaded(&*h, [x, 80, z])
            {
                continue;
            }
            let block = |y: i32| l.block(&*h, [x, y, z]).map(|b| b.id(&*h).owned_id().to_string());
            let (id, low, high) = if kind == 3 {
                let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
                let plot = regions::hash(seed ^ 8918, cx, cz);
                if cx.rem_euclid(4) == 0
                    || cz.rem_euclid(4) == 0
                    || plot % 11 == 0
                    || ![0, 15].iter().all(|dx| {
                        [0, 15]
                            .iter()
                            .all(|dz| regions::at(seed, cx * 16 + dx, cz * 16 + dz) == 3)
                    })
                {
                    continue;
                }
                let roof = 81 + crate::city::floors(seed, cx, cz) * 6;
                (ROOF, roof - 1, roof + 7)
            } else {
                let y = world::ground(seed, x, z);
                let mob = if (roll >> 24) % 4 == 0 { "minecraft:breeze" } else { "minecraft:bogged" };
                (mob, y, y)
            };
            let Some(y) = (low..=high).rev().find(|&y| {
                let ground = block(y);
                let support = if kind == 4 {
                    ground.as_deref() == Some("minecraft:grass_block")
                } else {
                    ground.is_some_and(|b| {
                        b != "minecraft:air"
                            && b != "minecraft:iron_bars"
                            && b != "minecraft:water"
                            && !b.contains("leaves")
                            && !b.contains("ladder")
                    })
                };
                support
                    && matches!(
                        block(y + 1).as_deref(),
                        Some("minecraft:air")
                    )
                    && block(y + 2).as_deref() == Some("minecraft:air")
            }) else {
                continue;
            };
            if l.biome_at(&*h, [x, y, z]).as_deref()
                != Some(if kind == 3 {
                    "strangely_charming:blighted_city"
                } else {
                    "strangely_charming:roseveil"
                })
            {
                continue;
            }
            if id == ROOF
                && l.brightness(h, LightLayer::Block, [x, y + 1, z])
                    .is_none_or(|light| light > 3)
            {
                continue;
            }
            if id == ROOF {
                let outfit = TYPES[(roll >> 21) as usize % 7];
                let job = JOBS[(roll >> 30) as usize % 15];
                let rank = 1 + (roll >> 40) % 5;
                let baby = if (roll >> 48) % 20 == 0 { 1 } else { 0 };
                h.commands().run_command(&format!("execute in {LEVEL} run summon {ROOF} {} {} {} {{Tags:[\"sc_roof_jumper\"],VillagerData:{{type:\"minecraft:{outfit}\",profession:\"minecraft:{job}\",level:{rank}}},IsBaby:{baby}b}}",x as f64+0.5,y+1,z as f64+0.5));
            } else {
                l.spawn_mob(
                    h,
                    id,
                    [x as f64 + 0.5, (y + 1) as f64, z as f64 + 0.5],
                    SpawnReason::Natural,
                );
            }
            break;
        }
    }
}
pub fn death(
    h: &mut dyn ServerHost,
    e: &LivingDeathPostEvent<'_>,
    strength: EffectKey,
    regeneration: EffectKey,
) {
    if let Some(foe) = h
        .entity(e.attacker)
        .filter(|a| a.kind(&*h).map(|k| k.id(&*h).owned_id()).as_deref() == Some(RIVAL))
        && let Some(living) = h.living(foe)
        && living.alive(&*h) == Some(true)
    {
        let previous = living.effect(&*h, strength);
        let capped = previous
            .as_ref()
            .is_some_and(|effect| effect.amplifier >= 3);
        let amp = previous.map_or(0, |s| (s.amplifier + 1).clamp(0, 3));
        if capped {
            living.add_effect(
                h,
                &ActiveEffect::new(regeneration, 160, 0, false, true, true),
            );
        } else if let Some(max) = living.max_health(&*h) {
            living.set_health(h, max);
        }
        living.remove_effect(h, strength);
        living.add_effect(
            h,
            &ActiveEffect::new(strength, 9600, amp, false, true, true),
        );
        if !capped {
            foe.play_sound(
                h,
                "strangely_charming:entity.seduced_adventurer.promotion",
                2.0,
                1.0,
            );
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _, EntitySnapshot as _};

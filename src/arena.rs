//! One shared encounter per generated sky temple. State lives with the save, not a player.
//! Visitors who return before ten empty minutes have elapsed restart that wait.
use crate::landmarks::sanctuary;
use mod_api::*;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Mutex,
};
type Center = (i32, i32, i32);
#[derive(Default)]
pub struct Arenas(Mutex<Memory>);
#[derive(Default)]
struct Memory {
    world: PathBuf,
    visited: HashSet<Center>,
    last_seen: HashMap<Center, i64>,
}
fn center(seed: i64, x: i32, z: i32) -> Option<Center> {
    let [a, b, c] = sanctuary(seed, x.div_euclid(100), z.div_euclid(100))?.center;
    Some((a, b, c))
}
fn save(p: &Path, t: i64) {
    let tmp = p.with_extension("tmp");
    if std::fs::write(&tmp, t.to_string()).is_ok() {
        let _ = std::fs::rename(tmp, p);
    }
}
impl Arenas {
    pub fn tick(&self, h: &mut dyn ServerHost, step: u64) {
        let Some(dir) = h
            .world_dir()
            .map(|p| p.join("strangely_charming/outerlands/arenas"))
        else {
            return;
        };
        let mut mem = self.0.lock().unwrap();
        if mem.world != dir {
            *mem = Memory {
                world: dir.clone(),
                ..Default::default()
            };
        }
        let mut now = HashSet::new();
        for p in h.players().server_players() {
            let (Some(l), Some([x, y, z])) = (p.level(&*h), p.entity().position(&*h)) else {
                continue;
            };
            if l.dimension_id() != crate::LEVEL {
                continue;
            }
            let Some((cx, cy, cz)) =
                center(l.seed(&*h).unwrap_or(0), x.floor() as i32, z.floor() as i32)
            else {
                continue;
            };
            if (x - cx as f64).abs() > 22.
                || (z - cz as f64).abs() > 16.
                || (y - cy as f64).abs() > 12.
            {
                continue;
            }
            let c = (cx, cy, cz);
            if !now.insert(c) {
                continue;
            }
            let clock = l.game_time(&*h).unwrap_or(0);
            let file = dir.join(format!("{cx}_{cz}.txt"));
            let close = l
                .entities_in(
                    &*h,
                    [(cx - 44) as f64, (cy - 20) as f64, (cz - 44) as f64],
                    [(cx + 44) as f64, (cy + 24) as f64, (cz + 44) as f64],
                )
                .unwrap_or_default();
            let warden = close
                .iter()
                .find(|e| e.kind(&*h).map(|k|k.id(&*h).owned_id()).as_deref() == Some("strangely_charming:progenitor_warden"))
                .copied();
            let line = |h: &mut dyn ServerHost, s: &str| {
                h.commands()
                    .run_command(&format!("execute in {} run {s}", crate::LEVEL))
            };
            if let Some(w) = warden {
                let Some([a, b, d]) = w.position(&*h) else {
                    continue;
                };
                // Return a wandering guardian to the altar; do not spawn another while it is alive.
                if (a - cx as f64).abs() > 19. || (d - cz as f64).abs() > 13. || b < (cy - 3) as f64
                {
                    line(
                        h,
                        &format!(
                            "tp @e[type=strangely_charming:progenitor_warden,x={cx},y={cy},z={cz},distance=..48,sort=nearest,limit=1] {} {} {cz}",
                            cx + 10,
                            cy + 1
                        ),
                    );
                }
                if step % 140 == 0 || step % 140 == 100 {
                    for q in h.players().server_players() {
                        if q.level(&*h) != Some(l)
                            || !matches!(
                                q.game_mode(&*h),
                                Some(GameMode::Survival | GameMode::Adventure)
                            )
                        {
                            continue;
                        }
                        let (Some([px, py, pz]), Some(name)) =
                            (q.entity().position(&*h), q.name(&*h).map(str::to_owned))
                        else {
                            continue;
                        };
                        let dist = (px - a).hypot(pz - d);
                        if (py - b).abs() > 5. {
                            continue;
                        }
                        if step % 140 == 0 && dist < 4.5 {
                            line(
                                h,
                                &format!(
                                    "particle minecraft:cloud {a} {b} {d} 1.5 0.2 1.5 0.05 24"
                                ),
                            );
                            line(h, &format!("damage {name} 5 minecraft:mob_attack"));
                            q.entity().push(
                                h,
                                [
                                    (px - a) / dist.max(1.) * 0.6,
                                    0.38,
                                    (pz - d) / dist.max(1.) * 0.6,
                                ],
                            );
                        } else if step % 140 == 100 && (4.5..=12.).contains(&dist) {
                            line(
                                h,
                                &format!(
                                    "particle minecraft:electric_spark {px} {} {pz} 0.3 0.4 0.3 0.04 14",
                                    py + 1.
                                ),
                            );
                            line(h, &format!("damage {name} 3 minecraft:magic"));
                        }
                    }
                }
            } else if !mem.visited.contains(&c)
                && l.block(&*h, [cx, cy, cz]).is_some_and(|k| {
                    k.id(&*h).owned_id() == "strangely_charming:temple_ashlar_bricks"
                        || k.id(&*h).owned_id().starts_with("strangely_charming:temple_ashlar_")
                })
            {
                let last = std::fs::read_to_string(&file)
                    .ok()
                    .and_then(|v| v.parse::<i64>().ok());
                if last.is_none_or(|t| clock.saturating_sub(t) >= 12000) {
                    if std::fs::create_dir_all(&dir).is_ok()
                        && line(
                            h,
                            &format!(
                                "summon strangely_charming:progenitor_warden {} {} {} {{PersistenceRequired:1b,CustomName:{{text:\"Progenitor Warden\"}},equipment:{{chest:{{id:\"minecraft:iron_chestplate\",count:1}},legs:{{id:\"minecraft:iron_leggings\",count:1}}}}}}",
                                cx + 9,
                                cy + 1,
                                cz
                            ),
                        )
                    {
                        save(&file, clock);
                    }
                }
            } else if !mem.visited.contains(&c) {
                now.remove(&c);
                continue;
            }
            if !mem.visited.contains(&c) || step % 200 == 0 {
                save(&file, clock)
            }
            mem.last_seen.insert(c, clock);
        }
        for c in mem.visited.difference(&now) {
            if let Some(t) = mem.last_seen.get(c) {
                save(&dir.join(format!("{}_{}.txt", c.0, c.2)), *t);
            }
        }
        mem.visited = now;
    }
}

use crate::dev_compat::{OwnedResourceId as _, EntitySnapshot as _};

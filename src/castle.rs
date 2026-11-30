//! One pale, curving castle per Moonhollow region; all floors share a real stair core.
use crate::{
    expeditions::{Brush, Room},
    regions, world,
};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Castle {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}
pub fn site(seed: i64, gx: i32, gz: i32) -> Option<Castle> {
    if regions::main_kind(gx, gz) != 1 {
        return None;
    }
    type Key = (i64, i32, i32);
    static CACHE: OnceLock<Mutex<HashMap<Key, Option<Castle>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(v) = cache.lock().unwrap().get(&(seed, gx, gz)) {
        return *v;
    }
    let [cx, cz] = regions::center(seed, gx, gz);
    let fits = |x, z| {
        [-44, 0, 44].iter().all(|dx| {
            [-44, 0, 44]
                .iter()
                .all(|dz| regions::at(seed, x + dx, z + dz) == 1)
        })
    };
    let mut offsets: Vec<_> = (-7i32..=7)
        .flat_map(|a| (-7i32..=7).map(move |b| (a, b)))
        .collect();
    offsets.sort_by_key(|&(a, b)| a * a + b * b);
    let found = offsets
        .into_iter()
        .map(|(a, b)| (cx + a * 80, cz + b * 80))
        .find(|&(x, z)| fits(x, z))
        .map(|(x, z)| Castle {
            x,
            y: world::ground(seed, x, z),
            z,
        });
    let mut c = cache.lock().unwrap();
    if c.len() > 512 {
        c.clear();
    }
    c.insert((seed, gx, gz), found);
    found
}
pub fn near(seed: i64, x: i32, z: i32) -> Vec<Castle> {
    let (gx, gz) = (
        x.div_euclid(regions::SPACING),
        z.div_euclid(regions::SPACING),
    );
    (gx - 1..=gx + 1)
        .flat_map(|a| (gz - 1..=gz + 1).filter_map(move |b| site(seed, a, b)))
        .filter(|s| (s.x - x).abs() < 850 && (s.z - z).abs() < 850)
        .collect()
}
pub fn nearest(seed: i64, x: i32, z: i32) -> Option<Castle> {
    let (gx, gz) = (
        x.div_euclid(regions::SPACING),
        z.div_euclid(regions::SPACING),
    );
    (gx - 3..=gx + 3)
        .flat_map(|a| (gz - 3..=gz + 3).filter_map(move |b| site(seed, a, b)))
        .min_by_key(|s| (s.x as i64 - x as i64).pow(2) + (s.z as i64 - z as i64).pow(2))
}
impl Castle {
    pub fn wing_caches(self) -> Vec<Room> {
        [1, 10, 19]
            .into_iter()
            .flat_map(|dy| {
                [
                    Room {
                        at: [self.x - 16, self.y + dy, self.z + 12],
                        kind: 5,
                    },
                    Room {
                        at: [self.x + 16, self.y + dy, self.z - 12],
                        kind: 5,
                    },
                ]
            })
            .collect()
    }
    pub fn residents(self) -> Vec<Room> {
        [1, 10, 19, 28, 37, 46]
            .map(|dy| Room {
                at: [self.x, self.y + dy, self.z],
                kind: if dy == 46 { 3 } else { 2 },
            })
            .to_vec()
    }
}
fn brick(seed: i64, x: i32, z: i32) -> &'static str {
    if regions::hash(seed ^ 0x4182, x, z) % 13 == 0 {
        "calcite"
    } else {
        "strangely_charming:calcite_bricks"
    }
}
pub fn generate(b: &mut Brush) {
    let (bx, bz) = b.bounds();
    let seed = b.c.seed();
    for s in near(seed, bx + 8, bz + 8) {
        if (s.x - bx - 8).abs() > 54 || (s.z - bz - 8).abs() > 54 {
            continue;
        }
        for x in bx..bx + 16 {
            for z in bz..bz + 16 {
                let (dx, dz) = (x - s.x, z - s.z);
                if dx.abs() > 41 || dz.abs() > 41 {
                    continue;
                }
                let radius = dx.abs().max(dz.abs());
                if radius > 40 {
                    continue;
                }
                let h = world::ground(seed, x, z);
                b.column(x, z, s.y.min(h) - 6, s.y, "minecraft:smooth_quartz");
                b.column(x, z, s.y + 1, h.max(s.y + 78), "air");
                b.set(
                    [x, s.y, z],
                    if radius > 35 {
                        "calcite"
                    } else if (dx + dz).rem_euclid(5) == 0 {
                        "minecraft:calcite"
                    } else {
                        "strangely_charming:calcite_bricks"
                    },
                );
                // Battlement walls and a pointed front gate.
                if radius >= 37 {
                    for dy in 1..=11 {
                        let gate = dz <= -37
                            && dx.abs() <= 4
                            && (dy <= 6
                                || (dy == 7 && dx.abs() <= 3)
                                || (dy == 8 && dx.abs() <= 2)
                                || (dy == 9 && dx == 0));
                        b.set(
                            [x, s.y + dy, z],
                            if gate {
                                "air"
                            } else if dy == 11 && (radius < 40 || (dx + dz).rem_euclid(4) >= 2) {
                                "air"
                            } else {
                                brick(seed, x, z)
                            },
                        );
                    }
                    if radius == 37 {
                        b.set([x, s.y + 9, z], "minecraft:calcite");
                    }
                }
                // Three full keep floors with paired reading/gallery wings.
                if dx.abs() <= 20 && dz.abs() <= 20 {
                    for dy in 1..=27 {
                        let outer = dx.abs() == 20 || dz.abs() == 20;
                        let floor = dy == 9 || dy == 18 || dy == 27;
                        let w = if dx.abs() == 20 { dz } else { dx };
                        let window = outer
                            && (w + 4).rem_euclid(8).abs_diff(4) <= 1
                            && (dy % 9 >= 3 && dy % 9 <= 6);
                        let door =
                            dz == -20 && dx.abs() <= 3 && dy <= if dx.abs() == 3 { 4 } else { 7 };
                        let part = dx.abs() == 11 && dz.abs() < 14 && dz.abs() > 2 && dy % 9 < 8;
                        let material = if door {
                            "air"
                        } else if floor {
                            "strangely_charming:calcite_bricks"
                        } else if window {
                            "strangely_charming:moonstone_white"
                        } else if outer || part {
                            brick(seed, x, z)
                        } else {
                            "air"
                        };
                        b.set([x, s.y + dy, z], material);
                        if !outer
                            && !floor
                            && dx.abs() == 19
                            && dz.rem_euclid(6) == 0
                            && dy % 9 == 2
                        {
                            b.set([x, s.y + dy, z], "sea_lantern");
                        }
                        if dx.abs() == 18 && dz.abs() < 14 && dy % 9 >= 1 && dy % 9 <= 3 {
                            b.set([x, s.y + dy, z], "bookshelf");
                        }
                    }
                    // Stepped shoulders frame the rising central spire, not a flat box roof.
                    for dy in 28..=32 {
                        let edge = 20 - (dy - 27) * 2;
                        if dx.abs() <= edge && dz.abs() <= edge {
                            b.set([x, s.y + dy, z], "minecraft:calcite");
                        }
                    }
                }
                // Slender corner towers with open floors, spiral-like vertical accents and spires.
                for tx in [-32, 32] {
                    for tz in [-32, 32] {
                        let (a, c) = (dx - tx, dz - tz);
                        let r = a * a + c * c;
                        if r <= 49 {
                            for dy in 1..=24 {
                                let material = if r >= 30 || dy == 10 || dy == 20 {
                                    if a.abs() == c.abs() {
                                        "minecraft:quartz_pillar"
                                    } else {
                                        "strangely_charming:calcite_bricks"
                                    }
                                } else {
                                    "air"
                                };
                                b.set([x, s.y + dy, z], material);
                            }
                            // Cut through both shell layers so the courtyard door is traversable.
                            if a.abs() <= 1 && c.signum() == -tz.signum() && c.abs() >= 6 {
                                b.column(x, z, s.y + 1, s.y + 4, "air");
                                if a == 0 {
                                    b.set([x, s.y + 5, z], "air");
                                }
                            }
                            // The middle floor opens onto the two adjoining wall walks.
                            let wall_door =
                                (a.signum() == tx.signum() && a.abs() >= 6 && c.abs() <= 1)
                                    || (c.signum() == tz.signum() && c.abs() >= 6 && a.abs() <= 1);
                            if wall_door {
                                b.column(x, z, s.y + 11, s.y + 14, "air");
                            }
                        }
                        for dy in 25..=40 {
                            let radius = (7 - (dy - 25) / 2).max(0);
                            if a * a + c * c <= radius * radius {
                                b.set(
                                    [x, s.y + dy, z],
                                    if a.abs() == c.abs() {
                                        "calcite"
                                    } else {
                                        "minecraft:calcite"
                                    },
                                );
                            }
                        }
                    }
                }
                // Fluted cylindrical central tower, nine-block floor cadence and a boss hall at45.
                let r = dx * dx + dz * dz;
                if r <= 121 {
                    for dy in 1..=55 {
                        let wall = r >= 90;
                        let floor = dy % 9 == 0 && dy <= 45;
                        let glass = wall && (dx == 0 || dz == 0) && dy % 9 >= 3 && dy % 9 <= 6;
                        let material = if floor {
                            "strangely_charming:calcite_bricks"
                        } else if glass {
                            "strangely_charming:moonstone_white"
                        } else if wall {
                            if dx.abs() <= 1 || dz.abs() <= 1 {
                                "minecraft:quartz_pillar"
                            } else {
                                "strangely_charming:calcite_bricks"
                            }
                        } else {
                            "air"
                        };
                        // Ground and keep-floor entrances leave the core open to the side galleries.
                        let opening = dy <= 26
                            && ((dx.abs() <= 2 && dz.abs() >= 9)
                                || (dz.abs() <= 2 && dx.abs() >= 9))
                            && dy % 9 <= 6
                            && dy % 9 != 0;
                        b.set([x, s.y + dy, z], if opening { "air" } else { material });
                        if !wall && floor && (dx == 0 && dz == 0) {
                            b.set([x, s.y + dy, z], "sea_lantern");
                        }
                    }
                }
                // Elongated ogee crown: alternating convex and concave radii.
                for dy in 56..=76 {
                    let k = dy - 56;
                    let rad = if k < 5 {
                        11 - k / 2
                    } else if k < 11 {
                        8 - (k - 5) / 3
                    } else {
                        (7 - (k - 11)).max(0)
                    };
                    if r <= rad * rad {
                        b.set(
                            [x, s.y + dy, z],
                            if dx.abs() <= 1 || dz.abs() <= 1 {
                                "calcite"
                            } else {
                                "minecraft:calcite"
                            },
                        );
                    }
                }
            }
        }
        for tx in [-32, 32] {
            for tz in [-32, 32] {
                for dy in 1..=23 {
                    b.props(
                        [s.x + tx - 5, s.y + dy, s.z + tz],
                        "ladder",
                        &[("facing", "east")],
                    );
                }
            }
        }
        for dy in [0, 9, 18, 27, 36, 45] {
            for (dx, dz) in [(-7, 0), (7, 0), (0, -7), (0, 7)] {
                b.set([s.x + dx, s.y + dy, s.z + dz], "sea_lantern");
            }
        }
        // The stair core is carved after floors and roof shoulders. Two flights per storey.
        for base in [0, 9, 18, 27, 36] {
            for x in 2..=5 {
                for z in -5..=1 {
                    b.set([s.x + x, s.y + base + 9, s.z + z], "air");
                }
            }
            for step in 1..=4 {
                for dx in 2..=3 {
                    b.props(
                        [s.x + dx, s.y + base + step, s.z - 5 + step],
                        "strangely_charming:calcite_brick_stairs",
                        &[("facing", "south")],
                    );
                }
            }
            for dx in 2..=5 {
                for dz in 0..=1 {
                    b.set([s.x + dx, s.y + base + 4, s.z + dz], "strangely_charming:calcite_bricks");
                }
            }
            for step in 5..=9 {
                for dx in 4..=5 {
                    b.props(
                        [s.x + dx, s.y + base + step, s.z + 4 - step],
                        "strangely_charming:calcite_brick_stairs",
                        &[("facing", "north")],
                    );
                }
            }
        }
        // Guard the open stair core; keep the first-flight entry and upper exit clear.
        for floor in [0, 9, 18, 27, 36, 45] {
            for z in -5..=1 {
                for x in [1, 6] {
                    if x == 1 && z == -4 && floor < 45 {
                        continue;
                    }
                    b.props(
                        [s.x + x, s.y + floor + 1, s.z + z],
                        "iron_bars",
                        &[("north", "true"), ("south", "true")],
                    );
                }
            }
            for x in 2..=5 {
                b.props(
                    [s.x + x, s.y + floor + 1, s.z + 2],
                    "iron_bars",
                    &[("east", "true"), ("west", "true")],
                );
                if x < 4 {
                    b.props(
                        [s.x + x, s.y + floor + 1, s.z - 6],
                        "iron_bars",
                        &[("east", "true"), ("west", "true")],
                    );
                }
            }
        }
        // Ring-wall access stairs in the front courtyard.
        for step in 1..=10 {
            for dx in 24..=25 {
                b.column(
                    s.x + dx,
                    s.z - 27 - step,
                    s.y,
                    s.y + step - 1,
                    "strangely_charming:calcite_bricks",
                );
                b.props(
                    [s.x + dx, s.y + step, s.z - 27 - step],
                    "strangely_charming:calcite_brick_stairs",
                    &[("facing", "north")],
                );
            }
        }
        for dx in -2..=2 {
            for dz in 7..=8 {
                b.set([s.x + dx, s.y + 46, s.z + dz], "chiseled_quartz_block");
            }
        }
        for r in s.wing_caches() {
            b.set(r.at, "strangely_charming:castle_cache");
        }
        for r in s.residents() {
            let [x, y, z] = r.at;
            b.set(
                [x, y - 1, z],
                if r.kind == 3 {
                    "strangely_charming:castle_boss"
                } else {
                    "strangely_charming:castle_residents"
                },
            );
            if r.kind == 3 {
                for dx in [-5, 5] {
                    b.set([x + dx, y, z + 5], "strangely_charming:castle_treasure");
                }
            } else {
                b.set([x - 6, y, z + 5], "strangely_charming:castle_cache");
            }
        }
    }
}

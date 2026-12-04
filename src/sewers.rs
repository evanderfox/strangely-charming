//! A reciprocal32-block tile graph. All pipes share one waterline and two banks.
use crate::{expeditions::Brush, regions};
pub const WALK: i32 = 60;
pub fn active(seed: i64, gx: i32, gz: i32) -> bool {
    let (x, z) = (gx * 32 + 8, gz * 32 + 8);
    [-13, 13].iter().all(|dx| {
        [-13, 13]
            .iter()
            .all(|dz| crate::city::inside(seed, x + dx, z + dz))
    })
}
fn turn(seed: i64, gx: i32, gz: i32) -> u8 {
    let d = (regions::hash(seed ^ 0x5197, gx, gz) % 4) as u8;
    (1 << d) | (1 << ((d + 1) % 4))
}
fn edge(seed: i64, gx: i32, gz: i32, d: usize) -> bool {
    let (dx, dz) = [(0, -1), (1, 0), (0, 1), (-1, 0)][d];
    let (a, c) = (gx + dx, gz + dz);
    if !active(seed, gx, gz) || !active(seed, a, c) {
        return false;
    }
    if dx != 0 {
        if gz.rem_euclid(2) == 0 {
            return true;
        }
        let ox = if gx.rem_euclid(2) == 1 { gx } else { a };
        let dir = if gx == ox { d } else { (d + 2) % 4 };
        turn(seed, ox, gz) & (1 << dir) != 0
    } else {
        if gx.rem_euclid(2) == 0 {
            return true;
        }
        let oz = if gz.rem_euclid(2) == 1 { gz } else { c };
        let dir = if gz == oz { d } else { (d + 2) % 4 };
        turn(seed, gx, oz) & (1 << dir) != 0
    }
}
pub fn links(seed: i64, gx: i32, gz: i32) -> u8 {
    (0..4).fold(0, |m, d| m | if edge(seed, gx, gz, d) { 1 << d } else { 0 })
}
pub fn reservoir(seed: i64, gx: i32, gz: i32) -> bool {
    active(seed, gx, gz)
        && links(seed, gx, gz).count_ones() >= 2
        && regions::hash(seed ^ 0x9517, gx, gz) % 19 == 0
}
fn open(mask: u8, x: i32, z: i32) -> bool {
    (x.abs() <= 3 && z.abs() <= 3)
        || (mask & 1 != 0 && x.abs() <= 3 && z <= 0)
        || (mask & 2 != 0 && z.abs() <= 3 && x >= 0)
        || (mask & 4 != 0 && x.abs() <= 3 && z >= 0)
        || (mask & 8 != 0 && z.abs() <= 3 && x <= 0)
}
pub fn manhole(seed: i64, gx: i32, gz: i32) -> bool {
    if gx.rem_euclid(4) != 0
        || gz.rem_euclid(4) != 0
        || !active(seed, gx, gz)
        || reservoir(seed, gx, gz)
    {
        return false;
    }
    let (x, z) = (gx * 32 + 8, gz * 32 + 8);
    let blasts =
        crate::lost_city_rules::explosions(seed, (x + 3).div_euclid(16), (z + 3).div_euclid(16));
    // A shaft must survive the actual crater pass from bank to hatch; do not
    // advertise a manhole whose top rungs or street support were erased.
    (61..=80)
        .all(|y| (2..=4).all(|dx| crate::lost_city_rules::damage(&blasts, x + dx, y, z + 3) == 0.))
}
pub fn nearest(seed: i64, x: i32, z: i32, res: bool) -> Option<[i32; 3]> {
    let (gx, gz) = ((x - 8).div_euclid(32), (z - 8).div_euclid(32));
    (-24..=24)
        .flat_map(|a| (-24..=24).map(move |b| (gx + a, gz + b)))
        .filter(|&(a, b)| {
            if res {
                reservoir(seed, a, b)
            } else {
                manhole(seed, a, b)
            }
        })
        .min_by_key(|&(a, b)| (a * 32 + 8 - x).pow(2) + (b * 32 + 8 - z).pow(2))
        .map(|(a, b)| {
            if res {
                [a * 32 + 10, 61, b * 32 + 8]
            } else {
                [a * 32 + 11, 61, b * 32 + 11]
            }
        })
}
pub fn reservoir_cache(seed: i64, gx: i32, gz: i32) -> bool {
    crate::regions::hash(seed ^ 0x29d8a, gx, gz) % 100 < 16
}

pub fn branch_cache(seed: i64, gx: i32, gz: i32) -> bool {
    crate::regions::hash(seed ^ 0x715, gx, gz) % 7 == 0
        && crate::regions::hash(seed ^ 0x78f19, gx, gz) % 100 < 2
}

pub fn generate(b: &mut Brush) {
    let (bx, bz) = b.bounds();
    let seed = b.c.seed();
    for gx in (bx - 8 + 16).div_euclid(32)..=(bx + 15 - 8 + 16).div_euclid(32) {
        for gz in (bz - 8 + 16).div_euclid(32)..=(bz + 15 - 8 + 16).div_euclid(32) {
            if !active(seed, gx, gz) {
                continue;
            }
            let mask = links(seed, gx, gz);
            if mask == 0 {
                continue;
            }
            let (cx, cz) = (gx * 32 + 8, gz * 32 + 8);
            let res = reservoir(seed, gx, gz);
            for x in bx..bx + 16 {
                for z in bz..bz + 16 {
                    let (dx, dz) = (x - cx, z - cz);
                    if !(-16..16).contains(&dx) || !(-16..16).contains(&dz) {
                        continue;
                    }
                    let pool = res && dx.abs() <= 11 && dz.abs() <= 11;
                    let inside = open(mask, dx, dz) || pool;
                    let wall = !inside
                        && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(a, c)| {
                            open(mask, dx + a, dz + c)
                                || (res && (dx + a).abs() <= 11 && (dz + c).abs() <= 11)
                        });
                    if !inside && !wall {
                        continue;
                    }
                    let top = if res {
                        68
                    } else if dx.abs() == 3 || dz.abs() == 3 {
                        65
                    } else {
                        66
                    };
                    let bottom: i32 = if res { 54 } else { 58 };

                    for y in bottom..=top {
                        let stone =
                            if regions::noise(seed ^ i64::from(y.div_euclid(3)), x, z, 5) > 0.64 {
                                "tuff"
                            } else {
                                "tuff_bricks"
                            };
                        let material = if wall || y == bottom || y == top {
                            stone
                        } else if pool {
                            if y <= 60 { "water" } else { "air" }
                        } else if y < 60 {
                            if dx.abs() <= 1 || dz.abs() <= 1 {
                                "water"
                            } else {
                                stone
                            }
                        } else if y == 60 {
                            if (dx.abs() <= 1 && (mask & 5 != 0 || dz.abs() <= 3))
                                || (dz.abs() <= 1 && (mask & 10 != 0 || dx.abs() <= 3))
                            {
                                "water"
                            } else {
                                stone
                            }
                        } else {
                            "air"
                        };
                        b.set([x, y, z], material);
                    }
                    // Wall ribs and vaulted shoulders remain modular through bends and junctions.
                    if !pool
                        && inside
                        && ((dx.abs() == 3 && dz.rem_euclid(8) == 0)
                            || (dz.abs() == 3 && dx.rem_euclid(8) == 0))
                    {
                        b.props(
                            [x, 64, z],
                            "tuff_brick_stairs",
                            &[
                                ("half", "top"),
                                (
                                    "facing",
                                    if dx == 3 {
                                        "east"
                                    } else if dx == -3 {
                                        "west"
                                    } else if dz == 3 {
                                        "south"
                                    } else {
                                        "north"
                                    },
                                ),
                            ],
                        );
                    }
                }
            }
            // Decoration follows the solid ceiling/floor, never unsupported midair.
            for x in bx..bx + 16 {
                for z in bz..bz + 16 {
                    let (dx, dz) = (x - cx, z - cz);
                    if !(-16..16).contains(&dx)
                        || !(-16..16).contains(&dz)
                        || !open(mask, dx, dz)
                        || res
                    {
                        continue;
                    }
                    let n = regions::hash(seed ^ 0x7231, x, z);
                    let ceiling = if dx.abs() == 3 || dz.abs() == 3 {
                        65
                    } else {
                        66
                    };
                    if n % 19 == 0 {
                        b.set([x, ceiling - 1, z], "hanging_roots");
                    } else if n % 29 == 0 {
                        b.props([x, ceiling - 1, z], "glow_lichen", &[("up", "true")]);
                    }
                    if dx.abs() > 1 && dz.abs() > 1 && n % 5 == 0 {
                        b.set([x, 60, z], "pale_moss_block");
                        b.set([x, 61, z], "pale_moss_carpet");
                    }
                }
            }
            if res {
                for dx in [-4, 4] {
                    for y in 55..59 {
                        b.props(
                            [cx + dx, y, cz],
                            "iron_chain",
                            &[("axis", "y"), ("waterlogged", "true")],
                        );
                    }
                }
                // Isolated maintenance shelf and a submerged cache: swimming is required.
                for dx in -10..=-8 {
                    for dz in 8..=10 {
                        b.set([cx + dx, 60, cz + dz], "tuff_bricks");
                        b.set([cx + dx, 61, cz + dz], "air");
                    }
                }
                b.set([cx, 54, cz], "strangely_charming:reservoir_residents");
                if reservoir_cache(seed, gx, gz) {
                    b.chest([cx - 9, 61, cz + 9], 3, false);
                    if crate::regions::hash(seed ^ 0x42f7c, gx, gz) % 4 == 0 {
                        b.column(cx + 6, cz - 6, 55, 56, "tuff_bricks");
                        b.chest([cx + 6, 57, cz - 6], 3, true);
                    }
                    // Enough dry space for the trial and its target to appear.
                    for dx in -9..=-5 {
                        for dz in 5..=9 {
                            b.set([cx + dx, 60, cz + dz], "tuff_bricks");
                        }
                    }
                    if crate::regions::hash(seed ^ 0x150f, gx, gz) % 3 == 0 {
                        b.set([cx - 7, 61, cz + 7], "strangely_charming:castle_boss");
                    }
                }
            }
            if !res && (regions::hash(seed ^ 0x5912, gx, gz) % 5 == 0 || branch_cache(seed, gx, gz)) {
                b.set(
                    [cx - 2, 60, cz + 2],
                    "strangely_charming:zombie_spawner_marker",
                );
                b.set([cx - 2, 61, cz + 2], "pale_moss_carpet");
            }
            if !res && branch_cache(seed, gx, gz) {
                b.chest([cx + 2, 61, cz + 2], 3, false);
            }
            if manhole(seed, gx, gz) {
                // Preserve the surface manhole experience; ladder rests on a dry bank.
                for y in 61..=79 {
                    b.set([cx + 4, y, cz + 3], "tuff_bricks");
                    b.set([cx + 2, y, cz + 3], "air");
                    b.props([cx + 3, y, cz + 3], "ladder", &[("facing", "west")]);
                }
                b.props(
                    [cx + 3, 80, cz + 3],
                    "pale_oak_trapdoor",
                    &[("half", "top"), ("facing", "west"), ("open", "false")],
                );
                b.set([cx + 3, 81, cz + 3], "air");
            }
        }
    }
}

//! Biome-specific circles share the original eight-pillar route/address layout.
use crate::{regions, terrain, world};
use mod_api::*;
pub(crate) const THUNDERWASTE_RUNE_SURFACE: &str = "strangely_charming:yellow_terracotta_rune_surface";
const IDS: [&str; 16] = [
    "minecraft:air",
    "minecraft:stone_bricks",
    "minecraft:cracked_stone_bricks",
    "minecraft:sandstone",
    "minecraft:smooth_sandstone",
    "strangely_charming:ash_soil",
    "minecraft:yellow_terracotta",
    "minecraft:ladder",
    "minecraft:oak_trapdoor",
    "minecraft:stone_bricks",
    "minecraft:lantern",
    THUNDERWASTE_RUNE_SURFACE,
    "strangely_charming:asphalt",
    "minecraft:fire",
    "minecraft:quartz_pillar",
    "minecraft:polished_tuff",
];
pub struct Sites {
    keys: Vec<BlockKey>,
    runes: Vec<BlockKey>,
    columns: [BlockKey; 4],
}
fn eligible(seed: i64, x: i32, z: i32, _k: u64) -> bool {
    let s = regions::sample(seed, x, z);
    s.kind != 4
        && s.edge > 18.
        && (s.kind != 1
            || !crate::castle::near(seed, x, z)
                .iter()
                .any(|c| (c.x - x).abs() < 58 && (c.z - z).abs() < 58))
        && (s.kind != 2
            || crate::hoodoos::circle_host(seed, x.div_euclid(192), z.div_euclid(192))
                .is_some_and(|h| h.x == x && h.z == z))
}
/// Deterministic priority thinning across chunk and biome boundaries. Lower ranks
/// win, independent of generation order; no global mutable worldgen ledger.
pub fn allowed(seed: i64, x: i32, z: i32, k: u64) -> bool {
    if !eligible(seed, x, z, k) {
        return false;
    }
    let (gx, gz) = (x.div_euclid(192), z.div_euclid(192));
    let rank = |a, b, salt| if (a, b) == (0, 0) { 0 } else { salt };
    let ours = (rank(gx, gz, k), gx, gz);
    for a in gx - 4..=gx + 4 {
        for b in gz - 4..=gz + 4 {
            let (cx, _, cz, n) = terrain::circle(seed, a * 192 + 8, b * 192 + 8);
            if (cx, cz) == (x, z) {
                continue;
            }
            if (cx as i64 - x as i64).pow(2) + (cz as i64 - z as i64).pow(2) < 500 * 500
                && (rank(a, b, n), a, b) < ours
                && eligible(seed, cx, cz, n)
            {
                return false;
            }
        }
    }
    (regions::at(seed, x, z) != 1 || k % 4 == 0)
        && (k >> 32) % 100 < crate::config::game().rune_circle_frequency as u64
}
pub fn nearest(seed: i64, x: i32, z: i32) -> Option<[i32; 3]> {
    let kind = regions::at(seed, x, z);
    if kind == 4 {
        return None;
    }
    let (gx, gz) = (x.div_euclid(192), z.div_euclid(192));
    (-12..=12)
        .flat_map(|a| {
            (-12..=12).map(move |b| terrain::circle(seed, (gx + a) * 192 + 8, (gz + b) * 192 + 8))
        })
        .filter(|&(a, _, b, k)| regions::at(seed, a, b) == kind && allowed(seed, a, b, k))
        .min_by_key(|&(a, _, b, _)| (a as i64 - x as i64).pow(2) + (b as i64 - z as i64).pow(2))
        .map(|(a, y, b, _)| [a, y + 1, b])
}
pub fn facing(dx: i32, dz: i32) -> &'static str {
    if dx.abs() > dz.abs() {
        if dx > 0 { "west" } else { "east" }
    } else if dz > 0 {
        "north"
    } else {
        "south"
    }
}
impl Sites {
    pub fn new(r: &mut dyn Registrar) -> Self {
        Self {
            keys: IDS.iter().map(|id| r.block_key(id)).collect(),
            columns: crate::ancient_columns::IDS.map(|id| r.block_key(id)),
            runes: ["ashlar", "calcite", "terracotta", "tuff", "stone"]
                .into_iter()
                .flat_map(|material| {
                    (0..26).map(move |i| format!("strangely_charming:runestone_{material}_{i}"))
                })
                .map(|id| r.block_key(&id))
                .collect(),
        }
    }
    pub fn generate(&self, c: &mut dyn ChunkAccess) {
        let (bx, bz) = (c.pos().x * 16, c.pos().z * 16);
        let seed = c.seed();
        let s: Vec<_> = self.keys.iter().map(|&k| c.state(k)).collect();
        let ladder = c.state_with(self.keys[7], &[("facing", "west")]);
        let hatch = c.state_with(
            self.keys[8],
            &[("facing", "west"), ("half", "top"), ("open", "false")],
        );
        for gx in (bx - 204).div_euclid(192)..=(bx + 204).div_euclid(192) {
            for gz in (bz - 204).div_euclid(192)..=(bz + 204).div_euclid(192) {
                let (a, y, b, k) = terrain::circle(seed, gx * 192 + 8, gz * 192 + 8);
                let kind = regions::at(seed, a, b);
                if kind == 0 || !allowed(seed, a, b, k) {
                    continue;
                }
                for x in bx..bx + 16 {
                    for z in bz..bz + 16 {
                        let (dx, dz) = (x - a, z - b);
                        let r2 = dx * dx + dz * dz;
                        if kind == 3 {
                            if dx.abs() <= 11 && dz.abs() <= 11 {
                                for h in y..=y + 10 {
                                    let wall =
                                        dx.abs() == 11 || dz.abs() == 11 || h == y || h == y + 10;
                                    c.set_block(
                                        [x, h, z],
                                        s[if wall {
                                            if regions::hash(seed ^ h as i64, x, z) % 7 == 0 {
                                                2
                                            } else {
                                                1
                                            }
                                        } else {
                                            0
                                        }],
                                    );
                                }
                            }
                            // A usable concealed ladder shaft reaches the street through the ceiling.
                            if dz == 0 && (dx == 9 || dx == 10) {
                                for h in y + 1..=79 {
                                    c.set_block([x, h, z], if dx == 9 { ladder } else { s[1] });
                                }
                                if dx == 9 {
                                    c.set_block([x, 80, z], hatch);
                                    c.set_block([x, 81, z], s[0]);
                                }
                            }
                        } else if r2 <= 90 {
                            let h = world::ground(seed, x, z);
                            if r2 < 65 || regions::hash(seed, x, z) % 5 != 0 {
                                for h2 in (if kind == 2 { y - 2 } else { h.min(y - 2) })..=y {
                                    c.set_block([x, h2, z], s[if kind == 1 { 5 } else { 6 }]);
                                }
                                for h2 in y + 1..=h.max(y) + 4 {
                                    c.set_block([x, h2, z], s[0]);
                                }
                                if r2 < 58 && regions::hash(seed ^ 35, x, z) % 4 == 0 {
                                    c.set_block([x, y, z], s[if kind == 1 { 2 } else { 3 }]);
                                }
                            }
                        }
                    }
                }
                // Return Keystones are retired; Return Rubies handle return travel.
                if kind == 3 {
                    for (dx, dz) in [(-9, -9), (9, -9), (-9, 9), (9, 9)] {
                        c.set_block([a + dx, y, b + dz], s[12]);
                        c.set_block([a + dx, y + 1, b + dz], s[13]);
                    }
                }
                for (i, (dx, dz)) in terrain::RING.iter().enumerate() {
                    let (x, z) = (a + dx, b + dz);
                    for dy in 0..3 {
                        let column = crate::ancient_columns::variant(seed, x, y + dy, z, dy == 0);
                        c.set_block([x, y + dy, z], c.state(self.columns[column]));
                    }
                    let glyph = ((k % 26) as usize + 7 * i) % 26;
                    c.set_block(
                        [x, y + 3, z],
                        c.state_with(
                            self.runes[kind as usize * 26 + glyph],
                            &[("facing", facing(*dx, *dz))],
                        ),
                    );
                }
            }
        }
    }
}

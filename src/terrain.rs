//! Pure seeded landforms; every structure is clipped to the current chunk. The same
//! neighboring cell can be regenerated in any chunk order, including after reload.
use mod_api::{BlockKey, ChunkAccess, ChunkGenerator, Registrar};
use crate::temple_masonry::{MasonryKeys, arch_rise};
const IDS: &[&str] = &[
    "minecraft:bedrock",
    "minecraft:tuff",
    "minecraft:dirt",
    "minecraft:coarse_dirt",
    "minecraft:rooted_dirt",
    "minecraft:terracotta",
    "strangely_charming:red_briar",
    "strangely_charming:redbark_log",
    "strangely_charming:redbark_leaves",
    "strangely_charming:redbark_leaves_fruiting",
    "strangely_charming:temple_ashlar_bricks",
    "strangely_charming:temple_ashlar_cracked",
    "strangely_charming:temple_ashlar_mossy",
    "strangely_charming:temple_ashlar_pillar",
    "strangely_charming:temple_ashlar_chiseled",
    "strangely_charming:temple_ashlar_polished",
    "strangely_charming:temple_ashlar_bricks",
    "strangely_charming:temple_ashlar_bricks",
    "strangely_charming:temple_ashlar_bricks",
    "strangely_charming:temple_ashlar_bricks",
    "minecraft:shroomlight",
    "minecraft:red_terracotta",
    "minecraft:grass_block",
    "minecraft:short_grass",
    "minecraft:fern",
    "minecraft:vine",
    "minecraft:podzol",
    "minecraft:leaf_litter",
    "minecraft:tall_grass",
    "minecraft:large_fern",
    "minecraft:oak_leaves",
    "minecraft:water",
    "strangely_charming:spring_runnel",
    "strangely_charming:spring_fall",
    "strangely_charming:spring_veil",
    "strangely_charming:spring_spray",
    "minecraft:air",
    "strangely_charming:temple_ashlar_slab",
    "strangely_charming:temple_ashlar_stairs",
    "strangely_charming:temple_ashlar_wall",
    "strangely_charming:temple_ashlar_polished",
    "strangely_charming:temple_ashlar_debris",
    "strangely_charming:temple_ashlar_brazier",
    "strangely_charming:packed_red_mud",
];
pub(crate) const ASHLAR_RUNE_SURFACE: &str = "strangely_charming:ashlar_rune_surface";
const GLYPHS: usize = IDS.len();
pub(crate) const RING: [(i32, i32); 8] = [
    (0, -6),
    (4, -4),
    (6, 0),
    (4, 4),
    (0, 6),
    (-4, 4),
    (-6, 0),
    (-4, -4),
];
pub const FIRST_CIRCLE: [i32; 3] = [30, 65, 31];
pub struct Terrain(Vec<BlockKey>, crate::landmarks::Builder, Vec<BlockKey>, MasonryKeys, [BlockKey; 4]);
impl Terrain {
    pub fn caches(&self) -> Vec<(crate::landmarks::Kind, [i32; 3])> {
        self.1.caches()
    }
    pub fn new(r: &mut dyn Registrar) -> Self {
        let mut ids: Vec<_> = IDS.iter().map(|s| r.block_key(s)).collect();
        ids.extend(
            (0..26).map(|i| r.block_key(&format!("strangely_charming:runestone_ashlar_{i}"))),
        );
        let extra = [
            "minecraft:soul_soil",
            "minecraft:yellow_terracotta",
            "minecraft:hanging_roots",
            "minecraft:glow_lichen",
            "minecraft:stone",
            "strangely_charming:red_mud",
            ASHLAR_RUNE_SURFACE,
            crate::temple_exit::PORTAL,
        ]
        .iter()
        .map(|id| r.block_key(id))
        .collect();
        Self(ids, crate::landmarks::Builder::new(r), extra, MasonryKeys::new(r),
             crate::ancient_columns::IDS.map(|id| r.block_key(id)))
    }
}
pub fn hash(seed: i64, x: i32, z: i32) -> u64 {
    let mut n = (seed as u64)
        ^ (x as u64).wrapping_mul(0x9e3779b185ebca87)
        ^ (z as u64).wrapping_mul(0xc2b2ae3d27d4eb4f);
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    n = (n ^ (n >> 27)).wrapping_mul(0x94d049bb133111eb);
    n ^ (n >> 31)
}
fn noise(s: i64, x: i32, z: i32, l: i32) -> f64 {
    let (a, b) = (x.div_euclid(l), z.div_euclid(l));
    let smooth = |t: f64| t * t * (3. - 2. * t);
    let (u, v) = (
        smooth(x.rem_euclid(l) as f64 / l as f64),
        smooth(z.rem_euclid(l) as f64 / l as f64),
    );
    let h = |i, j| (hash(s, a + i, b + j) % 65536) as f64 / 65535.;
    let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
    mix(mix(h(0, 0), h(1, 0), u), mix(h(0, 1), h(1, 1), u), v)
}
// Broad ridges and open swales; tree cover and small-scale roughness are separate.
fn hills(s: i64, x: i32, z: i32) -> f64 {
    let warp = (noise(s ^ 891, x, z, 96) * 34.) as i32;
    let ridge = (1. - (noise(s ^ 91, x + warp, z, 84) * 2. - 1.).abs()).powi(2);
    35. + noise(s, x + warp, z, 128) * 43. + ridge * 19. + noise(s ^ 123, x, z, 28) * 5.
}
fn smooth(x: f64) -> f64 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
pub(crate) fn circle_layout(s: i64, x: i32, z: i32) -> (i32, i32, i32, u64) {
    let (gx, gz) = (x.div_euclid(192), z.div_euclid(192));
    let k = hash(s ^ 9031, gx, gz);
    if (gx, gz) == (0, 0) {
        return (30, 64, 31, k);
    }
    let a = gx * 192 + 30 + (k % 132) as i32;
    let b = gz * 192 + 30 + ((k >> 17) % 132) as i32;
    (a, hills(s, a, b).round() as i32, b, k)
}
pub(crate) fn circle(seed: i64, x: i32, z: i32) -> (i32, i32, i32, u64) {
    let (a, y, b, k) = circle_layout(seed, x, z);
    let kind = crate::regions::at(seed, a, b);
    if kind == 2 {
        if let Some(h) = crate::hoodoos::circle_host(seed, x.div_euclid(192), z.div_euclid(192)) {
            return (h.x, h.base + h.height, h.z, k);
        }
    }
    (
        a,
        if kind == 0 {
            y
        } else if kind == 3 {
            40
        } else {
            crate::world::ground(seed, a, b)
        },
        b,
        k,
    )
}
pub(crate) fn raw_surface(s: i64, x: i32, z: i32) -> i32 {
    let (a, y, b, _) = circle_layout(s, x, z);
    let d = ((x - a) as f64).hypot((z - b) as f64);
    let terrain = y as f64 + (hills(s, x, z) - y as f64) * smooth((d - 8.) / 12.);
    let d = (x - 8).abs().max((z - 8).abs());
    (60. + (terrain - 60.) * smooth((d - 4) as f64 / 21.)).round() as i32
}
pub fn surface(seed: i64, x: i32, z: i32) -> i32 {
    crate::world::ground(seed, x, z)
}
pub const ISLAND_SPACING: i32 = 352;
/// Seeded broad islands, with at least 30 blocks above the highest surface for arches.
pub fn island(seed: i64, gx: i32, gz: i32) -> Option<(i32, i32, i32, i32, i32)> {
    let k = hash(seed ^ 48319, gx, gz);
    let first = (gx, gz) == (0, 0);
    let (x, z, y, rx, rz) = if first {
        (58, 44, 162, 54, 44)
    } else {
        (
            gx * ISLAND_SPACING + 48 + (k % 97) as i32,
            gz * ISLAND_SPACING + 48 + ((k >> 9) % 97) as i32,
            {
                let ground = surface(
                    seed,
                    gx * ISLAND_SPACING + 48 + (k % 97) as i32,
                    gz * ISLAND_SPACING + 48 + ((k >> 9) % 97) as i32,
                );
                let band = match (k >> 46) % 3 {
                    0 => 96 + ((k >> 20) % 39) as i32,
                    1 => 144 + ((k >> 20) % 42) as i32,
                    _ => 195 + ((k >> 20) % 31) as i32,
                };
                band.max(ground + 23).min(225)
            },
            if k % 4 == 0 {
                50 + ((k >> 27) % 42) as i32
            } else {
                23 + ((k >> 27) % 74) as i32
            },
            if k % 4 == 0 {
                42 + ((k >> 34) % 28) as i32
            } else {
                18 + ((k >> 34) % 63) as i32
            },
        )
    };
    if crate::landmarks::island_conflicts(seed, x, y, z, rx.max(rz))
        || [
            (0, 0),
            (rx.max(rz) + 52, 0),
            (-rx.max(rz) - 52, 0),
            (0, rx.max(rz) + 52),
            (0, -rx.max(rz) - 52),
            (rx + 30, rz + 30),
            (-rx - 30, rz + 30),
            (rx + 30, -rz - 30),
            (-rx - 30, -rz - 30),
        ]
        .iter()
        .any(|&(a, b)| crate::regions::at(seed, x + a, z + b) != 0)
    {
        return None;
    }
    Some((x, z, y, rx, rz))
}
pub(crate) fn island_height(
    seed: i64,
    x: i32,
    z: i32,
    cx: i32,
    cz: i32,
    top: i32,
    rx: i32,
    rz: i32,
    temple: bool,
) -> i32 {
    let (dx, dz) = (x - cx, z - cz);
    if (temple && dx.abs() <= 22 && dz.abs() <= 22) || (!temple && dx.abs() <= 16 && dz.abs() <= 3)
    {
        return top;
    }
    let k = hash(
        seed ^ 48319,
        cx.div_euclid(ISLAND_SPACING),
        cz.div_euclid(ISLAND_SPACING),
    );
    let edge = crate::islands::edge(seed, k, cx, cz, rx, rz, x, z, temple);
    let crown = (noise(seed ^ 0x7a43, x, z, 19) - 0.5) * 4.;
    let chamfer = (1. - edge / 0.22).clamp(0., 1.) * 3.;
    top + (crown - chamfer).round().clamp(-3., 3.) as i32
}
fn stream_shape(k: u64, dx: i32, dz: i32, rx: i32, rz: i32) -> (f64, f64, f64) {
    let angle = if k % 2 == 0 {
        0.
    } else {
        std::f64::consts::FRAC_PI_2
    };
    let (sin, cos) = angle.sin_cos();
    let (u, v) = (
        dx as f64 * cos + dz as f64 * sin,
        -dx as f64 * sin + dz as f64 * cos,
    );
    let r = if k % 2 == 0 { rx as f64 } else { rz as f64 };
    let phase = ((k >> 37) % 100) as f64 / 31.;
    let bend =
        -r * 0.47 + (v * 0.067 + phase).sin() * r * 0.09 + (v * 0.143 + phase * 0.3).sin() * 1.4;
    let width = 3.0 + ((k >> 18) % 3) as f64 + (v * 0.09 + phase).sin() * 0.65;
    (u - bend, v, width)
}

fn spring_water(
    edge: f64,
    top: i32,
    lane: f64,
    v: f64,
    width: f64,
    start: f64,
) -> Option<(i32, i32)> {
    if edge <= 0. || lane.abs() >= width || v <= start + 1.6 {
        return None;
    }
    let level = spring_level(top, edge);
    let depth = if lane.abs() < width * 0.55 { 2 } else { 1 };
    Some((level - depth + 1, level))
}

fn spring_level(top: i32, edge: f64) -> i32 {
    top - 1 - (2. * (1. - edge.clamp(0., 1.)).powi(2)).floor() as i32
}

/// Limit existing-save repairs to the stream corridors of generated islands.
pub fn spring_columns(seed: i64, [cx, cz]: [i32; 2]) -> Vec<[i32; 3]> {
    let [bx, bz] = [cx * 16, cz * 16];
    let mut columns = Vec::new();
    for gx in (bx - 352).div_euclid(ISLAND_SPACING)..=(bx + 128).div_euclid(ISLAND_SPACING) {
        for gz in (bz - 352).div_euclid(ISLAND_SPACING)..=(bz + 128).div_euclid(ISLAND_SPACING) {
            let k = hash(seed ^ 48319, gx, gz);
            let temple = (gx, gz) == (0, 0) || k % 4 == 0;
            let Some((ix, iz, top, rx, rz)) = island(seed, gx, gz) else {
                continue;
            };
            if !temple && (k >> 13) % 5 == 0
                || (ix - (bx + 8)).abs() > rx * 2 + 12
                || (iz - (bz + 8)).abs() > rz * 2 + 12
            {
                continue;
            }
            let start = -f64::from(if k % 2 == 0 { rz } else { rx }) * 0.34;
            for x in bx - 1..=bx + 16 {
                for z in bz - 1..=bz + 16 {
                    let edge = crate::islands::edge(seed, k, ix, iz, rx, rz, x, z, temple);
                    let (lane, v, width) = stream_shape(k, x - ix, z - iz, rx, rz);
                    if edge > -0.18 && v >= start - 5. && lane.abs() <= width + 6. {
                        columns.push([x, spring_level(top, edge), z]);
                    }
                }
            }
        }
    }
    columns
}

pub const SANCTUM: [i32; 3] = [58, 163, 44];
impl ChunkGenerator for Terrain {
    fn build_terrain(&self, c: &mut dyn ChunkAccess) {
        let seed = c.seed();
        let bx = c.pos().x * 16;
        let bz = c.pos().z * 16;
        let st: Vec<_> = self.0.iter().map(|&b| c.state(b)).collect();
        let xs: Vec<_> = self.2.iter().map(|&b| c.state(b)).collect();
        let polished = st[40];
        let debris = st[41];
        let brazier = st[42];
        let packed_mud = st[43];
        let masonry = self.3.resolve(c);
        let rim_slab = masonry.upper_slab;
        let threshold = ["north", "south"]
            .map(|facing| c.state_with(self.0[38], &[("facing", facing), ("half", "top")]));
        let parapet = c.state_with(self.0[39], &[("east", "low"), ("west", "low")]);
        let lichen = c.state_with(self.2[3], &[("up", "true")]);
        let ages: Vec<_> = ["0", "1", "2", "3"]
            .iter()
            .map(|a| c.state_with(self.0[6], &[("age", a)]))
            .collect();
        let leaves = [
            c.state_with(self.0[8], &[("persistent", "true")]),
            c.state_with(self.0[9], &[("persistent", "true")]),
        ];
        let vines = ["north", "south", "west", "east"]
            .map(|face| c.state_with(self.0[25], &[(face, "true")]));
        let tall = [28, 29]
            .map(|i| ["lower", "upper"].map(|half| c.state_with(self.0[i], &[("half", half)])));
        let tree_states = [
            c.state_with(self.0[7], &[("axis", "y")]),
            c.state_with(self.0[7], &[("axis", "x")]),
            c.state_with(self.0[7], &[("axis", "z")]),
            leaves[0],
            leaves[1],
            vines[0],
            vines[1],
            vines[2],
            vines[3],
        ];
        for x in bx..bx + 16 {
            for z in bz..bz + 16 {
                let h = surface(seed, x, z);
                let k = hash(seed ^ 189, x, z);
                // Shallow lenses run across chunk boundaries at varying depths below the soil.
                let mud = noise(seed ^ 0x27f11, x, z, 20);
                let mud_depth = 9 + (noise(seed ^ 0x5a05, x, z, 35) * 8.) as i32;
                let mud_radius = ((mud - 0.68) * 12.) as i32;
                for y in 0..=h {
                    let m = if y == 0 {
                        0
                    } else if y < h - 3 {
                        1
                    } else if y < h {
                        2
                    } else {
                        22
                    };
                    let state = if y == h {
                        match crate::regions::surface_kind(seed, x, z) {
                            1 => xs[0],
                            2 => xs[1],
                            _ => st[m],
                        }
                    } else if m == 1 && mud > 0.73 && (h - y - mud_depth).abs() <= mud_radius {
                        xs[5]
                    } else {
                        st[m]
                    };
                    c.set_block([x, y, z], state);
                }
                let (cx, cy, cz, ck) = circle(seed, x, z);
                let (rx, rz) = (x - cx, z - cz);
                let r = (rx as f64).hypot(rz as f64);
                let circle_enabled = crate::regions::at(seed, cx, cz) == 0
                    && crate::runic_sites::allowed(seed, cx, cz, ck);
                // Solid podzol in the center, scattered individual blocks at the irregular margin.
                let fringe = noise(seed ^ 232, x, z, 4) * 2.0 + (k % 100) as f64 / 54.;
                if circle_enabled && r + fringe < 8.2 {
                    c.set_block([x, h, z], st[26]);
                }
                let mut monument = false;
                for (i, (dx, dz)) in RING.iter().copied().enumerate() {
                    if !circle_enabled {
                        break;
                    }
                    if (rx, rz) == (dx, dz) {
                        let foot = (h + 1).min(cy);
                        for y in foot..=cy + 2 {
                            let column = crate::ancient_columns::variant(seed, x, y, z, y == foot);
                            c.set_block([x, y, z], c.state(self.4[column]));
                        }
                        let glyph = ((ck % 26) as usize + i * 7) % 26;
                        c.set_block(
                            [x, cy + 3, z],
                            c.state_with(
                                self.0[GLYPHS + glyph],
                                &[("facing", crate::runic_sites::facing(dx, dz))],
                            ),
                        );
                        monument = true;
                    }
                    // Climbing plants actually attach to the masonry; no six-face floating vines.
                    let (vx, vz, face) = if dx > 0 {
                        (-1, 0, 3)
                    } else if dx < 0 {
                        (1, 0, 2)
                    } else if dz > 0 {
                        (0, -1, 1)
                    } else {
                        (0, 1, 0)
                    };
                    if (rx, rz) == (dx + vx, dz + vz) {
                        for y in h + 1..=cy + 2 {
                            c.set_block([x, y, z], vines[face]);
                        }
                        monument = true;
                    }
                }
                if monument || r < 4. {
                    continue;
                }
                let patch = noise(seed ^ 42, x, z, 15);
                if patch > 0.43 && k % 9 < 4 {
                    c.set_block([x, h + 1, z], ages[(k >> 13) as usize % 4]);
                } else if k % 8 < 3 {
                    match (k >> 16) % 24 {
                        0..=2 => {
                            let t = tall[(k % 2) as usize];
                            c.set_block([x, h + 1, z], t[0]);
                            c.set_block([x, h + 2, z], t[1]);
                        }
                        3..=8 => {
                            c.set_block([x, h + 1, z], st[24]);
                        }
                        9..=13 => {
                            c.set_block([x, h + 1, z], st[27]);
                        }
                        _ => {
                            c.set_block([x, h + 1, z], st[23]);
                        }
                    }
                }
            }
        }
        // Tree crowns are reconstructed from roots in adjacent chunks, not chopped at borders.
        for gx in (bx - 9).div_euclid(11)..=(bx + 24).div_euclid(11) {
            for gz in (bz - 9).div_euclid(11)..=(bz + 24).div_euclid(11) {
                let k = hash(seed ^ 733, gx, gz);
                if k % 4 == 0 {
                    continue;
                }
                let x = gx * 11 + (k % 9) as i32;
                let z = gz * 11 + ((k >> 12) % 9) as i32;
                let (a, _, b, _) = circle(seed, x, z);
                if (x - 8).abs().max((z - 8).abs()) < 10
                    || (x - a).abs().max((z - b).abs()) < 13
                    || noise(seed ^ 512, x, z, 51) < 0.49
                {
                    continue;
                }
                let y = surface(seed, x, z) + 1;
                for (p, m) in crate::trees::shape(seed, [x, y, z], true) {
                    c.set_block(p, tree_states[m]);
                }
            }
        }
        // Include every neighboring anchor whose broad footprint can touch this chunk.
        for gx in (bx - 352).div_euclid(ISLAND_SPACING)..=(bx + 128).div_euclid(ISLAND_SPACING) {
            for gz in (bz - 352).div_euclid(ISLAND_SPACING)..=(bz + 128).div_euclid(ISLAND_SPACING)
            {
                let k = hash(seed ^ 48319, gx, gz);
                let first = (gx, gz) == (0, 0);
                let Some((cx, cz, top, rx, rz)) = island(seed, gx, gz) else {
                    continue;
                };
                let temple = first || k % 4 == 0;
                let arch_damage = if first { 0 } else { (k >> 15) % 3 };
                let spire = (k >> 24) % 3;
                let broken_roof = (k >> 30) & 1 == 0;
                for x in bx..bx + 16 {
                    for z in bz..bz + 16 {
                        let (dx, dz) = (x - cx, z - cz);
                        let a = dx.abs();
                        let b = dz.abs();
                        let edge = crate::islands::edge(seed, k, cx, cz, rx, rz, x, z, temple);
                        if edge <= 0. {
                            continue;
                        }
                        let surface_top = island_height(seed, x, z, cx, cz, top, rx, rz, temple);
                        let depth = crate::islands::thickness(seed, x, z, rx, rz, edge);
                        let bottom = top - depth.clamp(2, (top - surface(seed, x, z) - 10).max(2));
                        // Chamfered columns can taper to nothing; decorations need a real support.
                        if bottom > surface_top {
                            continue;
                        }
                        let soil = 2 + (noise(seed ^ 0x19dd, x, z, 12) * 4.) as i32;
                        for y in bottom..=surface_top {
                            let material = if y == surface_top {
                                st[22]
                            } else if y > surface_top - soil {
                                st[2]
                            } else if noise(seed ^ 0x71a, x + y / 3, z - y / 4, 13) > 0.70 {
                                xs[4]
                            } else {
                                st[1]
                            };
                            c.set_block([x, y, z], material);
                        }
                        let detail = hash(seed ^ 0x31a, x, z);
                        if detail % 17 == 0 {
                            c.set_block([x, bottom - 1, z], xs[2]);
                        } else if detail % 103 == 0 {
                            c.set_block([x, bottom - 1, z], lichen);
                        }
                        if !(temple && a <= 23 && b <= 23) && edge > 0.16 {
                            if detail % 9 == 0 {
                                c.set_block([x, surface_top + 1, z], st[23]);
                            } else if detail % 13 == 0 {
                                c.set_block([x, surface_top + 1, z], st[27]);
                            }
                        }
                        let brick = |y: i32| {
                            let t = hash(seed ^ y as i64, x, z) % 16;
                            if t == 0 {
                                12
                            } else if t < 4 {
                                11
                            } else {
                                10
                            }
                        };
                        // A few cracked stones read as age without breaking the clean silhouette.
                        let arch_brick = |y: i32| {
                            if hash(seed ^ y as i64, x, z) % 7 == 0 {
                                11
                            } else {
                                10
                            }
                        };
                        // A monumental, open horseshoe span defines the skyline from either approach.
                        // Two parallel arches with stepped voussoirs; portals and arena remain accessible below.
                        let radius = if temple { 13 } else { (rx / 2).min(11) };
                        let arch_z = if temple { 14 } else { 0 };
                        if (b - arch_z).abs() <= 1 && a <= radius + 3 {
                            let spring_y = if temple { 13 } else { 8 };
                            let inner = arch_rise(radius, a);
                            let outer = arch_rise(radius + 3, a);
                            let low = if a >= radius { 1 } else { spring_y + inner };
                            let fallen =
                                (arch_damage == 1 && a < 4) || (arch_damage == 2 && dx > -3);
                            if !temple && fallen && a < radius && hash(seed, x, z) % 3 != 0 {
                                c.set_block([x, top + 1, z], debris);
                            }
                            for dy in (low..=spring_y + outer).filter(|_| !fallen) {
                                let mut state = if a >= radius && dy < spring_y {
                                    if dy == 1 || dy == spring_y - 1 {
                                        st[14]
                                    } else {
                                        st[13]
                                    }
                                } else if a <= 1 && dy >= spring_y + outer - 1 {
                                    st[14]
                                } else {
                                    st[arch_brick(dy)]
                                };
                                if temple && a < radius && dy == low {
                                    state = masonry.soffit(false, dx, a > 0 && arch_rise(radius, a - 1) > inner);
                                } else if temple && a > 1 && b != arch_z && dy == spring_y + outer {
                                    state = masonry.coping(dx, arch_rise(radius + 3, a - 1) > outer);
                                }
                                c.set_block([x, top + dy, z], state);
                            }
                            if a >= radius - 1 {
                                c.set_block([x, top, z], st[10]);
                            }
                        } else if temple && a <= 20 && (12..=16).contains(&b) {
                            if a < 4 || (b >= 14 && a <= 14) {
                                c.set_block([x, top, z], st[arch_brick(0)]);
                            }
                        } else if temple && a <= 17 && b <= 11 {
                            // Polished processional stone between the open arch and the portal.
                            // Clay margins and patched steps keep the court legible as a ruin.
                            let floor = if b == 11 && a <= 2 {
                                threshold[usize::from(dz < 0)]
                            } else if a <= 2 {
                                polished
                            } else if (a == 3 || a == 5) && b >= 9 {
                                rim_slab
                            } else if (9..=15).contains(&a) && (7..=10).contains(&b) {
                                if a == 15 || detail % 5 == 0 { xs[5] } else { packed_mud }
                            } else {
                                st[brick(top)]
                            };
                            c.set_block([x, top, z], floor);
                            // Three chambers, vaulted gates, open forecourt, paired colonnades and a raised altar.
                            let doorway = if a < 3 && b == 11 {
                                Some((dx, false, 7 - a))
                            } else if (a == 17 || a == 6) && b < 3 {
                                Some((dz, true, 7 - b))
                            } else {
                                None
                            };
                            let wall = b == 11 || a == 17 || a == 6;
                            if wall {
                                let lintel = doorway.map_or(1, |(_, _, y)| y);
                                for dy in lintel..=8 {
                                    let state = if let Some((offset, along_z, low)) = doorway
                                        && dy == low
                                    {
                                        masonry.soffit(along_z, offset, offset != 0)
                                    } else if b == 11 && a == 4 && dy == 3 {
                                        xs[6]
                                    } else if (b == 11 && dx % 6 == 0) || (a == 17 && dz % 5 == 0) {
                                        st[13]
                                    } else if dy == 7 {
                                        st[14]
                                    } else if dy == 1 && detail % 5 == 0 {
                                        debris
                                    } else if doorway.is_some() {
                                        st[arch_brick(top + dy)]
                                    } else {
                                        st[brick(top + dy)]
                                    };
                                    c.set_block([x, top + dy, z], state);
                                }
                            }
                            // Slab cornices project from the façade above the framed panels.
                            if b == 10 && (3..=16).contains(&a) && a != 6 {
                                let trim = if a == 3 || a == 16 {
                                    masonry.soffit(false, if a == 3 { dx } else { -dx }, true)
                                } else {
                                    masonry.upper_slab
                                };
                                c.set_block([x, top + 8, z], trim);
                            }
                            if (a == 17 && b == 11) || (a == 6 && b == 11) {
                                for dy in 8..=11 {
                                    c.set_block(
                                        [x, top + dy, z],
                                        st[if dy == 10 { 14 } else { 13 }],
                                    );
                                }
                            }
                            if dx > 6
                                && b <= 10
                                && (!broken_roof || (dx - 12).abs() + (dz + 2).abs() > 6)
                            {
                                let vault = 11 - (b / 4);
                                c.set_block([x, top + vault, z], masonry.lower_slab);
                            }
                            if (a == 17 || b == 11 || a == 6) && (a + b) % 7 != 0 {
                                c.set_block([x, top + 9, z], if b == 11 { parapet } else { st[39] });
                            }
                            // A corner tower grows out of the masonry; a ruined variant retains its jagged stump.
                            let tower_r = (dx + 13).abs().max((dz - 7).abs());
                            if spire != 0 && tower_r <= 3 {
                                let peak = if spire == 1 {
                                    24
                                } else {
                                    13 + (hash(seed, x, z) % 3) as i32
                                };
                                for dy in 1..=peak {
                                    let radius = if dy < 12 {
                                        3
                                    } else if dy < 16 {
                                        2
                                    } else if dy < 20 {
                                        1
                                    } else {
                                        0
                                    };
                                    if tower_r == radius {
                                        c.set_block(
                                            [x, top + dy, z],
                                            st[if radius == 0 {
                                                39
                                            } else if dy == 12 || dy == 16 {
                                                38
                                            } else {
                                                arch_brick(dy)
                                            }],
                                        );
                                    }
                                }
                            }
                            if a == 4 && b == 6 {
                                c.set_block([x, top + 1, z], polished);
                                c.set_block([x, top + 2, z], brazier);
                            }
                            if dx == 12 && b <= 2 {
                                c.set_block([x, top + 1, z], polished);
                                if b == 0 {
                                    c.set_block([x, top + 2, z], polished);
                                }
                            }
                            if b == 0 && a == 8 {
                                c.set_block([x, top, z], polished);
                            }
                            if a == 0 && b == 8 {
                                c.set_block([x, top, z], st[if dz > 0 { 16 } else { 17 }]);
                            }
                        }
                        if temple && a >= 3 {
                            let below_arch = (12..=19).contains(&b)
                                && match arch_damage {
                                    1 => a <= 6,
                                    2 => dx > 2 && a < radius,
                                    _ => false,
                                };
                            let below_roof = broken_roof
                                && (7..=16).contains(&dx)
                                && (3..=6).contains(&((dx - 12).abs() + (dz + 2).abs()))
                                && !(dx == 12 && b <= 2);
                            let pier_foot = (13..=16).contains(&a) && (16..=18).contains(&b);
                            let scatter = hash(seed ^ 0x73e1, x, z);
                            if ((below_arch || below_roof) && scatter % 5 < 3)
                                || (pier_foot && scatter % 7 == 0)
                            {
                                c.set_block([x, top + 1, z], masonry.fallen_stone(scatter >> 12));
                            }
                        }
                    }
                }
                // A seeded spring meanders through the soil and breaks through the irregular coast.
                let spring = temple || (k >> 13) % 5 != 0;
                for x in bx..bx + 16 {
                    for z in bz..bz + 16 {
                        let (dx, dz) = (x - cx, z - cz);
                        let edge = crate::islands::edge(seed, k, cx, cz, rx, rz, x, z, temple);
                        let (lane, v, width) = stream_shape(k, dx, dz, rx, rz);
                        let long = if k % 2 == 0 { rz } else { rx };
                        let start = -(long as f64) * 0.34;
                        if spring && v >= start && lane.abs() <= width + 2.3 && edge > -0.17 {
                            let level = spring_level(top, edge);
                            if edge <= 0. && lane.abs() < width {
                                for y in level - 12..=top + 6 {
                                    c.set_block([x, y, z], st[36]);
                                }
                            } else if edge > 0. {
                                let water = spring_water(edge, top, lane, v, width, start);
                                let floor = water.map_or(level, |(bottom, _)| bottom - 1);
                                for y in floor..=top + 5 {
                                    c.set_block([x, y, z], st[36]);
                                }
                                if let Some((bottom, surface)) = water {
                                    c.set_block([x, floor, z], xs[5]);
                                    for y in bottom..=surface {
                                        c.set_block([x, y, z], st[31]);
                                    }
                                } else {
                                    c.set_block([x, level, z], st[2]);
                                    c.set_block([x, level + 1, z], st[22]);
                                }
                            }
                            // A few ancient spans remain over the otherwise natural watercourse.
                            if (first || k % 3 == 0) && v.abs() < 1.3 && lane.abs() < width + 3. {
                                let span = (width + 1.).round() as i32;
                                let u = lane.round() as i32;
                                let arch = 2
                                    + (((span * span - u * u).max(0) as f64).sqrt() * 0.45).round()
                                        as i32;
                                for y in level + arch..=level + arch + 1 {
                                    c.set_block(
                                        [x, y, z],
                                        st[if hash(seed, x, z) % 7 == 0 { 11 } else { 10 }],
                                    );
                                }
                            }
                        }
                        // Use the solid interval of this column and the wet intervals
                        // of all four neighbors. This includes the upstream end,
                        // outside banks, and a bank on either side of a chunk seam.
                        if spring && edge > 0. && v >= start - 2. && lane.abs() <= width + 4. {
                            let level = spring_level(top, edge);
                            let water = spring_water(edge, top, lane, v, width, start);
                            let bank_top = if let Some((bottom, _)) = water {
                                bottom - 1
                            } else if v >= start && lane.abs() <= width + 2.3 {
                                level + 1
                            } else {
                                island_height(seed, x, z, cx, cz, top, rx, rz, temple)
                            };
                            for (ox, oz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                                let adjacent = crate::islands::edge(
                                    seed,
                                    k,
                                    cx,
                                    cz,
                                    rx,
                                    rz,
                                    x + ox,
                                    z + oz,
                                    temple,
                                );
                                let (lane, v, width) = stream_shape(k, dx + ox, dz + oz, rx, rz);
                                if let Some((bottom, surface)) =
                                    spring_water(adjacent, top, lane, v, width, start)
                                {
                                    for y in bottom..=surface.min(bank_top) {
                                        c.set_block([x, y, z], xs[5]);
                                    }
                                }
                            }
                        }
                    }
                }
                for fragment in crate::islands::fragments(seed, k, cx, cz, top, rx, rz) {
                    let [fx, fy, fz] = fragment.center;
                    let [rx, ry, rz] = fragment.radius;
                    if fx + rx < bx || fx - rx >= bx + 16 || fz + rz < bz || fz - rz >= bz + 16 {
                        continue;
                    }
                    if fy - ry <= surface(seed, fx, fz) + 5 {
                        continue;
                    }
                    for x in (fx - rx).max(bx)..=(fx + rx).min(bx + 15) {
                        for z in (fz - rz).max(bz)..=(fz + rz).min(bz + 15) {
                            for y in fy - ry..=fy + ry {
                                if !fragment.contains([x, y, z]) {
                                    continue;
                                }
                                c.set_block(
                                    [x, y, z],
                                    if y >= fy + ry - 1 && fragment.salt % 3 == 0 {
                                        st[2]
                                    } else if fragment.salt % 4 == 0 {
                                        xs[4]
                                    } else {
                                        st[1]
                                    },
                                );
                            }
                        }
                    }
                }
                // Independent grove anchors reproduce whole canopies across chunk seams.
                for gx in (bx - 7).div_euclid(23)..=(bx + 22).div_euclid(23) {
                    for gz in (bz - 7).div_euclid(23)..=(bz + 22).div_euclid(23) {
                        let roll = hash(seed ^ 0x5f17, gx, gz);
                        if roll % 3 == 0 {
                            continue;
                        }
                        let x = gx * 23 + 4 + (roll % 15) as i32;
                        let z = gz * 23 + 4 + ((roll >> 14) % 15) as i32;
                        let (dx, dz) = (x - cx, z - cz);
                        let edge = crate::islands::edge(seed, k, cx, cz, rx, rz, x, z, temple);
                        if edge < 0.38 || (temple && dx.abs() <= 28 && dz.abs() <= 28) {
                            continue;
                        }
                        let (lane, v, width) = stream_shape(k, dx, dz, rx, rz);
                        if spring && v > -(rz.min(rx) as f64) * 0.4 && lane.abs() < width + 9. {
                            continue;
                        }
                        let y = island_height(seed, x, z, cx, cz, top, rx, rz, temple) + 1;
                        for (p, m) in crate::trees::shape(seed, [x, y, z], false) {
                            c.set_block(p, tree_states[m]);
                        }
                    }
                }
                if temple && (gx, gz) == (0, 0) {
                    crate::temple_exit::frame(c, [cx, top, cz - 5], st[10], xs[7]);
                }
            }
        }
        self.1.generate(c, &masonry);
    }
}

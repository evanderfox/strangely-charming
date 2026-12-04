//! Seeded city districts with procedural floors, roofs and street plots.
use crate::{
    city_collapse::{Fall, Ruin, RuinBlocks},
    city_scene::Scene,
    lost_city_rules as lost, regions,
};
use mod_api::*;
pub struct City {
    blocks: Vec<BlockKey>,
    palettes: Vec<Vec<(BlockKey, BlockKey)>>,
    tank_wood: (BlockKey, BlockKey),
    rubble: [[BlockKey; 2]; PALETTES.len()],
    road_base: [BlockKey; 2],
    smoking_rubble: BlockKey,
    burning_rubble: BlockKey,
    glass: BlockKey,
    ruin_finishes: [BlockKey; 8],
    roof_chest: BlockKey,
}
impl City {
    pub fn new(r: &mut dyn Registrar) -> Self {
        Self {
            roof_chest: r.block_key("minecraft:chest"),
            rubble: RUBBLE_PALETTES.map(|pair| pair.map(|id| r.block_key(id))),
            road_base: ["minecraft:gravel", "minecraft:cobbled_deepslate"]
                .map(|id| r.block_key(id)),
            smoking_rubble: r.block_key(crate::rubble::MARKER),
            burning_rubble: r.block_key(crate::rubble::BURNING_MARKER),
            glass: r.block_key("minecraft:gray_stained_glass"),
            ruin_finishes: [
                "minecraft:smooth_stone",
                "minecraft:white_terracotta",
                "minecraft:light_blue_terracotta",
                "minecraft:yellow_terracotta",
                "minecraft:bookshelf",
                "minecraft:spruce_planks",
                "minecraft:crafting_table",
                "minecraft:cauldron",
            ]
            .map(|id| r.block_key(id)),
            tank_wood: (
                r.block_key("minecraft:oak_planks"),
                r.block_key("strangely_charming:vertical_panneling"),
            ),
            // One coherent masonry family for the whole building, including its roof.
            palettes: PALETTES
                .iter()
                .map(|p| {
                    SOURCES
                        .iter()
                        .zip(p.iter())
                        .map(|(a, b)| (r.block_key(a), r.block_key(b)))
                        .collect()
                })
                .collect(),
            blocks: [
                "strangely_charming:asphalt",
                "minecraft:smooth_stone",
                "minecraft:stone_bricks",
                "minecraft:air",
                "minecraft:water",
                "minecraft:sculk",
                "minecraft:cobweb",
                "minecraft:oak_leaves",
                "minecraft:moss_block",
                "minecraft:iron_bars",
                "minecraft:ladder",
                "minecraft:oak_trapdoor",
                "strangely_charming:painted_asphalt",
                "strangely_charming:asphalt",
                "minecraft:fire",
                "minecraft:pale_oak_fence",
                "minecraft:lantern",
            ]
            .iter()
            .map(|id| r.block_key(id))
            .collect(),
        }
    }
    fn place(&self, c: &mut dyn ChunkAccess, name: &str, [x, y, z]: [i32; 3]) {
        let air = c.state(self.blocks[3]);
        let stone = c.state(self.blocks[1]);
        let road = c.state(self.blocks[0]);
        let leaves = c.state(self.blocks[7]);
        let moss = c.state(self.blocks[8]);
        if name == "highway_gas_station" {
            let pillar = c.state(self.blocks[2]);
            for dx in 2..14 {
                for dz in 3..13 {
                    c.set_block([x + dx, y - 1, z + dz], road);
                    c.set_block([x + dx, y + 4, z + dz], stone);
                    if matches!(dx, 3 | 12) && matches!(dz, 4 | 11) {
                        for dy in 0..4 {
                            c.set_block([x + dx, y + dy, z + dz], pillar);
                        }
                    }
                }
            }
        } else {
            for dx in 2..14 {
                for dz in 2..14 {
                    let path = matches!(dx, 7 | 8) || matches!(dz, 7 | 8);
                    c.set_block([x + dx, y - 1, z + dz], if path { stone } else { moss });
                    c.set_block([x + dx, y, z + dz],
                                if !path && matches!(dx, 3 | 12) { leaves } else { air });
                }
            }
        }
    }

    fn building_part(&self, c: &mut dyn ChunkAccess, name: &str, [x, y, z]: [i32; 3], palette: usize) {
        let material = &self.palettes[palette];
        let masonry = c.state(material[0].1);
        let trim = c.state(material[3].1);
        let glass = c.state(self.glass);
        let air = c.state(self.blocks[3]);
        let floor = c.state(self.ruin_finishes[0]);
        let roof = name.starts_with("top");
        let library = name.contains("library");
        let variant = name.bytes().fold(0u32, |acc, byte| acc.wrapping_add(u32::from(byte)));
        let (lo, hi) = if library { (0, 15) } else { (2, 13) };
        let ladder = c.state_with(self.blocks[10], &[("facing", "east")]);
        for dx in lo..=hi {
            for dz in lo..=hi {
                let edge = dx == lo || dx == hi || dz == lo || dz == hi;
                let shaft = dx == lo + 1 && dz == hi - 1;
                c.set_block([x + dx, y, z + dz],
                            if shaft { ladder } else if edge { trim } else { floor });
                if roof {
                    if edge && (variant % 3 == 0 || dx % 2 == 0 || dz % 2 == 0) {
                        c.set_block([x + dx, y + 1, z + dz], masonry);
                    }
                    continue;
                }
                for dy in 1..=5 {
                    let entrance = y == 81 && dz == lo && (7..=8).contains(&dx) && dy <= 3;
                    let window = (2..=4).contains(&dy)
                        && (if dx == lo || dx == hi { dz } else { dx }) % 4 != 0
                        && !((dx == lo || dx == hi) && (dz == lo || dz == hi));
                    let interior = if shaft {
                        ladder
                    } else if dy == 1 && dx == hi - 1 && dz % 3 == 0 {
                        c.state(self.ruin_finishes[if library || variant % 2 == 0 { 4 } else { 5 }])
                    } else {
                        air
                    };
                    let block = if entrance {
                        air
                    } else if edge {
                        if window { glass } else if dy == 5 { trim } else { masonry }
                    } else {
                        interior
                    };
                    c.set_block([x + dx, y + dy, z + dz], block);
                }
            }
        }
        if roof && name == "top1x1_5" {
            let timber = c.state(self.tank_wood.1);
            for dx in 6..=10 {
                for dz in 6..=10 {
                    if dx == 6 || dx == 10 || dz == 6 || dz == 10 {
                        for dy in 3..=6 {
                            c.set_block([x + dx, y + dy, z + dz], if dy == 4 { trim } else { timber });
                        }
                    }
                    c.set_block([x + dx, y + 6, z + dz], timber);
                    if matches!(dx, 6 | 10) && matches!(dz, 6 | 10) {
                        for dy in 1..=2 {
                            c.set_block([x + dx, y + dy, z + dz], trim);
                        }
                    }
                }
            }
        }
    }
    pub fn generate(&self, c: &mut dyn ChunkAccess) {
        let seed = c.seed();
        let pos = c.pos();
        let (bx, bz) = (pos.x * 16, pos.z * 16);
        self.walls(c);
        let s: Vec<_> = self.blocks.iter().map(|b| c.state(*b)).collect();
        let [gravel, deepslate] = self.road_base.map(|block| c.state(block));
        let roll = regions::hash(seed ^ 8918, pos.x, pos.z);
        for x in bx..bx + 16 {
            for z in bz..bz + 16 {
                if !inside(seed, x, z) {
                    continue;
                }
                let (v, h) = roads(x, z);
                if v || h {
                    c.set_block([x, 78, z], gravel);
                    c.set_block([x, 79, z], deepslate);
                }
                let (lx, lz) = (x.rem_euclid(64), z.rem_euclid(64));
                let crosswalk = v && h && (lx == 3 || lx == 13 || lz == 3 || lz == 13);
                let paint = crosswalk
                    || (v && !h && lx == 8 && z.rem_euclid(2) == 0)
                    || (h && !v && lz == 8 && x.rem_euclid(2) == 0);
                let top = if paint {
                    c.state_with(
                        self.blocks[12],
                        &[(
                            "facing",
                            if crosswalk {
                                if lx == 3 || lx == 13 { "north" } else { "east" }
                            } else if v {
                                "north"
                            } else {
                                "east"
                            },
                        )],
                    )
                } else {
                    s[if v || h { 0 } else { 1 }]
                };
                c.set_block([x, 80, z], top);
            }
        }
        let palette = palette(seed, pos.x, pos.z);
        match plot(seed, pos.x, pos.z) {
            Plot::Empty | Plot::Collapsed(..) => return,
            Plot::Park(part) => {
                self.place(c, part, [bx, 81, bz]);
                return;
            }
            Plot::ServiceStation => {
                self.place(c, "highway_gas_station", [bx, 81, bz]);
                return;
            }
            Plot::Library(dx, dz) => {
                let palette = crate::city::palette(seed, pos.x - dx, pos.z - dz);
                let part = ["library00_1", "library01_1", "library10_1", "library11_1"]
                    [(dx * 2 + dz) as usize];
                self.building_part(c, part, [bx, 81, bz], palette);
                let roof = if dx == 0 && dz == 0 {
                    "top_library00_1"
                } else {
                    "top_library_1"
                };
                self.building_part(c, roof, [bx, 87, bz], palette);
                return;
            }
            Plot::Building => {}
        }
        let family = 1 + (roll % 5);
        let floors = floors(seed, pos.x, pos.z);
        let variants = if family == 1 { 9 } else { 4 };
        for floor in 0..floors {
            let n = 1 + ((roll.rotate_left(floor as u32 * 3)) % variants);
            self.building_part(
                c,
                &format!("building{family}_{n}"),
                [bx, 81 + floor * 6, bz],
                palette,
            );
        }
        let roof = if family == 4 {
            format!("top4_{}", 1 + (roll >> 20) % 3)
        } else {
            format!("top1x1_{}", 1 + (roll >> 20) % 5)
        };
        self.building_part(c, &roof, [bx, 81 + floors * 6, bz], palette);
        if roll % 4 == 0 {
            c.set_block([bx + 4, 82, bz + 5], s[6]);
        }
    }
    pub fn rooftop_cache(&self, scene: &mut Scene<'_>) {
        let seed = scene.seed();
        let pos = scene.pos();
        if !roof_cache(seed, pos.x, pos.z) {
            return;
        }
        let floor = 81 + floors(seed, pos.x, pos.z) * 6;
        let [bx, bz] = [pos.x * 16, pos.z * 16];
        let candidate = |scene: &Scene<'_>, min, max, excluded: Option<[i32; 3]>| {
            (min..=max).flat_map(|x| (4..=11).map(move |z| (bx + x, bz + z)))
                .find_map(|(x,z)| {
                    let top = scene.top(x,z)?;
                    let at = [x, top + 1, z];
                    (top >= floor - 1 && top <= floor + 3
                        && scene.solid([x, top, z])
                        && scene.air(at) && scene.air([x, top + 2, z])
                        && Some(at) != excluded).then_some(at)
                })
        };
        if let Some(at) = candidate(scene, 4, 7, None)
            && let Some(guard) = candidate(scene, 8, 11, Some(at))
        {
            let chest = scene.state(self.roof_chest);
            crate::outerlands_cache::chest(scene, at, chest, 3);
            crate::outerlands_cache::spawner(scene, guard, "minecraft:phantom", true);
        }
    }
    pub fn collapse(&self, scene: &mut Scene<'_>, city: &[bool; 256], air: BlockState) {
        let seed = scene.seed();
        let p = scene.pos();
        let mut rebar = Vec::new();
        for [dx, dz] in [[0, 0], [-1, 0], [1, 0], [0, -1], [0, 1]] {
            let [sx, sz] = [p.x + dx, p.z + dz];
            let Plot::Collapsed(fall, stage) = plot(seed, sx, sz) else {
                continue;
            };
            if (dx != 0 || dz != 0) && fall.receiving_chunk(sx, sz) != [p.x, p.z] {
                continue;
            }
            let palette = palette(seed, sx, sz);
            let materials = &self.palettes[palette];
            let [rubble, slab] = self.rubble[palette];
            let [floor, white, blue, yellow, books, planks, table, cauldron] =
                self.ruin_finishes.map(|block| scene.state(block));
            let states = RuinBlocks {
                masonry: scene.state(materials[0].1),
                accent: scene.state(materials[3].1),
                rubble: scene.state(rubble),
                rubble_slab: scene
                    .state_with(slab, &[("type", "bottom"), ("waterlogged", "false")]),
                glass: scene.state(self.glass),
                floor,
                plaster: [white, blue, yellow],
                furniture: [books, planks, table, cauldron],
            };
            fall.place(scene, [sx, sz], stage, &states, &mut rebar);
        }
        scene.prune_city_debris(city, air);
        for rod in rebar {
            rod.place(scene, self.blocks[9]);
        }
    }

    fn walls(&self, c: &mut dyn ChunkAccess) {
        let (bx, bz) = (c.pos().x * 16, c.pos().z * 16);
        let seed = c.seed();
        let brick = c.state(self.blocks[2]);
        let air = c.state(self.blocks[3]);
        for x in bx..bx + 16 {
            for z in bz..bz + 16 {
                if !inside(seed, x, z) {
                    continue;
                }
                let boundary = [(-2, 0), (2, 0), (0, -2), (0, 2)]
                    .iter()
                    .any(|(dx, dz)| !inside(seed, x + dx, z + dz));
                if !boundary {
                    continue;
                }
                let (v, h) = roads(x, z);
                let gate = v || h;
                for y in 81..=87 {
                    c.set_block([x, y, z], if gate && y < 86 { air } else { brick });
                }
            }
        }
    }
    /// Place supported sidewalk lamps after damage; never bridge an erased crater.
    pub fn lamps(&self, c: &mut crate::city_scene::Scene<'_>) {
        let (bx, bz) = (c.pos().x * 16, c.pos().z * 16);
        let fence = c.state(self.blocks[15]);
        let lantern = c.state_with(
            self.blocks[16],
            &[("hanging", "false"), ("waterlogged", "false")],
        );
        for x in bx..bx + 16 {
            for z in bz..bz + 16 {
                if !lamp_site(c.seed(), x, z)
                    || !c.solid([x, 80, z])
                    || (81..=84).any(|y| !c.air([x, y, z]))
                {
                    continue;
                }
                for y in 81..=83 {
                    c.set_block([x, y, z], fence);
                }
                c.set_block([x, 84, z], lantern);
            }
        }
    }
    pub fn embers(&self, c: &mut crate::city_scene::Scene<'_>) {
        let (bx, bz) = (c.pos().x * 16, c.pos().z * 16);
        let seed = c.seed();
        let sites = crate::rubble::sites(seed, [c.pos().x, c.pos().z]);
        let mut fires = Vec::new();
        let ruined = matches!(
            crate::city::plot(seed, c.pos().x, c.pos().z),
            Plot::Collapsed(..)
        );
        let support = c.state(self.blocks[13]);
        let fire = c.state_with(self.blocks[14], &[("age", "0")]);
        let plot = regions::hash(seed ^ 8918, c.pos().x, c.pos().z) % 11 != 0
            && [0, 15].iter().all(|dx| {
                [0, 15].iter().all(|dz| {
                    let q = regions::sample(seed, bx + dx, bz + dz);
                    q.kind == 3 && q.edge > 36.
                })
            });
        let mut placed = 0;
        for dx in 2..14 {
            for dz in 2..14 {
                let (x, z) = (bx + dx, bz + dz);
                if !inside(seed, x, z) {
                    continue;
                }
                let n = regions::hash(seed ^ 0xc691, x, z);
                let (v, h) = roads(x, z);
                let Some(top) = c.top(x, z) else { continue };
                let crater = top < 79 && top > 45;
                if placed >= if crater { 48 } else { 18 }
                    || n % if crater { 2 } else { 7 } != 0
                    || (!crater && (!plot || v || h))
                {
                    continue;
                }
                let floor = if crater || n & 256 == 0 {
                    Some(top)
                } else {
                    (82..top).rev().find(|&y| {
                        c.solid([x, y, z]) && !c.solid([x, y + 1, z]) && !c.solid([x, y + 2, z])
                    })
                };
                if let Some(y) = floor.filter(|y| {
                    *y >= 70 && (!ruined || !(76..=80).contains(y)) && c.air([x, *y + 1, z])
                }) {
                    // Surface fires must not overwrite sewer seals or flood their chambers.
                    c.set_block([x, y, z], support);
                    c.set_block([x, y + 1, z], fire);
                    if sites.is_some() {
                        fires.push([x, y + 1, z]);
                    }
                    placed += 1;
                }
            }
        }
        let dry = |[x, y, z]: [i32; 3]| {
            ![[-1, 0], [1, 0], [0, -1], [0, 1]]
                .into_iter()
                .any(|[dx, dz]| c.wet([x + dx, y, z + dz]))
        };
        let candidates = sites.into_iter().flatten().filter_map(|[x, z]| {
            let y = c.top(x, z)? + 1;
            let pos = [x, y, z];
            let near_fire = fires.iter().copied().any(|fire @ [fx, fy, fz]| {
                let distance = (fx - x).abs() + (fz - z).abs();
                (1..=4).contains(&distance) && (fy - y).abs() <= 1 && dry(fire)
            });
            ((71..=132).contains(&y)
                && inside(seed, x, z)
                && c.air(pos)
                && c.air([x, y + 1, z])
                && dry(pos)
                && near_fire)
                .then_some(pos)
        });
        let mut cold = None;
        let mut burning = None;
        for pos @ [_, y, _] in candidates {
            if y < 80 || ruined {
                cold = cold.or(Some(pos));
            }
            if y >= 85 {
                burning = burning.or(Some(pos));
            }
        }
        if let Some(pos) = cold {
            c.set_block(pos, c.state(self.smoking_rubble));
        } else if let Some(pos) = burning {
            c.set_block(pos, c.state(self.burning_rubble));
        }
    }
}

#[derive(Clone, Copy)]
pub enum Plot {
    Empty,
    Building,
    Collapsed(Fall, Ruin),
    Park(&'static str),
    ServiceStation,
    Library(i32, i32),
}

fn fits(seed: i64, cx: i32, cz: i32) -> bool {
    [0, 15].into_iter().all(|dx| {
        [0, 15].into_iter().all(|dz| {
            let r = regions::sample(seed, cx * 16 + dx, cz * 16 + dz);
            r.kind == 3 && r.edge > 36.
        })
    })
}

pub fn plot(seed: i64, cx: i32, cz: i32) -> Plot {
    let [ix, iz] = [cx.rem_euclid(4), cz.rem_euclid(4)];
    if ix == 0 || iz == 0 || !fits(seed, cx, cz) {
        return Plot::Empty;
    }
    let [ax, az] = [cx - ix + 1, cz - iz + 1];
    if ix <= 2
        && iz <= 2
        && regions::hash(seed ^ 0xa071, ax, az) % 13 == 0
        && fits(seed, ax, az)
        && fits(seed, ax + 1, az)
        && fits(seed, ax, az + 1)
        && fits(seed, ax + 1, az + 1)
    {
        return Plot::Library(cx - ax, cz - az);
    }
    let roll = regions::hash(seed ^ 8918, cx, cz);
    if roll % 11 == 0 {
        return Plot::Park(
            [
                "park_trees",
                "park_plants_pillars",
                "park_fountain1",
                "park_fountain2",
            ][((roll >> 24) % 4) as usize],
        );
    }
    if let Some(direction) = Fall::streetward(cx, cz, roll >> 20) {
        if (roll >> 10) % 7 == 0 {
            let [nx, nz] = direction.receiving_chunk(cx, cz);
            if fits(seed, nx, nz) {
                return Plot::Collapsed(direction, Ruin::from_roll(roll >> 31));
            }
        }
        if (roll >> 18) % 17 == 0 {
            return Plot::ServiceStation;
        }
    }
    Plot::Building
}

pub fn roof_cache(seed: i64, cx: i32, cz: i32) -> bool {
    regions::hash(seed ^ 0x50a3c, cx, cz) % 1000 < 2
        && matches!(plot(seed, cx, cz), Plot::Building)
}

pub fn floors(seed: i64, cx: i32, cz: i32) -> i32 {
    let mut rng = lost::QualityRandom::new(
        seed.wrapping_add((cz as i64).wrapping_mul(341873128712))
            .wrapping_add((cx as i64).wrapping_mul(132897987541)),
    );
    let city_factor = (regions::sample(seed, cx * 16, cz * 16).edge / 250.).clamp(0., 1.);
    (1 + rng.int((4. + (city_factor + 0.1) * 2.) as u32)).clamp(1, 8)
}

const SOURCES: [&str; 4] = [
    "minecraft:stone_bricks",
    "minecraft:stone_brick_stairs",
    "minecraft:smooth_stone_slab",
    "minecraft:quartz_block",
];
const PALETTES: [[&str; 4]; 6] = [
    [
        "minecraft:stone_bricks",
        "minecraft:stone_brick_stairs",
        "minecraft:stone_brick_slab",
        "minecraft:chiseled_stone_bricks",
    ],
    [
        "minecraft:deepslate_bricks",
        "minecraft:deepslate_brick_stairs",
        "minecraft:deepslate_brick_slab",
        "minecraft:polished_deepslate",
    ],
    [
        "minecraft:mud_bricks",
        "minecraft:mud_brick_stairs",
        "minecraft:mud_brick_slab",
        "minecraft:packed_mud",
    ],
    [
        "minecraft:bricks",
        "minecraft:brick_stairs",
        "minecraft:brick_slab",
        "minecraft:stone_bricks",
    ],
    [
        "minecraft:tuff_bricks",
        "minecraft:tuff_brick_stairs",
        "minecraft:tuff_brick_slab",
        "minecraft:chiseled_tuff_bricks",
    ],
    [
        "minecraft:deepslate_tiles",
        "minecraft:deepslate_tile_stairs",
        "minecraft:deepslate_tile_slab",
        "minecraft:chiseled_deepslate",
    ],
];
const RUBBLE_PALETTES: [[&str; 2]; PALETTES.len()] = [
    ["minecraft:cobblestone", "minecraft:cobblestone_slab"],
    [
        "minecraft:cobbled_deepslate",
        "minecraft:cobbled_deepslate_slab",
    ],
    ["minecraft:packed_mud", "minecraft:mud_brick_slab"],
    ["minecraft:granite", "minecraft:granite_slab"],
    ["minecraft:tuff", "minecraft:tuff_slab"],
    [
        "minecraft:cobbled_deepslate",
        "minecraft:cobbled_deepslate_slab",
    ],
];

pub fn rubble_surface(block: &str) -> bool {
    RUBBLE_PALETTES.iter().flatten().any(|&id| id == block)
}

pub fn palette(seed: i64, cx: i32, cz: i32) -> usize {
    (regions::hash(seed ^ 0x6b21c, cx, cz) % PALETTES.len() as u64) as usize
}

pub fn inside(seed: i64, x: i32, z: i32) -> bool {
    let s = regions::sample(seed, x, z);
    s.kind == 3 && s.edge >= 20.
}
pub fn roads(x: i32, z: i32) -> (bool, bool) {
    (
        (3..=13).contains(&x.rem_euclid(64)),
        (3..=13).contains(&z.rem_euclid(64)),
    )
}

/// Both sidewalks, every32 blocks; offset from intersections and the city wall.
pub fn lamp_site(seed: i64, x: i32, z: i32) -> bool {
    let q = regions::sample(seed, x, z);
    q.kind == 3
        && q.edge > 32.
        && (([2, 14].contains(&x.rem_euclid(64)) && z.rem_euclid(32) == 24)
            || ([2, 14].contains(&z.rem_euclid(64)) && x.rem_euclid(32) == 24))
}

pub fn quest_ruin(seed: i64, x: i32, z: i32) -> Option<&'static str> {
    if crate::regions::at(seed, x, z) != 3 { return None; }
    let Plot::Collapsed(_, ruin) = plot(seed, x.div_euclid(16), z.div_euclid(16)) else { return None };
    Some(match ruin {
        Ruin::Exposed => "exposed",
        Ruin::Leaning => "leaning",
        Ruin::Destroyed => "destroyed",
    })
}

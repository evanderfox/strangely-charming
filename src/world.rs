use crate::{city::City, regions, terrain};
use mod_api::*;

const BLOCKS: &[&str] = &[
    "minecraft:air",
    "minecraft:bedrock",
    "minecraft:stone",
    "minecraft:dirt",
    "minecraft:grass_block",
    "strangely_charming:ash_soil",
    "strangely_charming:ash_soil",
    "minecraft:yellow_terracotta",
    "minecraft:white_terracotta",
    "minecraft:brown_terracotta",
    "minecraft:terracotta",
    "minecraft:red_sand",
    "minecraft:dead_bush",
    "minecraft:bone_block",
    "minecraft:basalt",
    "minecraft:water",
    "minecraft:cherry_log",
    "minecraft:cherry_leaves",
    "minecraft:pink_petals",
    "minecraft:poppy",
    "minecraft:rose_bush",
    "minecraft:short_grass",
    "minecraft:coarse_dirt",
    "minecraft:deepslate",
    "minecraft:gravel",
    crate::moonhollow_quartz::SHAFT,
    "minecraft:pale_oak_leaves",
    "strangely_charming:olivine_sand",
    "minecraft:clay",
    "minecraft:tuff",
];
pub struct Outerlands {
    briar: terrain::Terrain,
    blocks: Vec<BlockKey>,
    city: City,
    sites: crate::runic_sites::Sites,
    scenery: crate::scenery::Scenery,
    bars: BlockKey,
    expeditions:crate::expeditions::Structures,
    moonstone: [BlockKey; 16],
    quartz_crystal: BlockKey,
}
pub use crate::regions::noise;

pub fn raw_ground(seed: i64, kind: usize, x: i32, z: i32) -> f64 {
    match kind {
        0 => crate::terrain::raw_surface(seed, x, z) as f64,
        1 => 69. + noise(seed ^ 822, x, z, 130) * 6. + noise(seed ^ 831, x, z, 47) * 1.5,
        2 => 68. + noise(seed ^ 518, x, z, 128) * 3. + noise(seed ^ 923, x, z, 41),
        3 => 80.,
        _ => 77. + noise(seed ^ 223, x, z, 97) * 18. + noise(seed ^ 371, x, z, 27) * 3.,
    }
}
pub fn ground(seed: i64, x: i32, z: i32) -> i32 {
    ground_from_sample(seed, x, z, regions::sample(seed, x, z))
}
pub(crate) fn ground_from_sample(seed: i64, x: i32, z: i32, s: regions::RegionSample) -> i32 {
    if s.kind == 3 && s.edge >= 20. {
        return 80;
    }
    let blended = (0..5)
        .map(|k| raw_ground(seed, k, x, z) * s.weights[k])
        .sum::<f64>();
    if s.kind == 3 {
        return (blended + (80. - blended) * (s.edge / 20.).clamp(0., 1.)).round() as i32;
    }
    (0..5)
        .map(|k| raw_ground(seed, k, x, z) * s.weights[k])
        .sum::<f64>()
        .round() as i32
}

impl Outerlands {
    pub fn new(r: &mut dyn Registrar, briar: terrain::Terrain) -> Self {
        Self {
            briar,
            blocks: BLOCKS.iter().map(|id| r.block_key(id)).collect(),
            city: City::new(r),
            expeditions:crate::expeditions::Structures::new(r),
            bars: r.block_key("minecraft:iron_bars"),
            sites: crate::runic_sites::Sites::new(r),
            scenery: crate::scenery::Scenery::new(r),
            moonstone: crate::moonhollow_quartz::COLORS.map(|color|
                r.block_key(&format!("strangely_charming:moonstone_{color}"))),
            quartz_crystal: r.block_key(crate::moonhollow_quartz::CRYSTAL),
        }
    }
}
/// The existing Briar generator keeps all its structures. Writes are restricted to
/// Briar columns so its roots, islands and monuments cannot bleed into other biomes.
struct BriarOnly<'a> {
    inner: &'a mut dyn ChunkAccess,
    mask: [bool; 256],
    pos: ChunkPos,
}
impl ChunkAccess for BriarOnly<'_> {
    fn level(&self) -> &str {
        self.inner.level()
    }
    fn metadata(&self) -> &dyn BlockMetadata {
        self.inner.metadata()
    }
    fn pos(&self) -> ChunkPos {
        self.pos
    }
    fn seed(&self) -> i64 {
        self.inner.seed()
    }
    fn min_y(&self) -> i32 {
        self.inner.min_y()
    }
    fn height(&self) -> i32 {
        self.inner.height()
    }
    fn state(&self, b: BlockKey) -> BlockState {
        self.inner.state(b)
    }
    fn state_with(&self, b: BlockKey, p: &[(&str, &str)]) -> BlockState {
        self.inner.state_with(b, p)
    }
    fn set_block(&mut self, p: [i32; 3], s: BlockState) -> bool {
        if p[0] >> 4 != self.pos.x
            || p[2] >> 4 != self.pos.z
            || !self.mask[((p[2] & 15) * 16 + (p[0] & 15)) as usize]
        {
            return false;
        }
        self.inner.set_block(p, s)
    }
}
impl Outerlands {
    fn generate(&self, c: &mut dyn ChunkAccess) {
        let seed = c.seed();
        let pos = c.pos();
        let (bx, bz) = (pos.x * 16, pos.z * 16);
        let mask = std::array::from_fn(|i| {
            regions::at(seed, bx + (i % 16) as i32, bz + (i / 16) as i32) == 0
        });
        if mask.iter().any(|v| *v) {
            self.briar.build_terrain(&mut BriarOnly {
                inner: c,
                mask,
                pos,
            });
        }
        if mask.iter().all(|v| *v) {
            return;
        }
        let s: Vec<_> = self.blocks.iter().map(|b| c.state(*b)).collect();
        let moonstone = self.moonstone.map(|key| c.state(key));
        let quartz_crystal = c.state(self.quartz_crystal);
        for x in bx..bx + 16 {
            for z in bz..bz + 16 {
                let kind = regions::at(seed, x, z);
                if kind == 0 {
                    continue;
                }
                let h = ground(seed, x, z);
                let roll = regions::hash(seed ^ 0x981, x, z);
                let seam = if kind == 1 {
                    crate::moonhollow_quartz::Seam::sample(seed, x, z)
                } else {
                    None
                };
                let surface = if kind == 3 && regions::sample(seed, x, z).edge >= 18. {
                    3
                } else {
                    regions::surface_kind(seed, x, z)
                };
                // Broad 3-D lenses of clay interrupt the tuff beneath Moonhollow’s ash.
                let clay = if surface == 1 {
                    let patch = noise(seed ^ 0x9ab2, x, z, 70)
                        + 0.30 * noise(seed ^ 0x61ab, x, z, 28);
                    let depth = 7. + 6. * noise(seed ^ 0xec02, x, z, 56);
                    let radius = (patch - 0.45).max(0.) * 18.;
                    Some((depth, radius))
                } else {
                    None
                };
                for y in 0..=h {
                    let material = if y == 0 {
                        1
                    } else if surface == 1 {
                        if y >= h - 2 {
                            6
                        } else if y < 16 {
                            23
                        } else if clay.is_some_and(|(depth, radius)| ((h - y) as f64 - depth).abs() < radius) {
                            28
                        } else {
                            29
                        }
                    } else if y < if kind == 2 { 45 } else { h - 3 } {
                        if y < 16 { 23 } else { 2 }
                    } else {
                        match surface {
                            1 => 6,
                            2 => {
                                if y >= h - 2 {
                                    27
                                } else {
                                    let n = regions::hash(
                                        seed ^ 0x955a,
                                        (y + (noise(seed, x, z, 19) * 8.) as i32).div_euclid(3),
                                        0,
                                    ) % 100;
                                    if n < 13 {
                                        8
                                    } else if n < 16 {
                                        10
                                    } else {
                                        7
                                    }
                                }
                            }
                            3 => 2,
                            _ => {
                                if y == h {
                                    4
                                } else {
                                    3
                                }
                            }
                        }
                    };
                    let state = if matches!(material, 2 | 23 | 29) {
                        seam.and_then(|vein| vein.at(seed, x, y, z)).map_or(s[material], |color| moonstone[color])
                    } else {
                        s[material]
                    };
                    c.set_block([x, y, z], state);
                }
                if kind == 4 && surface == 4 && roll % 4 == 0
                    && !crate::scenery::in_pond(seed, x, z, 2)
                {
                    let amount = ["1", "2", "3", "4"][((roll >> 12) % 4) as usize];
                    let facing = ["north", "east", "south", "west"][((roll >> 17) % 4) as usize];
                    let petals = c.state_with(self.blocks[18], &[("flower_amount", amount), ("facing", facing)]);
                    c.set_block([x, h + 1, z], petals);
                }
                if kind == 2 && roll % 65 == 0 {
                    c.set_block([x, h + 1, z], s[12]);
                }
                if kind == 1 && surface == 1 && roll % 768 == 0 {
                    c.set_block([x, h + 1, z], quartz_crystal);
                }
            }
        }
        // Flowers and ponds first: tree logs must win every overlap.
        self.scenery.decorate(c);
        // Reconstruct vegetation and fossils from neighboring roots, preserving chunk seams.
        let persistent = c.state_with(self.blocks[17], &[("persistent", "true")]);
        for gx in (bx - 9).div_euclid(16)..=(bx + 24).div_euclid(16) {
            for gz in (bz - 9).div_euclid(16)..=(bz + 24).div_euclid(16) {
                if let Some([x,z]) = cherry_tree(seed,gx,gz) {
                    let h = ground(seed,x,z);
                    // A forked cherry crown, using the vanilla log/leaves/petal artwork.
                    for dx in -5i32..=5 {
                        for dz in -4i32..=4 {
                            for dy in 4..=7 {
                                if dx * dx + dz * dz + (dy - 5i32).abs() * 5 <= 26 {
                                    c.set_block([x + dx, h + dy, z + dz], persistent);
                                }
                            }
                        }
                    }
                    for dy in 1..=5 {
                        c.set_block([x, h + dy, z], s[16]);
                    }
                    for dx in [-2, 2] {
                        c.set_block([x + dx, h + 4, z], s[16]);
                    }
                }
            }
        }
        for gx in (bx - 18).div_euclid(128)..=(bx + 33).div_euclid(128) {
            for gz in (bz - 18).div_euclid(128)..=(bz + 33).div_euclid(128) {
                let Some([x, z]) = pale_tree(seed, gx, gz) else {
                    continue;
                };
                let y = ground(seed, x, z);
                for (p, axis) in crate::dead_oak::tree(seed, x, y, z) {
                    if regions::at(seed, p[0], p[2]) == 1 {
                        c.set_block(p, c.state_with(self.blocks[25], &[("axis", axis)]));
                    }
                }
            }
        }
        self.city.generate(c);
        self.expeditions.generate(c);
        self.sites.generate(c);
    }
}

// Sparse silhouettes, on average one tree per 49,152 square blocks before pond exclusion.
pub fn pale_tree(seed: i64, gx: i32, gz: i32) -> Option<[i32; 2]> {
    let n = regions::hash(seed ^ 0x419b, gx, gz);
    if n % 3 != 0 {
        return None;
    }
    let x = gx * 128 + 8 + ((n >> 12) % 112) as i32;
    let z = gz * 128 + 8 + ((n >> 29) % 112) as i32;
    let (x, z) = (x as i32, z as i32);
    (regions::at(seed, x, z) == 1 && !crate::scenery::in_pond(seed, x, z, 5)).then_some([x, z])
}

struct Weathered<'a> {
    inner: &'a mut dyn ChunkAccess,
    blasts: &'a [crate::lost_city_rules::Explosion],
    city: &'a [bool; 256],
    air: BlockState,
    bars: BlockState,
}
impl ChunkAccess for Weathered<'_> {
    fn metadata(&self) -> &dyn BlockMetadata {
        self.inner.metadata()
    }
    fn pos(&self) -> ChunkPos {
        self.inner.pos()
    }
    fn level(&self) -> &str {
        self.inner.level()
    }
    fn seed(&self) -> i64 {
        self.inner.seed()
    }
    fn min_y(&self) -> i32 {
        self.inner.min_y()
    }
    fn height(&self) -> i32 {
        self.inner.height()
    }
    fn state(&self, b: BlockKey) -> BlockState {
        self.inner.state(b)
    }
    fn state_with(&self, b: BlockKey, p: &[(&str, &str)]) -> BlockState {
        self.inner.state_with(b, p)
    }
    fn set_block(&mut self, p: [i32; 3], mut s: BlockState) -> bool {
        if p[0].div_euclid(16) != self.pos().x || p[2].div_euclid(16) != self.pos().z {
            return false;
        }
        if p[1] >= 45 && self.city[((p[2] & 15) * 16 + (p[0] & 15)) as usize] {
            let id = self.metadata().name(s.block()).unwrap_or("");
            let glass = id.contains("glass");
            let protected = matches!(id, "minecraft:bedrock" | "minecraft:water" | "minecraft:iron_chain")
                || id.starts_with("strangely_charming:") && (id.ends_with("_residents")
                    || id.ends_with("_cache") || id.ends_with("_spawner_marker"));
            let d = crate::lost_city_rules::damage(self.blasts, p[0], p[1], p[2])
                * if glass { 2.5 } else { 1. };
            let roll = crate::regions::hash(self.seed() ^ p[1] as i64, p[0], p[2]);
            if !protected && (roll % 1000000) as f64 / 1000000. < d {
                s = if glass && d < 0.7 && (roll >> 20) % 10 < 7 {
                    self.bars
                } else {
                    self.air
                };
            }
        }
        self.inner.set_block(p, s)
    }
}
impl ChunkGenerator for Outerlands {
    fn build_terrain(&self, c: &mut dyn ChunkAccess) {
        let p = c.pos();
        let seed = c.seed();
        let [bx, bz] = [p.x * 16, p.z * 16];
        let city_quart: [bool; 16] = std::array::from_fn(|i| {
            regions::at(seed, bx + (i % 4) as i32 * 4, bz + (i / 4) as i32 * 4) == 3
        });
        let city = std::array::from_fn(|i| city_quart[(i / 64) * 4 + i % 16 / 4]);
        let air = c.state(self.blocks[0]);
        let mut scene = crate::city_scene::Scene::new(c);
        if city.iter().any(|&v| v) {
            let blasts = crate::lost_city_rules::explosions(seed, p.x, p.z);
            let bars = scene.state(self.bars);
            self.generate(&mut Weathered { inner: &mut scene, blasts: &blasts, city: &city, air, bars });
            self.city.collapse(&mut scene, &city, air);
            let water = scene.state(self.blocks[15]);
            for x in bx..bx + 16 {
                for z in bz..bz + 16 {
                    if !crate::city::inside(seed, x, z) {
                        continue;
                    }
                    if let Some(y) = scene.top(x, z).filter(|y| (45..=77).contains(y))
                        && scene.air([x, y + 1, z])
                        && crate::lost_city_rules::damage(&blasts, x, y + 1, z) > 0.60
                    {
                        scene.set_block([x, y + 1, z], water);
                    }
                }
            }
            self.city.embers(&mut scene);
            self.city.lamps(&mut scene);
            self.city.rooftop_cache(&mut scene);
        } else {
            self.generate(&mut scene);
        }
        scene.ground_water(air);
    }
}

/// A crown may extend five blocks from its root; exclude the complete pond bank.
pub fn cherry_tree(seed:i64,gx:i32,gz:i32)->Option<[i32;2]> {
    let roll=regions::hash(seed^2371,gx,gz);
    let x=gx*16+(roll%13)as i32;
    let z=gz*16+((roll>>17)%13)as i32;
    (regions::at(seed,x,z)==4 && roll%3!=0
        && (roll>>39)%100 < (regions::sample(seed,x,z).weights[4]*100.)as u64
        && !crate::scenery::in_pond(seed,x,z,7)).then_some([x,z])
}

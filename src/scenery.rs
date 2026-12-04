//! Original native scenery and biome fog. Mahou Tsukai was a visual reference only.
use crate::{regions, world::ground};
use mod_api::*;
const IDS: [&str; 19] = [
    "minecraft:yellow_terracotta",
    "minecraft:white_terracotta",
    "minecraft:terracotta",
    "minecraft:tuff",
    "minecraft:potent_sulfur",
    "minecraft:magma_block",
    "minecraft:water",
    "minecraft:air",
    "minecraft:lily_pad",
    "minecraft:stone_bricks",
    "minecraft:mossy_stone_bricks",
    "minecraft:rose_bush",
    "minecraft:poppy",
    "minecraft:dirt",
    "minecraft:grass_block",
    "minecraft:rooted_dirt",
    "strangely_charming:ash_soil",
    "strangely_charming:olivine_sand",
    "minecraft:water",
];
pub struct Scenery {
    keys: Vec<BlockKey>,
    caves: crate::dens::Caves,
    harpist: BlockKey,
    spring_chest: BlockKey,
}
pub const HOODOO_SPACING: i32 = crate::hoodoos::SPACING;
pub fn hoodoo(seed: i64, gx: i32, gz: i32) -> Option<[i32; 3]> {
    crate::hoodoos::at(seed, gx, gz).map(|h| [h.x, h.base, h.z])
}
pub fn geyser(seed: i64, gx: i32, gz: i32) -> Option<[i32; 3]> {
    let n = regions::hash(seed ^ 0x52f74, gx, gz);
    let x = gx * 64 + 16 + (n % 33) as i32;
    let z = gz * 64 + 16 + ((n >> 17) % 33) as i32;
    (n % 3 != 0 && regions::at(seed, x, z) == 4 && !in_pond(seed, x, z, 7)).then_some([
        x,
        ground(seed, x, z),
        z,
    ])
}
#[derive(Clone, Copy, Debug)]
pub struct Pond {
    pub x: i32,
    pub z: i32,
    pub level: i32,
    pub rx: i32,
    pub rz: i32,
    pub kind: usize,
}
pub fn pond(seed: i64, gx: i32, gz: i32) -> Option<Pond> {
    let n = regions::hash(seed ^ 0x437ba, gx, gz);
    let (x, z) = (
        gx * 96 + 24 + (n % 49) as i32,
        gz * 96 + 24 + ((n >> 16) % 49) as i32,
    );
    let q = regions::sample(seed, x, z);
    let kind = q.kind;
    if !matches!(kind, 1 | 4) || n % 4 == 0 || (kind == 1 && n % 3 != 0) || q.edge < 35. {
        return None;
    }
    let rx = if kind == 4 {
        17 + ((n >> 29) % 9) as i32
    } else {
        11 + ((n >> 29) % 7) as i32
    };
    let rz = if kind == 4 {
        13 + ((n >> 35) % 8) as i32
    } else {
        9 + ((n >> 35) % 6) as i32
    };
    Some(Pond {
        x,
        z,
        level: ground(seed, x, z) - 1,
        rx,
        rz,
        kind,
    })
}
pub fn spring_cache(seed: i64, p: Pond) -> bool {
    p.kind == 4 && crate::outerlands_cache::selected(seed, [p.x, p.level, p.z], 0x19771, 13)
}

pub fn in_pond(seed: i64, x: i32, z: i32, margin: i32) -> bool {
    for gx in x.div_euclid(96) - 1..=x.div_euclid(96) + 1 {
        for gz in z.div_euclid(96) - 1..=z.div_euclid(96) + 1 {
            if let Some(p) = pond(seed, gx, gz) {
                if ((x - p.x) as f64 / (p.rx + margin) as f64).powi(2)
                    + ((z - p.z) as f64 / (p.rz + margin) as f64).powi(2)
                    <= 1.38
                {
                    return true;
                }
            }
        }
    }
    false
}
impl Scenery {
    pub fn new(r: &mut dyn Registrar) -> Self {
        Self {
            keys: IDS.iter().map(|id| r.block_key(id)).collect(),
            harpist: r.block_key("strangely_charming:grand_harpist_statue"),
            spring_chest: r.block_key("minecraft:chest"),
            caves: crate::dens::Caves::new(r),
        }
    }
    pub fn decorate(&self, c: &mut dyn ChunkAccess) {
        let seed = c.seed();
        let (bx, bz) = (c.pos().x * 16, c.pos().z * 16);
        let s: Vec<_> = self.keys.iter().map(|&k| c.state(k)).collect();
        for gx in (bx - 52).div_euclid(HOODOO_SPACING)..=(bx + 67).div_euclid(HOODOO_SPACING) {
            for gz in (bz - 52).div_euclid(HOODOO_SPACING)..=(bz + 67).div_euclid(HOODOO_SPACING) {
                let Some(h) = crate::hoodoos::at(seed, gx, gz) else {
                    continue;
                };
                let bound = h.bound();
                for x in (h.x - bound).max(bx)..=(h.x + bound).min(bx + 15) {
                    for z in (h.z - bound).max(bz)..=(h.z + bound).min(bz + 15) {
                        let sand_h = 1;
                        if [(-2, 0), (2, 0), (0, -2), (0, 2), (0, 0)]
                            .iter()
                            .any(|(dx, dz)| h.contains(seed, x + dx, 0, z + dz))
                            && [(-2, 0), (2, 0), (0, -2), (0, 2)]
                                .iter()
                                .any(|(dx, dz)| !h.contains(seed, x + dx, 0, z + dz))
                        {
                            let floor = ground(seed, x, z);
                            // A feathered one-step skirt follows the local floor, never a two-block wall.
                            let raised = regions::hash(seed ^ 0x9283, x, z) % 3 != 0
                                && [(-1, 0), (1, 0), (0, -1), (0, 1)]
                                    .iter()
                                    .all(|(dx, dz)| ground(seed, x + dx, z + dz) >= floor);
                            for y in floor..=floor + i32::from(raised) {
                                c.set_block([x, y, z], s[17]);
                            }
                        }
                        for y in 0..=h.height {
                            if h.contains(seed, x, y, z) {
                                let edge = h.contains(seed, x, 0, z)
                                    && [(-2, 0), (2, 0), (0, -2), (0, 2)]
                                        .iter()
                                        .any(|(dx, dz)| !h.contains(seed, x + dx, 0, z + dz));
                                let state = if edge && h.base + y <= ground(seed, x, z) + sand_h {
                                    s[17]
                                } else {
                                    s[h.material(seed, x, h.base + y, z)]
                                };
                                c.set_block([x, h.base + y, z], state);
                                if y == 0 {
                                    for floor in ground(seed, x, z)..h.base {
                                        c.set_block([x, floor, z], state);
                                    }
                                }
                            }
                        }
                    }
                }
                self.caves.carve(c, h);
            }
        }
        self.ponds(c, &s);
        self.flowers(c, &s);
    }
    fn ponds(&self, c: &mut dyn ChunkAccess, s: &[BlockState]) {
        let seed = c.seed();
        let (bx, bz) = (c.pos().x * 16, c.pos().z * 16);
        for gx in (bx - 48).div_euclid(96)..=(bx + 63).div_euclid(96) {
            for gz in (bz - 48).div_euclid(96)..=(bz + 63).div_euclid(96) {
                let Some(p) = pond(seed, gx, gz) else {
                    continue;
                };
                for x in bx..bx + 16 {
                    for z in bz..bz + 16 {
                        let d = ((x - p.x) as f64 / p.rx as f64).powi(2)
                            + ((z - p.z) as f64 / p.rz as f64).powi(2);
                        if d > 1.38 || regions::at(seed, x, z) != p.kind {
                            continue;
                        }
                        let h = ground(seed, x, z);
                        if d <= 1. {
                            let floor = if p.kind == 4 {
                                p.level - 1
                            } else {
                                p.level - 1 - ((1. - d) * 3.).round() as i32
                            };
                            for y in h.min(floor - 2)..=floor {
                                c.set_block([x, y, z], s[if y == floor { 13 } else { 3 }]);
                            }
                            for y in floor + 1..=h.max(p.level) + 12 {
                                c.set_block([x, y, z], s[7]);
                            }
                            for y in floor + 1..=p.level {
                                c.set_block([x, y, z], s[if p.kind == 4 { 18 } else { 6 }]);
                            }
                            if p.kind == 4 {
                                let [dx, dz] = [x - p.x, z - p.z];
                                if (-2..=3).contains(&dx) && (-2..=3).contains(&dz) {
                                    for y in floor..p.level {
                                        c.set_block([x, y, z], s[10]);
                                    }
                                    if (-1..=2).contains(&dx) && (-1..=2).contains(&dz) {
                                        c.set_block([x, p.level, z], s[9]);
                                    }
                                    if (0..=1).contains(&dx) && (0..=1).contains(&dz) {
                                        c.set_block([x, p.level + 1, z], s[9]);
                                    }
                                } else if regions::hash(seed ^ 0x920b, x, z) % 8 == 0 {
                                    c.set_block([x, p.level + 1, z], s[8]);
                                }
                            }
                        } else {
                            let t = ((d - 1.) / 0.38).clamp(0., 1.);
                            let edge = if p.kind == 4 { p.level } else { p.level + 1 };
                            let top =
                                (edge as f64 * (1. - t) + (h.max(edge)) as f64 * t).round() as i32;
                            for y in h.min(p.level - 3)..=top {
                                c.set_block([x, y, z], s[13]);
                            }
                            for y in top + 1..=h.max(top) + 9 {
                                c.set_block([x, y, z], s[7]);
                            }
                            c.set_block([x, top, z], s[if p.kind == 4 { 14 } else { 16 }]);
                        }
                    }
                }
                if spring_cache(seed, p) {
                    // Extend the plinth toward the pools without obscuring the harpist.
                    for dx in 3..=8 {
                        for dz in -1..=2 {
                            c.set_block([p.x + dx, p.level, p.z + dz], s[9]);
                            c.set_block([p.x + dx, p.level + 1, p.z + dz], s[7]);
                        }
                    }
                    let chest = c.state(self.spring_chest);
                    crate::outerlands_cache::chest(c, [p.x + 7, p.level + 1, p.z + 1], chest, 4);
                    crate::outerlands_cache::spawner(
                        c, [p.x + 4, p.level + 1, p.z - 1], "minecraft:bogged", true,
                    );
                }
                if p.kind == 4 {
                    for &([dx, dy, dz], part) in crate::harp_statue_parts::PARTS_2 {
                        let state = c.state_with(self.harpist, &[("facing", "north"), ("part", part)]);
                        c.set_block([p.x + dx, p.level + 2 + dy, p.z + dz], state);
                    }
                }
            }
        }
    }
    fn flowers(&self, c: &mut dyn ChunkAccess, s: &[BlockState]) {
        let seed = c.seed();
        let (bx, bz) = (c.pos().x * 16, c.pos().z * 16);
        let rose = ["lower", "upper"].map(|half| c.state_with(self.keys[11], &[("half", half)]));
        for gx in (bx - 12).div_euclid(29)..=(bx + 27).div_euclid(29) {
            for gz in (bz - 12).div_euclid(29)..=(bz + 27).div_euclid(29) {
                let n = regions::hash(seed ^ 0x834b, gx, gz);
                if n % 3 == 0 {
                    continue;
                }
                let (a, b) = (
                    gx * 29 + 8 + (n % 13) as i32,
                    gz * 29 + 8 + ((n >> 11) % 13) as i32,
                );
                let radius = 5. + ((n >> 21) % 5) as f64;
                for x in bx..bx + 16 {
                    for z in bz..bz + 16 {
                        if regions::at(seed, x, z) != 4 || in_pond(seed, x, z, 4) {
                            continue;
                        }
                        let (dx, dz) = ((x - a) as f64, (z - b) as f64);
                        let boundary =
                            radius * (0.88 + 0.14 * (dx.atan2(dz) * 5. + (n % 19) as f64).sin());
                        let d = dx.hypot(dz) / boundary;
                        if d > 1. {
                            continue;
                        }
                        let r = regions::hash(seed ^ 0x947, x, z);
                        let y = ground(seed, x, z) + 1;
                        if d < 0.38 && r % 5 != 0 {
                            c.set_block([x, y, z], rose[0]);
                            c.set_block([x, y + 1, z], rose[1]);
                        } else if ((r % 100) as f64) < (1. - d) * 85. + 8. {
                            c.set_block([x, y, z], s[12]);
                        }
                    }
                }
            }
        }
    }
}
/// Coherent, wind-driven banks: a still player sees visibility wax and wane as fog passes.
pub fn fog(h: &dyn ClientHost, e: &mut RenderFogEvent<'_>) {
    use mod_api::client::fog::FogType;
    if h.dimension() != crate::LEVEL || e.fog_type != FogType::Atmospheric {
        return;
    }
    if let Some(w) = crate::wind::client_weather(h) {
        if w.sand > 0.01 {
            let t = w.sand;
            let f = &mut e.fog;
            for (i, v) in [0.66, 0.51, 0.22].iter().enumerate() {
                f.color[i] += (v - f.color[i]) * t;
            }
            f.environmental_start = f.environmental_start.min(8. + (1. - t) * 32.);
            f.environmental_end = f.environmental_end.min(28. + (1. - t) * 100.);
            f.render_distance_start = f.render_distance_start.min(f.environmental_start);
            f.render_distance_end = f.render_distance_end.min(f.environmental_end);
        }
    }
    let Some(l) = h.level(crate::LEVEL) else {
        return;
    };
    let [x, _, z] = e.camera;
    let mut rose_weight = 0.;
    let mut city_weight = 0.;
    let mut total = 0.;
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            let w = (3 - dx.abs()) * (3 - dz.abs());
            total += w as f32;
            match l
                .client_biome(
                    h,
                    [x.floor() as i32 + dx * 16, 64, z.floor() as i32 + dz * 16],
                )
                .as_deref()
            {
                Some("strangely_charming:roseveil") => rose_weight += w as f32,
                Some("strangely_charming:blighted_city") => city_weight += w as f32,
                _ => {}
            }
        }
    }
    let blend = |weight: f32| {
        let t = weight / total;
        t * t * (3. - 2. * t)
    };
    let city = blend(city_weight);
    if city > 0. {
        // Sunrise mixes fog with the sky and can normalize it to full brightness
        // under Night Vision. Give the city's terrain a separate, dark fade.
        for (color, soot) in e.fog.color[..3].iter_mut().zip([0.053, 0.070, 0.063]) {
            *color += (soot - *color) * city;
        }
    }
    let t = blend(rose_weight);
    if t <= 0. {
        return;
    }
    let seconds = h.clock().map_or(0., |c| c.game_time as f64 / 20.);
    let bank = fog_bank(x, z, seconds);
    let start = 8. + bank * 4.;
    let end = 25. + bank * 19.;
    let f = &mut e.fog;
    let mix = |a: f32, b: f32| a + (b - a) * t;
    for (i, v) in [0.78 + bank * 0.035, 0.68 + bank * 0.025, 0.73 + bank * 0.03]
        .iter()
        .enumerate()
    {
        f.color[i] = mix(f.color[i], *v);
    }
    f.environmental_start = mix(f.environmental_start, start);
    f.environmental_end = mix(f.environmental_end, end);
    f.render_distance_start = mix(f.render_distance_start, start);
    f.render_distance_end = mix(f.render_distance_end, end);
    f.sky_end = mix(f.sky_end, end);
    f.cloud_end = mix(f.cloud_end, end);
}

fn fog_bank(x: f64, z: f64, seconds: f64) -> f32 {
    let broad = ((x * 0.035 + z * 0.021 - seconds * 0.11).sin() + 1.) * 0.5;
    let curl = ((x * 0.071 - z * 0.048 + seconds * 0.17).sin() + 1.) * 0.5;
    let v = (broad * 0.75 + curl * 0.25) as f32;
    v * v * (3. - 2. * v)
}

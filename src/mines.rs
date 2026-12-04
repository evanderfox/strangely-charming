//! Connected, multilevel badlands galleries with earth floors and timber supports.
use crate::{
    expeditions::{Brush, Pos},
    regions, world,
};
pub const SPACING: i32 = 256;
#[derive(Clone, Copy, Debug)]
pub struct Mine {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub salt: u64,
}
pub fn site(seed: i64, gx: i32, gz: i32) -> Option<Mine> {
    let n = regions::hash(seed ^ 0x6947a, gx, gz);
    let x = gx * SPACING + 128 + (n % 49) as i32 - 24;
    let z = gz * SPACING + 128 + ((n >> 17) % 49) as i32 - 24;
    if n % 3 == 0
        || ![-76, 0, 76].iter().all(|dx| {
            [-76, 0, 76]
                .iter()
                .all(|dz| regions::at(seed, x + dx, z + dz) == 2)
        })
    {
        return None;
    }
    Some(Mine {
        x,
        y: world::ground(seed, x, z) - 13,
        z,
        salt: n,
    })
}
impl Mine {
    pub fn node(self, i: usize) -> Pos {
        [
            self.x + (i % 5) as i32 * 24 - 48,
            self.y - 3 * (regions::hash(self.salt as i64, i as i32, 0xdec) % 6) as i32,
            self.z + (i / 5) as i32 * 24 - 48,
        ]
    }
    pub fn camps(self) -> Vec<Pos> {
        [0, 12, 24]
            .map(|i| {
                let [x, y, z] = self.node(i);
                [x, y + 1, z]
            })
            .to_vec()
    }
    fn section(self, i: usize, links: u8, x: i32, z: i32) -> Section {
        let [nx, ny, nz] = self.node(i);
        let (dx, dz) = (x - nx, z - nz);
        let room = [0, 12, 24].contains(&i) && dx.abs() <= 7 && dz.abs() <= 6;
        let ns = dx.abs() <= 1
            && ((dz <= 0 && dz >= -12 && links & 1 != 0)
                || (dz >= 0 && dz <= 12 && links & 4 != 0));
        let ew = dz.abs() <= 1
            && ((dx >= 0 && dx <= 12 && links & 2 != 0)
                || (dx <= 0 && dx >= -12 && links & 8 != 0));
        let hub = dx.abs() <= 1 && dz.abs() <= 1;
        // Each half-edge interpolates between the same pair of node heights.
        // Three blocks of run per one-block rise remains walkable without stairs.
        let mut floor = ny;
        for (direction, neighbor, distance) in [
            (0, i.checked_sub(5), (-dz).max(0)),
            (1, if i % 5 < 4 { Some(i + 1) } else { None }, dx.max(0)),
            (2, if i < 20 { Some(i + 5) } else { None }, dz.max(0)),
            (3, if i % 5 > 0 { Some(i - 1) } else { None }, (-dx).max(0)),
        ] {
            if links & (1 << direction) != 0 && distance > 1 {
                if let Some(j) = neighbor {
                    floor =
                        ny + ((self.node(j)[1] - ny) as f64 * distance as f64 / 24.).round() as i32;
                }
            }
        }
        Section {
            dx,
            dz,
            floor,
            room,
            ns,
            ew,
            hub,
        }
    }
    pub fn graph(self) -> [u8; 25] {
        let mut mask = [0u8; 25];
        let mut visited = [false; 25];
        let mut stack = vec![12usize];
        visited[12] = true;
        while let Some(&i) = stack.last() {
            let n = regions::hash(self.salt as i64, i as i32, stack.len() as i32);
            let mut choices = Vec::new();
            for (d, j) in [
                (0, i.checked_sub(5)),
                (1, if i % 5 < 4 { Some(i + 1) } else { None }),
                (2, if i < 20 { Some(i + 5) } else { None }),
                (3, if i % 5 > 0 { Some(i - 1) } else { None }),
            ] {
                if let Some(j) = j {
                    if !visited[j] {
                        choices.push((d, j));
                    }
                }
            }
            if choices.is_empty() {
                stack.pop();
                continue;
            }
            let (d, j) = choices[n as usize % choices.len()];
            mask[i] |= 1 << d;
            mask[j] |= 1 << ((d + 2) % 4);
            visited[j] = true;
            stack.push(j);
        }
        for i in 0..25 {
            for (d, j) in [
                (1, if i % 5 < 4 { Some(i + 1) } else { None }),
                (2, if i < 20 { Some(i + 5) } else { None }),
            ] {
                if let Some(j) = j {
                    if regions::hash(self.salt as i64, i as i32, j as i32) % 5 == 0 {
                        mask[i] |= 1 << d;
                        mask[j] |= 1 << ((d + 2) % 4);
                    }
                }
            }
        }
        mask
    }
}
struct Section {
    dx: i32,
    dz: i32,
    floor: i32,
    room: bool,
    ns: bool,
    ew: bool,
    hub: bool,
}

pub fn contains(seed: i64, [x, y, z]: Pos) -> bool {
    // Every gallery and its service shaft fit inside their anchor's grid cell.
    let Some(mine) = site(seed, x.div_euclid(SPACING), z.div_euclid(SPACING)) else {
        return false;
    };
    if (x - mine.x).abs() > 55 || (z - mine.z).abs() > 55 {
        return false;
    }
    let [ex, ey, ez] = mine.node(0);
    if x == ex && (ez - 1..=ez).contains(&z) && (ey + 1..=world::ground(seed, ex, ez)).contains(&y)
    {
        return true;
    }
    mine.graph().into_iter().enumerate().any(|(i, links)| {
        let section = mine.section(i, links, x, z);
        let height = if section.room { 6 } else { 3 };
        (section.room || section.ns || section.ew || section.hub)
            && (section.floor + 1..=section.floor + height).contains(&y)
    })
}

pub fn nearest(seed: i64, x: i32, z: i32) -> Option<Mine> {
    let (gx, gz) = (x.div_euclid(SPACING), z.div_euclid(SPACING));
    (-8..=8)
        .flat_map(|a| (-8..=8).filter_map(move |b| site(seed, gx + a, gz + b)))
        .min_by_key(|m| (m.x as i64 - x as i64).pow(2) + (m.z as i64 - z as i64).pow(2))
}
pub fn cache_at(seed: i64, at: Pos, index: usize) -> bool {
    index == 1 || (index == 2 && crate::outerlands_cache::selected(seed, at, 0x682ab, 46))
}

pub fn generate(b: &mut Brush) {
    let (bx, bz) = b.bounds();
    let seed = b.c.seed();
    for gx in (bx - 80).div_euclid(SPACING)..=(bx + 95).div_euclid(SPACING) {
        for gz in (bz - 80).div_euclid(SPACING)..=(bz + 95).div_euclid(SPACING) {
            let Some(m) = site(seed, gx, gz) else {
                continue;
            };
            let graph = m.graph();
            for x in bx..bx + 16 {
                for z in bz..bz + 16 {
                    for (i, &links) in graph.iter().enumerate() {
                        let Section {
                            dx,
                            dz,
                            floor,
                            room,
                            ns,
                            ew,
                            hub,
                        } = m.section(i, links, x, z);
                        if room || ns || ew || hub {
                            b.set([x, floor, z], "strangely_charming:olivine_sand");
                            b.column(x, z, floor + 1, floor + if room { 6 } else { 3 }, "air");
                            if !room
                                && ((dx == 0 && ns) || (dz == 0 && ew))
                                && regions::hash(m.salt as i64, i as i32, 11) % 4 != 0
                            {
                                b.props(
                                    [x, floor + 1, z],
                                    "rail",
                                    &[("shape", if ns { "north_south" } else { "east_west" })],
                                );
                            }
                            if room && (dx.abs() == 6 && dz.abs() == 5) {
                                b.column(x, z, floor + 1, floor + 5, "dark_oak_log");
                            }
                            if room && (dx.abs() == 7 || dz.abs() == 6) {
                                b.set([x, floor + 5, z], "dark_oak_planks");
                            }
                        }
                        let beam_ns = links & 5 != 0
                            && dx.abs() <= 2
                            && dz.abs() <= 12
                            && dz.rem_euclid(5) == 0;
                        let beam_ew = links & 10 != 0
                            && dz.abs() <= 2
                            && dx.abs() <= 12
                            && dx.rem_euclid(5) == 0;
                        if !room && (beam_ns || beam_ew) {
                            if (beam_ns && dx.abs() == 2) || (beam_ew && dz.abs() == 2) {
                                b.column(x, z, floor + 1, floor + 3, "dark_oak_fence");
                            }
                            b.set([x, floor + 4, z], "dark_oak_planks");
                        }
                        if !room
                            && ((ns && dx.abs() == 1) || (ew && dz.abs() == 1))
                            && regions::hash(seed ^ 0x87, x, z) % 41 == 0
                        {
                            b.set([x, floor + 3, z], "cobweb");
                        }
                    }
                }
            }
            // A simple supported service shaft, with no artificial surface staircase.
            let [ex, ey, ez] = m.node(0);
            for y in ey + 1..=world::ground(seed, ex, ez) + 1 {
                b.set([ex + 1, y, ez], "yellow_terracotta");
                b.props([ex, y, ez], "ladder", &[("facing", "west")]);
                b.set([ex, y, ez - 1], "air");
            }
            for (index, at) in m.camps().into_iter().enumerate() {
                let [x, y, z] = at;
                b.set([x, y - 1, z], "strangely_charming:camp_residents");
                b.props(at, "campfire", &[("lit", "true")]);
                if cache_at(seed, at, index) {
                    b.chest([x - 5, y, z + 4], 2, false);
                }
                b.spawner([x + 5, y, z + 4], if index == 1 {
                    "minecraft:wither_skeleton"
                } else {
                    "minecraft:husk"
                }, true);
                if index == 1 && crate::outerlands_cache::selected(seed, at, 0x4317e, 25) {
                    b.set([x, y, z - 5], "strangely_charming:castle_boss");
                }
            }
        }
    }
}

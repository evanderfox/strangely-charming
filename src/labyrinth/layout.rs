//! One surveyed, deterministic labyrinth per Roseveil basin.
use crate::{regions, world};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};

pub type Pos = [i32; 3];
pub const FLOORS: usize = 4;
pub const LADDER_X: i32 = 143;
pub const GATE_X: i32 = 121;
pub const NAMES: [&str; FLOORS] = [
    "Everbloom Cloister",
    "Blackwater Ossuary",
    "The Cinderworks",
    "The Hollow Crown",
];
const MAINS: [&[usize]; FLOORS] = [
    &[10, 5, 0, 1, 6, 7, 2, 3, 8, 13],
    &[10, 15, 20, 21, 16, 17, 22, 23, 18, 13],
    &[10, 5, 6, 1, 2, 7, 12, 17, 18, 13],
    &[10, 15, 16, 21, 22, 17, 12, 7, 8, 13],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    Hall,
    Refuge,
    Cache,
    Crossing,
    Nest,
    Boss,
}

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub west: i32,
    pub east: i32,
    pub north: i32,
    pub south: i32,
}
impl Rect {
    pub const fn new(west: i32, east: i32, north: i32, south: i32) -> Self {
        Self {
            west,
            east,
            north,
            south,
        }
    }
    pub fn around([x, z]: [i32; 2], rx: i32, rz: i32) -> Self {
        Self::new(x - rx, x + rx, z - rz, z + rz)
    }
    pub fn contains(self, x: i32, z: i32) -> bool {
        (self.west..=self.east).contains(&x) && (self.north..=self.south).contains(&z)
    }
    pub fn intersects(self, b: Self) -> bool {
        self.west <= b.east && self.east >= b.west && self.north <= b.south && self.south >= b.north
    }
    pub fn edge(self, x: i32, z: i32) -> bool {
        x == self.west || x == self.east || z == self.north || z == self.south
    }
}

pub struct Plan {
    pub rooms: [Room; 25],
    pub links: Vec<(usize, usize)>,
    pub radius: [i32; 25],
}

pub fn node(i: usize) -> [i32; 2] {
    [(i % 5) as i32 * 50 - 100, (i / 5) as i32 * 50 - 100]
}

impl Plan {
    fn new(seed: i64, center: [i32; 2], floor: usize) -> Self {
        let mut rooms = [Room::Cache; 25];
        let mut radius = std::array::from_fn(|i| {
            13 + (regions::hash(seed ^ floor as i64, center[0] + i as i32, center[1]) % 7) as i32
        });
        let main = MAINS[floor];
        let mut links: Vec<_> = main.windows(2).map(|p| (p[0], p[1])).collect();
        links.push((13, 14));
        let mut connected = [false; 25];
        for (step, &i) in main.iter().enumerate() {
            connected[i] = true;
            rooms[i] = match step {
                0 | 7 | 9 => Room::Hall,
                3 | 6 => Room::Refuge,
                2 | 5 => Room::Crossing,
                _ => Room::Nest,
            };
        }
        connected[14] = true;
        radius[14] = 21;
        rooms[14] = Room::Boss;
        let mut candidates = Vec::new();
        for i in 0..25 {
            for j in [if i % 5 < 4 { i + 1 } else { 25 }, i + 5] {
                if j < 25 && i != 14 && j != 14 {
                    let order = regions::hash(
                        seed ^ (floor as i64 * 0x117d),
                        center[0] + i as i32,
                        center[1] + j as i32,
                    );
                    candidates.push((order, i, j));
                }
            }
        }
        candidates.sort_unstable();
        // Grow branches from the authored route so the entrance, safe rooms and
        // boss always connect. Extra links close loops within individual branches.
        let mut branch: [usize; 25] = std::array::from_fn(|i| i);
        while let Some(&(_, a, b)) = candidates
            .iter()
            .find(|&&(_, a, b)| connected[a] != connected[b])
        {
            let (parent, child) = if connected[a] { (a, b) } else { (b, a) };
            links.push((parent, child));
            connected[child] = true;
            branch[child] = branch[parent];
            if regions::hash(seed, center[0] + child as i32, center[1] + floor as i32) % 3 == 0 {
                rooms[child] = Room::Nest;
            }
        }
        for &(_, a, b) in candidates
            .iter()
            .filter(|&&(_, a, b)| branch[a] == branch[b])
        {
            if links.len() >= 27 {
                break;
            }
            if !links.contains(&(a, b)) && !links.contains(&(b, a)) {
                links.push((a, b));
            }
        }
        debug_assert!(connected.iter().all(|&v| v));
        Self {
            rooms,
            links,
            radius,
        }
    }
}

pub struct Basin {
    pub district: [i32; 2],
    pub anchor: [i32; 2],
    pub roof: i32,
    pub plans: [Plan; FLOORS],
    pub seed: i64,
    pub fringe: [i32; 2],
}
impl Basin {
    pub fn sign(floor: usize) -> i32 {
        if floor % 2 == 0 { 1 } else { -1 }
    }
    pub fn slab(&self, floor: usize) -> i32 {
        self.roof * (FLOORS - floor - 1) as i32 / FLOORS as i32
    }
    pub fn walk(&self, floor: usize) -> i32 {
        self.slab(floor) + 3
    }
    pub fn ceiling(&self, floor: usize) -> i32 {
        self.walk(floor) + self.roof / FLOORS as i32 - 4
    }
    pub fn at(&self, floor: usize, x: i32, y: i32, z: i32) -> Pos {
        world_at(self.anchor, floor, x, y, z)
    }
    pub fn local(&self, floor: usize, x: i32, z: i32) -> [i32; 2] {
        [(x - self.anchor[0]) * Self::sign(floor), z - self.anchor[1]]
    }
    pub fn arrival(&self) -> Pos {
        self.at(0, -LADDER_X + 3, self.walk(0), 0)
    }
    pub fn boss(&self, floor: usize) -> Pos {
        self.at(floor, 100, self.walk(floor) + 1, 0)
    }
    pub fn gate(&self, floor: usize) -> Pos {
        self.at(floor, GATE_X, self.walk(floor), 0)
    }
    pub fn vault(&self, floor: usize, x: i32, y: i32, z: i32) -> bool {
        let [x, z] = self.local(floor, x, z);
        (GATE_X + 1..=154).contains(&x)
            && (-11..=12).contains(&z)
            && (self.walk(floor)..self.ceiling(floor)).contains(&y)
    }
}

pub fn world_at(anchor: [i32; 2], floor: usize, x: i32, y: i32, z: i32) -> Pos {
    [anchor[0] + x * Basin::sign(floor), y, anchor[1] + z]
}

type Key = (i64, [i32; 2]);
static BASINS: LazyLock<Mutex<HashMap<Key, Arc<Basin>>>> = LazyLock::new(Mutex::default);

pub fn at(seed: i64, x: i32, z: i32) -> Option<Arc<Basin>> {
    regions::sample(seed, x, z)
        .rose
        .map(|district| basin(seed, district))
}

pub fn basin(seed: i64, district: [i32; 2]) -> Arc<Basin> {
    BASINS
        .lock()
        .unwrap()
        .entry((seed, district))
        .or_insert_with(|| Arc::new(survey(seed, district)))
        .clone()
}

fn survey(seed: i64, [gx, gz]: [i32; 2]) -> Basin {
    let (center, radius) = regions::rose(seed, gx, gz).expect("Roseveil district");
    // The region selector bends each axis by at most 180 blocks, then samples
    // in quart cells. Survey the full possible extent, including boundary cells.
    let bound = radius + 184;
    let [ox, oz] = center.map(|v| (v - bound).div_euclid(4));
    let span = (bound / 2 + 4) as usize;
    let stride = span + 1;
    let mut sums = vec![0usize; stride * stride];
    let mut lowest = i32::MAX;
    for z in 0..span {
        for x in 0..span {
            let (wx, wz) = ((ox + x as i32) * 4, (oz + z as i32) * 4);
            let r = regions::sample(seed, wx, wz);
            let inside = r.rose == Some([gx, gz]);
            if inside {
                for dx in 0..4 {
                    for dz in 0..4 {
                        lowest = lowest.min(world::ground_from_sample(seed, wx + dx, wz + dz, r));
                    }
                }
            }
            let i = (z + 1) * stride + x + 1;
            sums[i] = sums[i - 1] + sums[i - stride] - sums[i - stride - 1] + usize::from(inside);
        }
    }
    let covered = |r: Rect| {
        let x1 = r.west.div_euclid(4) - ox;
        let z1 = r.north.div_euclid(4) - oz;
        let x2 = r.east.div_euclid(4) - ox + 1;
        let z2 = r.south.div_euclid(4) - oz + 1;
        if x1 < 0 || z1 < 0 || x2 > span as i32 || z2 > span as i32 {
            return false;
        }
        let sum = |x, z| sums[z as usize * stride + x as usize];
        sum(x2, z2) + sum(x1, z1) - sum(x1, z2) - sum(x2, z1) == ((x2 - x1) * (z2 - z1)) as usize
    };
    // Pick the center with the largest complete footprint. The 4-block
    // alignment keeps the double door's two leaves in the same chunk.
    let mut best = (-1, i64::MAX, center);
    let aligned = center.map(|v| v.div_euclid(4) * 4);
    for dz in (-192..=192).step_by(8) {
        for dx in (-192..=192).step_by(8) {
            let at = [aligned[0] + dx, aligned[1] + dz];
            let distance = i64::from(dx * dx + dz * dz);
            if !covered(Rect::around(at, 158, 124)) {
                continue;
            }
            let mut margin = 0;
            for more in (8..=128).step_by(8) {
                if !covered(Rect::around(at, 158 + more, 124 + more)) {
                    break;
                }
                margin = more;
            }
            if margin > best.0 || (margin == best.0 && distance < best.1) {
                best = (margin, distance, at);
            }
        }
    }
    let anchor = best.2;
    let fringe = [-1, 1].map(|sign| {
        (150..=490)
            .step_by(40)
            .take_while(|&z| covered(Rect::around([anchor[0], anchor[1] + sign * z], 20, 22)))
            .last()
            .unwrap_or(0)
    });
    // Rosewater beds may lie two blocks below the surveyed ground. Reserve
    // another three blocks of solid cover, then divide the remaining height.
    let roof = (lowest - 5).div_euclid(FLOORS as i32) * FLOORS as i32;
    Basin {
        district: [gx, gz],
        anchor,
        roof,
        plans: std::array::from_fn(|floor| Plan::new(seed, anchor, floor)),
        seed,
        fringe,
    }
}

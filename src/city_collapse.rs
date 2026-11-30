//! Three degrees of building loss, with exposed rooms and streetward debris.
use crate::{city, city_scene::Scene, regions::hash};
use mod_api::{BlockKey, BlockState, ChunkAccess};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ruin {
    Exposed,
    Leaning,
    Destroyed,
}

pub struct RuinBlocks {
    pub masonry: BlockState,
    pub accent: BlockState,
    pub rubble: BlockState,
    pub rubble_slab: BlockState,
    pub glass: BlockState,
    pub floor: BlockState,
    pub plaster: [BlockState; 3],
    pub furniture: [BlockState; 4],
}

impl Ruin {
    pub fn from_roll(roll: u64) -> Self {
        match roll % 3 {
            0 => Self::Exposed,
            1 => Self::Leaning,
            _ => Self::Destroyed,
        }
    }

    /// Sample the building in its original frame after shifting the upper
    /// stories streetward and pitching the floors down at the damaged face.
    fn shell_block(
        self,
        [u, height, v]: [i32; 3],
        floors: i32,
        grain: u64,
        blocks: &RuinBlocks,
    ) -> Option<(BlockState, bool)> {
        if u > 0 {
            return None;
        }
        if self == Self::Destroyed {
            let wall = (u == -13 && (-5..=4).contains(&v) && v != 0)
                || (v == -5 && (-12..=-8).contains(&u));
            let pier = v == 5 && (-8..=-7).contains(&u);
            let limit = if pier { 3 } else { (grain % 4) as i32 };
            return ((wall || pier) && height <= limit).then_some((
                if height == limit {
                    blocks.rubble
                } else {
                    blocks.masonry
                },
                height == limit,
            ));
        }

        let leaning = self == Self::Leaning;
        let u = u - if leaning { (height / 3).min(7) } else { 0 };
        if u < -14 || v.abs() > 6 {
            return None;
        }
        let y = height + if leaning { (u + 14) / 6 } else { 0 };
        let (story, layer) = (y.div_euclid(6), y.rem_euclid(6));
        if y > floors * 6 {
            return None;
        }

        // One side keeps more of its facade. On the torn edge each floor
        // extends a different distance toward the street.
        let intact_wing = if leaning { v >= -3 } else { v >= 5 || v <= -6 };
        let face = if leaning { -7 } else { -1 };
        let notch = (v + story * 3).div_euclid(2).rem_euclid(3);
        let spall = i32::from(layer == 0 && grain % 7 == 0)
            - i32::from(layer == 0 && (v + story).rem_euclid(5) == 0);
        let broken_edge = face - 1 - notch + spall;
        let front = if intact_wing || (leaning && story == floors && grain % 4 != 0) {
            face
        } else {
            broken_edge
        };
        if u > front {
            return None;
        }
        let seam = u >= front - 1;
        if layer == 0 {
            let roof_break =
                story == floors && !intact_wing && u > -12 && (v <= -3 || grain % 5 == 0);
            if roof_break || (seam && !intact_wing && grain % 13 == 0) {
                return None;
            }
            return Some((
                if intact_wing && u == front {
                    blocks.accent
                } else {
                    blocks.floor
                },
                seam && !intact_wing,
            ));
        }

        let window = matches!(layer, 2 | 3);
        let bay = (v + 6).rem_euclid(4);
        let front_wall = intact_wing && u >= front - i32::from(leaning);
        if v.abs() == 6 || front_wall {
            let window_bay = if v.abs() == 6 {
                u.rem_euclid(4) == 1
            } else {
                bay == 1 || bay == 2
            };
            if window && window_bay {
                return (grain % 4 > 0).then_some((blocks.glass, false));
            }
            let missing_corner = !intact_wing && u >= front - 1 && (story + v) % 3 == 0;
            return (!missing_corner).then_some((blocks.masonry, false));
        }

        let room = usize::from(v > 0);
        let wall = blocks.plaster[(story as usize + room * 2) % blocks.plaster.len()];
        // The extra rear wythe keeps each story joined as the upper shell shifts.
        if u == -14 || u == -13 {
            if window && matches!(bay, 1 | 2) && grain % 7 != 0 {
                return (grain % 3 > 0).then_some((blocks.glass, false));
            }
            return Some((if u == -13 { wall } else { blocks.masonry }, false));
        }
        if v == 0 && u <= front - 2 {
            return (!(matches!(u, -10 | -9) && layer <= 2)).then_some((wall, false));
        }
        if layer == 1 && u == -12 && matches!(v, -4 | -3 | 2 | 3) {
            let offset = (v + story * 2).rem_euclid(4) as usize;
            return Some((blocks.furniture[offset], false));
        }
        None
    }
}

struct Fragment {
    u: i32,
    v: i32,
    length: i32,
    width: i32,
    height: i32,
    shear: i32,
    brick: bool,
}

impl Fragment {
    fn new(seed: i64, sx: i32, sz: i32, i: usize, site: [i32; 5]) -> Self {
        let [u, v, length, width, height] = site;
        let roll = hash(seed ^ (0x590a + i as i64 * 7789), sx, sz);
        Self {
            u: u + (roll % 3) as i32 - 1,
            v: v + ((roll >> 9) % 3) as i32 - 1,
            length,
            width,
            height: height + ((roll >> 16) % 3) as i32 - 1,
            shear: ((roll >> 24) % 5) as i32 - 2,
            brick: roll & 128 != 0,
        }
    }

    fn extent(&self, u: i32, v: i32) -> (i32, i32) {
        let du = u - self.u;
        let cross = (v - self.v) * 2 + du * self.shear;
        let length = self.length;
        let width = self.width * 2;
        let edge = (du.abs() - length)
            .max((cross.abs() - width).div_euclid(2))
            .max(
                (du.abs() * width + cross.abs() * length - length * width * 3 / 2)
                    .div_euclid(width + length),
            );
        // The fragments near the street can be taller than those behind them.
        // Tilt each fragment independently and cut away at its edges.
        let tilt = (du * self.shear + cross).div_euclid(4);
        (edge, (self.height + tilt).clamp(1, self.height + 2))
    }
}

pub struct Rebar {
    base: [i32; 3],
    tall: bool,
    bend: &'static str,
}

impl Rebar {
    pub fn place(self, scene: &mut Scene<'_>, iron_bars: BlockKey) {
        let [x, y, z] = self.base;
        if !scene.solid(self.base) || !scene.air([x, y + 1, z]) {
            return;
        }
        if self.tall && scene.air([x, y + 2, z]) {
            scene.set_block([x, y + 1, z], scene.state(iron_bars));
            let bent = scene.state_with(iron_bars, &[(self.bend, "true")]);
            scene.set_block([x, y + 2, z], bent);
        } else {
            let bent = scene.state_with(iron_bars, &[(self.bend, "true")]);
            scene.set_block([x, y + 1, z], bent);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fall {
    North,
    East,
    South,
    West,
}

impl Fall {
    fn vector(self) -> [i32; 2] {
        match self {
            Self::North => [0, -1],
            Self::East => [1, 0],
            Self::South => [0, 1],
            Self::West => [-1, 0],
        }
    }

    pub fn streetward(cx: i32, cz: i32, roll: u64) -> Option<Self> {
        let horizontal = match cx.rem_euclid(4) {
            1 => Some(Self::West),
            3 => Some(Self::East),
            _ => None,
        };
        let vertical = match cz.rem_euclid(4) {
            1 => Some(Self::North),
            3 => Some(Self::South),
            _ => None,
        };
        if roll & 1 == 0 {
            horizontal.or(vertical)
        } else {
            vertical.or(horizontal)
        }
    }

    pub fn receiving_chunk(self, sx: i32, sz: i32) -> [i32; 2] {
        let [dx, dz] = self.vector();
        [sx + dx, sz + dz]
    }

    fn bend(self, sideways: bool) -> &'static str {
        match (self, sideways) {
            (Self::North, false) | (Self::East, true) => "north",
            (Self::East, false) | (Self::South, true) => "east",
            (Self::South, false) | (Self::West, true) => "south",
            (Self::West, false) | (Self::North, true) => "west",
        }
    }

    pub fn place(
        self,
        scene: &mut Scene<'_>,
        [sx, sz]: [i32; 2],
        stage: Ruin,
        blocks: &RuinBlocks,
        rebar: &mut Vec<Rebar>,
    ) {
        let seed = scene.seed();
        let roll = hash(seed ^ 0x3901, sx, sz);
        let minimum_floors = if stage == Ruin::Leaning { 4 } else { 3 };
        let floors = city::floors(seed, sx, sz).clamp(minimum_floors, 5);
        let [dx, dz] = self.vector();
        let [ex, ez] = [
            sx * 16 + 7 + dx.max(0) * 8 + dx.min(0) * 7,
            sz * 16 + 7 + dz.max(0) * 8 + dz.min(0) * 7,
        ];
        let side = if roll & 1 == 0 { -1 } else { 1 };
        let sites: &[[i32; 5]] = match stage {
            Ruin::Exposed => &[
                [-1, -3, 2, 2, 1],
                [1, 4, 2, 2, 2],
                [3, 0, 2, 2, 1],
                [5, -4, 1, 2, 1],
                [8, 3, 1, 1, 1],
            ],
            Ruin::Leaning => &[
                [0, -4, 3, 3, 2],
                [1, 4, 3, 3, 2],
                [5, -1, 3, 2, 2],
                [8, 3, 2, 2, 2],
                [10, -5, 2, 2, 1],
                [12, 3, 1, 2, 1],
            ],
            Ruin::Destroyed => &[
                [-10, -3, 3, 3, 2],
                [-8, 4, 3, 3, 2],
                [-5, -3, 3, 3, 2],
                [-2, 4, 3, 3, 2],
                [1, -3, 3, 3, 3],
                [4, 3, 3, 3, 2],
                [6, -4, 2, 3, 2],
                [9, 0, 3, 2, 2],
                [12, -4, 2, 2, 1],
                [13, 4, 2, 2, 1],
            ],
        };
        let fragments: Vec<_> = sites
            .iter()
            .enumerate()
            .map(|(i, site)| Fragment::new(seed, sx, sz, i, *site))
            .collect();
        let [masonry, accent, rubble, shards] =
            [blocks.masonry, blocks.accent, blocks.rubble, blocks.glass];
        let [bx, bz] = [scene.pos().x * 16, scene.pos().z * 16];
        for x in bx..bx + 16 {
            for z in bz..bz + 16 {
                let u = (x - ex) * dx + (z - ez) * dz;
                let v = ((x - ex) * dz - (z - ez) * dx) * side;
                if !(-15..=15).contains(&u) || v.abs() > 8 || !scene.air([x, 81, z]) {
                    continue;
                }
                let grain = hash(seed ^ 0x991d, x, z);
                let Some(floor) = (76..=80).rev().find(|&y| scene.solid([x, y, z])) else {
                    continue;
                };
                // Replace the whole surviving footprint, then break up the
                // transition from its curb into the road.
                let curb =
                    (1..=3).contains(&u) && v.abs() <= 7 && (((grain >> 24) % 4) as i32) < 4 - u;
                let footing = u <= 0 || (floor == 80 && curb);
                if footing {
                    scene.set_block([x, floor, z], rubble);
                }
                if u <= 0 {
                    for height in 0..=if stage == Ruin::Destroyed {
                        3
                    } else {
                        floors * 6
                    } {
                        let texture = grain.rotate_right((height * 3) as u32);
                        let Some((state, edge)) =
                            stage.shell_block([u, height, v], floors, texture, blocks)
                        else {
                            continue;
                        };
                        if height == 0 {
                            for y in floor + 1..81 {
                                scene.set_block([x, y, z], masonry);
                            }
                        }
                        scene.set_block([x, 81 + height, z], state);
                        if edge && texture % 7 == 0 {
                            rebar.push(Rebar {
                                base: [x, 81 + height, z],
                                tall: false,
                                bend: self.bend(texture & 64 != 0),
                            });
                        }
                    }
                }

                if stage != Ruin::Destroyed && !scene.air([x, 81, z]) {
                    continue;
                }
                let mut top = floor;
                let mut edge = 10;
                for fragment in &fragments {
                    let (distance, height) = fragment.extent(u, v);
                    edge = edge.min(distance);
                    if distance > 0 || (distance == 0 && grain % 4 == 0) {
                        continue;
                    }
                    let height = (height - i32::from(distance == 0) * 2).clamp(1, 4);
                    let lip = distance == 0 && height >= 3 && (grain >> 13) % 3 != 0;
                    let start = if lip { 2 } else { 1 };
                    for layer in start..=height {
                        let at = [x, floor + layer, z];
                        if !scene.air(at) {
                            continue;
                        }
                        let chip = (grain.rotate_right(layer as u32 * 5) & 15) < 4;
                        let block = if fragment.brick && !chip {
                            masonry
                        } else if layer == height && distance < 0 && !chip {
                            accent
                        } else {
                            rubble
                        };
                        scene.set_block(at, block);
                        top = top.max(at[1]);
                    }
                }
                if top == floor {
                    // Loose blocks give way to chips set flush in the asphalt.
                    if (edge <= 2 && grain % 9 == 0) || (footing && grain % 11 == 0) {
                        scene.set_block(
                            [x, floor + 1, z],
                            if footing || grain & 16 == 0 {
                                blocks.rubble_slab
                            } else {
                                rubble
                            },
                        );
                    } else if floor == 80 && edge <= 3 && scene.solid([x, 79, z]) {
                        let (vertical, horizontal) = city::roads(x, z);
                        let cluster = hash(seed ^ 0x7739, x.div_euclid(2), z.div_euclid(2));
                        if (vertical || horizontal)
                            && (cluster % 12) as i32 + (grain % 3) as i32 + edge * 2 < 10
                            && city::inside(seed, x, z)
                        {
                            scene.set_block([x, 80, z], rubble);
                        }
                    }
                } else if (top == floor + 1 || edge == 0)
                    && grain % 5 < 2
                    && scene.air([x, top + 1, z])
                    && scene.solid([x, top - 1, z])
                {
                    scene.set_block([x, top, z], blocks.rubble_slab);
                } else if stage == Ruin::Destroyed
                    && grain % 6 == 0
                    && scene.air([x, top + 1, z])
                    && scene.solid([x, top, z])
                {
                    let furnishing = blocks.furniture[((grain >> 16) % 4) as usize];
                    scene.set_block([x, top + 1, z], furnishing);
                } else if edge >= -1 && top >= 82 && grain % 6 == 0 {
                    rebar.push(Rebar {
                        base: [x, top, z],
                        tall: (grain >> 9) % 3 == 0,
                        bend: self.bend(grain & 64 != 0),
                    });
                } else if edge >= -1 && grain % 19 == 0 && scene.air([x, top + 1, z]) {
                    scene.set_block([x, top + 1, z], shards);
                }
            }
        }
    }
}

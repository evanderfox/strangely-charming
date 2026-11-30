//! Chunk-clipped rooms and bedrock partitions. All coordinates are basin-local.
use super::gallery;
use super::layout::{self, Basin, FLOORS, GATE_X, LADDER_X, Pos, Rect, Room};
use crate::regions;
use mod_api::*;
use std::collections::HashMap;

pub const SEAL: &str = "strangely_charming:labyrinth_fixture";
pub const CLEARED: &str = "strangely_charming:labyrinth_clear";
pub const ENTRY: &str = "strangely_charming:labyrinth_arrival";
pub const DOOR: &str = "strangely_charming:treasure_door";
pub const LADDER: &str = "strangely_charming:labyrinth_ladder";
pub const EXIT: &str = "strangely_charming:labyrinth_exit";
const FRAMES: [&str; FLOORS] = [
    "strangely_charming:labyrinth_vault_frame_1",
    "strangely_charming:labyrinth_vault_frame_2",
    "strangely_charming:labyrinth_vault_frame_3",
    "strangely_charming:labyrinth_vault_frame_4",
];

const ROSEWATER: &str = "minecraft:water";

const VANILLA: &[&str] = &[
    "air",
    "bedrock",
    "pink_terracotta",
    "cherry_planks",
    "cherry_log",
    "cherry_leaves",
    "smooth_quartz",
    "calcite",
    "pink_stained_glass",
    "flower_pot",
    "potted_poppy",
    "tuff_bricks",
    "polished_tuff",
    "tuff",
    "dark_prismarine",
    "prismarine_bricks",
    "cut_copper",
    "oxidized_cut_copper",
    "polished_blackstone_bricks",
    "polished_blackstone",
    "blackstone",
    "cracked_polished_blackstone_bricks",
    "polished_basalt",
    "magma_block",
    "deepslate_bricks",
    "polished_deepslate",
    "deepslate_tiles",
    "cracked_deepslate_tiles",
    "amethyst_block",
    "purple_stained_glass",
    "soul_sand",
    "soul_soil",
    "soul_lantern",
    "sea_lantern",
    "lantern",
    "shroomlight",
    "ochre_froglight",
    "verdant_froglight",
    "gilded_blackstone",
    "chiseled_tuff_bricks",
    "chiseled_deepslate",
    "chiseled_quartz_block",
    "chiseled_polished_blackstone",
    "iron_bars",
    "iron_door",
    "stone_button",
    "ender_chest",
    "chipped_anvil",
    "pink_bed",
    "cyan_bed",
    "red_bed",
    "purple_bed",
    "pink_carpet",
    "cyan_carpet",
    "red_carpet",
    "purple_carpet",
    "water",
    "lava",
    "cobweb",
    "bookshelf",
    "lectern",
    "copper_grate",
    "waxed_oxidized_copper_grate",
    "gold_block",
    "end_rod",
    "crimson_hyphae",
];

pub fn door_id(leaf: usize, row: usize) -> &'static str {
    const PANELS: [[&str; 3]; 2] = [
        [
            DOOR,
            "strangely_charming:treasure_door_left_middle",
            "strangely_charming:treasure_door_left_top",
        ],
        [
            "strangely_charming:treasure_door_right_bottom",
            "strangely_charming:treasure_door_right_middle",
            "strangely_charming:treasure_door_right_top",
        ],
    ];
    PANELS[leaf][row]
}
pub fn facing(floor: usize) -> &'static str {
    if Basin::sign(floor) == 1 {
        "east"
    } else {
        "west"
    }
}
fn panel(floor: usize, side: usize, row: usize) -> &'static str {
    let leaf = if Basin::sign(floor) == 1 {
        side
    } else {
        1 - side
    };
    door_id(leaf, row)
}

pub fn door_cells(site: &Basin, floor: usize) -> impl Iterator<Item = (Pos, &'static str)> {
    let [x, y, z] = site.gate(floor);
    (0..2).flat_map(move |side| {
        (0..3).map(move |row| {
            (
                [x, y + row as i32, z + side as i32],
                panel(floor, side, row),
            )
        })
    })
}

struct Palette {
    wall: &'static str,
    floor: &'static str,
    ceiling: &'static str,
    rib: &'static str,
    trim: &'static str,
    lamp: &'static str,
    bed: &'static str,
    carpet: &'static str,
}
const PALETTES: [Palette; FLOORS] = [
    Palette {
        wall: "pink_terracotta",
        floor: "smooth_quartz",
        ceiling: "calcite",
        rib: "chiseled_quartz_block",
        trim: "cherry_planks",
        lamp: "lantern",
        bed: "pink_bed",
        carpet: "pink_carpet",
    },
    Palette {
        wall: "tuff_bricks",
        floor: "polished_tuff",
        ceiling: "tuff",
        rib: "chiseled_tuff_bricks",
        trim: "dark_prismarine",
        lamp: "sea_lantern",
        bed: "cyan_bed",
        carpet: "cyan_carpet",
    },
    Palette {
        wall: "polished_blackstone_bricks",
        floor: "polished_blackstone",
        ceiling: "blackstone",
        rib: "polished_basalt",
        trim: "cut_copper",
        lamp: "ochre_froglight",
        bed: "red_bed",
        carpet: "red_carpet",
    },
    Palette {
        wall: "deepslate_tiles",
        floor: "polished_deepslate",
        ceiling: "deepslate_bricks",
        rib: "chiseled_deepslate",
        trim: "amethyst_block",
        lamp: "soul_lantern",
        bed: "purple_bed",
        carpet: "purple_carpet",
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rest,
    Supplies,
    Treasure,
    Nest,
    Archer,
    Magma,
    ReturnSign,
    Trial,
}
#[derive(Clone, Copy)]
pub struct Fixture {
    pub at: Pos,
    pub kind: Kind,
}
pub fn fixtures(site: &Basin, floor: usize) -> Vec<Fixture> {
    let y = site.walk(floor);
    let mut out = Vec::new();
    let mut add = |x, height, z, kind| {
        out.push(Fixture {
            at: site.at(floor, x, y + height, z),
            kind,
        })
    };
    add(-LADDER_X - 7, 0, -6, Kind::Rest);
    add(-LADDER_X - 7, 0, 4, Kind::Rest);
    let plan = &site.plans[floor];
    for (i, room) in plan.rooms.iter().enumerate() {
        let [x, z] = layout::node(i);
        match room {
            Room::Refuge => add(x + 7, 0, z - 7, Kind::Rest),
            Room::Cache => add(x + 4, 0, z + 4, Kind::Supplies),
            Room::Crossing => {
                add(x - 8, 3, z - 8, Kind::Archer);
                add(
                    x + 8,
                    3,
                    z + 8,
                    if floor == 2 {
                        Kind::Magma
                    } else {
                        Kind::Archer
                    },
                );
            }
            Room::Hall => {
                if i != 10 {
                    add(x - 6, 1, z - 6, Kind::Nest);
                }
            }
            Room::Nest => {
                add(x - 4, 0, z - 4, Kind::Nest);
                if floor >= 2 {
                    add(x + 4, 0, z + 4, Kind::Nest);
                }
            }
            Room::Boss => add(x, 1, z, Kind::Trial),
        }
    }
    for &(i, j) in &plan.links {
        // The last corridor gives players a quiet approach to the real trial.
        if j == 14 || plan.rooms[i] == Room::Refuge || plan.rooms[j] == Room::Refuge {
            continue;
        }
        let [x, z] = layout::node(i);
        let [a, b] = layout::node(j);
        if regions::hash(
            site.seed ^ floor as i64,
            site.anchor[0] + x + a,
            site.anchor[1] + z + b,
        ) % 3
            == 0
        {
            add(
                (x + a) / 2 + if x == a { 2 } else { 0 },
                1,
                (z + b) / 2 + if z == b { 2 } else { 0 },
                Kind::Nest,
            );
        }
    }
    for (edge, end) in site.fringe.iter().copied().enumerate() {
        let sign = if edge == 0 { -1 } else { 1 };
        for z in (150..=end).step_by(40) {
            add(-7, 0, sign * z - 5, Kind::Nest);
            add(8, 0, sign * z + 6, Kind::Supplies);
        }
    }
    add(129, 0, -6, Kind::Treasure);
    add(136, 0, 7, Kind::Treasure);
    add(149, 0, -6, Kind::Treasure);
    if floor == FLOORS - 1 {
        add(146, 0, 0, Kind::ReturnSign);
    }
    out
}

pub struct Blocks(HashMap<&'static str, BlockKey>);
impl Blocks {
    pub fn new(r: &mut dyn Registrar) -> Self {
        let mut blocks = HashMap::new();
        for &id in VANILLA {
            blocks.insert(id, r.block_key(&format!("minecraft:{id}")));
        }
        for id in [SEAL, CLEARED, ENTRY, EXIT, ROSEWATER, LADDER]
            .into_iter()
            .chain(FRAMES)
        {
            blocks.insert(id, r.block_key(id));
        }
        for leaf in 0..2 {
            for row in 0..3 {
                let id = door_id(leaf, row);
                blocks.insert(id, r.block_key(id));
            }
        }
        Self(blocks)
    }
    pub fn generate(&self, c: &mut dyn ChunkAccess) {
        let pos = c.pos();
        let [bx, bz] = [pos.x * 16, pos.z * 16];
        let seed = c.seed();
        let sample: [[Option<[i32; 2]>; 6]; 6] = std::array::from_fn(|z| {
            std::array::from_fn(|x| {
                regions::sample(seed, bx + x as i32 * 4 - 4, bz + z as i32 * 4 - 4).rose
            })
        });
        let mut districts = Vec::new();
        let masonry = c.state(self.0["deepslate_bricks"]);
        for qz in 1..=4 {
            for qx in 1..=4 {
                let Some(district) = sample[qz][qx] else {
                    continue;
                };
                let site = if let Some((_, site)) = districts.iter().find(|(d, _)| *d == district) {
                    site
                } else {
                    districts.push((district, layout::basin(seed, district)));
                    &districts.last().unwrap().1
                };
                for dx in 0..4 {
                    for dz in 0..4 {
                        let x = bx + (qx as i32 - 1) * 4 + dx;
                        let z = bz + (qz as i32 - 1) * 4 + dz;
                        let rim = dx == 0 && sample[qz][qx - 1] != Some(district)
                            || dx == 3 && sample[qz][qx + 1] != Some(district)
                            || dz == 0 && sample[qz - 1][qx] != Some(district)
                            || dz == 3 && sample[qz + 1][qx] != Some(district);
                        if rim {
                            for y in 0..=site.roof {
                                c.set_block([x, y, z], masonry);
                            }
                        } else {
                            c.set_block([x, site.roof, z], masonry);
                            for f in 0..FLOORS {
                                c.set_block([x, site.slab(f), z], masonry);
                            }
                        }
                    }
                }
            }
        }
        for (_, site) in districts {
            let core = Rect::around(site.anchor, 158, 124);
            let fringe = Rect::new(
                site.anchor[0] - 22,
                site.anchor[0] + 22,
                site.anchor[1] - site.fringe[0] - 22,
                site.anchor[1] + site.fringe[1] + 22,
            );
            let chunk = Rect::new(bx, bx + 15, bz, bz + 15);
            if !chunk.intersects(core) && !chunk.intersects(fringe) {
                continue;
            }
            let states = self.0.iter().map(|(&s, &k)| (s, c.state(k))).collect();
            for floor in 0..FLOORS {
                let [x1, z1] = site.local(floor, bx, bz);
                let [x2, z2] = site.local(floor, bx + 15, bz + 15);
                let mut g = Brush {
                    c,
                    keys: &self.0,
                    states: &states,
                    anchor: site.anchor,
                    floor,
                    area: Rect::new(x1.min(x2), x1.max(x2), z1, z2),
                    y: site.walk(floor),
                    top: site.ceiling(floor),
                    p: &PALETTES[floor],
                };
                g.generate(&site);
            }
            for floor in 0..FLOORS - 1 {
                let y = site.walk(floor);
                let low = site.walk(floor + 1);
                let [x, _, z] = site.at(floor, LADDER_X, y, 0);
                let ladder = c.state_with(self.0[LADDER], &[("facing", "south")]);
                let backing = c.state(self.0[FRAMES[floor + 1]]);
                for dy in low..y {
                    if chunk.contains(x, z) {
                        c.set_block([x, dy, z], ladder);
                    }
                    if chunk.contains(x, z - 1) {
                        c.set_block([x, dy, z - 1], backing);
                    }
                }
            }
        }
    }
}
struct Brush<'a> {
    c: &'a mut dyn ChunkAccess,
    keys: &'a HashMap<&'static str, BlockKey>,
    states: &'a HashMap<&'static str, BlockState>,
    anchor: [i32; 2],
    floor: usize,
    area: Rect,
    y: i32,
    top: i32,
    p: &'a Palette,
}
impl Brush<'_> {
    fn set(&mut self, x: i32, y: i32, z: i32, id: &str) {
        if self.area.contains(x, z) {
            self.c.set_block(
                layout::world_at(self.anchor, self.floor, x, y, z),
                self.states[id],
            );
        }
    }
    fn state(&mut self, x: i32, y: i32, z: i32, id: &str, props: &[(&str, &str)]) {
        if self.area.contains(x, z) {
            let s = self.c.state_with(self.keys[id], props);
            self.c
                .set_block(layout::world_at(self.anchor, self.floor, x, y, z), s);
        }
    }
    fn column(&mut self, x: i32, z: i32, bot: i32, top: i32, id: &str) {
        for y in bot..=top {
            self.set(x, y, z, id);
        }
    }
    fn fill(&mut self, rect: Rect, bot: i32, top: i32, id: &str) {
        for x in rect.west.max(self.area.west)..=rect.east.min(self.area.east) {
            for z in rect.north.max(self.area.north)..=rect.south.min(self.area.south) {
                self.column(x, z, bot, top, id);
            }
        }
    }
    fn room(&mut self, rect: Rect, bevel: i32, top: i32) {
        for x in rect.west.max(self.area.west)..=rect.east.min(self.area.east) {
            for z in rect.north.max(self.area.north)..=rect.south.min(self.area.south) {
                let hx = (x - rect.west).min(rect.east - x);
                let hz = (z - rect.north).min(rect.south - z);
                if hx + hz < bevel {
                    continue;
                }
                self.set(x, self.y - 2, z, self.p.ceiling);
                let wall = rect.edge(x, z) || hx + hz == bevel;
                let stripe = (x + z).rem_euclid(8) == 0;
                self.set(
                    x,
                    self.y - 1,
                    z,
                    if stripe { self.p.trim } else { self.p.floor },
                );
                self.column(
                    x,
                    z,
                    self.y,
                    top - 1,
                    if wall { self.p.wall } else { "air" },
                );
                self.set(x, top, z, self.p.ceiling);
                if wall {
                    self.set(x, self.y, z, self.p.rib);
                    self.set(x, top - 1, z, self.p.trim);
                    if stripe {
                        self.column(x, z, self.y + 1, top - 2, self.p.rib);
                    }
                }
            }
        }
    }
    fn light(&mut self, x: i32, z: i32) {
        if self.p.lamp.ends_with("lantern") && self.p.lamp != "sea_lantern" {
            self.set(x, self.y, z, self.p.lamp);
        } else {
            self.set(x, self.y - 1, z, self.p.lamp);
        }
    }
    fn passage(&mut self, rect: Rect, along_x: bool, gauntlet: bool) {
        let top = self.top - 4;
        if !self.area.intersects(rect) {
            return;
        }
        for x in rect.west.max(self.area.west)..=rect.east.min(self.area.east) {
            for z in rect.north.max(self.area.north)..=rect.south.min(self.area.south) {
                let (across, along, edge) = if along_x {
                    (
                        z - (rect.north + rect.south) / 2,
                        x,
                        z == rect.north || z == rect.south,
                    )
                } else {
                    (
                        x - (rect.west + rect.east) / 2,
                        z,
                        x == rect.west || x == rect.east,
                    )
                };
                let rib = along.rem_euclid(8) == 0;
                let floor = if gauntlet && along.rem_euclid(16) >= 6 && across != 0 && !edge {
                    match self.floor {
                        0 => self.p.trim,
                        1 => "water",
                        2 => "magma_block",
                        _ => "soul_sand",
                    }
                } else if across == 0 {
                    self.p.trim
                } else {
                    self.p.floor
                };
                self.set(x, self.y - 2, z, self.p.ceiling);
                self.set(x, self.y - 1, z, floor);
                self.set(x, top, z, if rib { self.p.rib } else { self.p.ceiling });
                self.column(
                    x,
                    z,
                    self.y,
                    top - 1,
                    if !edge {
                        "air"
                    } else if rib {
                        self.p.rib
                    } else {
                        self.p.wall
                    },
                );
                if !edge && rib && across == -1 {
                    self.set(x, self.y - 1, z, "shroomlight");
                }
            }
        }
    }
    fn support(&mut self, x: i32, z: i32, height: i32) {
        self.column(x, z, self.y, self.y + height - 1, self.p.rib);
    }
    fn grate(&mut self, x: i32, z: i32, top: i32) {
        self.column(
            x,
            z,
            self.y,
            top,
            if self.floor >= 2 {
                "copper_grate"
            } else {
                "iron_bars"
            },
        );
    }
    fn bedroom(&mut self, x: i32, z: i32) {
        for (d, part) in [(0, "foot"), (-1, "head")] {
            self.state(
                x,
                self.y,
                z + d,
                self.p.bed,
                &[("part", part), ("facing", "north")],
            );
        }
    }
    fn door(&mut self, x: i32, z: i32, direction: &str) {
        for (d, half) in [(0, "lower"), (1, "upper")] {
            self.state(
                x,
                self.y + d,
                z,
                "iron_door",
                &[("half", half), ("facing", direction)],
            );
        }
    }
    fn room_door(&mut self, r: Rect, [x, z]: [i32; 2], [a, b]: [i32; 2]) {
        if z == b {
            let dir = (a - x).signum();
            let edge = if dir > 0 { r.east } else { r.west };
            for dz in [-2, -1, 1, 2] {
                self.column(edge, z + dz, self.y, self.top - 5, self.p.rib);
            }
            self.column(edge, z, self.y + 2, self.top - 5, self.p.rib);
            self.door(edge, z, facing(self.floor));
            for off in [-1, 1] {
                let button = if off * Basin::sign(self.floor) > 0 {
                    "east"
                } else {
                    "west"
                };
                self.state(
                    edge + off,
                    self.y + 1,
                    z + 1,
                    "stone_button",
                    &[("face", "wall"), ("facing", button)],
                );
            }
        } else {
            let dir = (b - z).signum();
            let edge = if dir > 0 { r.south } else { r.north };
            for dx in [-2, -1, 1, 2] {
                self.column(x + dx, edge, self.y, self.top - 5, self.p.rib);
            }
            self.column(x, edge, self.y + 2, self.top - 5, self.p.rib);
            self.door(x, edge, "south");
            for off in [-1, 1] {
                let button = if off > 0 { "south" } else { "north" };
                self.state(
                    x + 1,
                    self.y + 1,
                    edge + off,
                    "stone_button",
                    &[("face", "wall"), ("facing", button)],
                );
            }
        }
    }
    fn bath(&mut self, x: i32, z: i32, radius: i32) {
        self.fill(
            Rect::around([x, z], radius, 2),
            self.y - 2,
            self.y - 2,
            self.p.trim,
        );
        self.fill(
            Rect::around([x, z], radius, 2),
            self.y - 1,
            self.y - 1,
            ROSEWATER,
        );
        for dx in [-radius - 1, radius + 1] {
            for dz in [-2, 2] {
                self.support(x + dx, z + dz, 1);
                self.set(x + dx, self.y + 1, z + dz, "potted_poppy");
            }
        }
        self.set(x, self.y - 2, z, "shroomlight");
    }
    fn refuge(&mut self, x: i32, z: i32, large: bool) {
        for dx in [-7, 7] {
            for dz in [-7, 7] {
                self.set(x + dx, self.y - 1, z + dz, "sea_lantern");
            }
            self.bedroom(x + dx, z + 7);
        }
        self.bath(x, z - 5, if large { 4 } else { 3 });
        self.set(x + 7, self.y, z + 4, "ender_chest");
        self.set(
            x - 7,
            self.y,
            z + 4,
            if large { SEAL } else { "chipped_anvil" },
        );
        self.fill(
            Rect::new(x - 3, x + 3, z + 2, z + 3),
            self.y,
            self.y,
            self.p.carpet,
        );
        self.fill(
            Rect::new(x - 5, x - 3, z + 7, z + 7),
            self.y,
            self.y + 2,
            "bookshelf",
        );
        self.fill(
            Rect::new(x + 3, x + 5, z + 7, z + 7),
            self.y,
            self.y + 2,
            "bookshelf",
        );
        self.set(x - 8, self.y, z - 3, "lectern");
    }
    fn crossing(&mut self, x: i32, z: i32, r: i32) {
        let pool = match self.floor {
            0 => "water",
            1 => "water",
            2 => "lava",
            _ => "soul_sand",
        };
        let d = r - 3;
        for a in -d..=d {
            for b in -d..=d {
                if a.abs() + b.abs() >= 2 * d - 4 {
                    continue;
                }
                let bridge = a.abs() <= 1 || b.abs() <= 1;
                let gap =
                    self.floor == 2 && a.abs().max(b.abs()) % 4 == 2 && a.abs().max(b.abs()) > 4;
                let islet = (a.abs() == 7 || a.abs() == 8) && (b.abs() == 7 || b.abs() == 8);
                self.set(
                    x + a,
                    self.y - 1,
                    z + b,
                    if (bridge && !gap) || islet {
                        self.p.floor
                    } else {
                        pool
                    },
                );
            }
        }
        if self.floor == 1 {
            for a in [-d + 1, d - 1] {
                for b in -d + 2..=d - 2 {
                    if b.abs() > 3 {
                        self.set(x + a, self.y, z + b, "water");
                    }
                }
            }
        }
        for (a, b) in [(-8, -8), (8, 8), (-8, 8), (8, -8)] {
            self.fill(
                Rect::around([x + a, z + b], 1, 1),
                self.y,
                self.y + 2,
                self.p.rib,
            );
            self.set(x + a, self.y + 2, z + b, self.p.lamp);
            if self.floor > 0 {
                self.grate(x + a + 1, z + b + 1, self.y + 1);
            }
        }
        for a in [-4, 4] {
            for b in [-4, 4] {
                self.support(x + a, z + b, self.top - self.y);
            }
        }
    }
    fn nest(&mut self, x: i32, z: i32) {
        for dx in [-8, 8] {
            for dz in [-8, 8] {
                self.support(x + dx, z + dz, self.top - self.y);
                let (base, detail) = match self.floor {
                    0 => ("cherry_log", "cherry_leaves"),
                    1 => ("prismarine_bricks", "oxidized_cut_copper"),
                    2 => ("cracked_polished_blackstone_bricks", "magma_block"),
                    _ => ("cracked_deepslate_tiles", "purple_stained_glass"),
                };
                self.fill(
                    Rect::around([x + dx, z + dz], 2, 2),
                    self.y - 1,
                    self.y - 1,
                    base,
                );
                self.set(x + dx - 1, self.y, z + dz, detail);
                self.set(x + dx + 1, self.top - 2, z + dz, detail);
                self.light(x + dx, z + dz + 2);
            }
        }
        for d in [-6, 6] {
            let id = if self.floor == 0 {
                "cobweb"
            } else if self.floor == 3 {
                "soul_soil"
            } else {
                self.p.trim
            };
            self.set(x + d, self.y, z + 4, id);
            self.set(x + 4, self.y, z + d, id);
        }
    }
    fn arena(&mut self) {
        let rect = Rect::new(79, GATE_X - 1, -21, 21);
        self.room(rect, 5, self.top);
        // The arena's last column may be in a different chunk from the vault.
        self.fill(
            Rect::new(GATE_X - 1, GATE_X - 1, 0, 1),
            self.y,
            self.y + 2,
            "air",
        );
        if !self.area.intersects(rect) {
            return;
        }
        // The four arenas share their room envelope. Different column
        // arrangements, floor traps and galleries change firing lanes.
        let piers: &[(i32, i32)] = match self.floor {
            0 => &[(90, -8), (90, 8), (110, -8), (110, 8)],
            1 => &[(88, -9), (94, 9), (107, -9), (113, 9)],
            2 => &[
                (88, -7),
                (88, 7),
                (100, -10),
                (100, 10),
                (112, -7),
                (112, 7),
            ],
            _ => &[
                (90, -10),
                (90, 10),
                (97, -6),
                (103, 6),
                (111, -11),
                (111, 11),
            ],
        };
        for &(x, z) in piers {
            self.fill(Rect::around([x, z], 1, 1), self.y, self.y + 1, self.p.trim);
            self.support(x, z, self.top - self.y);
            self.grate(x, z + 1, self.y + 3);
            self.light(x - 2, z);
        }
        for z in [-15, 15] {
            self.fill(
                Rect::new(87, 112, z - 2, z + 2),
                self.y - 1,
                self.y - 1,
                ["pink_stained_glass", "water", "lava", "soul_sand"][self.floor],
            );
            for x in [87, 94, 106, 112] {
                self.light(x, z + 3);
            }
        }
        self.fill(
            Rect::around([100, 0], 3, 3),
            self.y - 1,
            self.y - 1,
            self.p.trim,
        );
        if self.floor == 1 {
            // Ossa fights from a drowned choir. Players can wade to draw the
            // harpoon attacks or make a circuit around the dry stone rim.
            for z in [-4, 4] {
                self.fill(
                    Rect::new(90, 110, z - 1, z + 1),
                    self.y - 1,
                    self.y - 1,
                    "water",
                );
            }
        }
        self.set(100, self.y, 0, self.p.rib);
        for x in [98, 102] {
            self.light(x, 0);
        }
    }
    fn vault(&mut self) {
        let rect = Rect::new(GATE_X, 154, -11, 12);
        if !self.area.intersects(rect) {
            return;
        }
        self.room(rect, 0, self.top);
        for x in rect.west.max(self.area.west)..=rect.east.min(self.area.east) {
            for z in rect.north.max(self.area.north)..=rect.south.min(self.area.south) {
                if rect.edge(x, z) {
                    self.column(x, z, self.y - 2, self.top, "deepslate_bricks");
                }
            }
        }
        // An uninterrupted decorative lining hides the bedrock vault shell.
        for z in [-10, 11] {
            self.fill(
                Rect::new(GATE_X + 1, 153, z, z),
                self.y,
                self.top,
                self.p.wall,
            );
        }
        for x in [GATE_X + 1, 153] {
            self.fill(Rect::new(x, x, -10, 11), self.y, self.top, self.p.wall);
        }
        self.fill(
            Rect::new(GATE_X - 1, GATE_X + 2, 0, 1),
            self.y,
            self.y + 2,
            "air",
        );
        for z in 0..=1 {
            self.set(GATE_X, self.y - 1, z, FRAMES[self.floor]);
            self.set(GATE_X, self.y + 3, z, FRAMES[self.floor]);
        }
        for z in [-1, 2] {
            self.column(GATE_X, z, self.y - 1, self.y + 3, FRAMES[self.floor]);
        }
        for side in 0..2 {
            for row in 0..3 {
                self.state(
                    GATE_X,
                    self.y + row as i32,
                    side as i32,
                    panel(self.floor, side, row),
                    &[("facing", facing(self.floor)), ("swing", "0")],
                );
            }
        }
        for z in [-6, 7] {
            self.fill(
                Rect::new(125, 151, z, z),
                self.y - 1,
                self.y - 1,
                self.p.trim,
            );
            for x in [126, 135, 145, 151] {
                self.light(x, z + 1);
            }
            self.support(146, z, self.top - self.y);
        }
        for x in [125, 132, 140, 148] {
            for z in [-9, 10] {
                self.support(x, z, self.top - self.y);
                self.set(x, self.y + 3, z, self.p.trim);
            }
            for z in -8..=9 {
                self.set(x, self.top - 1, z, self.p.rib);
            }
        }
        self.fill(
            Rect::around([LADDER_X, 0], 2, 2),
            self.y - 1,
            self.y - 1,
            "gold_block",
        );
        if self.floor + 1 == FLOORS {
            self.set(LADDER_X, self.y - 1, 0, EXIT);
            self.set(LADDER_X, self.y, -1, "end_rod");
            self.set(LADDER_X, self.y, 1, "end_rod");
        }
    }
    fn antechamber(&mut self) -> Rect {
        let ante = Rect::around([-LADDER_X, 0], 10, 11);
        self.room(ante, 2, self.top);
        if self.area.intersects(ante) {
            self.refuge(-LADDER_X, 0, true);
            if self.floor == 0 {
                self.set(-LADDER_X + 3, self.y - 1, 0, ENTRY);
            }
        }
        ante
    }
    fn core_room(&mut self, room: Room, [x, z]: [i32; 2], radius: i32, entry_hall: bool) {
        let rect = Rect::around([x, z], radius, radius);
        if room == Room::Boss {
            self.arena();
            return;
        }
        if !self.area.intersects(rect) {
            return;
        }
        self.room(rect, 3, self.top);
        match room {
            Room::Refuge => self.refuge(x, z, false),
            Room::Nest => self.nest(x, z),
            Room::Crossing => self.crossing(x, z, radius),
            Room::Cache | Room::Hall => {
                for dx in [-8, 8] {
                    for dz in [-8, 8] {
                        self.support(x + dx, z + dz, self.top - self.y);
                        self.light(x + dx + 1, z + dz + 1);
                    }
                }
                if room == Room::Cache {
                    self.fill(
                        Rect::around([x + 4, z + 4], 2, 2),
                        self.y - 1,
                        self.y - 1,
                        self.p.trim,
                    );
                    self.set(x + 4, self.y, z + 3, "potted_poppy");
                } else if !entry_hall {
                    self.support(x - 6, z - 6, 1);
                }
            }
            Room::Boss => unreachable!(),
        }
    }
    fn outer_gallery(&mut self, z: i32) {
        self.room(Rect::around([0, z], 16, 17), 5, self.top);
        for x in [-8, 8] {
            self.support(x, z, self.top - self.y);
            self.light(x, z + 3);
        }
    }
    fn generate(&mut self, site: &Basin) {
        let ante = self.antechamber();
        self.passage(
            Rect::new(
                ante.east - 1,
                -100 - site.plans[self.floor].radius[10] + 1,
                -3,
                3,
            ),
            true,
            false,
        );
        self.room_door(ante, [-LADDER_X, 0], [-100, 0]);
        let plan = &site.plans[self.floor];
        for (i, room) in plan.rooms.iter().enumerate() {
            let [x, z] = layout::node(i);
            let radius = plan.radius[i];
            self.core_room(*room, [x, z], radius, i == 10);
        }
        for &(i, j) in &plan.links {
            let [x, z] = layout::node(i);
            let [a, b] = layout::node(j);
            let ra = plan.radius[i];
            let rb = plan.radius[j];
            let gauntlet = i != 10
                && j != 14
                && plan.rooms[i] != Room::Refuge
                && plan.rooms[j] != Room::Refuge;
            if z == b {
                let (lo, hi) = if x < a {
                    (x + ra - 1, a - rb + 1)
                } else {
                    (a + rb - 1, x - ra + 1)
                };
                self.passage(Rect::new(lo, hi, z - 3, z + 3), true, gauntlet);
            } else {
                let (lo, hi) = if z < b {
                    (z + ra - 1, b - rb + 1)
                } else {
                    (b + rb - 1, z - ra + 1)
                };
                self.passage(Rect::new(x - 3, x + 3, lo, hi), false, gauntlet);
            }
            if plan.rooms[i] == Room::Refuge {
                self.room_door(Rect::around([x, z], ra, ra), [x, z], [a, b]);
            }
            if plan.rooms[j] == Room::Refuge {
                self.room_door(Rect::around([a, b], rb, rb), [a, b], [x, z]);
            }
        }
        for (edge, end) in site.fringe.iter().copied().enumerate() {
            let sign = if edge == 0 { -1 } else { 1 };
            let mut previous = 100 + plan.radius[if edge == 0 { 2 } else { 22 }] - 1;
            for z in (150..=end).step_by(40) {
                let (a, b) = (previous * sign, (z - 16) * sign);
                self.outer_gallery(sign * z);
                self.passage(Rect::new(-3, 3, a.min(b), a.max(b)), false, true);
                previous = z + 16;
            }
        }
        self.vault();
        for f in fixtures(site, self.floor) {
            let [x, z] = site.local(self.floor, f.at[0], f.at[2]);
            self.set(x, f.at[1], z, SEAL);
        }
    }
}

/// The review gallery changes placement and adds inspection entrances. Room
/// masonry, fittings and the six-panel doors are the dungeon's own builders.
pub struct Gallery {
    blocks: Blocks,
    slab: BlockKey,
    walk: BlockKey,
    base: BlockKey,
}
impl Gallery {
    pub fn new(r: &mut dyn Registrar) -> Self {
        Self {
            blocks: Blocks::new(r),
            slab: r.block_key("minecraft:bedrock"),
            walk: r.block_key("minecraft:smooth_quartz"),
            base: r.block_key("minecraft:polished_andesite"),
        }
    }
}
impl ChunkGenerator for Gallery {
    fn build_terrain(&self, c: &mut dyn ChunkAccess) {
        use gallery::{Design, ROOF, WALK};
        let [slab, walk, base] = [self.slab, self.walk, self.base].map(|k| c.state(k));
        let cp = c.pos();
        let (bx, bz) = (cp.x * 16, cp.z * 16);
        let chunk = Rect::new(bx, bx + 15, bz, bz + 15);
        for x in bx..bx + 16 {
            for z in bz..bz + 16 {
                c.set_block([x, 0, z], slab);
                c.set_block(
                    [x, WALK - 1, z],
                    if gallery::aisle(z) { walk } else { base },
                );
            }
        }
        let states = self
            .blocks
            .0
            .iter()
            .map(|(&id, &b)| (id, c.state(b)))
            .collect();
        for e in gallery::exhibits() {
            let [cx, cz] = e.center();
            if !chunk.intersects(Rect::around([cx, cz + 5], 25, 28)) {
                continue;
            }
            let anchor = e.anchor();
            let x1 = (bx - anchor[0]) * Basin::sign(e.floor);
            let x2 = (bx + 15 - anchor[0]) * Basin::sign(e.floor);
            let mut g = Brush {
                c,
                keys: &self.blocks.0,
                states: &states,
                anchor,
                floor: e.floor,
                area: Rect::new(x1.min(x2), x1.max(x2), bz - cz, bz - cz + 15),
                y: WALK,
                top: ROOF,
                p: &PALETTES[e.floor],
            };
            match e.design {
                Design::Antechamber => {
                    let ante = g.antechamber();
                    g.passage(Rect::new(ante.east - 1, ante.east + 5, -3, 3), true, false);
                    g.room_door(ante, [-LADDER_X, 0], [-100, 0]);
                }
                Design::Refuge => {
                    g.core_room(Room::Refuge, [0, 0], 16, false);
                    g.passage(Rect::new(15, 21, -3, 3), true, false);
                    g.room_door(e.design.bounds(), [0, 0], [20, 0]);
                }
                Design::Cache => g.core_room(Room::Cache, [0, 0], 16, false),
                Design::Gauntlet => g.passage(e.design.bounds(), false, true),
                Design::Crossing => g.core_room(Room::Crossing, [0, 0], 16, false),
                Design::Nest => g.core_room(Room::Nest, [0, 0], 16, false),
                Design::GuardHall => g.core_room(Room::Hall, [0, 0], 16, false),
                Design::OuterGallery => g.outer_gallery(0),
                Design::Arena => g.arena(),
                Design::Vault => {
                    g.vault();
                    if e.floor + 1 < FLOORS {
                        g.fill(
                            Rect::around([LADDER_X, 0], 2, 2),
                            WALK - 8,
                            WALK - 8,
                            g.p.floor,
                        );
                        g.column(LADDER_X, -1, WALK - 7, WALK - 1, FRAMES[e.floor + 1]);
                        for y in WALK - 7..WALK {
                            g.state(LADDER_X, y, 0, LADDER, &[("facing", "south")]);
                        }
                    }
                }
            }
            let center = e.design.center();
            let bounds = e.design.bounds();
            g.fill(
                Rect::new(center - 1, center + 1, bounds.south - 1, bounds.south),
                WALK,
                WALK + 2,
                "air",
            );
            g.fill(
                Rect::new(center - 1, center + 1, bounds.south + 1, 30),
                WALK - 1,
                WALK - 1,
                g.p.trim,
            );
            let [x, y, z] = e.sign();
            g.set((x - anchor[0]) * Basin::sign(e.floor), y, z - cz, SEAL);
            for f in e.fixtures() {
                g.set(
                    (f.at[0] - anchor[0]) * Basin::sign(e.floor),
                    f.at[1],
                    f.at[2] - cz,
                    SEAL,
                );
            }
        }
    }
}

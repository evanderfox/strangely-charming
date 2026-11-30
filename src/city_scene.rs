//! Track the actual generated terrain so debris, water and decorations agree.
use mod_api::*;
use std::collections::VecDeque;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cell {
    Air,
    Solid,
    Fixture,
    Waterlogged,
    Water,
    StrangeWater,
    Rosewater,
    Lily,
}

impl Cell {
    fn fluid(self) -> bool {
        matches!(self, Self::Water | Self::StrangeWater | Self::Rosewater)
    }

    fn classify(id: &str) -> Self {
        match id {
            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" => Self::Air,
            "minecraft:water" => Self::Water,
            "strangely_charming:strange_water" => Self::StrangeWater,
            "strangely_charming:rosewater" => Self::Rosewater,
            "minecraft:lily_pad" => Self::Lily,
            "minecraft:lava"
            | "minecraft:iron_bars"
            | "minecraft:iron_chain"
            | "minecraft:cobweb"
            | "minecraft:fire"
            | "minecraft:soul_fire"
            | "minecraft:lantern"
            | "minecraft:ladder"
            | "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:vine"
            | "minecraft:hanging_roots"
            | "minecraft:glow_lichen"
            | "minecraft:leaf_litter"
            | "strangely_charming:red_briar" => Self::Fixture,
            _ if id.ends_with("torch") || id.ends_with("_sapling") => Self::Fixture,
            _ => Self::Solid,
        }
    }
}

pub struct Scene<'a> {
    inner: &'a mut dyn ChunkAccess,
    cells: Vec<Cell>,
    min: i32,
    height: i32,
    bx: i32,
    bz: i32,
    has_water: bool,
}

impl<'a> Scene<'a> {
    pub fn new(inner: &'a mut dyn ChunkAccess) -> Self {
        let min = inner.min_y();
        let height = inner.height();
        let p = inner.pos();
        Self {
            inner,
            cells: vec![Cell::Air; (height * 256) as usize],
            min,
            height,
            bx: p.x * 16,
            bz: p.z * 16,
            has_water: false,
        }
    }

    fn index(&self, [x, y, z]: [i32; 3]) -> Option<usize> {
        ((self.bx..self.bx + 16).contains(&x)
            && (self.bz..self.bz + 16).contains(&z)
            && (self.min..self.min + self.height).contains(&y))
        .then(|| ((y - self.min) * 256 + (z - self.bz) * 16 + x - self.bx) as usize)
    }

    fn pos_at(&self, i: usize) -> [i32; 3] {
        [
            self.bx + (i % 16) as i32,
            self.min + (i / 256) as i32,
            self.bz + (i % 256 / 16) as i32,
        ]
    }

    pub fn solid(&self, p: [i32; 3]) -> bool {
        self.index(p).is_some_and(|i| self.cells[i] == Cell::Solid)
    }

    pub fn air(&self, p: [i32; 3]) -> bool {
        self.index(p).is_some_and(|i| self.cells[i] == Cell::Air)
    }

    pub fn wet(&self, p: [i32; 3]) -> bool {
        self.index(p)
            .is_some_and(|i| self.cells[i].fluid() || self.cells[i] == Cell::Waterlogged)
    }

    pub fn top(&self, x: i32, z: i32) -> Option<i32> {
        (self.min..self.min + self.height)
            .rev()
            .find(|&y| self.solid([x, y, z]))
    }

    /// Keep pieces that reach terrain through their own floors, walls or beams.
    /// Roofs or spans can bear sideways onto a grounded column.
    pub fn prune_city_debris(&mut self, city: &[bool; 256], air: BlockState) {
        let Some(foundation) = self.index([self.bx, 44, self.bz]) else {
            return;
        };
        let mut rooted = vec![false; self.cells.len()];
        let mut pending = VecDeque::new();
        for i in foundation..foundation + 256 {
            if self.cells[i] == Cell::Solid {
                pending.push_back(i);
                rooted[i] = true;
            }
        }
        while let Some(i) = pending.pop_front() {
            let [x, y, z] = self.pos_at(i);
            for [dx, dy, dz] in NEIGHBORS {
                if let Some(j) = self.index([x + dx, y + dy, z + dz])
                    && j >= foundation
                    && !rooted[j]
                    && self.cells[j] == Cell::Solid
                {
                    rooted[j] = true;
                    pending.push_back(j);
                }
            }
        }
        let Some(start) = self.index([self.bx, 80, self.bz]) else {
            return;
        };
        for i in start..self.cells.len() {
            if !city[i % 256] {
                continue;
            }
            let [x, y, z] = self.pos_at(i);
            let removing = match self.cells[i] {
                Cell::Solid => !rooted[i],
                Cell::Fixture | Cell::Waterlogged => NEIGHBORS
                    .iter()
                    .filter_map(|[dx, dy, dz]| self.index([x + dx, y + dy, z + dz]))
                    .all(|j| !rooted[j]),
                _ => false,
            };
            if removing {
                self.set_block([x, y, z], air);
            }
        }
    }

    /// Validate after every terrain and structure pass. A basin can stack its
    /// own fluid, but the bottom source must bear on a real surviving floor.
    pub fn ground_water(&mut self, air: BlockState) {
        if !self.has_water {
            return;
        }
        for i in 0..self.cells.len() {
            let cell = self.cells[i];
            let below = i.checked_sub(256).map_or(Cell::Air, |j| self.cells[j]);
            if (cell.fluid() && !matches!(below, Cell::Solid | Cell::Waterlogged) && below != cell)
                || (cell == Cell::Lily && !below.fluid())
            {
                self.set_block(self.pos_at(i), air);
            }
        }
    }
}

const NEIGHBORS: [[i32; 3]; 6] = [
    [-1, 0, 0],
    [1, 0, 0],
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
];

impl ChunkAccess for Scene<'_> {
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
        self.min
    }
    fn height(&self) -> i32 {
        self.height
    }
    fn state(&self, b: BlockKey) -> BlockState {
        self.inner.state(b)
    }
    fn state_with(&self, b: BlockKey, p: &[(&str, &str)]) -> BlockState {
        self.inner.state_with(b, p)
    }
    fn set_block(&mut self, p: [i32; 3], s: BlockState) -> bool {
        let Some(i) = self.index(p) else {
            return false;
        };
        if !self.inner.set_block(p, s) {
            return false;
        }
        let metadata = self.metadata();
        let mut cell = Cell::classify(metadata.name(s.block()).unwrap_or(""));
        if cell == Cell::Fixture
            && s.property(metadata, "waterlogged").ok().flatten() == Some("true")
        {
            cell = Cell::Waterlogged;
        } else if cell.fluid()
            && s.property(metadata, "level")
                .ok()
                .flatten()
                .is_some_and(|v| v != "0")
        {
            cell = Cell::Fixture;
        }
        self.cells[i] = cell;
        self.has_water |= cell.fluid() || cell == Cell::Lily;
        true
    }
}

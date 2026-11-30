//! The old jigsaw connectors are already aligned in the imported column files.
//! Resolve a piece's palette only in chunks its footprint actually intersects.
use mod_api::{BlockKey, ChunkAccess, Registrar};

pub struct Rooms {
    palette: Vec<(BlockKey, Vec<(&'static str, &'static str)>)>,
    columns: Vec<Column>,
    pub caches: Vec<[i32; 3]>,
}
struct Column {
    x: i32,
    z: i32,
    bottom: i32,
    states: Vec<i16>,
}
impl Rooms {
    pub fn new(r: &mut dyn Registrar, file: &'static str) -> Self {
        let (header, columns) = file.split_once("\n--\n").unwrap();
        let mut palette = Vec::new();
        let mut cache_state = None;
        for entry in header.lines().filter(|l| !l.starts_with('#')) {
            let mut parts = entry.split_whitespace();
            let id = parts.next().unwrap();
            if id.ends_with(":sealed_cache") {
                cache_state = Some(palette.len() as i16);
            }
            palette.push((
                r.block_key(id),
                parts.map(|v| v.split_once('=').unwrap()).collect(),
            ));
        }
        let mut out = Self {
            palette,
            columns: Vec::new(),
            caches: Vec::new(),
        };
        for line in columns.lines() {
            let mut parts = line.split_whitespace().map(|v| v.parse::<i16>().unwrap());
            let (x, z, bottom) = (
                parts.next().unwrap() as i32,
                parts.next().unwrap() as i32,
                parts.next().unwrap() as i32,
            );
            let states: Vec<_> = parts.collect();
            for (dy, &s) in states.iter().enumerate() {
                if Some(s) == cache_state {
                    out.caches.push([x, bottom + dy as i32, z]);
                }
            }
            out.columns.push(Column {
                x,
                z,
                bottom,
                states,
            });
        }
        out
    }
    pub fn place(&self, c: &mut dyn ChunkAccess, [cx, cy, cz]: [i32; 3]) {
        self.place_mapped(c, [cx, cy, cz], &[]);
    }
    pub fn place_mapped(
        &self,
        c: &mut dyn ChunkAccess,
        [cx, cy, cz]: [i32; 3],
        replacements: &[(BlockKey, BlockKey)],
    ) {
        self.place_details(c, [cx, cy, cz], replacements, None);
    }
    pub fn place_tank(
        &self,
        c: &mut dyn ChunkAccess,
        pos: [i32; 3],
        replacements: &[(BlockKey, BlockKey)],
        wood: BlockKey,
    ) {
        self.place_details(c, pos, replacements, Some(wood));
    }
    fn place_details(
        &self,
        c: &mut dyn ChunkAccess,
        [cx, cy, cz]: [i32; 3],
        replacements: &[(BlockKey, BlockKey)],
        tank: Option<BlockKey>,
    ) {
        let bx = c.pos().x * 16;
        let bz = c.pos().z * 16;
        let states: Vec<_> = self
            .palette
            .iter()
            .map(|(key, props)| {
                let key = replacements
                    .iter()
                    .find(|(from, _)| from == key)
                    .map_or(*key, |(_, to)| *to);
                c.state_with(key, props)
            })
            .collect();
        for col in &self.columns {
            let (x, z) = (cx + col.x, cz + col.z);
            if !(bx..bx + 16).contains(&x) || !(bz..bz + 16).contains(&z) {
                continue;
            }
            for (dy, &state) in col.states.iter().enumerate() {
                if state >= 0 {
                    let y = col.bottom + dy as i32;
                    // Original tower: iron legs below3, wooden hoop at4. The rest is tank.
                    let placed = if let Some(wood) = tank
                        && y >= 3
                        && state != 0
                        && state != 1
                        && state != 4
                    {
                        c.state(wood)
                    } else {
                        states[state as usize]
                    };
                    c.set_block([x, cy + y, z], placed);
                }
            }
        }
    }
}

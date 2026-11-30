//! Vanilla-dimension rune circles represented by saved Sunrise structure starts.
use crate::dev_compat::OwnedResourceId as _;
use mod_api::*;
use std::sync::Arc;

const MAX_SUPPORT_DEPTH: i32 = 32;
const END_EXCLUSION: i64 = 1024;
const NETHER_CAP_TOP: i32 = 123;

fn central_end(x: i32, z: i32) -> bool {
    // Check the closest corner of the ring's footprint to the central island.
    let x = (i64::from(x).abs() - 6).max(0);
    let z = (i64::from(z).abs() - 6).max(0);
    x * x + z * z < END_EXCLUSION * END_EXCLUSION
}

fn footing(context: &mut dyn GenerationContext, x: i32, z: i32) -> Option<i32> {
    let biome = context.noise_biome([x.div_euclid(4), 16, z.div_euclid(4)]);
    if biome.namespace() == "minecraft"
        && matches!(biome.path(), "the_end" | "end_highlands" | "end_midlands"
            | "small_end_islands" | "end_barrens")
        && central_end(x, z)
    {
        return None;
    }
    let min = context.min_y();
    let max = context.max_y();
    let columns = std::iter::once((0, 0)).chain(crate::terrain::RING)
        .map(|(dx, dz)| context.noise_column(x + dx, z + dz))
        .collect::<Vec<_>>();
    if context.min_y() == 0 && context.sea_level() == 32
        || biome.namespace() == "minecraft" && matches!(biome.path(),
            "nether_wastes" | "crimson_forest" | "warped_forest" | "soul_sand_valley" | "basalt_deltas")
    {
        // Find a room under the roof, with actual air for the full ring and
        // reachable dry footing in every column. Never use the roof heightmap.
        return (min + 2..=(NETHER_CAP_TOP - 3).min(max - 5)).rev().find(|&y| {
            columns.iter().all(|column| {
                (0..=4).all(|dy| column.get(y + dy) == NoiseBlock::Air)
                    && (1..=6).find_map(|depth| match column.get(y - depth) {
                        NoiseBlock::Air => None,
                        block => Some(block.is_solid()),
                    }) == Some(true)
            }) && columns.iter().any(|column| column.get(y - 1).is_solid())
        });
    }
    // Only examine the topmost noise block. A cave with four air blocks of
    // headroom must never serve as the ground for an Overworld or End circle.
    let mut low = i32::MAX;
    let mut high = i32::MIN;
    for column in columns {
        let surface = (min..max).rev().find(|&y| column.get(y) != NoiseBlock::Air)?;
        if !column.get(surface).is_solid() {
            return None;
        }
        low = low.min(surface);
        high = high.max(surface);
    }
    // Allow uneven hills, while keeping every cap above the upper footing.
    (high - low <= 12 && high + 4 < max).then_some((low + 1).max(high - 2))
}

struct CircleType {
    columns: [BlockKey; 4],
    caps: [BlockKey; 26],
}

#[derive(Debug)]
struct Circle {
    center: [i32; 3],
    first: u8,
    columns: [BlockState; 4],
    caps: Vec<BlockState>,
}

impl CircleType {
    fn piece(&self, metadata: &dyn BlockMetadata, center: [i32; 3], first: u8) -> Option<Circle> {
        let caps = crate::terrain::RING.iter().enumerate().map(|(i, &(x, z))| {
            let key = self.caps[(usize::from(first) + 7 * i) % 26];
            BlockState::of(metadata, key, &[StateConstraint::new(
                "facing", crate::runic_sites::facing(x, z)
            )]).ok()
        }).collect::<Option<Vec<_>>>()?;
        let columns = self.columns.into_iter()
            .map(|key| BlockState::of(metadata, key, &[]))
            .collect::<Result<Vec<_>, _>>().ok()?.try_into().ok()?;
        Some(Circle { center, first, caps, columns })
    }
}

impl StructureType for CircleType {
    fn find_generation_point(&self, context: &mut dyn GenerationContext) -> Option<FoundStructure> {
        if crate::showcase::in_workshop() { return None; }
        let chunk = context.chunk();
        let roll = crate::regions::hash(context.seed(), chunk.x, chunk.z);
        if (roll >> 32) % 100 >= crate::config::game().rune_circle_frequency as u64 {
            return None;
        }
        let [x, z] = [chunk.x * 16 + 7, chunk.z * 16 + 7];
        let y = footing(context, x, z)?;
        let position = [x, y, z];
        let piece = self.piece(context.metadata(), position, (roll % 26) as u8)?;
        Some(FoundStructure { position, pieces: vec![Arc::new(piece)], pool_pieces: Vec::new() })
    }

    fn load_piece(&self, metadata: &dyn BlockMetadata, tag: &Compound) -> Result<Arc<dyn StructurePiece>, StructureError> {
        let load = || {
            let Tag::IntArray(pos) = tag.get(&"center".into())? else { return None; };
            let Tag::Byte(first) = tag.get(&"glyph".into())? else { return None; };
            let first = u8::try_from(*first).ok().filter(|v| *v < 26)?;
            self.piece(metadata, pos.as_slice().try_into().ok()?, first)
        };
        load().map(|piece| Arc::new(piece) as Arc<dyn StructurePiece>)
            .ok_or_else(|| StructureError::new(std::io::Error::other("Invalid rune circle piece")))
    }
}

impl StructurePiece for Circle {
    fn bounding_box(&self) -> BoundingBox {
        let [x, y, z] = self.center;
        BoundingBox::new([x-6, y-MAX_SUPPORT_DEPTH, z-6], [x+6, y+3, z+6])
    }
    fn post_process(&self, context: &mut dyn PieceContext) -> Result<(), StructureError> {
        let [x, y, z] = self.center;
        for (&(dx, dz), cap) in crate::terrain::RING.iter().zip(&self.caps) {
            let mut support = Vec::new();
            for depth in 1..=MAX_SUPPORT_DEPTH {
                let pos = [x + dx, y - depth, z + dz];
                let Some(terrain) = context.block(pos) else { break };
                if context.solid_render(terrain) {
                    for pos in support {
                        context.set_block(pos, self.columns[0]);
                    }
                    break;
                }
                if context.is_air(terrain) {
                    support.push(pos);
                }
            }
            for height in 0..3 {
                let column = crate::ancient_columns::variant(
                    i64::from(self.first), x + dx, y + height, z + dz, height == 0,
                );
                context.set_block([x+dx, y+height, z+dz], self.columns[column]);
            }
            context.set_block([x+dx, y+3, z+dz], *cap);
        }
        Ok(())
    }
    fn add_additional_save_data(&self, tag: &mut Compound) {
        tag.insert("center".into(), Tag::IntArray(self.center.to_vec()));
        tag.insert("glyph".into(), Tag::Byte(self.first as i8));
    }
}

pub fn register(r: &mut dyn Registrar) {
    let columns = crate::ancient_columns::IDS.map(|id| r.block_key(id));
    let caps = std::array::from_fn(|glyph| r.block_key(
        &format!("strangely_charming:runic_capstone_{glyph}")
    ));
    r.register_structure_type("rune_circle", CircleType { columns, caps });
}


/// Resolve a structure locator's chunk position to a surviving, exposed circle.
pub fn arrival(h: &dyn ServerHost, level: LevelRef, at: [i32; 3]) -> Option<[i32; 3]> {
    let [x, z] = [at[0], at[2]].map(|v| v.div_euclid(16) * 16 + 7);
    let nether = level.dimension_id() == "minecraft:the_nether";
    if !level.is_loaded(h, [x, 64, z])
        || level.dimension_id() == "minecraft:the_end" && central_end(x, z)
    {
        return None;
    }
    let (min, height) = level.height(h)?;
    let cols = crate::terrain::RING.map(|(dx, dz)| (x + dx, z + dz));
    let is_cap = |x, y, z| level.block(h, [x, y, z]).is_some_and(|block| {
        crate::experimentation::circle_glyph(&block.id(h).owned_id()).is_some()
    });
    let cap = if nether {
        (min + 4..=NETHER_CAP_TOP).rev().find(|&y| {
            cols.iter().any(|&(x, z)| is_cap(x, y, z))
        })
    } else {
        let mut cap = None;
        let _ = level.visit_surface_heights(h, &cols, Heightmap::WorldSurface, &mut |(x, z), top| {
            // The collision heightmap skips decorative columns and caps.
            // Look through foliage only. A buried circle is still ineligible.
            let exposed = |top: i32| {
                for y in ((top - 12).max(min)..top.min(min + height)).rev() {
                    let block = level.block(h, [x, y, z])?;
                    let id = block.id(h).owned_id();
                    if crate::experimentation::circle_glyph(&id).is_some() {
                        return Some(y);
                    }
                    if !matches!(id.as_str(), "minecraft:air" | "minecraft:cave_air")
                        && crate::dev_compat::block_in_tag(h, block, "minecraft:leaves") != Some(true)
                    {
                        break;
                    }
                }
                None
            };
            if let Some(y) = top.and_then(exposed) {
                cap = Some(cap.map_or(y, |best: i32| best.max(y)));
            }
            std::ops::ControlFlow::Continue(())
        });
        cap
    }?;
    // Arrival is in the plaza or near its edge, near the capstone elevation.
    let mut candidates = (-4_i32..=4).flat_map(|a| (-4_i32..=4).map(move |b| (a, b)))
        .collect::<Vec<_>>();
    candidates.sort_unstable_by_key(|&(a, b)| a * a + b * b);
    let top = (cap + 3).min(min + height - 2).min(if nether { 124 } else { i32::MAX });
    let bottom = (cap - 8).max(min + 1);
    let border = level.world_border(h);
    for (dx, dz) in candidates {
        if border.is_some_and(|[west, north, east, south]| {
            let px = f64::from(x + dx) + 0.5;
            let pz = f64::from(z + dz) + 0.5;
            px <= west || px >= east || pz <= north || pz >= south
        }) {
            continue;
        }
        if let Some(y) = (bottom..=top).rev().find(|&y| {
            crate::rune_landing::safe(h, level, [x + dx, y, z + dz], nether)
        }) {
            return Some([x + dx, y, z + dz]);
        }
    }
    None
}

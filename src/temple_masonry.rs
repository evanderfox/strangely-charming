use mod_api::{BlockKey, BlockState, ChunkAccess, Registrar};

pub struct MasonryKeys {
    slab: BlockKey,
    stairs: BlockKey,
    debris: BlockKey,
    cinnabar: BlockKey,
}

impl MasonryKeys {
    pub fn new(r: &mut dyn Registrar) -> Self {
        Self {
            slab: r.block_key("strangely_charming:temple_ashlar_slab"),
            stairs: r.block_key("strangely_charming:temple_ashlar_stairs"),
            debris: r.block_key("strangely_charming:temple_ashlar_debris"),
            cinnabar: r.block_key("minecraft:cinnabar_slab"),
        }
    }

    pub fn resolve(&self, chunk: &dyn ChunkAccess) -> Masonry {
        let stairs = |half| {
            ["east", "west", "south", "north"]
                .map(|facing| chunk.state_with(self.stairs, &[("facing", facing), ("half", half)]))
        };
        Masonry {
            upper_stairs: stairs("top"),
            lower_stairs: stairs("bottom"),
            upper_slab: chunk.state_with(self.slab, &[("type", "top")]),
            lower_slab: chunk.state_with(self.slab, &[("type", "bottom")]),
            debris: chunk.state(self.debris),
            cinnabar: chunk.state_with(self.cinnabar, &[("type", "bottom")]),
        }
    }
}

pub struct Masonry {
    upper_stairs: [BlockState; 4],
    lower_stairs: [BlockState; 4],
    pub upper_slab: BlockState,
    pub lower_slab: BlockState,
    debris: BlockState,
    cinnabar: BlockState,
}

impl Masonry {
    /// Fill the low half next to the pier and bevel toward the opening.
    pub fn soffit(&self, along_z: bool, offset: i32, stepped: bool) -> BlockState {
        if stepped {
            self.upper_stairs[2 * usize::from(along_z) + usize::from(offset < 0)]
        } else {
            self.upper_slab
        }
    }

    /// The upper face steps up toward the crown, the reverse of the soffit.
    pub fn coping(&self, offset: i32, stepped: bool) -> BlockState {
        if stepped {
            self.lower_stairs[usize::from(offset > 0)]
        } else {
            self.lower_slab
        }
    }

    pub fn fallen_stone(&self, grain: u64) -> BlockState {
        if grain % 12 < 2 {
            self.cinnabar
        } else {
            self.debris
        }
    }
}

pub fn arch_rise(radius: i32, offset: i32) -> i32 {
    f64::from((radius * radius - offset * offset).max(0))
        .sqrt()
        .ceil() as i32
}

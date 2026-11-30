use mod_api::*;

struct Canvas([BlockKey; 3]);

pub fn register(r: &mut dyn Registrar) {
    let blocks = [
        "minecraft:smooth_stone",
        "minecraft:polished_andesite",
        "minecraft:bedrock",
    ]
    .map(|id| r.block_key(id));
    r.register_chunk_generator("canvas", Canvas(blocks));
    let materials=["stone","stone_bricks","cracked_bricks","deepslate_bricks","polished_deepslate","tuff_bricks","bricks","mud_bricks","sandstone","quartz","temple_ashlar","cracked_ashlar","yellow_terracotta"];
    let plain=["minecraft:stone","minecraft:stone_bricks","minecraft:cracked_stone_bricks","minecraft:deepslate_bricks","minecraft:polished_deepslate","minecraft:tuff_bricks","minecraft:bricks","minecraft:mud_bricks","minecraft:sandstone","minecraft:quartz_block","strangely_charming:temple_ashlar_bricks","strangely_charming:temple_ashlar_cracked","minecraft:yellow_terracotta"].map(|s|r.block_key(s));
    let carved=materials.iter().flat_map(|name|(0..26).map(move |n|format!("strangely_charming:rune_study_carved_{name}_{n}"))).map(|id|r.block_key(&id)).collect();
    let vanilla=materials.iter().flat_map(|name|(0..26).map(move |n|format!("strangely_charming:rune_study_sga_{name}_{n}"))).map(|id|r.block_key(&id)).collect();
    let glyphs=materials.iter().flat_map(|name|(0..26).map(move |n|format!("strangely_charming:rune_study_{name}_{n}"))).map(|id|r.block_key(&id)).collect();
    r.register_chunk_generator("rune_studio",RuneStudio{floor:Canvas(blocks),plain,glyphs,vanilla,carved});
    r.register_dimension("rune_studio",DimensionSettings{min_y:0,height:256,logical_height:256,generator:"strangely_charming:rune_studio".into(),biome:"minecraft:plains".into(),has_fixed_time:true,day_cycle:"none".into(),ambient_light:0.4,sky_light_level:15.,..Default::default()});
    r.register_dimension(
        "building_canvas",
        DimensionSettings {
            min_y: 0,
            height: 256,
            logical_height: 256,
            generator: "strangely_charming:canvas".into(),
            biome: "minecraft:plains".into(),
            ..Default::default()
        },
    );
}

impl ChunkGenerator for Canvas {
    fn build_terrain(&self, c: &mut dyn ChunkAccess) {
        let [stone, grid, bedrock] = self.0.map(|b| c.state(b));
        let (bx, bz) = (c.pos().x * 16, c.pos().z * 16);
        for x in bx..bx + 16 {
            for z in bz..bz + 16 {
                c.set_block([x, 0, z], bedrock);
                for y in 1..64 {
                    c.set_block([x, y, z], stone);
                }
                c.set_block([x, 64, z], if x == bx || z == bz { grid } else { stone });
            }
        }
    }
}

struct RuneStudio {floor:Canvas,plain:[BlockKey;13],glyphs:Vec<BlockKey>,vanilla:Vec<BlockKey>,carved:Vec<BlockKey>}
impl ChunkGenerator for RuneStudio {
    fn build_terrain(&self,c:&mut dyn ChunkAccess) {
        self.floor.build_terrain(c);
        // Thirteen material rows, alphabetic columns. Separate uncarved controls.
        for row in 0..13 {
            let y=65+row as i32;
            for x in [-50,-49] {c.set_block([x,y,18],c.state(self.plain[row]));}
            for glyph in 0..26 {c.set_block([glyph as i32+17,y,18],c.state(self.glyphs[row*26+glyph]));
                c.set_block([glyph as i32-13,y,18],c.state(self.vanilla[row*26+glyph]));
                c.set_block([glyph as i32-43,y,18],c.state(self.carved[row*26+glyph]));}
        }
    }
}

struct RuneInk;
impl BlockTintSource for RuneInk {
    fn color(&self,state:&BlockState,m:&dyn BlockMetadata)->u32{
        if m.name(state.block()).is_ok_and(|s|s.contains("_carved_") || s.starts_with("strangely_charming:runestone_")){0xff777777}else{0xff3c3023}
    }
}
pub fn tints(e:&mut RegisterBlockTintSourcesEvent<'_>) {
    let materials=["stone","stone_bricks","cracked_bricks","deepslate_bricks","polished_deepslate","tuff_bricks","bricks","mud_bricks","sandstone","quartz","temple_ashlar","cracked_ashlar","yellow_terracotta"];
    let mut ids: Vec<String>=materials.iter().flat_map(|m|["sga","carved"].into_iter().flat_map(move |style|(0..26).map(move |n|format!("strangely_charming:rune_study_{style}_{m}_{n}")))).collect();
    ids.extend(["ashlar","calcite","terracotta","tuff","stone","amethyst"].into_iter().flat_map(|m|(0..26).map(move |n|format!("strangely_charming:runestone_{m}_{n}"))));
    e.sources.register(vec![TintLayer::Source(std::sync::Arc::new(RuneInk))],ids);
}

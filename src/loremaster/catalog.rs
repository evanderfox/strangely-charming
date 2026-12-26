#[derive(Clone, Copy)]
pub enum Goal {
    Action(&'static str, u32),
    Delivery(&'static str, u32),
    Possession(&'static str, u32),
}

pub struct QuestDef {
    pub id: &'static str,
    pub pool: &'static str,
    pub rank: u8,
    pub name: &'static str,
    pub objective: &'static str,
    pub goals: &'static [Goal],
    pub rewards: &'static [(&'static str, u32)],
}

macro_rules! quest {
    ($id:literal, $pool:literal, $rank:literal, $name:literal, $ask:literal,
     [$($goal:expr),+], $coins:literal $(, $item:literal => $amount:literal)*) => {
        QuestDef {
            id: $id, pool: $pool, rank: $rank, name: $name, objective: $ask,
            goals: &[$($goal),+],
            rewards: &[("minecraft:emerald", $coins), $(($item, $amount)),*],
        }
    };
}
use Goal::{Action as A, Delivery as D, Possession as P};

pub static QUESTS: &[QuestDef] = &[
    quest!("bed_before_dark", "novice", 1, "A Bed Before Dark", "have a bed of any color in your inventory.",
        [P("quest:any_bed", 1)], 2, "minecraft:torch" => 8),
    quest!("a_light_at_hand", "novice", 1, "A Light at Hand", "have 8 ordinary torches in your inventory.",
        [P("minecraft:torch", 8)], 2, "minecraft:charcoal" => 4),
    quest!("bread_for_the_road", "novice", 1, "From Field to Table", "craft a composter and bake 2 loaves of bread.",
        [A("craft:minecraft:composter", 1), A("craft:minecraft:bread", 2)], 2, "minecraft:apple" => 2),
    quest!("river_rations", "apprentice", 2, "River Rations", "catch 4 fish with a fishing rod. Cod and salmon both count toward the total.",
        [A("fish", 4)], 3, "minecraft:smoker" => 1),
    quest!("spring_lambs", "apprentice", 2, "Spring Lambs", "feed pairs of adult sheep wheat and breed 2 lambs.",
        [A("breed_sheep", 2)], 3, "minecraft:white_wool" => 6),
    quest!("first_firing", "apprentice", 2, "First Firing", "take 8 iron ingots yourself from the output slot of a furnace or blast furnace.",
        [A("iron_furnace", 8)], 3, "minecraft:shield" => 1),
    quest!("night_watch", "apprentice", 2, "The Night Watch", "deal the killing blow to one Zombie, one Skeleton, and one Spider.",
        [A("kill:minecraft:zombie", 1), A("kill:minecraft:skeleton", 1), A("kill:minecraft:spider", 1)], 4, "minecraft:arrow" => 12),
    quest!("surveyors_duplicate", "journeyman", 3, "A Surveyor’s Duplicate", "record a new location in your Gazetteer, then use Copy to Paper on that same entry.",
        [A("copy_new_record", 1)], 5, "minecraft:compass" => 1, "minecraft:paper" => 4),
    quest!("safer_throw", "journeyman", 3, "A Safer Throw", "craft 2 Rune Pearls, then throw a Rune Pearl at a rune in an Overworld circle and successfully reach its destination.",
        [A("craft:strangely_charming:rune_pearl", 2), A("pearl_overworld", 1)], 5, "strangely_charming:rune_dust" => 4),
    quest!("name_in_stone", "journeyman", 3, "A Name in Stone", "craft a Rune Chisel and use it to inscribe a glyph you know on a carvable block.",
        [A("craft:strangely_charming:rune_chisel", 1), A("carve", 1)], 5, "strangely_charming:rune_iron" => 2),
    quest!("slime_underfoot", "journeyman", 3, "Slime Underfoot", "use Crystallized Slime while standing in a slime chunk.",
        [A("slime", 1)], 4, "minecraft:slime_ball" => 4),
    quest!("recipe_keeper", "journeyman", 3, "The Recipe Keeper", "bring one Enlightenment Emerald to a Loremaster. Wandering traders sell it.",
        [D("strangely_charming:enlightenment_emerald", 1)], 6, "minecraft:amethyst_block" => 8),
    quest!("twelve_faces", "expert", 4, "Twelve Faces", "light a complete 12-glyph Runic Gateway with flint and steel, then travel through that same gateway.",
        [A("new_portal_trip", 1)], 8, "strangely_charming:rune_dust" => 4),
    quest!("plans_for_another_hand", "expert", 4, "Plans for Another Hand", "scribe a Portal Diagram, then use that same diagram to build the entire gateway frame.",
        [A("own_diagram_built", 1)], 8, "minecraft:amethyst_block" => 8),
    quest!("needle_remembers", "expert", 4, "The Needle Remembers", "bind a compass to a Gazetteer location. Start Point me there from at least 200 blocks away in the same dimension, then follow it to the site.",
        [A("compass_arrival", 1)], 7, "minecraft:map" => 2),
    quest!("proper_quarry_tool", "expert", 4, "A Proper Quarry Tool", "craft a Runebreaker and use a Runebreaker to break 6 fully grown amethyst clusters that drop items.",
        [A("craft:strangely_charming:runebreaker", 1), A("cluster", 6)], 8, "strangely_charming:rune_iron" => 2),
    quest!("second_line", "expert", 4, "The Second Line", "learn 2 new glyphs. If fewer than 2 are unknown when you accept, learn the remaining glyphs and make up the difference by carving distinct glyphs on different materials.",
        [A("research_or_carve", 2)], 8, "strangely_charming:rune_pearl" => 4),
    quest!("round_trip", "master", 5, "The Round Trip", "use a Runic Gateway to travel from the Overworld to the Nether, then use a Runic Gateway to return to the Overworld.",
        [A("portal_to_nether", 1), A("portal_from_nether", 1)], 10, "minecraft:obsidian" => 8),
    quest!("roads_older_than_maps", "master", 5, "Roads Older Than Maps", "make successful pearl trips from 3 different Overworld rune circles. Each trip must land at a different destination.",
        [A("different_circle", 3)], 10, "strangely_charming:rune_pearl" => 4),
    quest!("borrowed_experience", "master", 5, "Borrowed Experience", "sneak-use a Totem of Experience to store at least 100 XP points, then use that same totem without sneaking to release at least 100 XP points.",
        [A("xp_banked", 100), A("xp_released", 100)], 10, "minecraft:experience_bottle" => 4),
    quest!("notes_from_the_rim", "master", 5, "Notes from the Rim", "create two Gazetteer entries in the End, one in End Highlands and one in End Midlands.",
        [A("record:minecraft:end_highlands", 1), A("record:minecraft:end_midlands", 1)], 11, "potion/slow_falling" => 2),
    quest!("stone_archive", "master", 5, "The Stone Archive", "at one site, carve 4 distinct glyphs on 4 different materials within 16 blocks of the first carving. Then record the site nearby in your Gazetteer.",
        [A("archive_carving", 4), A("archive_record", 1)], 12, "strangely_charming:return_ruby" => 1),
    quest!(
        "rune_research",
        "master",
        5,
        "Rune Research",
        "bring 12 books and 2 pieces of Rune Iron to a Loremaster to learn one unknown glyph.",
        [
            D("minecraft:book", 12),
            D("strangely_charming:rune_iron", 2)
        ],
        0
    ),
    quest!("bell_at_daybreak", "overworld", 1, "A Bell at Daybreak", "right-click a bell to ring it yourself.",
        [A("ring_bell", 1)], 2, "minecraft:bread" => 4),
    quest!("three_coats_of_wool", "overworld", 1, "Three Coats of Wool", "use shears on sheep of 3 different wool colors.",
        [A("shear_color", 3)], 3, "minecraft:lead" => 2),
    quest!("seed_ledger", "overworld", 1, "Seed Ledger", "bring 4 carrots, 4 potatoes, and 4 beetroot seeds to a Loremaster.",
        [D("minecraft:carrot", 4), D("minecraft:potato", 4), D("minecraft:beetroot_seeds", 4)], 4, "minecraft:bone_meal" => 8),
    quest!("light_for_the_road", "overworld", 1, "A Light for the Road", "craft a campfire and bring 6 charcoal to a Loremaster.",
        [A("craft:minecraft:campfire", 1), D("minecraft:charcoal", 6)], 3, "minecraft:torch" => 12),
    quest!("wrecks_last_map", "overworld", 2, "The Wreck’s Last Map", "carry a buried treasure map and open the unopened buried treasure chest marked by its red X. Look for a map in a shipwreck.",
        [A("mapped_treasure", 1)], 4, "minecraft:spyglass" => 1),
    quest!("shape_beneath_the_sand", "overworld", 2, "A Shape Beneath the Sand", "use a brush on suspicious sand or gravel to uncover a pottery sherd, then bring a sherd of that same design to a Loremaster.",
        [A("brush_sherd", 1), D("quest:sherd", 1)], 4, "minecraft:decorated_pot" => 1),
    quest!("written_record", "overworld", 2, "A Written Record", "write and sign a Book and Quill, then bring that signed book to a Loremaster.",
        [A("sign_book", 1), D("quest:book", 1)], 3, "minecraft:bookshelf" => 2),
    quest!("window_of_ones_own", "overworld", 2, "A Window of One’s Own", "craft stained glass blocks, then turn them into matching panes. Do this in 2 different colors.",
        [A("glass_pair", 2)], 4, "minecraft:glass" => 16),
    quest!("lamps_below", "overworld", 3, "The Lamps Below", "open 2 different chest minecarts with generated loot in abandoned mineshafts.",
        [A("mineshaft_cart", 2)], 5, "minecraft:rail" => 16, "minecraft:powered_rail" => 4),
    quest!("names_in_the_library", "overworld", 3, "Names in the Library", "open a loot chest in a stronghold library.",
        [A("library_chest", 1)], 6, "minecraft:bookshelf" => 6, "strangely_charming:rune_dust" => 4),
    quest!("soundings", "overworld", 3, "Soundings", "create two Gazetteer entries in the Overworld, one in Warm Ocean and one in Deep Ocean.",
        [A("record:minecraft:warm_ocean", 1), A("record:minecraft:deep_ocean", 1)], 5, "potion/water_breathing" => 2),
    quest!("smoke_before_honey", "overworld", 3, "Smoke Before Honey", "use a glass bottle on a full bee nest or beehive with a lit campfire beneath it. Craft 4 candles of any color.",
        [A("smoked_honey", 1), A("craft:minecraft:candle", 4)], 6, "minecraft:honeycomb" => 8),
    quest!("quiet_city", "overworld_deep", 4, "The Quiet City", "open a loot chest in an Ancient City and bring an echo shard to a Loremaster.",
        [A("ancient_city_chest", 1), D("minecraft:echo_shard", 1)], 8, "book/swift_sneak/1" => 1),
    quest!("trial_by_key", "overworld_deep", 4, "Trial by Key", "use a regular Trial Key to unlock a regular vault in a Trial Chamber.",
        [A("trial_key", 1)], 7, "strangely_charming:rune_pearl" => 4),
    quest!("three_under_the_banner", "overworld_deep", 4, "Three Under the Banner", "deal the killing blow to one Pillager, one Vindicator, and one Evoker.",
        [A("kill:minecraft:pillager", 1), A("kill:minecraft:vindicator", 1), A("kill:minecraft:evoker", 1)], 8, "book/protection/3" => 1),
    quest!("trial_by_omen", "overworld_deep", 5, "Trial by Omen", "use an Ominous Trial Key to unlock an ominous vault in a Trial Chamber.",
        [A("ominous_trial_key", 1)], 10, "minecraft:diamond" => 2, "strangely_charming:rune_dust" => 4),
    quest!("elder_court", "overworld_deep", 5, "The Elder Court", "deal the killing blow to an Elder Guardian.",
        [A("kill:minecraft:elder_guardian", 1)], 10, "book/respiration/3" => 1, "minecraft:prismarine_shard" => 12),
    quest!("breath_in_a_bottle", "overworld_deep", 5, "Breath in a Bottle", "bring 3 bottles of Dragon’s Breath to a Loremaster.",
        [D("minecraft:dragon_breath", 3)], 10, "potion/long_slow_falling" => 2),
    quest!("outer_isle_almanac", "overworld_deep", 5, "The Outer Isle Almanac", "open an unopened End City loot chest, then record a Gazetteer entry within 64 blocks of it.",
        [A("end_city_chest", 1), A("end_city_record", 1)], 10, "strangely_charming:totem_of_experience" => 1),

    quest!("red_apothecary", "briar_fields", 3, "The Red Apothecary", "eat Red Fruit in Briar Fields, then wash off Stinky in water.",
        [A("red_fruit", 1), A("wash_stinky", 1)], 6, "strangely_charming:temple_ashlar_bricks" => 16),
    quest!("whitewood_on_the_wastes", "moonhollow", 3, "Whitewood on the Wastes", "record a generated quartz tree in Moonhollow.",
        [A("dead_oak_record", 1)], 6, "strangely_charming:calcite_bricks" => 16),
    quest!("road_through_the_ash", "moonhollow", 3, "A Road Through the Ash", "walk at least 300 blocks in Moonhollow and reach Moonhollow Manor.",
        [A("moonhollow_walk", 300), A("reach_castle", 1)], 6, "book/soul_speed/1" => 1),
    quest!("sand_for_glass", "thunderwaste", 3, "Sand for Glass", "smelt 8 Olivine Sand and collect the glass in Thunderwaste.",
        [A("olivine_furnace", 8)], 6, "minecraft:yellow_terracotta" => 16),
    quest!("shelter_in_a_dry_storm", "thunderwaste", 3, "Shelter in a Dry Storm", "gain Static outside, then lose it by finding cover while still armored.",
        [A("gain_static", 1), A("ground_static", 1)], 6, "minecraft:lightning_rod" => 2, "minecraft:copper_lantern" => 2),
    quest!("high_road", "thunderwaste", 5, "The High Road", "use a Rune Pearl at a hoodoo-top circle and record the landing.",
        [A("hoodoo_pearl", 1), A("hoodoo_landing", 1)], 10, "strangely_charming:rune_pearl" => 6, "minecraft:spyglass" => 1),
    quest!("streets_after_the_fall", "blighted_city", 3, "Streets After the Fall", "record 2 different stages of ruin in the Gazetteer.",
        [A("different_ruin", 2)], 6, "strangely_charming:asphalt" => 16, "strangely_charming:painted_asphalt" => 4),
    quest!("second_manhole", "blighted_city", 4, "The Second Manhole", "enter a manhole, cross a sewer reservoir, and surface from a different manhole.",
        [A("sewer_entry", 1), A("cross_reservoir", 1), A("sewer_exit", 1)], 9, "book/depth_strider/2" => 1),
    quest!("lamp_in_the_wreckage", "blighted_city", 5, "A Lamp in the Wreckage", "place a sculk sensor beside a redstone lamp in Blighted City and light it with your movement.",
        [A("sculk_lamp", 1)], 11, "minecraft:calibrated_sculk_sensor" => 1, "minecraft:crafter" => 1),
    quest!("two_pools_in_the_mist", "roseveil", 3, "Two Pools in the Mist", "Stand beside a spring and click the Gazetteer feather to save your location. Repeat at a different spring before leaving Roseveil.",
        [A("different_pond", 2)], 6, "strangely_charming:rune_iron" => 4, "strangely_charming:rune_pearl" => 2),
];

pub static LEGACY: &[QuestDef] = &[
    quest!(
        "wheat",
        "",
        1,
        "Wheat Quest",
        "deliver 12 wheat.",
        [D("minecraft:wheat", 12)],
        3
    ),
    quest!(
        "bread",
        "",
        2,
        "Bread Quest",
        "bake 8 loaves of bread.",
        [A("craft:minecraft:bread", 8)],
        5
    ),
    quest!(
        "coal",
        "",
        3,
        "Coal Quest",
        "mine 12 coal ore.",
        [A("mine_coal", 12)],
        8
    ),
    quest!(
        "zombies",
        "",
        4,
        "Zombies Quest",
        "defeat 5 zombies.",
        [A("legacy_zombie", 5)],
        10
    ),
    quest!(
        "books",
        "",
        5,
        "Books Quest",
        "deliver 16 books.",
        [D("minecraft:book", 16)],
        12
    ),
    quest!(
        "insight_books",
        "",
        5,
        "Rune Research",
        "deliver 16 books to learn a glyph.",
        [D("minecraft:book", 16)],
        0
    ),
];

pub fn definition(id: &str) -> Option<&'static QuestDef> {
    QUESTS.iter().chain(LEGACY).find(|q| q.id == id)
}

pub fn eligible_on_stock(id: &str) -> bool {
    !matches!(
        id,
        "water_that_falls"
            | "under_the_standing_stones"
            | "empty_pulpit"
            | "camp_under_stone"
            | "pink_bath"
            | "face_in_the_fog"
            | "fountain_out"
    )
}

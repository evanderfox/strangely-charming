//! Additive native loot hook: honors data packs and other mods' existing pools.
use mod_api::*;

pub const MINESHAFT: &str = "minecraft:chests/abandoned_mineshaft";

pub fn extend(e: &mut LootTableLoadEvent<'_>) {
    let discovery_chest = matches!(
        e.id,
        "minecraft:chests/simple_dungeon" | "minecraft:chests/ancient_city" | "minecraft:chests/ruined_portal"
    );
    if !discovery_chest && !matches!(
        e.id,
        MINESHAFT
            | "minecraft:chests/stronghold_corridor"
            | "minecraft:chests/stronghold_crossing"
            | "minecraft:chests/stronghold_library"
            | "minecraft:chests/trial_chambers/reward"
            | "minecraft:chests/trial_chambers/reward_ominous"
    ) {
        return;
    }
    append_counted_pool(
        e,
        "minecraft:item",
        "name",
        "strangely_charming:rune_dust",
        0.25,
        Some((2, 4)),
    );
    if discovery_chest {
        append_counted_pool(
            e, "minecraft:item", "name", "strangely_charming:rune_dust_block", 0.01, None,
        );
    }
}

pub fn end_city_moonstone(e: &mut LootTableLoadEvent<'_>) {
    if e.id == "minecraft:chests/end_city_treasure" {
        append_counted_pool(
            e,
            "minecraft:loot_table",
            "value",
            "strangely_charming:chests/end_city_moonstone",
            0.20,
            Some((2, 4)),
        );
    }
}

fn append_counted_pool(
    e: &mut LootTableLoadEvent<'_>,
    entry_type: &str,
    entry_key: &str,
    entry_id: &str,
    chance: f64,
    count_range: Option<(i32, i32)>,
) {
    // Infer the SDK's JSON value type, avoiding a second serde ABI across the API.
    let mut pool = e.table.clone();
    let Some(map) = pool.as_object_mut() else {
        return;
    };
    map.clear();
    let mut entry = pool.clone();
    entry["type"] = entry_type.into();
    entry[entry_key] = entry_id.into();
    if let Some((min, max)) = count_range {
        let mut range = pool.clone();
        range["type"] = "minecraft:uniform".into();
        range["min"] = min.into();
        range["max"] = max.into();
        let mut count = pool.clone();
        count["type"] = "minecraft:set_count".into();
        count["count"] = range;
        entry["modifier"] = vec![count].into();
    }
    let mut condition = pool.clone();
    condition["type"] = "minecraft:random_chance".into();
    condition["chance"] = chance.into();
    pool["rolls"] = 1.into();
    pool["condition"] = condition;
    pool["entries"] = vec![entry].into();
    if e.table["pools"].is_null() {
        e.table["pools"] = vec![pool].into();
    } else if let Some(pools) = e.table["pools"].as_array_mut() {
        pools.push(pool);
    }
}

type Drop = (&'static str, u32, u32, u64);
const REGIONAL: [&[Drop]; 5] = [
    &[
        ("minecraft:water_bucket", 1, 1, 15_00),
        ("strangely_charming:red_mud", 4, 30, 25_00),
        ("strangely_charming:red_briar_seeds", 2, 10, 22_00),
        ("strangely_charming:temple_ashlar_bricks", 4, 16, 22_00),
        ("strangely_charming:woodcutter", 1, 1, 12_00),
        ("minecraft:fire_charge", 6, 12, 18_00),
        ("minecraft:firework_rocket", 4, 20, 18_00),
        ("strangely_charming:red_fruit", 3, 8, 22_00),
        ("minecraft:elytra", 1, 1, 40),
    ],
    &[
        ("minecraft:echo_shard", 1, 1, 18_00),
        ("minecraft:enchanted_book", 1, 1, 10_000 * 10 / 89),
        ("minecraft:netherite_scrap", 1, 1, 15_00),
        ("minecraft:splash_potion", 1, 2, 20_00),
        ("strangely_charming:calcite_bricks", 4, 20, 25_00),
        ("minecraft:dried_ghast", 1, 1, 14_00),
        ("minecraft:ghast_tear", 1, 2, 22_00),
    ],
    &[
        ("minecraft:diamond_spear", 1, 1, 3_00),
        ("minecraft:wolf_armor", 1, 1, 3_00),
        ("minecraft:copper_lantern", 2, 3, 20_00),
        ("minecraft:yellow_terracotta", 8, 64, 24_00),
        ("minecraft:copper_chain", 4, 12, 24_00),
        ("minecraft:lightning_rod", 1, 2, 18_00),
        ("strangely_charming:olivine_sand", 4, 32, 25_00),
        ("minecraft:pumpkin_pie", 1, 1, 18_00),
        ("minecraft:spyglass", 1, 1, 18_00),
        ("minecraft:tnt", 1, 2, 17_00),
        ("minecraft:sniffer_egg", 1, 1, 40),
    ],
    &[
        ("strangely_charming:asphalt", 8, 64, 25_00),
        ("strangely_charming:painted_asphalt", 2, 15, 20_00),
        ("strangely_charming:rubble", 1, 2, 14_00),
        ("strangely_charming:burning_rubble", 1, 2, 14_00),
        ("minecraft:sculk", 2, 10, 24_00),
        ("minecraft:sculk_sensor", 1, 2, 20_00),
        ("minecraft:echo_shard", 1, 1, 18_00),
        ("minecraft:calibrated_sculk_sensor", 1, 1, 15_00),
        ("minecraft:crafter", 1, 1, 14_00),
        ("minecraft:conduit", 1, 1, 40),
        ("minecraft:splash_potion", 1, 1, 20_00),
        ("minecraft:golden_apple", 1, 1, 18_00),
    ],
    &[
        ("minecraft:water_bucket", 1, 1, 16_00),
        ("minecraft:compass", 1, 1, 19_00),
        ("strangely_charming:kiln", 1, 1, 12_00),
        ("minecraft:splash_potion", 1, 1, 22_00),
        ("minecraft:milk_bucket", 1, 1, 18_00),
        ("strangely_charming:red_fruit", 1, 1, 18_00),
        ("minecraft:potion", 1, 1, 18_00),
        ("minecraft:dragon_breath", 1, 1, 14_00),
        ("minecraft:dragon_egg", 1, 1, 40),
    ],
];

const BANNERS: &[&str] = &[
    "minecraft:creeper_banner_pattern", "minecraft:skull_banner_pattern",
    "minecraft:flower_banner_pattern", "minecraft:mojang_banner_pattern",
    "minecraft:globe_banner_pattern", "minecraft:piglin_banner_pattern",
    "minecraft:flow_banner_pattern", "minecraft:guster_banner_pattern",
    "minecraft:field_masoned_banner_pattern", "minecraft:bordure_indented_banner_pattern",
];

static KEYS: std::sync::OnceLock<std::collections::BTreeMap<&str, ItemKey>> =
    std::sync::OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    KEYS.get_or_init(|| {
        REGIONAL.iter().flat_map(|rows| rows.iter()).map(|row| row.0)
            .chain(BANNERS.iter().copied())
            .chain(["strangely_charming:runebreaker", "minecraft:bow"])
            .map(|id| (id, r.item_key(id))).collect()
    });
}

pub fn regional(biome: usize, seed: u64, drops: &mut Vec<ItemStack>) {
    let Some(keys) = KEYS.get() else { return };
    for (i, &(id, low, high, chance)) in REGIONAL[biome].iter().enumerate() {
        let roll = crate::regions::hash(seed as i64, biome as i32, i as i32);
        if roll % 10_000 >= chance {
            continue;
        }
        let count = low + ((roll >> 24) as u32) % (high - low + 1);
        let Some(mut item) = ItemStack::new(keys[id], if id == "minecraft:splash_potion" { 1 } else { count }) else {
            continue;
        };
        let potion = match (biome, id) {
            (1, "minecraft:splash_potion") => Some("minecraft:harming"),
            (3, "minecraft:splash_potion") => Some("minecraft:weakness"),
            (4, "minecraft:splash_potion") => Some("minecraft:healing"),
            (4, "minecraft:potion") => Some("minecraft:invisibility"),
            _ => None,
        };
        let component = if let Some(potion) = potion {
            Some(("minecraft:potion_contents", [("potion".into(), Tag::String(potion.into()))].into()))
        } else if id == "minecraft:firework_rocket" {
            Some(("minecraft:fireworks", [("flight_duration".into(), Tag::Byte(3))].into()))
        } else if id == "minecraft:enchanted_book" {
            Some(("minecraft:stored_enchantments", [("minecraft:soul_speed".into(), Tag::Int(1 + ((roll >> 38) % 3) as i32))].into()))
        } else {
            None
        };
        if let Some((key, value)) = component
            && item.apply_components(&[(key.into(), Tag::Compound(value))].into()).is_err()
        {
            continue;
        }
        if id == "minecraft:splash_potion" {
            drops.extend(std::iter::repeat_n(item, count as usize));
        } else {
            drops.push(item);
        }
    }
    let roll = crate::regions::hash(seed as i64, 7919, 2017);
    if biome == 1 && roll % 100 < 3 {
        drops.push(ItemStack::of(keys[BANNERS[((roll >> 32) as usize) % BANNERS.len()]]));
    }
}

pub fn exploration_table(biome: usize) -> String {
    format!("strangely_charming:chests/outerlands/{}_exploration", crate::regions::NAMES[biome])
}

pub fn boss_table(biome: usize) -> String {
    format!("strangely_charming:chests/outerlands/{}_boss", crate::regions::NAMES[biome])
}

pub fn loot_biome(table: &str) -> Option<usize> {
    let name = table.strip_prefix("strangely_charming:chests/")?;
    if let Some(zone) = name.strip_prefix("outerlands/")
        .and_then(|id| id.strip_suffix("_exploration").or_else(|| id.strip_suffix("_boss")))
    {
        return crate::regions::NAMES.iter().position(|name| *name == zone);
    }
    match name {
        "overgrown_vault" | "buried_chambers" => Some(0),
        "castle_cache" | "castle_treasure" => Some(1),
        "kobold_den" | "mine_cache" => Some(2),
        "sewer_cache" => Some(3),
        _ if name.starts_with("misty_") => Some(4),
        _ => None,
    }
}

fn enchanted_item(
    keys: &std::collections::BTreeMap<&str, ItemKey>,
    id: &str,
    title: Option<&str>,
    enchantments: impl IntoIterator<Item = (&'static str, i32)>,
) -> Option<ItemStack> {
    let mut stack = ItemStack::of(*keys.get(id)?);
    let levels = enchantments.into_iter().map(|(key, rank)| (key.into(), Tag::Int(rank))).collect();
    let mut components: Compound = [("minecraft:enchantments".into(), Tag::Compound(levels))].into();
    if let Some(name) = title {
        components.insert("minecraft:custom_name".into(), crate::writing_desk::literal_title(name, Some("dark_purple")));
    }
    stack.apply_components(&components).ok()?;
    Some(stack)
}

pub fn premium(biome: usize, seed: u64, boss: bool) -> Vec<ItemStack> {
    let mut drops = Vec::new();
    let book_odds = [400, 1400, 1400, 0, 350][biome];
    let scale = if boss { 3 } else { 1 };
    let roll = crate::regions::hash(seed as i64, 0x5343, 1);
    if roll % 10_000 < book_odds * scale
        && let Some(book) = crate::enchantments::book(biome, roll)
    {
        drops.push(book);
    }
    let Some(keys) = KEYS.get() else { return drops };
    let tool = crate::regions::hash(seed as i64, 0x5343, 2);
    if tool % 10_000 < 250 * scale
        && let Some(stack) = enchanted_item(keys, "strangely_charming:runebreaker", None, [
            ("minecraft:efficiency", 3 + ((tool >> 32) % 3) as i32),
            ("minecraft:unbreaking", 2 + ((tool >> 39) % 2) as i32),
        ])
    {
        drops.push(stack);
    }
    if biome == 2 && crate::regions::hash(seed as i64, 0x5343, 3) % 10_000 < 300 * scale
        && let Some(stack) = enchanted_item(keys, "minecraft:bow", Some("Eldritch Bow"),
            crate::enchantments::ELDRITCH.map(|id| (id, 1)))
    {
        drops.push(stack);
    }
    drops
}

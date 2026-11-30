//! Surface the mod's items alongside their vanilla counterparts.
use mod_api::*;

const PREFIX: &str = "strangely_charming:";

pub fn hide_legacy(id: &str) -> bool {
    // Legacy identities still exist so placed blocks and existing stacks load.
    crate::retired_content::is_retired(id)
        || crate::item_id_migration::canonical(id) != id
        || id.starts_with("strangely_charming:scroll_")
        && !id.starts_with("strangely_charming:scroll_sealed_")
        || id.strip_prefix(PREFIX).is_some_and(|name| {
            name.starts_with("inscribed_")
                || name.starts_with("runestone_") || name.ends_with("_tombstone")
                || name.starts_with("runic_amethyst_")
                || name.ends_with("_rune_surface")
        })
        || matches!(id,
            "strangely_charming:redbark_pressure_plate" |
            "strangely_charming:waterproof_stone_pressure_plate" |
            "strangely_charming:redstone_rune_surface" |
            "strangely_charming:stone_rune" |
            "strangely_charming:yellow_terracotta_rune" |
            "strangely_charming:polished_tuff_rune" |
            "strangely_charming:polished_ashlar_rune")
}

pub fn edit(side: HostSide<'_>, event: &mut BuildCreativeModeTabContentsEvent<'_>) {
    let host: &dyn Host = match &side {
        HostSide::Client(host) => &**host,
        HostSide::Server(host) => &**host,
    };
    let tab = event.tab.rsplit(':').next().unwrap_or(event.tab);
    let edit = &mut *event.output;
    let visibility = CreativeTabVisibility::Both;
    let _ = edit.remove_if(visibility, &mut |item| hide_legacy(&item.item().id(host).owned_id()));
    let mut original = Vec::new();
    let _ = edit.entries(CreativeTabList::Parent, &mut |view| {
        if let Some(stack) = view.project() { original.push(stack); }
    });
    let stack = |id: &str| host.item_key(&Identifier::parse(id).ok()?)
        .and_then(|key| ItemStack::new(key, 1));
    let mut insert = |name: &str, after: Option<&str>| {
        let Some(value) = stack(&format!("{PREFIX}{name}")) else { return };
        let anchor = after.and_then(|id| original.iter().find(|item| item.item().id(host).owned_id() == id));
        let placement = anchor.cloned().map(CreativeTabPlacement::After)
            .unwrap_or(CreativeTabPlacement::Last);
        if edit.insert( placement, value.clone(), visibility).is_err() {
            let _ = edit.insert( CreativeTabPlacement::Last, value, visibility);
        }
    };
    if original.iter().any(|item| item.item().id(host).owned_id() == "minecraft:redstone") {
        insert("rune_dust", Some("minecraft:redstone"));
    }
    let additions: &[&str] = match tab {
        "building_blocks" => &[
            "rune_iron_block", "ender_pearl_block",
            "asphalt", "painted_asphalt",
            "redbark_log", "redbark_wood", "stripped_redbark_log", "stripped_redbark_wood", "redbark_planks", "redbark_stairs", "redbark_slab",
            "redbark_fence", "player_only_door", "redbark_trapdoor", "player_only_pressure_plate",
            "temple_ashlar_bricks", "temple_ashlar_polished", "temple_ashlar_chiseled",
            "temple_ashlar_cracked", "temple_ashlar_mossy", "temple_ashlar_debris",
            "temple_ashlar_pillar", "temple_ashlar_brazier",
            "temple_ashlar_slab", "temple_ashlar_stairs", "temple_ashlar_wall",
            "moonhollow_quartz", "moonhollow_quartz_cap", "calcite_bricks",
        ],
        "natural_blocks" => &[
            "redbark_log", "redbark_leaves", "redbark_leaves_fruiting", "redbark_sapling",
            "red_briar", "red_mud", "packed_red_mud", "ash_soil", "olivine_sand", "rune_dust_block",
            "branching_quartz_crystal", "moonhollow_quartz",
            "moonstone", "turquoise_moonstone", "pink_moonstone", "gold_moonstone",
        ],
        "functional_blocks" => &[
            "writing_desk", "exact_center_chute", "woodcutter", "kiln", "rune_torch", "carved_bookshelf",
            "harpist_statue", "grand_harpist_statue",
            "moonhollow_wizard_statue", "grand_moonhollow_wizard_statue",
        ],
        "redstone_blocks" => &[
            "rune_dust", "rune_dust_block", "rune_torch", "exact_center_chute",
            "auto_dropper", "auto_dispenser", "auto_harvest_beehive", "non_destructive_tnt",
            "waterproof_lever", "waterproof_stone_button",
            "waterproof_comparator", "waterproof_repeater", "player_only_pressure_plate",
        ],
        "tools_and_utilities" => &[
            "strangely_charming_journal", "rune_chisel", "runebreaker", "wooden_trowel", "crystallized_slime",
            "spade", "raid_horn",
            "location_paper", "portal_diagram", "totem_of_returning", "totem_of_transferring",
            "totem_of_preserving", "totem_of_experience", "totem_of_flying", "return_ruby",
            "restoration_pearl", "strange_water_bucket", "rosewater_bucket",
        ],
        "combat" => &["runebreaker", "totem_of_shielding", "rune_pearl"],
        "food_and_drinks" => &[
            "red_fruit", "poison_apple", "greater_invisibility", "long_greater_invisibility",
            "splash_greater_invisibility", "splash_long_greater_invisibility",
            "lingering_greater_invisibility", "lingering_long_greater_invisibility",
        ],
        "ingredients" => &[
            "rune_iron", "enlightenment_emerald", "rune_pearl", "red_briar_seeds",
        ],
        "spawn_eggs" => &["coral_squid_spawn_egg"],
        _ => &[],
    };
    for name in additions {
        let anchor = match (tab, *name) {
            ("building_blocks", "rune_iron_block") => Some("minecraft:netherite_block"),
            ("building_blocks", "redbark_log") => Some("minecraft:cherry_log"),
            ("building_blocks", "stripped_redbark_log") => Some("minecraft:stripped_cherry_log"),
            ("building_blocks", "redbark_wood") => Some("minecraft:cherry_wood"),
            ("building_blocks", "stripped_redbark_wood") => Some("minecraft:stripped_cherry_wood"),
            ("building_blocks", "redbark_planks") => Some("minecraft:cherry_planks"),
            ("building_blocks", "redbark_stairs") => Some("minecraft:cherry_stairs"),
            ("building_blocks", "redbark_slab") => Some("minecraft:cherry_slab"),
            ("redstone_blocks", "rune_torch") => Some("minecraft:redstone_torch"),
            ("redstone_blocks", "rune_dust_block") => Some("minecraft:redstone_block"),
            _ => None,
        };
        insert(name, anchor);
    }
    if tab == "spawn_eggs" {
        for key in super::journal_guide::CUSTOM_SPAWN_EGGS {
            if let Some(name) = key.strip_prefix(PREFIX) {
                insert(name, None);
            }
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _};

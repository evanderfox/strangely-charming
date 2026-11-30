//! Stock API implementations for the legacy survival items.
use crate::dev_compat::OwnedResourceId as _;
use mod_api::*;

const PEARL_BLOCK: &str = "strangely_charming:ender_pearl_block";

pub fn chorus_destination(host: &mut dyn ServerHost, event: &mut ItemConsumptionTeleportEvent<'_>) {
    if event.consumed.item().id(host).owned_id() != "minecraft:chorus_fruit" {
        return;
    }
    let Some(player) = host.players().acting_player() else {
        return;
    };
    if player.entity().id() != event.consumer.entity().id() {
        return;
    }
    let Some(level) = player.level(host) else {
        return;
    };
    let Some(pearl) = host.block_key(PEARL_BLOCK) else {
        return;
    };
    let air = ["minecraft:air", "minecraft:cave_air", "minecraft:void_air"]
        .into_iter()
        .filter_map(|key| host.block_key(key))
        .collect::<Vec<_>>();
    let origin = event.from.map(|coordinate| coordinate.floor() as i32);
    let mut closest = None;
    let mut distance_squared = 257;
    for dx in -16i32..=16 {
        for dz in -16i32..=16 {
            let horizontal = dx * dx + dz * dz;
            for dy in -16i32..=16 {
                let distance = horizontal + dy * dy;
                if distance >= distance_squared {
                    continue;
                }
                let pos = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
                if level.block(host, pos) == Some(pearl)
                    && (1..=2).all(|above| {
                        level
                            .block(host, [pos[0], pos[1] + above, pos[2]])
                            .is_some_and(|block| air.contains(&block))
                    })
                {
                    closest = Some(pos);
                    distance_squared = distance;
                }
            }
        }
    }
    if let Some([x, y, z]) = closest {
        *event.target = [f64::from(x) + 0.5, f64::from(y) + 1.0, f64::from(z) + 0.5];
    }
}

fn reclaimable_material(host: &dyn Host, stack: &ItemStack) -> Option<&'static str> {
    if stack.count() != 1 || stack.damage() != 0 {
        return None;
    }
    if stack.components().is_some_and(|patch| {
        ["minecraft:enchantments", "minecraft:stored_enchantments"]
            .iter()
            .any(|name| matches!(patch.as_nbt().get(&(*name).into()), Some(Tag::Compound(value)) if !value.is_empty()))
    }) {
        return None;
    }
    let id = stack.item().id(host).owned_id();
    let (material, kind) = id.strip_prefix("minecraft:")?.split_once('_')?;
    if !matches!(
        kind,
        "helmet" | "chestplate" | "leggings" | "boots" | "horse_armor"
    ) {
        return None;
    }
    match material {
        "leather" => Some("minecraft:leather"),
        "iron" | "chainmail" => Some("minecraft:iron_ingot"),
        "golden" => Some("minecraft:gold_ingot"),
        "netherite" => Some("minecraft:netherite_ingot"),
        "diamond" => Some("minecraft:diamond"),
        "copper" => Some("minecraft:copper_ingot"),
        _ => None,
    }
}

pub fn grindstone(host: &mut dyn ServerHost, event: &mut GrindstonePlaceEvent<'_>) {
    let ((Some(input), None) | (None, Some(input))) = (event.inputs.top, event.inputs.bottom)
    else {
        return;
    };
    let Some(material) = reclaimable_material(host, input) else {
        return;
    };
    if let Some(output) = host
        .item_key(&Identifier::parse(material).unwrap())
        .and_then(|key| ItemStack::new(key, 1))
    {
        event.edits.output = Some(output);
        event.edits.xp = 0;
    }
}

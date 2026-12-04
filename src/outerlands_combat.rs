//! Persistent attribute changes for hostile Outerlands mobs.
use mod_api::*;
use std::ops::ControlFlow;

const MODIFIER: &str = "strangely_charming:outerlands_difficulty";

struct Profile {
    health: f64,
    armor: f64,
    attack: f64,
    speed: f64,
}

fn profile(entity: &str) -> Profile {
    match entity {
        "minecraft:evoker" | "minecraft:illusioner" | "minecraft:breeze" | "minecraft:witch" => {
            Profile {
                health: 0.50,
                armor: 3.,
                attack: 0.,
                speed: 0.12,
            }
        }
        "minecraft:warden"
        | "minecraft:ravager"
        | "minecraft:wither"
        | "minecraft:ender_dragon" => Profile {
            health: 0.20,
            armor: 0.,
            attack: 0.20,
            speed: 0.,
        },
        "minecraft:vex" | "minecraft:silverfish" | "minecraft:slime" | "minecraft:magma_cube" => {
            Profile {
                health: 0.30,
                armor: 1.,
                attack: 0.35,
                speed: 0.08,
            }
        }
        _ => Profile {
            health: 0.65,
            armor: 5.,
            attack: 0.55,
            speed: 0.12,
        },
    }
}

fn attributes(profile: Profile) -> [(&'static str, f64, AttributeOperation); 6] {
    use AttributeOperation::{AddMultipliedTotal, AddValue};
    [
        ("minecraft:max_health", profile.health, AddMultipliedTotal),
        ("minecraft:armor", profile.armor, AddValue),
        (
            "minecraft:attack_damage",
            profile.attack,
            AddMultipliedTotal,
        ),
        (
            "minecraft:movement_speed",
            profile.speed,
            AddMultipliedTotal,
        ),
        ("minecraft:follow_range", 8., AddValue),
        ("minecraft:knockback_resistance", 0.12, AddValue),
    ]
}

pub fn on_join(host: &mut dyn ServerHost, event: &EntityJoinLevelEvent<'_>) {
    const HEALTH: &str = "minecraft:max_health";
    let in_outerlands = event.dimension == crate::LEVEL;
    if !in_outerlands && event.loaded_from_disk {
        return;
    }
    if !host.entity_type_in_tag(event.kind, "strangely_charming:outerlands_hostiles") {
        return;
    }
    let entity = event.subject;
    // Authored trials set their own health and damage budgets.
    if entity.tags(host).is_some_and(|tags| {
        tags.iter_utf16()
            .any(|tag| String::from_utf16_lossy(tag).starts_with("sc_dungeon_boss/"))
    }) {
        return;
    }
    let Some(body) = host.living(entity) else {
        return;
    };
    let already_tuned = body
        .visit_attribute_modifiers(host, HEALTH, &mut |entry| {
            if entry.id == MODIFIER {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })
        .is_ok_and(|result| result.is_break());
    if already_tuned == in_outerlands {
        return;
    }
    let fraction = body
        .health(host)
        .zip(body.attribute_value(host, HEALTH))
        .filter(|(_, maximum)| *maximum > 0.)
        .map_or(1., |(health, maximum)| {
            (f64::from(health) / maximum).clamp(0., 1.)
        });
    let modifier = Identifier::parse(MODIFIER).unwrap();
    for (attribute, amount, operation) in attributes(profile(event.kind)) {
        if amount == 0. {
            continue;
        }
        if in_outerlands {
            let _ = body.add_attribute_modifier(
                host,
                attribute,
                AttributeModifier::new(modifier.clone(), amount, operation),
                ModifierLifetime::Permanent,
            );
        } else {
            let _ = body.remove_attribute_modifier(host, attribute, &modifier);
        }
    }
    if let Some(maximum) = body.attribute_value(host, HEALTH) {
        let _ = body.set_health(host, (maximum * fraction) as f32);
    }
}

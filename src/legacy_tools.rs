use crate::dev_compat::{OwnedInventory as _, OwnedResourceId as _};
use crate::progression::{self, Request};
use mod_api::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const MOD_ID: &str = "strangely_charming";
const CRAFTING: &str = "strangely_charming:portable_crafting";
static TIDY_MENU: AtomicBool = AtomicBool::new(false);

pub fn inventory_key(host: &dyn ClientHost, event: &ScreenKeyPressedPreEvent<'_>) -> Flow {
    inventory_binding(host, event.screen, event.key, event.modifiers)
}

pub fn inventory_mouse(host: &dyn ClientHost, event: &ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    let name = match event.button {
        0 => "key.mouse.left",
        1 => "key.mouse.right",
        2 => "key.mouse.middle",
        button if button >= 3 => {
            return inventory_binding(
                host, event.screen, &format!("key.mouse.{}", i64::from(button) + 1), event.modifiers,
            );
        }
        _ => return Flow::Continue,
    };
    inventory_binding(host, event.screen, name, event.modifiers)
}

fn inventory_binding(host: &dyn ClientHost, screen: &ScreenView<'_>, input: &str, held: u32) -> Flow {
    if screen.id == "inventory"
        && screen.menu.is_none_or(|kind| {
            kind == "minecraft:shulker_box" || kind.starts_with("minecraft:generic_9x")
        })
        && let Ok(mapping) = host.mod_key_mapping(MOD_ID, "tidy_inventory")
        && let Ok((key, modifiers)) = mapping.binding(host)
        && key == input
        && modifiers.bits == held
    {
        TIDY_MENU.store(true, Relaxed);
        return Flow::Cancel;
    }
    Flow::Continue
}

struct RetreatHorn;

#[mod_api::sunrise_part]
impl ItemPart for RetreatHorn {
    fn use_duration(&self, _: &dyn Host, event: &mut UseDurationEvent<'_>) {
        event.duration = 140; // The vanilla Dream instrument lasts seven seconds.
    }

    fn use_animation(&self, _: &dyn Host, event: &mut UseAnimationEvent<'_>) {
        *event.animation = UseAnimation::TootHorn;
    }
}

pub fn register(r: &mut dyn Registrar) {
    let horn = r.item_key("strangely_charming:raid_horn");
    r.item_part(horn, RetreatHorn);
    r.register_key_mapping(
        KeyRegistration::new("portable_crafting", "key.keyboard.v")
            .label("key.strangely_charming.portable_crafting"),
    );
    r.register_key_mapping(
        KeyRegistration::new("tidy_inventory", "key.mouse.middle")
            .label("key.strangely_charming.tidy_inventory")
            .context(KeyConflictContext::Gui),
    );

}

pub fn tick(host: &mut dyn ClientHost) {
    if TIDY_MENU.swap(false, Relaxed) {
        progression::request(host, Request::TidyInventory);
    }
    if !host.playing() {
        return;
    }
    if let Ok(mapping) = host.mod_key_mapping(MOD_ID, "portable_crafting")
        && mapping.consume_click(host).unwrap_or(false)
    {
        progression::request(host, Request::PortableCrafting);
    }
}

pub fn craft(host: &mut dyn ServerHost, player: PlayerRef) {
    if !matches!(
        player.game_mode(host),
        Some(GameMode::Creative | GameMode::Survival | GameMode::Adventure)
    ) {
        return;
    }
    if progression::count(host, player, "minecraft:crafting_table") == 0 {
        let _ = player.action_bar(
            host,
            Text::literal("Carry a crafting table to craft on the go."),
        );
        return;
    }
    let Some(menu) = host
        .menu_keys()
        .into_iter()
        .find(|key| key.id(host).owned_id() == CRAFTING)
    else {
        return;
    };
    let _ = player.open_mod_menu(host, ModMenuOpen::new(menu, Text::literal("Crafting")));
}

pub fn tidy(host: &mut dyn ServerHost, player: PlayerRef) {
    if player.game_mode(host) == Some(GameMode::Spectator) {
        return;
    }
    let Some(menu) = player.container_menu(host) else {
        return;
    };
    let Some(kind) = menu.kind(host) else { return };
    let slots: Vec<usize> = match kind.as_deref() {
        None | Some("minecraft:inventory") => (9..36).collect(),
        Some("minecraft:shulker_box") => (0..27).collect(),
        Some(kind) if kind.starts_with("minecraft:generic_9x") => {
            let Some(rows) = kind
                .rsplit_once('x')
                .and_then(|(_, n)| n.parse::<usize>().ok())
            else {
                return;
            };
            if !(1..=6).contains(&rows) {
                return;
            }
            (0..rows * 9).collect()
        }
        _ => return,
    };
    if menu.carried(host) != Some(None) {
        return;
    }
    let Some(before) = slots
        .iter()
        .map(|&slot| menu.slot(host, slot))
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    let mut stacks: Vec<ItemStack> = Vec::new();
    for mut stack in before.iter().flatten().cloned() {
        let mut left = stack.count();
        let Some(limit) = menu.slot_holds(host, slots[0], &stack) else {
            return;
        };
        if limit == 0 {
            return;
        }
        for existing in stacks.iter_mut().filter(|s| s.is_stackable_with(&stack)) {
            let transfer = left.min(limit.saturating_sub(existing.count()));
            if existing.set_count(existing.count() + transfer).is_err() {
                return;
            }
            left -= transfer;
            if left == 0 {
                break;
            }
        }
        if left != 0 {
            if stack.set_count(left).is_err() {
                return;
            }
            stacks.push(stack);
        }
    }
    stacks.sort_by_cached_key(|stack| stack.item().id(host).owned_id());
    let _: Result<(), TransactionError<()>> = host.transaction(|host, tx| {
        for (index, &slot) in slots.iter().enumerate() {
            let place = ItemPlace::MenuSlot { menu, slot };
            let next = stacks.get(index).cloned();
            if next
                .as_ref()
                .zip(before[index].as_ref())
                .is_some_and(|(a, b)| a.is_stackable_with(b) && a.count() == b.count())
                || (next.is_none() && before[index].is_none())
            {
                continue;
            }
            if let Some(old) = &before[index] {
                let took = place
                    .extract(host, tx, &ItemResource::of(old), old.count())
                    .map_err(|_| ())?;
                if took != old.count() {
                    return Err(());
                }
            }
            if let Some(new) = next {
                let put = place
                    .insert(host, tx, &ItemResource::of(&new), new.count())
                    .map_err(|_| ())?;
                if put != new.count() {
                    return Err(());
                }
            }
        }
        Ok(())
    });
}

pub fn tote(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) -> bool {
    if event.kind != "minecraft:player" {
        return false;
    }
    let bypass = host
        .tags()
        .key(&Identifier::parse("minecraft:bypasses_invulnerability").unwrap())
        .and_then(|key| {
            host.tags()
                .damage_type_in_tag(event.source.damage_type, key.typed())
        });
    if bypass.unwrap_or(matches!(
        event.source.damage_type,
        "minecraft:generic_kill" | "minecraft:out_of_world"
    )) {
        return false;
    }
    let Some(player) = host
        .players()
        .server_players()
        .into_iter()
        .find(|p| p.entity().id() == event.entity as u32)
    else {
        return false;
    };
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let Some(slot_and_totem) = player.inventory_slots(host).and_then(|stacks| {
        stacks.into_iter().find(|(slot, item)| {
            *slot < 36
                && Some(*slot as usize) != player.selected_slot(host)
                && item.item().id(host).owned_id() == "minecraft:totem_of_undying"
        })
    }) else {
        return false;
    };
    let (slot, stack) = slot_and_totem;
    if !living.set_health(host, 1.0) {
        return false;
    }
    if player
        .set_inventory_slot(host, slot, stack.shrink(1))
        .is_err()
    {
        living.set_health(host, 0.0);
        return false;
    }
    living.remove_all_effects(host);
    player.award_stat(host, StatType::Used, "minecraft:totem_of_undying", 1);
    for (effect, ticks, amplifier) in [
        ("minecraft:regeneration", 900, 1),
        ("minecraft:absorption", 100, 1),
        ("minecraft:fire_resistance", 800, 0),
    ] {
        if let Some(key) = host.effect_key(effect) {
            living.add_effect(
                host,
                &ActiveEffect::new(key, ticks, amplifier, false, true, true),
            );
        }
    }
    player.play_sound(
        host,
        "minecraft:item.totem.use",
        SoundSource::Players,
        1.0,
        1.0,
    );
    true
}

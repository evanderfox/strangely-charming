fn click_harvest_inventory(
    game: &mut Game<'_>,
    conn: u32,
    packet: &play::ContainerClick,
) -> std::ops::ControlFlow<Option<Vec<ItemStack>>> {
    use crate::game::api_values::{TryIntoApi, TryIntoEngine};
    use mod_api::{ItemPlace, ItemResource};
    use std::ops::ControlFlow::{Break, Continue};
    use strangely_charming::mechanics::hive::HIVE;
    use sunrise_client::menu::{Kind, Menu};

    let Some(gi) = game.guest_index(conn) else {
        return Continue(());
    };
    let guest = &game.lan.as_ref().unwrap().hub.guests[gi];
    let Some(open) = guest
        .menu
        .as_ref()
        .filter(|open| open.window == packet.container && open.registry_id.as_ref() == HIVE)
    else {
        return Continue(());
    };
    let uuid = guest.uuid;
    if guest.spectator() || guest.dead {
        if let Some(host) = game.lan.as_mut() {
            host.hub.resend_menu(conn, packet.container, &game.world);
        }
        return Break(Some(Vec::new()));
    }
    let (Some(kind), Some(player), Some(handle), Some(backing)) = (
        open.mod_type.map(Kind::Mod),
        game.player(uuid),
        game.player(uuid).and_then(|p| p.container_menu(game))
            .filter(|menu| menu.container_id(game) == Some(packet.container)),
        game.native_menu_place(conn, packet.container, 0),
    ) else {
        return Break(Some(Vec::new()));
    };
    if !backing.resolves(game, player) {
        handle.close_container(game);
        return Break(Some(Vec::new()));
    }

    let slot = ItemPlace::MenuSlot { menu: handle, slot: 0 };
    let stored = slot.with_stack(game, |stack| stack.project()).flatten();
    let before = match &stored {
        Some(stack) => match stack.try_into_engine(game.items()) {
            Ok(stack) => Some(stack),
            Err(_) => return Break(Some(Vec::new())),
        },
        None => None,
    };
    // Reuse the ordinary machine menu's per-window engine, including its
    // quick-craft state, slot rules and click ordering.
    let mut menu = game
        .lan
        .as_mut()
        .unwrap()
        .menus
        .entry(conn)
        .or_default()
        .crafting
        .machine
        .take()
        .filter(|(window, menu)| *window == packet.container && menu.kind() == kind)
        .map_or_else(|| Box::new(Menu::new(kind)), |(_, menu)| menu);
    menu.set_registry_id(Some(HIVE));
    let (index, button, mode) = crate::game::lan_pickup::click_of(packet);
    let result = game.storage_transaction_settled(|game, tx| {
        game.journal_guest_click(conn);
        let changed = game
            .guest_menu_op(gi, &mut menu, |menu, env| {
                menu.load_container(env, std::slice::from_ref(&before), None);
                let slots: Vec<_> = (0..menu.slot_count())
                    .map(|index| menu.slot(index).cloned())
                    .collect();
                menu.click(env, index, button, mode).map_err(|_| ())?;
                Ok::<_, ()>(
                    (0..menu.slot_count())
                        .filter(|&index| menu.slot(index) != slots[index].as_ref())
                        .collect::<Vec<_>>(),
                )
            })
            .ok_or(())??;
        let after = menu.slot(0);
        if before.as_ref() != after {
            let after = after
                .map(|stack| stack.try_into_api())
                .transpose()
                .map_err(|_| ())?;
            if let Some(old) = &stored
                && slot.extract(game, tx, &ItemResource::of(old), old.count()) != Ok(old.count())
            {
                return Err(());
            }
            if let Some(new) = &after
                && slot.insert(game, tx, &ItemResource::of(new), new.count()) != Ok(new.count())
            {
                return Err(());
            }
        }
        Ok(changed)
    });

    // Send the authoritative answer only after the shared click and hive
    // storage both settle, so a queued click cannot publish the old cursor.
    if result.is_ok() {
        game.menu_places_changed(uuid, packet.container);
    }
    if let Some(host) = game.lan.as_mut() {
        if let Ok(changed) = result {
            *host.menus.entry(conn).or_default().crafting.machine = Some((packet.container, menu));
            host.hub.inventory_clicked(conn, packet, &game.world, &changed);
        } else {
            host.hub.resend_menu(conn, packet.container, &game.world);
        }
    }
    Break(Some(Vec::new()))
}

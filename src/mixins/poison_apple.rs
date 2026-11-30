fn hook(
    game: &mut Game<'_>, hand: Hand, entity: i32, kind: &str, stack: Option<&ItemStack>,
    result: &mut Option<mod_api::InteractionResult>,
) -> std::ops::ControlFlow<()> {
    if game.remote.is_some() || kind != "minecraft:villager"
        || stack.is_none_or(|item| &*item.item != "strangely_charming:poison_apple")
    {
        return std::ops::ControlFlow::Continue(());
    }
    let Some(index) = game.mobs.iter().position(|mob| mob.id == entity as u32) else {
        return std::ops::ControlFlow::Continue(());
    };
    let villager = &game.mobs[index];
    if villager.species() != sunrise_client::mobs::Species::Villager || !villager.alive() || villager.removed {
        return std::ops::ControlFlow::Continue(());
    }
    *result = Some(mod_api::InteractionResult::Success);
    if villager.is_baby() || villager.extra.variant2 == sunrise_client::mobs::villager::NITWIT {
        return std::ops::ControlFlow::Break(());
    }
    game.ensure_offers(index);
    let previous = game.mobs[index].clone();
    let at = [previous.position.x, previous.position.y, previous.position.z];
    let Some(id) = game.spawn_mob("minecraft:zombie_villager", at, true,
        crate::game::creatures::SpawnSite::Finalizing(sunrise_client::mobs::spawn_rules::Reason::Conversion)) else {
        return std::ops::ControlFlow::Break(());
    };
    let Some(zombie) = game.mobs.iter_mut().find(|mob| mob.id == id) else {
        return std::ops::ControlFlow::Break(());
    };
    crate::game::zombie_villagers::convert_to_zombie_villager(&previous, zombie);
    zombie.persistent = true;
    zombie.add_effect_with("minecraft:weakness", 6000, 99, false, true);
    zombie.add_effect("minecraft:slowness", 100, 99);
    zombie.mod_fire_immune = true;
    zombie.fire_ticks = 0;
    zombie.add_effect_with("minecraft:fire_resistance", -1, 98, false, false);
    game.mobs[index].removed = true;
    for passenger in game.mobs.iter_mut() {
        if passenger.extra.mount == Some(previous.id) {
            passenger.extra.mount = Some(id);
        }
    }
    game.with_hand(hand, |game| game.consume_held());
    game.load_advancements();
    let tree = game.advancement_tree();
    if let Some(&milestone) = tree.by_id.get("strangely_charming:discovery/poison_apple") {
        game.grant_advancement(milestone, None);
    }
    game.level_event_at(1026, at.map(|value| value.floor() as i32), 0);
    std::ops::ControlFlow::Break(())
}

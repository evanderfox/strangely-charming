// Based on the corresponding Sunrise bdad86d function. Keep vanilla behavior
// outside the Strangely Charming entry check and audio bridge.
fn compat_use_beehive(game: &mut Game<'_>, pos: [i32; 3], held: Option<&ItemStack>) -> Result<bool> {
    fn open_harvest_hive_menu(
        game: &mut Game<'_>,
        pos: [i32; 3],
        held: Option<&ItemStack>,
    ) -> std::ops::ControlFlow<Result<bool>> {
        use crate::game::general::{GeneralEntityRecord, GeneralTypeEnvelope};
        use mod_api::Host;
        use strangely_charming::mechanics::hive::HIVE;
        use strangely_charming::mechanics::hive_menu::{self, VIEW};
        if !game.is_logical_server()
            || game
                .res
                .facts()
                .get(game.world.block(pos[0], pos[1], pos[2]))
                .name
                .as_ref()
                != HIVE
        {
            return std::ops::ControlFlow::Continue(());
        }
        if game
            .hive_state(pos)
            .is_some_and(|(honey, _)| honey == Some(5))
            && held.is_some_and(|stack| {
                game.stack_shears(stack, ability::SHEARS_HARVEST)
                    || &*stack.item == "minecraft:glass_bottle"
            })
        {
            return std::ops::ControlFlow::Continue(());
        }
        let Some(player) = game.native_acting_player() else {
            return std::ops::ControlFlow::Continue(());
        };
        let tag = GeneralEntityRecord {
            position: pos.map(|coordinate| f64::from(coordinate) + 0.5),
            velocity: [0.0; 3],
            rotation: [0.0; 2],
            uuid: sunrise_client::save::random_uuid(),
            envelope: GeneralTypeEnvelope {
                type_key: VIEW.to_owned(),
                payload_version: 1,
                payload_bytes: Vec::new(),
            },
            owner: None, passengers: Vec::new(),
            custom_name: None, custom_name_visible: false,
        }
        .to_tag();
        let Some(crate::game::commands::Target::General(id)) = game.spawn_entity_from_nbt(tag) else {
            return std::ops::ControlFlow::Continue(());
        };
        let Some(entity) = game.entity(id) else {
            return std::ops::ControlFlow::Continue(());
        };
        hive_menu::request_open(game, player, pos, entity);
        std::ops::ControlFlow::Break(Ok(true))
    }
    if let std::ops::ControlFlow::Break(result) = open_harvest_hive_menu(game, pos, held) {
        return result;
    }

    let Some(held) = held else { return Ok(false) };
    let shears = game.stack_shears(held, ability::SHEARS_HARVEST);
    if !shears && &*held.item != "minecraft:glass_bottle" {
        return Ok(false);
    }
    let state = game.world.block(pos[0], pos[1], pos[2]);
    if !matches!(
        &*game.res.facts().get(state).name,
        "minecraft:beehive" | "minecraft:bee_nest"
    ) {
        return Ok(false);
    }
    let prop = |key: &str| {
        game.pack
            .assets
            .registry
            .state(state)
            .and_then(|s| s.properties.get(key).cloned())
    };
    if prop("honey_level").and_then(|v| v.parse::<i32>().ok()) != Some(5) {
        return Ok(false);
    }
    let facing = beehive::facing_step(prop("facing").as_deref());
    let at = game
        .player
        .as_ref()
        .map(|p| [p.position.x, p.position.y, p.position.z]);
    if shears {
        // dropHoneycomb (harvest/beehive), the shear sound, hurtAndBreak.
        let actor = game.interacting_loot_entity();
        for stack in game.interact_loot_at(
            "minecraft:harvest/beehive",
            pos,
            state,
            Some(actor),
            Some(held),
        ) {
            game.pop_resource(pos, stack);
        }
        crate::game::sc_dev_audio::play(game, "minecraft:block.beehive.shear", at, 1.0, 1.0);
        game.damage_held(1);
        game.post_block_game_event("minecraft:shear", pos, game.sculk_actor(), None);
    } else {
        // shrink(1), then the honey bottle in the hand, the inventory or
        // on the ground.
        crate::game::sc_dev_audio::play(game, "minecraft:item.bottle.fill", at, 1.0, 1.0);
        game.consume_player_slot(game.held_slot(), 1);
        let bottle = ItemStack::new("minecraft:honey_bottle", 1);
        if game.held().is_none() {
            *game.held_mut() = Some(bottle);
        } else if let Some(rest) = game.add_stack_to_inventory(bottle)
            && let Some(eye) = game.eye_position()
        {
            // `player.drop(stack, false, PREDICTED)`: thrown from below
            // the eyes along the view, with no thrower.
            game.throw_from_eyes(rest, eye, false, false);
        }
        game.post_block_game_event("minecraft:fluid_pickup", pos, game.sculk_actor(), None);
    }
    game.award_stat("used", &held.item, 1);
    let smokey = beehive::smokey(&game.mob_world_base(&[]), pos);
    let key = (pos[0], pos[1], pos[2]);
    if !smokey
        && matches!(game.world.block_entities.get(&key), Some(BlockEntity::Beehive(h)) if !h.bees.is_empty())
    {
        game.anger_nearby_bees(pos);
    }
    // resetHoneyLevel.
    if let Some(reset) = game.with_props(state, &[("honey_level", "0")]) {
        game.level_set(pos, reset)?;
    }
    if !smokey
        && let Some((lease, BlockEntity::Beehive(mut hive))) =
            game.world.block_entities.take(&key)
    {
        // emptyAllLivingFromHive: the bees within 4 blocks of the player
        // go for them.
        let released = hive.release_all(
            pos,
            facing,
            None,
            Release::Emergency,
            &mut GameHive::new(game),
        );
        game.world
            .block_entities
            .put(lease, BlockEntity::Beehive(hive));
        if let Some(p) = game.player_view().map(|p| p.position) {
            let ids: Vec<u32> = game
                .mobs
                .iter()
                .filter(|m| released.contains(&m.id) && m.distance_sqr(p) <= 16.0)
                .map(|m| m.id)
                .collect();
            for id in ids {
                game.set_event_ai_target(id, Some(Who::Player), game.lan_acting);
            }
        }
    }
    // ServerPlayerGameMode.useItemOn: the action was consumed.
    game.trigger_block("minecraft:item_used_on_block", pos, held);
    Ok(true)

}

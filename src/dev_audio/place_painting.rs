// Based on the corresponding Sunrise bdad86d function. Keep vanilla behavior
// outside the Strangely Charming entry check and audio bridge.
fn compat_place_painting(game: &mut Game<'_>, hit: &Hit, stack: &ItemStack) -> bool {
    fn hook(game: &mut Game<'_>, hit: &Hit, stack: &ItemStack) -> std::ops::ControlFlow<bool> {
        const VARIANT: &str = "minecraft:painting/variant";
        if stack.item.as_ref() != "minecraft:painting"
            || stack.data().is_some_and(|data| data.other(VARIANT).is_some())
            || random_source::entity().next_int_bound(8).ok() != Some(0)
        {
            return std::ops::ControlFlow::Continue(());
        }
        let mut handshake = stack.clone();
        handshake.data_mut().set_other(
            VARIANT,
            Some(sunrise_core::nbt::Tag::String("strangely_charming:the_handshake".into())),
        );
        if world_paintings!(game).of_stack(&handshake).is_some() && game.painting_fits(hit, &handshake) {
            return std::ops::ControlFlow::Break(game.place_painting(hit, &handshake));
        }
        std::ops::ControlFlow::Continue(())
    }
    if let std::ops::ControlFlow::Break(result) = hook(game, hit, stack) {
        return result;
    }

    if &*stack.item != "minecraft:painting" {
        return false;
    }
    // HangingEntityItem.mayPlace: never on a top or bottom face (FAIL).
    let Some(facing) = painting_facing(hit.face) else {
        game.use_failed = true;
        return true;
    };
    let pos = [
        hit.pos[0] + hit.face[0],
        hit.pos[1],
        hit.pos[2] + hit.face[2],
    ];
    game.next_entity += 1;
    let mut candidate = Painting {
        attachment_lifetime: Default::default(),
        join: Default::default(),
        id: game.next_entity,
        pos,
        facing,
        variant: Arc::from(""),
        asset: None,
        width: 1,
        height: 1,
        check_interval: 0,
        ticks: 0,
    };
    // Painting.create: the largest placeable variants that survive, one at random.
    let mut fitting: Vec<Variant> = Vec::new();
    for id in world_paintings!(game).placeable.clone() {
        let Some(v) = world_paintings!(game).get(&id).cloned() else {
            continue;
        };
        (candidate.width, candidate.height) = (v.width, v.height);
        if game.painting_survives(&candidate) {
            fitting.push(v);
        }
    }
    // Nothing fits: CONSUME, which ItemStack.useOn still counts as a use.
    let Some(largest) = fitting.iter().map(|v| v.width * v.height).max() else {
        game.award_stat("used", &stack.item, 1);
        return true;
    };
    fitting.retain(|v| v.width * v.height >= largest);
    // Util.getRandomSafe(variants, candidate.random): the painting's own random.
    let pick = random_source::entity()
        .next_int_bound(fitting.len() as i32)
        .unwrap_or(0) as usize;
    let v = &fitting[pick];
    (candidate.variant, candidate.width, candidate.height) = (v.id.clone(), v.width, v.height);
    // EntityType.createDefaultStackConfig -> Painting.applyImplicitComponents:
    // the stack's `painting/variant` replaces the random pick, and that
    // painting has to survive where it goes (else the use is CONSUME).
    if let Some(v) = world_paintings!(game).of_stack(stack).cloned() {
        (candidate.variant, candidate.width, candidate.height) = (v.id, v.width, v.height);
        if !game.painting_survives(&candidate) {
            game.award_stat("used", &stack.item, 1);
            return true;
        }
    }
    // `updateCustomEntityTag`: the item's `custom_data` and its `entity_data`
    // merged over the painting, so a `variant` there replaces the pick (and
    // has to survive, else the use is CONSUME).
    let own = sunrise_client::entity_nbt::painting_to_nbt(&candidate, [0; 4], None);
    let mut raw = sunrise_client::block_entity_item::stack_configured_entity(
        stack,
        "minecraft:painting",
        &own,
    );
    if let Some((_, _, Some(variant))) = sunrise_client::entity_nbt::painting_from_nbt(&raw)
        && *candidate.variant != *variant
        && let Some(v) = world_paintings!(game)
            .get(&sunrise_world::datafix::dynamic::namespaced(&variant))
            .cloned()
    {
        (candidate.variant, candidate.width, candidate.height) = (v.id, v.width, v.height);
        if !game.painting_survives(&candidate) {
            game.award_stat("used", &stack.item, 1);
            return true;
        }
    }
    if let sunrise_core::nbt::Tag::Compound(map) = &mut raw {
        map.remove(&"UUID".into());
    }
    if game.hanging_place_cancelled("minecraft:painting", pos) {
        return true;
    }
    game.persist.raw.insert(candidate.id, raw);
    let (lo, hi) = candidate.bounds();
    let at = [
        (lo[0] + hi[0]) / 2.0,
        (lo[1] + hi[1]) / 2.0,
        (lo[2] + hi[2]) / 2.0,
    ];
    crate::game::sc_dev_audio::play(game, "minecraft:entity.painting.place", Some(at), 1.0, 1.0);
    // HangingEntityItem.useOn: ENTITY_PLACE at the painting, by the player, before it is
    // added; ItemStack.useOn then counts the use.
    let ctx = game.player_context(None);
    game.post_game_event("minecraft:entity_place", at, ctx);
    game.paintings.push(candidate);
    game.world.modified.insert((pos[0] >> 4, pos[2] >> 4));
    if !game.creative {
        game.consume_held();
    }
    game.award_stat("used", &stack.item, 1);
    // HangingEntityItem.useOn returns SUCCESS: the hand swings.
    game.swing_arm();
    true

}

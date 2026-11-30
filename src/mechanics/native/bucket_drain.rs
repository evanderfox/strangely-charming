fn drain_waterproof_redstone(
    game: &mut Game<'_>,
    stack: &ItemStack,
) -> std::ops::ControlFlow<Result<sunrise_client::first_person::UseResult>> {
    use sunrise_client::first_person::UseResult;
    if stack.item.as_ref() != "minecraft:bucket"
        || matches!(game.guest_use, Some(GuestUse::OnBlock { .. }))
    {
        return std::ops::ControlFlow::Continue(());
    }
    let Some(hit) = game.bucket_hit() else {
        return std::ops::ControlFlow::Continue(());
    };
    let [x, y, z] = hit.pos;
    let state = game.world.block(x, y, z);
    if !strangely_charming::mechanics::waterproof(game.res.facts().get(state).name.as_ref()) {
        return std::ops::ControlFlow::Continue(());
    }
    let Some(dry) = game
        .with_props(state, &[("waterlogged", "false")])
        .filter(|dry| *dry != state)
    else {
        return std::ops::ControlFlow::Continue(());
    };
    if game.bucket_use_refused(hit.pos) {
        return std::ops::ControlFlow::Break(Ok(UseResult::Fail));
    }
    let mut canceled = false;
    game.native_fill_bucket(stack, hit.pos, &mut canceled);
    if canceled {
        return std::ops::ControlFlow::Break(Ok(UseResult::Fail));
    }
    if let Err(error) = game.level_set(hit.pos, dry) {
        return std::ops::ControlFlow::Break(Err(error));
    }
    game.award_stat("used", "minecraft:bucket", 1);
    let at = hit.pos.map(|coordinate| coordinate as f64 + 0.5);
    game.audio
        .play("minecraft:item.bucket.fill", Some(at), 1.0, 1.0);
    game.post_block_game_event("minecraft:fluid_pickup", hit.pos, game.sculk_actor(), None);
    let filled = ItemStack::new("minecraft:water_bucket", 1);
    game.filled_result(filled.clone());
    game.trigger_item("minecraft:filled_bucket", &filled);
    std::ops::ControlFlow::Break(Ok(UseResult::Success { swing: true }))
}

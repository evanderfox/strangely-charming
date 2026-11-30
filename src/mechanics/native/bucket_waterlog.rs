fn waterlog_redstone(
    game: &mut Game<'_>,
    stack: &ItemStack,
    target: [i32; 3],
    hit: &Hit,
) -> std::ops::ControlFlow<Option<UseResult>> {
    let [x, y, z] = target;
    let state = game.world.block(x, y, z);
    if stack.item.as_ref() != "minecraft:water_bucket"
        || target != hit.pos
        || !strangely_charming::mechanics::waterproof(game.res.facts().get(state).name.as_ref())
    {
        return std::ops::ControlFlow::Continue(());
    }
    let at = target.map(|coordinate| coordinate as f64 + 0.5);
    if game.dimension_type().water_evaporates {
        game.evaporation_smoke(target);
        game.audio
            .play("minecraft:block.fire.extinguish", Some(at), 0.5, 2.6);
    } else {
        let Some(wet) = game.with_props(state, &[("waterlogged", "true")]) else {
            return std::ops::ControlFlow::Break(Some(UseResult::Fail));
        };
        if game.level_set(target, wet).is_err() {
            return std::ops::ControlFlow::Break(Some(UseResult::Fail));
        }
        game.audio
            .play("minecraft:item.bucket.empty", Some(at), 1.0, 1.0);
        game.post_block_game_event("minecraft:fluid_place", target, game.sculk_actor(), None);
        game.trigger_block("minecraft:placed_block", target, stack);
    }
    game.bucket_emptied(&stack.item);
    std::ops::ControlFlow::Break(Some(UseResult::Success { swing: true }))
}

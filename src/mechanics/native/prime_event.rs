fn prime_safe_tnt_event(game: &mut Game<'_>, pos: BlockPos, rot: f64) -> std::ops::ControlFlow<()> {
    let at = [pos.x, pos.y, pos.z];
    if !strangely_charming::mechanics::take_safe_prime(at, rot) {
        return std::ops::ControlFlow::Continue(());
    }
    if game.tnt_prime_allowed(pos) {
        strangely_charming::mechanics::queue_safe_prime(at, rot);
        game.add_primed_tnt(pos, rot, 80, None, None);
    } else {
        // Vanilla suppresses the queued fuse sound and restores the block
        // which the redstone or fire simulation just removed.
        game.tnt_refused = Some(pos);
        if game.world.block(pos.x, pos.y, pos.z) == game.world.air
            && let Some(state) = game
                .pack
                .assets
                .registry
                .default_state("strangely_charming:non_destructive_tnt")
        {
            let flags = level_flags::UPDATE_CLIENTS | level_flags::UPDATE_SKIP_ON_PLACE;
            game.with_level(|blocks, level, ticks| {
                blocks.set_block(level, ticks, pos, state, flags)
            });
        }
    }
    std::ops::ControlFlow::Break(())
}

fn mark_primed_variant(game: &mut Game<'_>, pos: BlockPos, rot: f64, _result: ()) {
    let from_event = strangely_charming::mechanics::take_safe_prime([pos.x, pos.y, pos.z], rot);
    let state = game.world.block(pos.x, pos.y, pos.z);
    if (from_event
        || game.res.facts().get(state).name.as_ref() == "strangely_charming:non_destructive_tnt")
        && let Some(tnt) = game.tnts.last_mut()
    {
        tnt.block_state = game
            .pack
            .assets
            .registry
            .default_state("strangely_charming:non_destructive_tnt");
    }
}

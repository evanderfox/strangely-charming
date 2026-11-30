fn waterproof_bucket_target(
    game: &Game<'_>,
    content: BucketContent,
    hit: &Hit,
) -> std::ops::ControlFlow<[i32; 3]> {
    let [x, y, z] = hit.pos;
    let state = game.world.block(x, y, z);
    if content == BucketContent::Fluid(sunrise_world::fluid::FluidKind::Water)
        && strangely_charming::mechanics::waterproof(game.res.facts().get(state).name.as_ref())
        && game
            .with_props(state, &[("waterlogged", "true")])
            .is_some_and(|wet| wet != state)
    {
        return std::ops::ControlFlow::Break(hit.pos);
    }
    std::ops::ControlFlow::Continue(())
}

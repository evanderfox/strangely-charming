fn tick_safe_fuse(
    game: &mut Game<'_>,
    index: usize,
    entities: &[Aabb],
) -> std::ops::ControlFlow<Result<()>> {
    let tnt = &game.tnts[index];
    let id = tnt.id;
    if tnt.fuse > 1
        || !tnt.block_state.is_some_and(|state| {
            game.res.facts().get(state).name.as_ref() == "strangely_charming:non_destructive_tnt"
        })
    {
        return std::ops::ControlFlow::Continue(());
    }
    let Some(_scope) = strangely_charming::mechanics::SafeBlast::enter(id) else {
        return std::ops::ControlFlow::Continue(());
    };
    std::ops::ControlFlow::Break(game.tick_one_tnt(index, entities))
}

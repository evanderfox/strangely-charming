fn skip_priming_tnt_loot(
    game: &Game<'_>,
    state: BlockStateId,
) -> std::ops::ControlFlow<Option<bool>> {
    if game.res.facts().get(state).name.as_ref() == "strangely_charming:non_destructive_tnt" {
        return std::ops::ControlFlow::Break(Some(false));
    }
    std::ops::ControlFlow::Continue(())
}

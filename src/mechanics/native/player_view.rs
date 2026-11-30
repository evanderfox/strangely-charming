fn hide_from_mob_ai(game: &Game<'_>) -> ::core::ops::ControlFlow<Option<PlayerView>> {
    if game
        .potions
        .effects
        .get("invisibility")
        .is_some_and(|effect| effect.amplifier == strangely_charming::mechanics::GREATER_AMPLIFIER)
    {
        return ::core::ops::ControlFlow::Break(None);
    }
    ::core::ops::ControlFlow::Continue(())
}

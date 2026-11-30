fn hook(game: &Game<'_>) -> std::ops::ControlFlow<()> {
    if game.potions.effects.get("invisibility").is_some_and(|effect|
        effect.amplifier == strangely_charming::mechanics::GREATER_AMPLIFIER)
    {
        std::ops::ControlFlow::Break(())
    } else {
        std::ops::ControlFlow::Continue(())
    }
}

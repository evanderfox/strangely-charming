fn apply_fullbright(game: &mut Game<'_>) -> core::ops::ControlFlow<()> {
    if !strangely_charming::fullbright::enabled() {
        return core::ops::ControlFlow::Continue(());
    }
    // Match Sunrise's restriction for guest clients using its own renderer flag.
    let held = game.remote.is_some() && game.integrated.is_none() && !game.replay.playing();
    game.settings.fullbright_held = held;
    if let Some(renderer) = game.renderer.as_mut() {
        renderer.fullbright = !held;
    }
    core::ops::ControlFlow::Break(())
}

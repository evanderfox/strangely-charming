fn cancel_preview_on_escape(game: &Game<'_>, key: KeyCode) -> std::ops::ControlFlow<Result<()>> {
    if key == KeyCode::Escape
        && game.screen == Screen::Playing
        && (strangely_charming::journal::cancel_inscription()
            || strangely_charming::journal::cancel_world_action())
    {
        return std::ops::ControlFlow::Break(Ok(()));
    }
    std::ops::ControlFlow::Continue(())
}

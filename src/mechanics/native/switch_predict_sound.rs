fn leave_rune_switch_audio_to_server(
    game: &Game<'_>,
    sound: &LevelSound<'_>,
) -> std::ops::ControlFlow<()> {
    let pos = sound.at.map(|axis| axis.floor() as i32);
    if game.remote.is_some()
        && crate::game::mechanics_redstone::rune_control_sound(game, pos, sound.name)
    {
        std::ops::ControlFlow::Break(())
    } else {
        std::ops::ControlFlow::Continue(())
    }
}

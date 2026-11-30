// Based on the corresponding Sunrise bdad86d function. Keep vanilla behavior
// outside the Strangely Charming entry check and audio bridge.
fn compat_play_client_local_sound(game: &mut Game<'_>, sound: LevelSound<'_>) -> () {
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
    if let std::ops::ControlFlow::Break(result) = leave_rune_switch_audio_to_server(game, &sound) {
        return result;
    }

    let seed = game.audio.next_sound_seed();
    let at = sound.at;
    if let Some(heard) = game.ask_level_sound(game.dim.id(), sound) {
        crate::game::sc_dev_audio::play_on_seeded(game, heard.source.index(),
            &heard.name,
            Some(at),
            heard.volume,
            heard.pitch,
            seed,
        );
    }

}

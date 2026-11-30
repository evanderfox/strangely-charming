fn broadcast_one_rune_switch_sound(game: &mut Game<'_>, heard: usize) {
    let Some(captured) = game.audio.capture.as_ref() else {
        return;
    };
    let mut rune_sounds = Vec::new();
    for (index, sound) in captured.iter().enumerate().skip(heard) {
        let pos = sound.position.map(|axis| axis.floor() as i32);
        if crate::game::mechanics_redstone::rune_control_sound(game, pos, &sound.event) {
            rune_sounds.push(index);
        }
    }
    for index in rune_sounds.into_iter().rev() {
        if let Some(capture) = game.audio.capture.as_mut() {
            let sound = capture.remove(index);
            game.send_captured_level_sound(sound, None);
        }
    }
}

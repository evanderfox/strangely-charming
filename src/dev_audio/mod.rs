//! The pinned Dev declares these Game forwards inside a macro. The stock
//! function-replacement mirror can call the shared dispatcher through its
//! supported bridge, while keeping vanilla position, category and random seed.
use super::Game;
use crate::game::native_hooks::play_sound::__Fnr_Bridge___horizon_mixins_strangely_charming_dispatch_copied_audio as _;

pub fn play(game: &mut Game<'_>, event: &str, at: Option<[f64; 3]>, volume: f32, pitch: f32) {
    game.audio.play(event, at, volume, pitch);
    game.__horizon_mixins_strangely_charming_dispatch_copied_audio();
}

pub fn play_on_seeded(
    game: &mut Game<'_>, source: usize, event: &str, at: Option<[f64; 3]>,
    volume: f32, pitch: f32, seed: i64,
) {
    game.audio.play_on_seeded(source, event, at, volume, pitch, seed);
    game.__horizon_mixins_strangely_charming_dispatch_copied_audio();
}

// Queue a pre-HUD capture using Sunrise's world-icon frame. Leave existing shots alone.
fn arm_gazetteer_photo(game: &mut Game<'_>) {
    if game.title.is_some() || game.player.is_none() || game.screenshot_sequence.is_some() {
        strangely_charming::journal_photo::after_frame();
        return;
    }
    strangely_charming::journal_photo::set_screenshot_root(|| {
        sunrise_client::logging::player_dir().join("screenshots")
    });
    let Some(renderer) = game.renderer.as_mut() else {
        return;
    };
    let side = renderer
        .config
        .width
        .min(renderer.config.height)
        .min(strangely_charming::journal_photo::MAX_SIDE);
    let existing = renderer
        .screenshot
        .as_ref()
        .map(|request| request.path.as_path());
    if let Some(path) =
        strangely_charming::journal_photo::arm(existing, !renderer.suspended && side > 0)
    {
        renderer.screenshot = Some(sunrise_client::gfx::ScreenshotRequest {
            path,
            size: Some([side, side]),
            scaled: false,
            background: true,
        });
    }
}

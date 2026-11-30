fn share_item_key(game: &Game<'_>, key: KeyCode, repeat: bool) -> core::ops::ControlFlow<bool> {
    use core::ops::ControlFlow::{Break, Continue};
    if repeat
        || !matches!(game.screen, Screen::Inventory | Screen::Creative)
        || !game.has_shift_down()
        || keybinds::key_name(key) != Some(game.settings.keys.get("key.chat"))
        || game.recipe_search_focused()
        || game.station_typing()
        || game.mod_browser_typing()
    {
        return Continue(());
    }
    let Some(render) = game.renderer.as_ref() else {
        return Continue(());
    };
    let batch = sunrise_client::hud::HudBatch::new(
        [render.config.width, render.config.height],
        game.settings.gui_scale_inputs(),
    );
    let Some(index) = game.slot_at(&batch, game.cursor.0, game.cursor.1) else {
        return Continue(());
    };
    let slot = match index {
        0..=35 => index as u8,
        500..=503 => (39 - (index - 500)) as u8,
        504 => 40,
        _ => return Continue(()),
    };
    let Some(stack) = game.slot_view(index) else {
        return Continue(());
    };
    strangely_charming::item_links::queue(slot, &stack.item);
    Break(true)
}

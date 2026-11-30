fn hook(game: &mut Game<'_>, right: bool) -> std::ops::ControlFlow<bool> {
    let result_slot = game.native_screen_container_slot_base() + 1;
    if right || game.inventory_target().0 != Some(result_slot) || game.slot_view(result_slot).is_some() {
        return std::ops::ControlFlow::Continue(());
    }
    let Some(screen) = game.shown_native_screen() else {
        return std::ops::ControlFlow::Continue(());
    };
    let batch = game.has_shift_down();
    match screen.menu.name.as_str() {
        "strangely_charming:woodcutter" => {
            let _ = game.remote_button_click(strangely_charming::table_saw::take_button(batch));
        }
        "strangely_charming:writing_desk" => strangely_charming::writing_desk::request_take(batch),
        _ => return std::ops::ControlFlow::Continue(()),
    }
    std::ops::ControlFlow::Break(true)
}

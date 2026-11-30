fn hook(game: &mut Game<'_>, batch: &mut HudBatch) -> std::ops::ControlFlow<()> {
    let result_slot = game.native_screen_container_slot_base() + 1;
    if game.native_screen_menu() == Some("strangely_charming:writing_desk")
        && game.carried.is_none()
        && game.slot_at(batch, game.cursor.0, game.cursor.1) == Some(result_slot)
        && game.slot_view(result_slot).is_none()
        && let Some(output) = strangely_charming::writing_desk::drawn_preview()
        && let Ok(stack) = crate::game::api_values::stack_value(&output)
    {
        let (x, y) = game.cursor;
        game.draw_stack_tooltip(batch, &stack, x, y);
        return std::ops::ControlFlow::Break(());
    }
    std::ops::ControlFlow::Continue(())
}

fn hook(game: &mut Game<'_>, ops: &[(Option<usize>, i32, Input)]) -> std::ops::ControlFlow<bool> {
    if let [(Some(slot), _, Input::QuickMove)] = ops
        && game.native_screen_menu() == Some("strangely_charming:kiln")
        && *slot < 36
        && game.slot_view(*slot).is_some_and(|stack| &*stack.item == "minecraft:charcoal")
    {
        return std::ops::ControlFlow::Break(game.remote_quick_move_unpredicted(*slot));
    }
    std::ops::ControlFlow::Continue(())
}

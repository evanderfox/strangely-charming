fn predict_inventory_use(
    game: &Game<'_>,
    hit: &super::Hit,
) -> std::ops::ControlFlow<(Option<InteractionResult>, DryUse)> {
    use strangely_charming::mechanics::hive::HIVE;

    match game.block_name(hit.pos).as_ref() {
        HIVE
        | "strangely_charming:exact_center_chute"
        | "strangely_charming:auto_dropper"
        | "strangely_charming:auto_dispenser" => {
            // The server opens the menu. This client still sends UseItemOn,
            // but the consumed block interaction ends before item placement.
            std::ops::ControlFlow::Break((Some(InteractionResult::Consume), DryUse::default()))
        }
        _ => std::ops::ControlFlow::Continue(()),
    }
}

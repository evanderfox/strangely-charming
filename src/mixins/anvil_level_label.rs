fn hook(game: &mut Game<'_>, batch: &mut HudBatch) -> core::ops::ControlFlow<bool> {
    if game.creative
        || !game.station.as_ref().is_some_and(|station| {
            station.kind == Kind::Anvil
                && station.anvil.cost >= 40
                && station.anvil.cost <= game.experience.level
                && station.result.is_some()
        })
    {
        return core::ops::ControlFlow::Continue(());
    }
    // The renderer's survival warning masks a valid paid result. Use its normal
    // cost display for this draw only. The server still charges survival prices.
    game.creative = true;
    let rendered = game.draw_station(batch);
    game.creative = false;
    core::ops::ControlFlow::Break(rendered)
}

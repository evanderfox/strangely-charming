// Bridge the stock locate generator to one background worker. No live world
// reference crosses the boundary, and the mod returns results on the tick thread.
fn launch_rune_search(game: &mut Game<'_>, phase: mod_api::ServerTickPhase) {
    if !matches!(
        phase,
        mod_api::ServerTickPhase::ServerTickStart {
            world_running: true
        }
    ) {
        return;
    }
    strangely_charming::route_worker::launch(|dimension| {
        let terrain = if dimension == game.dim.id() {
            game.end.locator()
        } else {
            game.levels.parked_locator_of(dimension)
        }?;
        Some(move |id: &str, origin, radius| {
            terrain
                .locate(&[id.to_owned()], origin, radius)
                .map(|(_, at)| at)
        })
    });
}

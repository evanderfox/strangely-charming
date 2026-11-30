fn hook(game: &mut Game<'_>, level: LevelRef, id: i32, colors: &[u8]) -> std::ops::ControlFlow<bool> {
    use strangely_charming::gazetteer_map;
    if id != gazetteer_map::ALLOCATE_ID || !colors.is_empty() {
        return std::ops::ControlFlow::Continue(());
    }
    let Some(at) = gazetteer_map::take_request() else { return std::ops::ControlFlow::Continue(()) };
    if !game.native_world_data_allowed(level) {
        return std::ops::ControlFlow::Break(false);
    }
    let mut data = super::maps::MapData::fresh(
        f64::from(at[0]), f64::from(at[2]), 1, level.dimension_id(),
    );
    data.unlimited = true;
    let id = game.new_map_id(data);
    game.render_biome_preview(id);
    gazetteer_map::allocated(id);
    std::ops::ControlFlow::Break(true)
}

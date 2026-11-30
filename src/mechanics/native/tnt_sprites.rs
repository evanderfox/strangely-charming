fn primed_tnt_sprites(
    game: &Game<'_>,
    vanilla: [Option<sunrise_client::hud::Rect>; 6],
) -> [Option<sunrise_client::hud::Rect>; 6] {
    let Some(id) = strangely_charming::mechanics::take_tnt_render_id() else {
        return vanilla;
    };
    let state = game
        .tnts
        .iter()
        .find(|tnt| tnt.id == id)
        .and_then(|tnt| tnt.block_state);
    let Some(state) = state.filter(|state| {
        game.res.facts().get(*state).name.as_ref() == "strangely_charming:non_destructive_tnt"
    }) else {
        return vanilla;
    };
    let Ok(models) = game
        .pack
        .render
        .model_catalog
        .collect(state, BlockPos::new(0, 0, 0))
    else {
        return vanilla;
    };
    let mut sprites = vanilla;
    for face in models.iter().flat_map(|(_, model)| model.faces.iter()) {
        use sunrise_assets::model::Direction;
        let index = match face.quad.facing {
            Direction::Up => 0,
            Direction::Down => 1,
            Direction::North => 2,
            Direction::South => 3,
            Direction::West => 4,
            Direction::East => 5,
        };
        if let Some(sprite) = game
            .pack
            .layer_names
            .get(&face.layer)
            .and_then(|name| game.gui.atlas.sprites.get(name))
        {
            sprites[index] = Some(*sprite);
        }
    }
    sprites
}

fn refresh_hive_menu(game: &mut Game<'_>, key: (i32, i32, i32), _result: ()) {
    let Some(level) = game.level(game.dim.id()) else {
        return;
    };
    for (uuid, window) in
        strangely_charming::mechanics::hive_menu::viewers(level, [key.0, key.1, key.2])
    {
        game.menu_places_changed(uuid, window);
    }
}

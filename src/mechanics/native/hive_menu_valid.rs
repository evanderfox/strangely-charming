fn harvest_hive_menu_valid(
    game: &Game<'_>,
    guest: &sunrise_client::lan::guest::Guest,
    valid: bool,
) -> bool {
    use strangely_charming::mechanics::hive::HIVE;

    valid
        && guest
            .menu
            .as_ref()
            .filter(|menu| menu.registry_id == HIVE)
            .is_none_or(|menu| {
                menu.pos.is_some_and(|(x, y, z)| {
                    guest.within_block_range([x, y, z], 4.0)
                        && game.res.facts().get(game.world.block(x, y, z)).name.as_ref() == HIVE
                })
            })
}

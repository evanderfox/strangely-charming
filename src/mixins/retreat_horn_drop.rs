fn hook(game: &mut Game<'_>, raider: &Mob, by_player: bool) {
    if by_player
        && sunrise_client::mobs::raider::is_captain(raider)
        && sunrise_core::random::RandomSource::next_int_bound(&mut game.world.random, 20) == Ok(0)
    {
        let at = [raider.position.x, raider.position.y, raider.position.z];
        game.spawn_item_own(
            sunrise_client::items::ItemStack::new("strangely_charming:raid_horn", 1),
            at,
            10,
        );
    }
}

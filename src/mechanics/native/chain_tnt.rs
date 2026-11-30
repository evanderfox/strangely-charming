fn chain_nondestructive_tnt(game: &mut Game<'_>, pos: [i32; 3], state: BlockStateId) {
    use sunrise_core::random::RandomSource;

    let [x, y, z] = pos;
    if !game.is_logical_server()
        || game.world.block(x, y, z) != state
        || game.res.facts().get(state).name.as_ref() != "strangely_charming:non_destructive_tnt"
        || !game
            .ui
            .rules
            .bool_at(sunrise_client::gamerules::vanilla::TNT_EXPLODES)
    {
        return;
    }

    let random = &mut game.world.random;
    let rot = random.next_double() * f64::from(std::f32::consts::TAU);
    let fuse = random.next_int_bound(20).unwrap_or(0) + 10;
    let combat = &game.combat;
    let owner = if combat.explicit_explosion_cause.is_some() {
        None
    } else if combat.blast_owner_player {
        Some(Who::Player)
    } else if let Some(id) = combat
        .blast_owner
        .as_ref()
        .map(|(id, _)| *id)
        .or(combat.explosion_owner)
    {
        game.mobs
            .iter()
            .any(|entity| entity.id == id && !entity.removed)
            .then_some(Who::Mob(id))
    } else {
        combat.explosion_source.map(Who::Mob)
    };
    let guest = if matches!(owner, Some(Who::Player)) {
        combat.blast_guest
    } else {
        None
    };
    game.add_primed_tnt(BlockPos::new(x, y, z), rot, fuse, owner, guest);
}

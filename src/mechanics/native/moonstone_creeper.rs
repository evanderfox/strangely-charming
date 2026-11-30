fn defuse_moonstone_creepers(game: &mut Game<'_>) {
    if !game.is_logical_server() {
        return;
    }
    strangely_charming::moonstone::with_calm_field(game.dim.id(), |contains| {
        for mob in game.mobs.iter_mut() {
            if mob.species() == sunrise_client::mobs::Species::Creeper
                && (mob.swell > 0 || mob.extra.counter > 0 || mob.extra.flag)
                && contains([mob.position.x, mob.position.y, mob.position.z])
            {
                mob.swell = 0;
                mob.previous_swell = 0;
                mob.extra.counter = -1;
                mob.extra.flag = false;
            }
        }
    });
}

fn rocket(game: &mut Game<'_>, r: &mut Rocket) {
    let hand = game.rocket_hand_angle();
    let look = sunrise_world::view_direction::view_vector(game.pitch, game.yaw);
    let wind = game
        .potions
        .effects
        .get("strangely_charming:strong_winds")
        .is_some();
    let Some(p) = game.player.as_mut() else {
        return;
    };
    if p.fall_flying {
        if wind && r.guest.is_none() {
            strangely_charming::portable::rocket_pulse(game.world.game_time);
        }
        let thrust = if wind { 2.0 } else { 1.0 };
        let m = p.velocity;
        p.velocity = Vec3::new(
            m.x + look.x * 0.1 * thrust + (look.x * 1.5 * thrust - m.x) * 0.5,
            m.y + look.y * 0.1 * thrust + (look.y * 1.5 * thrust - m.y) * 0.5,
            m.z + look.z * 0.1 * thrust + (look.z * 1.5 * thrust - m.z) * 0.5,
        );
    }
    r.position = p.position.add_vector(Vec3::new(hand[0], hand[1], hand[2]));
    r.velocity = p.velocity;
}

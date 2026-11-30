fn show_powered_rune_dust(game: &mut Game<'_>) {
    let Some(eye) = game.eye_position() else {
        return;
    };
    let registry = game.pack.assets.registry;
    let mut random = LegacyRandom::new(game.world.game_time.wrapping_mul(323_141_569));
    let center = eye.map(|coordinate| coordinate.floor() as i32);
    for _ in 0..64 {
        let x = center[0] + random.next_int_bound(17).unwrap_or(8) - 8;
        let y = center[1] + random.next_int_bound(7).unwrap_or(3) - 3;
        let z = center[2] + random.next_int_bound(17).unwrap_or(8) - 8;
        let state = game.world.block(x, y, z);
        let name = game.res.facts().get(state).name.as_ref();
        if name == "strangely_charming:waterproof_lever" {
            let Some(state) = registry.state(state) else { continue };
            let prop = |key| state.properties.get(key).map(String::as_str);
            if prop("powered") != Some("true") || random.next_float() >= 0.25 {
                continue;
            }
            let facing = match prop("facing") {
                Some("north") => [0, 0, -1],
                Some("south") => [0, 0, 1],
                Some("west") => [-1, 0, 0],
                Some("east") => [1, 0, 0],
                _ => continue,
            };
            let connected = match prop("face") {
                Some("ceiling") => [0, -1, 0],
                Some("floor") => [0, 1, 0],
                _ => facing,
            };
            let pos = [x, y, z];
            let at = std::array::from_fn(|i| {
                f64::from(pos[i]) + 0.5 - 0.1 * f64::from(facing[i]) - 0.2 * f64::from(connected[i])
            });
            game.particles.add(&ParticleOptions::dust([1.0, 0.0, 0.0], 0.5), at, [0.0; 3]);
            continue;
        }
        if name != "strangely_charming:rune_dust_block"
            || !registry.state(state).is_some_and(|state| {
                state
                    .properties
                    .get("power")
                    .is_some_and(|power| power == "15")
            })
        {
            continue;
        }
        let at = [
            x as f64 + f64::from(random.next_float()),
            y as f64 + 1.0625,
            z as f64 + f64::from(random.next_float()),
        ];
        if !game
            .res
            .facts()
            .get(game.world.block(x, y + 1, z))
            .solid_render
        {
            game.particles
                .add(&ParticleOptions::dust([1.0, 0.2, 0.1], 1.0), at, [0.0; 3]);
        }
    }
}

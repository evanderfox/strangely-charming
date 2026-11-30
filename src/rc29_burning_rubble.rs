fn emit_burning_rubble(game: &mut Game<'_>) {
    use sunrise_client::particles::{ParticleLevel, ParticleOptions};

    if game.pause || game.title.is_some() || !game.clock.runs_normally() {
        return;
    }

    let Some(camera) = game.eye_position() else { return };
    let Some(request) = strangely_charming::burning_rubble_options() else { return };
    let Some(options) = request.typed().cloned().and_then(ParticleOptions::typed) else { return };
    let center = camera.map(|coordinate| coordinate.floor() as i32);
    let Some(positions) = game.world.block_entities_in_box(
        center.map(|coordinate| coordinate.saturating_sub(125)),
        center.map(|coordinate| coordinate.saturating_add(126)),
    ) else { return };
    let registry = game.pack.assets.registry;
    let level = ParticleLevel::new(&game.world, game.res.facts(), game.collision);
    let mut emitted = 0;
    for (x, y, z) in positions {
        let step = game.world.game_time.wrapping_add(i64::from(x) * 37 + i64::from(z) * 17);
        if step.rem_euclid(2) != 0 || (game.settings.particles == 2 && step.rem_euclid(8) != 0) {
            continue;
        }
        let state = game.world.block(x, y, z);
        let Some(block) = registry.state(state) else { continue };
        if block.name.as_str() != "strangely_charming:burning_rubble"
            || !block.properties.get("lit").is_some_and(|value| value == "true")
        {
            continue;
        }
        let at = [f64::from(x) + 0.5, f64::from(y) + 0.76, f64::from(z) + 0.5];
        if camera.into_iter().zip(at).map(|(a, b)| (a - b).powi(2)).sum::<f64>() > 124.0_f64.powi(2) {
            continue;
        }
        let roll = (step as u64).wrapping_mul(0x9e3779b97f4a7c15).rotate_left(27)
            ^ (step as u64).wrapping_mul(0xbf58476d1ce4e5b9);
        let scatter = |bits: u64| (bits & 255) as f64 / 128.0 - 1.0;
        let velocity = [scatter(roll), 0.87 + ((roll >> 16) & 31) as f64 * 0.008, scatter(roll >> 32)];
        game.particles.add_with(Some(&level), &options, at, velocity, true, true);
        emitted += 1;
        if emitted == 16 {
            break;
        }
    }
}

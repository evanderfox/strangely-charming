// Based on the corresponding Sunrise bdad86d function. Keep vanilla behavior
// outside the Strangely Charming entry check and audio bridge.
fn compat_dispenser_event(game: &mut Game<'_>, id: i32, pos: Pos, data: i32) -> () {
    fn automatic_dispenser_sound(game: &mut Game<'_>, id: i32, pos: Pos) -> std::ops::ControlFlow<()> {
        if !matches!(
            game.res
                .facts()
                .get(game.world.block(pos.0, pos.1, pos.2))
                .name
                .as_ref(),
            "strangely_charming:auto_dropper" | "strangely_charming:auto_dispenser"
        ) {
            return std::ops::ControlFlow::Continue(());
        }
        let (sound, volume, pitch) = match id {
            1000 => ("minecraft:block.dispenser.dispense", 1.0, 1.0),
            1001 => ("minecraft:block.dispenser.fail", 1.0, 1.2),
            1002 => ("minecraft:block.dispenser.launch", 1.0, 1.2),
            1004 => ("minecraft:entity.firework_rocket.shoot", 1.0, 1.2),
            1018 => {
                let random = game.particles.random();
                let pitch = (random.next_float() - random.next_float()) * 0.2 + 1.0;
                ("minecraft:entity.blaze.shoot", 2.0, pitch)
            }
            1051 => {
                let pitch = 0.4 / (game.particles.random().next_float() * 0.4 + 0.8);
                ("minecraft:entity.wind_charge.throw", 0.5, pitch)
            }
            _ => return std::ops::ControlFlow::Continue(()),
        };
        game.audio
            .play(sound, Some(Game::center(pos)), volume * 0.6, pitch);
        std::ops::ControlFlow::Break(())
    }
    if let std::ops::ControlFlow::Break(result) = automatic_dispenser_sound(game, id, pos) {
        return result;
    }

    if game.has_level_transaction() {
        game.after_commit(super::transactions::After::DispenseEvent(id, pos, data));
        return;
    }
    super::dispense_fixture::record(|| format!("L {id} {},{},{} {data}", pos.0, pos.1, pos.2));
    let c = Game::center(pos);
    match id {
        1000 => game
            .audio
            .play("minecraft:block.dispenser.dispense", Some(c), 1.0, 1.0),
        1001 => game
            .audio
            .play("minecraft:block.dispenser.fail", Some(c), 1.0, 1.2),
        1002 => game
            .audio
            .play("minecraft:block.dispenser.launch", Some(c), 1.0, 1.2),
        1004 => game
            .audio
            .play("minecraft:entity.firework_rocket.shoot", Some(c), 1.0, 1.2),
        // LevelEventHandler runs on the client: its pitch draws come from
        // the client level's random, never the server stream.
        1018 => {
            let r = game.particles.random();
            let pitch = (r.next_float() - r.next_float()) * 0.2 + 1.0;
            crate::game::sc_dev_audio::play(game, "minecraft:entity.blaze.shoot", Some(c), 2.0, pitch);
        }
        1051 => {
            let pitch = 0.4 / (game.particles.random().next_float() * 0.4 + 0.8);
            crate::game::sc_dev_audio::play(game, "minecraft:entity.wind_charge.throw", Some(c), 0.5, pitch);
        }
        1049 => game
            .audio
            .play("minecraft:block.crafter.craft", Some(c), 1.0, 1.0),
        1050 => game
            .audio
            .play("minecraft:block.crafter.fail", Some(c), 1.0, 1.0),
        // LevelEventHandler.shootParticles: smoke for dispensers, white
        // smoke out of a crafter's front.
        2000 | 2010 => {
            let particle = if id == 2010 {
                ParticleType::WhiteSmoke
            } else {
                ParticleType::Smoke
            };
            let s = match data {
                0 => [0, -1, 0],
                1 => [0, 1, 0],
                2 => [0, 0, -1],
                3 => [0, 0, 1],
                4 => [-1, 0, 0],
                _ => [1, 0, 0],
            };
            for _ in 0..10 {
                let r = game.particles.random();
                let pow = r.next_double() * 0.2 + 0.01;
                let (sx, sy, sz) = (f64::from(s[0]), f64::from(s[1]), f64::from(s[2]));
                let p = [
                    f64::from(pos.0)
                        + sx * 0.6
                        + 0.5
                        + sx * 0.01
                        + (r.next_double() - 0.5) * sz * 0.5,
                    f64::from(pos.1)
                        + sy * 0.6
                        + 0.5
                        + sy * 0.01
                        + (r.next_double() - 0.5) * sy * 0.5,
                    f64::from(pos.2)
                        + sz * 0.6
                        + 0.5
                        + sz * 0.01
                        + (r.next_double() - 0.5) * sx * 0.5,
                ];
                let v = [
                    sx * pow + r.next_gaussian() * 0.01,
                    sy * pow + r.next_gaussian() * 0.01,
                    sz * pow + r.next_gaussian() * 0.01,
                ];
                game.particles.add(&ParticleOptions::simple(particle), p, v);
            }
        }
        _ => {}
    }

}

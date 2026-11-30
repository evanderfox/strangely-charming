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

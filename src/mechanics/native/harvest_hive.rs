fn automatically_harvest_hive(game: &mut Game<'_>, key: (i32, i32, i32)) {
    let pos = [key.0, key.1, key.2];
    let state = game.world.block(key.0, key.1, key.2);
    if game.res.facts().get(state).name.as_ref() != strangely_charming::mechanics::hive::HIVE {
        return;
    }
    let Some((Some(5), facing)) = game.hive_state(pos) else {
        return;
    };
    let Some(reset) = game.with_props(state, &[("honey_level", "0")]) else {
        return;
    };
    let Some(level) = game.level(game.dim.id()) else {
        return;
    };
    let Some(cut) = strangely_charming::mechanics::hive::harvest(game, level, pos, facing) else {
        return;
    };
    if game.level_set(pos, reset).is_ok() {
        game.empty_hive(pos, facing, sunrise_client::beehive::Release::BeeReleased);
        let sound = if cut {
            "minecraft:block.beehive.shear"
        } else {
            "minecraft:item.bottle.fill"
        };
        game.audio.play(
            sound,
            Some(pos.map(|coordinate| f64::from(coordinate) + 0.5)),
            1.0,
            1.0,
        );
        let event = if cut {
            "minecraft:shear"
        } else {
            "minecraft:fluid_pickup"
        };
        game.post_block_game_event(event, pos, None, None);
    }
}

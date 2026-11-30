fn tick_automatic_inventory(game: &mut Game<'_>, pos: Pos) {
    if !game.is_logical_server() {
        return;
    }
    let state = game.world.block(pos.0, pos.1, pos.2);
    let name = game.res.facts().get(state).name.as_ref();
    let (vanilla, is_chute) = match name {
        "strangely_charming:exact_center_chute" => ("", true),
        "strangely_charming:auto_dropper" => ("minecraft:dropper", false),
        "strangely_charming:auto_dispenser" => ("minecraft:dispenser", false),
        _ => return,
    };
    if !is_chute && game.world.game_time.rem_euclid(8) != 0 {
        return;
    }
    let at = BlockPos::new(pos.0, pos.1, pos.2);
    let locked = game.with_level(|blocks, level, ticks| {
        blocks.best_neighbor_signal(level, ticks, at) > 0
            || (!is_chute
                && blocks.best_neighbor_signal(level, ticks, BlockPos::new(at.x, at.y + 1, at.z))
                    > 0)
    });
    if locked {
        return;
    }
    let Some(BlockEntity::Mod(entity)) = game.world.block_entities.get(&pos) else {
        return;
    };
    if !entity.items.iter().any(Option::is_some) {
        return;
    }
    if !is_chute {
        // Keep the vanilla ejection behavior, including projectiles and target inventories.
        let registry = game.pack.assets.registry;
        if let Some(mut alias) = registry.state(state).cloned() {
            alias.name = vanilla.to_owned();
            if let Some(alias) = registry.id(&alias) {
                let _ = game.dispense_from(at, alias);
            }
        }
        return;
    }
    let Some(level) = game.level(game.dim.id()) else {
        return;
    };
    let Some(BlockEntity::Mod(entity)) = game.world.block_entities.get_mut(&pos) else {
        return;
    };
    let Some(stack) = entity.items[0].take() else {
        return;
    };
    let center = [
        f64::from(at.x) + 0.5,
        f64::from(at.y) - 0.25,
        f64::from(at.z) + 0.5,
    ];
    if game
        .level_spawn_item_with_motion(
            level,
            center[0],
            center[1],
            center[2],
            stack.clone(),
            [0.0; 3],
            0,
        )
        .is_some()
    {
        thread_local! {
            static NEXT_STEP: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }
        const STEPS: [&str; 4] = [
            "strangely_charming:block.exact_center_chute.step_1",
            "strangely_charming:block.exact_center_chute.step_2",
            "strangely_charming:block.exact_center_chute.step_3",
            "strangely_charming:block.exact_center_chute.step_4",
        ];
        NEXT_STEP.with(|next| {
            let index = next.get();
            next.set((index + 1) % STEPS.len());
            game.audio.play(STEPS[index], Some(center), 0.6, 1.0);
        });
    } else if let Some(BlockEntity::Mod(entity)) = game.world.block_entities.get_mut(&pos)
        && let Some(slot @ None) = entity.items.first_mut()
    {
        *slot = Some(stack);
    }
    game.container_changed(pos);
}

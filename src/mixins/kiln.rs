fn fire_kiln(game: &mut Game<'_>, pos: Pos) -> core::ops::ControlFlow<Result<()>> {
    if &*game.block_name([pos.0, pos.1, pos.2]) != "strangely_charming:kiln" {
        return core::ops::ControlFlow::Continue(());
    }
    let Some(BlockEntity::Furnace(furnace)) = game.world.block_entities.get_mut(&pos) else {
        return core::ops::ControlFlow::Continue(());
    };
    let Some(input) = furnace.items[0].as_ref() else {
        return core::ops::ControlFlow::Continue(());
    };
    let accepts = input.item.strip_prefix("minecraft:").is_some_and(|id| {
        matches!(id, "clay_ball" | "clay" | "sand" | "red_sand" | "cobblestone" | "stone"
            | "sandstone" | "red_sandstone" | "quartz_block" | "stone_bricks"
            | "nether_bricks" | "netherrack") || id.ends_with("_terracotta")
    });
    if !accepts {
        // Use vanilla's empty-input tick for cooldown and animation, then put the input back.
        let held = furnace.items[0].take();
        let result = game.tick_furnace(pos);
        if let Some(BlockEntity::Furnace(furnace)) = game.world.block_entities.get_mut(&pos) {
            furnace.items[0] = held;
        }
        return core::ops::ControlFlow::Break(result);
    }
    if furnace.lit_remaining > 1 && furnace.cooking_timer > 0
        && furnace.cooking_timer + 1 < furnace.cooking_total
    {
        furnace.cooking_timer += 1;
    }
    core::ops::ControlFlow::Continue(())
}

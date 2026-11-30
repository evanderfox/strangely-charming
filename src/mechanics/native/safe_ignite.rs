fn ignite_safe_tnt(game: &mut Game<'_>, stack: &ItemStack) -> std::ops::ControlFlow<Result<bool>> {
    let item = stack.item.as_ref();
    if !matches!(item, "minecraft:flint_and_steel" | "minecraft:fire_charge") {
        return std::ops::ControlFlow::Continue(());
    }
    let Some(hit) = game.pick() else {
        return std::ops::ControlFlow::Continue(());
    };
    let [x, y, z] = hit.pos;
    if game
        .res
        .facts()
        .get(game.world.block(x, y, z))
        .name
        .as_ref()
        != "strangely_charming:non_destructive_tnt"
    {
        return std::ops::ControlFlow::Continue(());
    }
    if !game
        .ui
        .rules
        .bool_at(sunrise_client::gamerules::vanilla::TNT_EXPLODES)
    {
        game.send_overlay_message(Text::translate("block.minecraft.tnt.disabled", &[]));
        return std::ops::ControlFlow::Break(Ok(false));
    }
    if !game.may_build() && !game.can_break_in_adventure(hit.pos) {
        game.swing_arm();
        return std::ops::ControlFlow::Break(Ok(true));
    }
    let pos = BlockPos::new(x, y, z);
    if game.tnt_prime_allowed(pos) {
        game.spawn_primed_tnt(pos, false, Some(Who::Player), game.lan_acting);
        let air = game.world.air;
        game.with_level(|blocks, level, ticks| {
            blocks.set_block(level, ticks, pos, air, level_flags::UPDATE_ALL_IMMEDIATE)
        });
        if let Err(error) = game.process_level_events() {
            return std::ops::ControlFlow::Break(Err(error));
        }
        game.swing_arm();
        if item == "minecraft:flint_and_steel" {
            game.damage_held(1);
        } else {
            game.consume_held();
        }
        game.award_stat("used", item, 1);
    }
    std::ops::ControlFlow::Break(Ok(true))
}

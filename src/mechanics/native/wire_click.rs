fn toggle_rune_dust_shape(
    game: &mut Game<'_>,
    click: &BlockClick<'_>,
    cancellation_result: &mut mod_api::InteractionResult,
    canceled: &mut bool,
) {
    if *canceled || click.stack.is_some() || !game.is_logical_server() || !game.may_build() {
        return;
    }
    let [x, y, z] = click.pos;
    let state = game.world.block(x, y, z);
    if game.res.facts().get(state).name.as_ref() != crate::game::mechanics_redstone::WIRE {
        return;
    }
    let Some(properties) = game
        .pack
        .assets
        .registry
        .state(state)
        .map(|state| &state.properties)
    else {
        return;
    };
    let arms = ["north", "east", "south", "west"]
        .into_iter()
        .filter(|side| properties.get(*side).is_some_and(|shape| shape != "none"))
        .count();
    if arms != 0 && arms != 4 {
        return;
    }
    let next = if arms == 0 { "false" } else { "true" };
    let Some(state) = game.with_props(state, &[("dot", next)]) else {
        return;
    };
    if game.level_set(click.pos, state).is_ok() {
        *cancellation_result = mod_api::InteractionResult::Success;
        *canceled = true;
    }
}

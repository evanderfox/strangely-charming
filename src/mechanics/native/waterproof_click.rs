fn use_bucket_on_waterproof_component(
    game: &Game<'_>,
    click: &BlockClick<'_>,
    use_block: &mut TriState,
) {
    let Some(stack) = click.stack else {
        return;
    };
    let item = stack.item().id(game);
    let target = match item.as_deref() {
        Some("minecraft:water_bucket") => "true",
        Some("minecraft:bucket") => "false",
        _ => return,
    };
    let [x, y, z] = click.pos;
    let state = game.world.block(x, y, z);
    if strangely_charming::mechanics::waterproof(game.res.facts().get(state).name.as_ref())
        && game
            .with_props(state, &[("waterlogged", target)])
            .is_some_and(|changed| changed != state)
    {
        *use_block = TriState::False;
    }
}

fn rune_dust_placement(
    level: &GameLevel<'_>,
    item: &str,
    context: &PlacementContext,
) -> std::ops::ControlFlow<Option<Option<PlacementContext>>> {
    if !matches!(
        item,
        "strangely_charming:rune_dust" | "strangely_charming:instant_wire"
    ) {
        return std::ops::ControlFlow::Continue(());
    }
    let clicked = level.block_state(context.hit_pos);
    let at = context.pos;
    let support = level.block_state(BlockPos::new(at.x, at.y - 1, at.z));
    if level.facts.get(clicked).name.as_ref() == crate::game::mechanics_redstone::WIRE
        || !crate::game::mechanics_redstone::supports_wire(level, support)
    {
        return std::ops::ControlFlow::Break(Some(None));
    }
    std::ops::ControlFlow::Continue(())
}

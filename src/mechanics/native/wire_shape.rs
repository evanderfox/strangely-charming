fn rune_dust_shape_after_neighbor(
    level: &GameLevel<'_>,
    pos: BlockPos,
    state: BlockStateId,
    direction: Direction,
    new: &mut Option<BlockStateId>,
) {
    if direction == Direction::Down
        && crate::game::mechanics_redstone::support(level, pos, state) == Some(false)
    {
        *new = Some(level.world.air);
    }
}

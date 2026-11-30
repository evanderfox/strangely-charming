fn signal(
    level: &GameLevel<'_>,
    pos: BlockPos,
    state: BlockStateId,
    direction: Direction,
    direct: bool,
    vanilla: i32,
) -> i32 {
    crate::game::mechanics_redstone::signal(level, pos, state, direction, direct, vanilla)
}

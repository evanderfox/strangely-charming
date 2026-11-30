fn changed_state(level: &GameLevel<'_>, pos: BlockPos, old: BlockStateId, new: BlockStateId) {
    crate::game::mechanics_redstone::changed_state(level, pos, old, new);
}

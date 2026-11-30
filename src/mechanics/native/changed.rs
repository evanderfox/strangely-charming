fn record_change(level: &GameLevel<'_>, pos: BlockPos) {
    crate::game::mechanics_redstone::changed(level, pos);
}

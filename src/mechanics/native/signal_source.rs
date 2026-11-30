fn is_probe_signal_source(level: &GameLevel<'_>, state: BlockStateId, vanilla: bool) -> bool {
    vanilla || crate::game::mechanics_redstone::is_signal_source(level, state)
}

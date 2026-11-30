fn keep_vanilla_dust_separate(level: &GameLevel<'_>, state: BlockStateId, vanilla: bool) -> bool {
    vanilla && level.facts.get(state).name.as_ref() != crate::game::mechanics_redstone::WIRE
}

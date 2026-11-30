fn allow_harvest_hive(vanilla: bool, game: &Game<'_>, state: BlockStateId) -> bool {
    vanilla
        && game.res.facts().get(state).name.as_ref() != strangely_charming::mechanics::hive::HIVE
}

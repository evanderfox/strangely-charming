fn sync_primed_tnt_state(game: &Game<'_>, states: &mut States, _result: ()) {
    for row in states
        .as_mut_slice()
        .iter_mut()
        .filter(|row| row.kind == "minecraft:tnt")
    {
        if let Some(state) = game
            .tnts
            .iter()
            .find(|tnt| tnt.id == row.id as u32)
            .and_then(|tnt| tnt.block_state)
            .filter(|state| {
                game.res.facts().get(*state).name.as_ref()
                    == "strangely_charming:non_destructive_tnt"
            })
        {
            row.meta
                .push((9, serializer::BLOCK_STATE, Value::Id(state.0 as i32)));
        }
    }
}

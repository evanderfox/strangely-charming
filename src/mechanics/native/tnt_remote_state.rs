fn read_primed_tnt_state(game: &mut Game<'_>, id: i32, values: &[(u8, i32, Value)]) {
    use sunrise_protocol::entity_data::serializer;
    let Some(state) =
        values.iter().find_map(
            |(index, serializer, value)| match (index, serializer, value) {
                (9, &serializer::BLOCK_STATE, Value::Id(state)) if *state >= 0 => {
                    Some(BlockStateId(*state as u32))
                }
                _ => None,
            },
        )
    else {
        return;
    };
    if game.pack.assets.registry.state(state).is_some()
        && let Some(tnt) = game.tnts.iter_mut().find(|tnt| tnt.id == id as u32)
    {
        tnt.block_state = Some(state);
    }
}

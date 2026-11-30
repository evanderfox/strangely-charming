fn sync_custom_projectile_state(game: &mut Game<'_>, states: &mut States, _result: ()) {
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
    let Some(host) = game.lan.as_mut() else {
        return;
    };
    for row in states.as_mut_slice().iter_mut().filter(|row| row.kind == "minecraft:ender_pearl") {
        let Some(projectile) = game.creatures.projectiles.iter().find(|p| p.id == row.id as u32)
        else {
            continue;
        };
        if projectile.item.as_ref().is_some_and(|stack| {
            &*stack.item == "strangely_charming:rune_pearl"
        }) {
            let carried = host.hub.stack(&projectile.item);
            row.meta.push((8, serializer::ITEM_STACK, Value::Item(carried)));
        }
    }
}

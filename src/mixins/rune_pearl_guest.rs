fn read_rune_pearl_stack(game: &mut Game<'_>, id: i32, values: &[(u8, i32, Value)]) {
    let Some(stack) = values.iter().find_map(|(index, _, value)| match (index, value) {
        (8, Value::Item(stack)) => game.to_stack(stack),
        _ => None,
    }).filter(|stack| &*stack.item == "strangely_charming:rune_pearl") else {
        return;
    };
    if let Some(index) = game.creatures.projectiles.iter().position(|p| {
        p.id == id as u32 && p.entity_type() == "minecraft:ender_pearl"
    }) {
        game.creatures.projectiles.update(index, |p| p.item = Some(stack));
    }
}

fn hook(
    game: &super::Game<'_>,
    inputs: &crate::menu::AnvilUpdateInputs<'_>,
    result: &mut crate::stations::AnvilResult,
) {
    if result.cost < 40 || result.result.is_some() || inputs.left.count != 1 {
        return;
    }
    let Some(right) = inputs.right else { return };
    let enchants = game.item_enchantments();
    let items = game.items();
    let mut allowed = right.clone();
    let applicable: Vec<_> = right
        .crafting_enchantments()
        .iter()
        .filter(|(id, _)| {
            enchants.get(id).is_some_and(|enchantment| {
                enchants.can_enchant_in_anvil(items, enchantment, &inputs.left.item)
            })
        })
        .cloned()
        .collect();
    if applicable.len() != right.crafting_enchantments().len() {
        allowed.set_crafting_enchantments(applicable);
    }
    // Vanilla has already priced this operation in survival. Recompute only the item
    // behind the level ceiling, after filtering out the enchantments creative accepts.
    let hover = game.stack_hover_name_text(inputs.left).plain();
    let revised = crate::stations::anvil_result(
        enchants,
        items,
        Some(inputs.left),
        Some(&allowed),
        inputs.name,
        &hover,
        true,
    );
    result.result = revised.result;
}

fn capture_grave_without_source(
    game: &mut Game<'_>,
    at: [f64; 3],
    dying: &creatures::DyingDrops<'_>,
    stacks: &mut Vec<ItemStack>,
) {
    use crate::game::api_values::TryIntoApi;

    if dying.source.is_some() || stacks.is_empty() {
        return;
    }
    let Some(owner) = dying.player else { return };
    let Ok(items): std::result::Result<Vec<mod_api::ItemStack>, _> = stacks.try_into_api() else { return };
    if strangely_charming::graves::capture(game, owner, at, &items) {
        stacks.clear();
    }
}

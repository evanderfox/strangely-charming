fn remember_grave_slots(game: &Game<'_>, dying: &creatures::DyingDrops<'_>) {
    if let Some(owner) = dying.player {
        strangely_charming::graves::remember(game, owner);
    }
}

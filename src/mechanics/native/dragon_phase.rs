fn begin_dragon_combat_view() {
    // The first operation in tick_phase is its fight_players query. Scope the
    // invisibility filter to that query, leaving collision and area effects alone.
    strangely_charming::mechanics::begin_dragon_combat_view();
}

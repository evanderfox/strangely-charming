fn remember_safe_prime(level: &GameLevel<'_>, event: &LevelEvent) {
    if let LevelEvent::PrimeTnt { pos, rot } = event
        && level
            .behaviours
            .table
            .name(level.world.block(pos.x, pos.y, pos.z))
            == "strangely_charming:non_destructive_tnt"
    {
        strangely_charming::mechanics::queue_safe_prime([pos.x, pos.y, pos.z], *rot);
    }
}

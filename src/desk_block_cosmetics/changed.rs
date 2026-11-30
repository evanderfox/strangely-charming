fn desk_block_changed(level: &mut GameLevel<'_>, pos: BlockPos, state: BlockStateId) {
    if !level.native_authoritative
        || level.debug
        || !level.world.loaded(pos.x, pos.z)
        || !(level.world.bottom_y()..level.world.top_y()).contains(&pos.y)
    {
        return;
    }
    let previous = level.world.block(pos.x, pos.y, pos.z);
    if previous != state && level.facts.get(previous).name != level.facts.get(state).name {
        crate::game::desk_block_cosmetics::replaced(level, pos);
    }
}

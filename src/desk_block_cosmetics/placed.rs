fn desk_block_placed(game: &mut Game<'_>, stack: &ItemStack, ctx: &PlacementContext) {
    crate::game::desk_block_cosmetics::placed(game, stack, ctx.pos);
}

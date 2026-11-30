fn hook(game: &mut Game<'_>, block_hit: Option<&Hit>) -> core::ops::ControlFlow<Result<bool>> {
    use core::ops::ControlFlow::{Break, Continue};
    let Some(hit) = block_hit else {
        return Continue(());
    };
    if game.remote.is_some()
        || game.guest_use.is_none()
        || game
            .held()
            .is_none_or(|item| item.item.as_ref() != "strangely_charming:spade")
    {
        return Continue(());
    }
    let slots: Vec<_> = (0..9)
        .filter(|&slot| {
            game.stack_in(slot).is_some_and(|stack| {
                stack.count > 0
                    && stack.item.as_ref() != "minecraft:air"
                    && game
                        .items()
                        .get(&stack.item)
                        .is_some_and(|item| item.block.is_some())
            })
        })
        .collect();
    if slots.is_empty() {
        return Continue(());
    }
    let pick = game
        .world
        .random
        .next_int_bound(slots.len() as i32)
        .unwrap_or(0) as usize;
    let slot = slots[pick];
    let block = game.stack_in_mut(slot).take();
    let tool = std::mem::replace(game.held_mut(), block);
    let result = game.use_hand(Some(hit));
    let remaining = std::mem::replace(game.held_mut(), tool);
    *game.stack_in_mut(slot) = remaining;
    Break(result)
}

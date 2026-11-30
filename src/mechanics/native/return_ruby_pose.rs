fn hook(stack: Option<&ItemStack>, mut owner: OwnerState) -> OwnerState {
    if owner.using_this_item
        && stack.is_some_and(|stack| stack.item.as_ref() == "strangely_charming:return_ruby")
    {
        let elapsed = owner.use_duration - owner.use_item_remaining_ticks;
        if elapsed > 50 {
            owner.using_this_item = false;
        } else {
            owner.use_item_remaining_ticks = owner.use_duration - elapsed / 2;
        }
    }
    owner
}

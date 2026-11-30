fn hook(game: &mut Game<'_>, hit: &Hit, stack: &ItemStack) -> std::ops::ControlFlow<bool> {
    const VARIANT: &str = "minecraft:painting/variant";
    if stack.item.as_ref() != "minecraft:painting"
        || stack.data().is_some_and(|data| data.other(VARIANT).is_some())
        || random_source::entity().next_int_bound(8).ok() != Some(0)
    {
        return std::ops::ControlFlow::Continue(());
    }
    let mut handshake = stack.clone();
    handshake.data_mut().set_other(
        VARIANT,
        Some(sunrise_core::nbt::Tag::String("strangely_charming:the_handshake".into())),
    );
    if game.painting_variants.of_stack(&handshake).is_some() && game.painting_fits(hit, &handshake) {
        return std::ops::ControlFlow::Break(game.place_painting(hit, &handshake));
    }
    std::ops::ControlFlow::Continue(())
}

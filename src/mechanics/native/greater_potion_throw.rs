fn greater_potion_throw(
    game: &mut Game<'_>,
    stack: &ItemStack,
) -> core::ops::ControlFlow<sunrise_client::Result<bool>> {
    use core::ops::ControlFlow::{Break, Continue};
    use sunrise_core::nbt::{Compound, Tag};

    let (kind, seconds) = match &*stack.item {
        "strangely_charming:splash_greater_invisibility" => ("minecraft:splash_potion", 90),
        "strangely_charming:splash_long_greater_invisibility" => ("minecraft:splash_potion", 240),
        "strangely_charming:lingering_greater_invisibility" => ("minecraft:lingering_potion", 90),
        "strangely_charming:lingering_long_greater_invisibility" => ("minecraft:lingering_potion", 240),
        _ => return Continue(()),
    };
    let effect: Compound = [
        ("id".into(), Tag::String("minecraft:invisibility".into())),
        ("amplifier".into(), Tag::Int(strangely_charming::mechanics::GREATER_AMPLIFIER)),
        ("duration".into(), Tag::Int(seconds * 20)),
        ("show_particles".into(), Tag::Byte(0)),
        ("show_icon".into(), Tag::Byte(1)),
    ].into();
    let contents: Compound = [
        ("custom_color".into(), Tag::Int(16185078)),
        ("custom_effects".into(), Tag::List(vec![Tag::Compound(effect)])),
    ].into();
    // Sunrise Dispatch keys thrown potions by the vanilla ID. Only the
    // projectile receives this converted stack. Vanilla consumes the actual
    // held item and handles the throw, impact, cloud, and multiplayer events.
    let components = Tag::Compound([("minecraft:potion_contents".into(), Tag::Compound(contents))].into());
    let (_, extra) = sunrise_client::item_data::decode_components(Some(&components));
    let projectile = ItemStack { item: kind.into(), extra, ..stack.clone() };
    Break(game.use_potion_item(&projectile))
}

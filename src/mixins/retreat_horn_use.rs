fn hook(game: &mut Game<'_>, stack: &ItemStack) -> core::ops::ControlFlow<Option<bool>> {
    use core::ops::ControlFlow::{Break, Continue};
    const HORN: &str = "strangely_charming:raid_horn";
    if stack.item.as_ref() != HORN {
        return Continue(());
    }
    if game.cooldowns.is_on_cooldown(HORN) {
        return Break(Some(false));
    }

    // The engine's instrument lookup only accepts the vanilla horn item ID.
    // Use the Dream instrument for sound and keep the Retreat Horn in-hand.
    let mut dream = ItemStack::new("minecraft:goat_horn", 1);
    dream.data_mut().set_other(
        "minecraft:instrument",
        Some(sunrise_core::nbt::Tag::String("minecraft:dream_goat_horn".into())),
    );
    let Some(instrument) = game.items().instrument(&dream) else {
        return Break(Some(false));
    };
    if !game.start_using_item() {
        return Break(Some(false));
    }
    game.play_player_bound_sound(&instrument.sound, 2, instrument.range / 16.0, 1.0, true);
    game.add_cooldown(HORN.into(), 12_000);
    if game.remote.is_none() {
        game.post_entity_event(
            "minecraft:instrument_play",
            sunrise_client::mobs::Who::Player,
        );
        game.award_stat("used", &stack.item, 1);
        if let Some(p) = &game.player {
            let at = [p.position.x, p.position.y, p.position.z].map(|v| v.floor() as i32);
            if let Some(raid) = game.__horizon_mixins_strangely_charming_raid_nearby(at) {
                game.__horizon_mixins_strangely_charming_raid_stop(raid);
            }
        }
    }
    Break(Some(true))
}

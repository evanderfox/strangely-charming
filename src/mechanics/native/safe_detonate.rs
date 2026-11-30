fn protect_safe_blast(
    game: &Game<'_>,
    blocks: &mut Vec<[i32; 3]>,
    entities: &mut Vec<mod_api::EntityRef>,
) {
    if game
        .combat
        .explosion_direct
        .is_some_and(strangely_charming::mechanics::SafeBlast::contains)
    {
        blocks.clear();
        entities.retain(|entity| {
            use crate::game::commands::Target;
            matches!(
                game.native_living_target(mod_api::LivingRef::new(*entity)),
                Some(Target::Player | Target::Guest(_) | Target::Mob(_) | Target::Dragon(_))
            )
        });
    }
}

fn keep_one_cape(game: &Game<'_>, mob: &Mob) -> core::ops::ControlFlow<()> {
    if let Some(location) = mob.skin.as_deref()
        && strangely_charming::ears_skin::get(location).is_some_and(|skin| skin.features.cape)
        && game.gui.atlas.sprites.contains_key(&strangely_charming::ears_skin::texture_name(location, "cape"))
    {
        return core::ops::ControlFlow::Break(());
    }
    core::ops::ControlFlow::Continue(())
}

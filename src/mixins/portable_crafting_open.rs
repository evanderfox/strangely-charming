fn hook(
    game: &mut Game<'_>,
    conn: u32,
    requested: &PendingModMenuOpen,
) -> core::ops::ControlFlow<Result<Option<MenuRef>, mod_api::OpenMenuError>> {
    use core::ops::ControlFlow::{Break, Continue};
    if requested.id != "strangely_charming:portable_crafting" {
        return Continue(());
    }
    let Some(guest) = game.lan.as_ref().and_then(|host| host.hub.guest(conn)) else {
        return Break(Err(mod_api::OpenMenuError::PlayerUnavailable));
    };
    // A position below the level's build range marks a carried crafting table.
    // The vanilla window still owns the recipe book, inputs and result.
    let [x, _, z] = guest.position.map(|coord| coord.floor() as i32);
    let marker = [x, game.world.bottom_y() - 1, z];
    game.__horizon_mixins_strangely_charming_open_vanilla_crafting(conn, marker);
    Break(Ok(None))
}

fn draw_arm_features(
    game: &Game<'_>,
    left: bool,
    base: glam::Mat4,
    light: u32,
    out: &mut Vec<Vertex>,
) {
    if game.potions.effects.get("invisibility").is_some() { return; }
    let Some(player) = game.player_model.as_ref() else { return };
    let Some(arm) = game.res.player_arm(player.slim, left).as_ref() else { return; };
    let atlas = |key: &str| game.gui.atlas.sprites.get(key).map(|r| [r.u0, r.v0, r.u1, r.v1]);
    super::perspective::sc_skin_geometry::arm(arm, player, left, base, &atlas, light, out);
}

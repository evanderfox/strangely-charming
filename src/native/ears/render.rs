fn draw_skin_features(
    game: &Game<'_>,
    mob: &Mob,
    partial: f32,
    camera: glam::DVec3,
    light: u32,
    out: &mut Vec<sunrise_client_render::render_geometry::Vertex>,
) {
    let is_local = game.player_model.as_ref().is_some_and(|local| local.id == mob.id);
    if mob.is_invisible() || (is_local && game.own_invisible()) { return; }
    let atlas = |key: &str| game.gui.atlas.sprites.get(key).map(|r| [r.u0, r.v0, r.u1, r.v1]);
    let base = sunrise_client::mobs::render::base_transform(mob, partial, camera);
    sc_skin_geometry::draw(mob, partial, base, &atlas, light, game, true, out);
}

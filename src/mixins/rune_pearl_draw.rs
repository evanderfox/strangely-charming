fn draw_rune_pearl(
    game: &Game<'_>,
    projectile: &Projectile,
    position: [f64; 3],
    relative: glam::Vec3,
    light: u32,
    vertices: &mut Vec<Vertex>,
) -> core::ops::ControlFlow<bool> {
    let Some(stack) = projectile.item.as_ref().filter(|stack| {
        projectile.kind == ProjectileKind::EnderPearl
            && &*stack.item == "strangely_charming:rune_pearl"
    }) else {
        return core::ops::ControlFlow::Continue(());
    };
    let owner = super::item_draw::owner_at(position, 0.0, projectile.kind.id());
    let model = game.resolve_item(stack, DisplayContext::Ground, Some(&owner), 0);
    let pose = glam::Mat4::from_translation(relative)
        * glam::Mat4::from_quat(game.camera_orientation());
    game.submit_item_world(&model, pose, light, vertices);
    core::ops::ControlFlow::Break(true)
}

fn hook(
    game: &Game<'_>,
    a: &Projectile,
    at: [f64; 3],
    c: glam::Vec3,
    packed: u32,
    out: &mut Vec<Vertex>,
) -> std::ops::ControlFlow<bool> {
    if matches!(a.kind, ProjectileKind::EnderPearl)
        && let Some(stack) = a.item.as_ref()
        && stack.item.as_ref() == "strangely_charming:rune_pearl"
    {
        let owner = super::item_draw::owner_at(at, 0.0, a.kind.id());
        let state = game.resolve_item(stack, DisplayContext::Ground, Some(&owner), 0);
        let pose = glam::Mat4::from_translation(c) * glam::Mat4::from_quat(game.camera_orientation());
        game.submit_item_world(&state, pose, packed, out);
        return std::ops::ControlFlow::Break(true);
    }
    std::ops::ControlFlow::Continue(())
}

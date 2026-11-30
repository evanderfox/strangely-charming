fn player_plate_contacts(level: &GameLevel<'_>, area: Aabb) -> std::ops::ControlFlow<usize> {
    use sunrise_core::geometry::Axis;
    let x = area.min(Axis::X).floor() as i32;
    let y = area.min(Axis::Y).floor() as i32;
    let z = area.min(Axis::Z).floor() as i32;
    let plate_bounds = Aabb::new(
        Vec3::new(x as f64 + 0.0625, y as f64, z as f64 + 0.0625),
        Vec3::new(x as f64 + 0.9375, y as f64 + 0.25, z as f64 + 0.9375),
    );
    if area != plate_bounds
        || !matches!(
            level.behaviours.table.name(level.world.block(x, y, z)),
            "strangely_charming:player_only_pressure_plate"
                | "strangely_charming:waterproof_stone_pressure_plate"
        )
    {
        return std::ops::ControlFlow::Continue(());
    }
    let count = level
        .player_box
        .iter()
        .chain(&level.guest_boxes)
        .filter(|(low, high)| {
            area.intersects(Aabb::new(
                Vec3::new(low[0], low[1], low[2]),
                Vec3::new(high[0], high[1], high[2]),
            ))
        })
        .count();
    std::ops::ControlFlow::Break(count)
}

fn press_sturdy_buttons_near_golems(game: &mut Game<'_>) {
    use sunrise_client::mobs::Species;
    use sunrise_core::geometry::{BlockHit, Vec3};
    use sunrise_world::level::PlayerContext;
    if !game.is_logical_server() {
        return;
    }
    let mut presses = std::collections::BTreeSet::new();
    let blocks = &game.pack.assets.registry;
    for mob in game
        .mobs
        .iter()
        .filter(|mob| mob.kind.species == Species::CopperGolem && mob.alive())
    {
        let feet = mob.position;
        let body = Vec3::new(feet.x, feet.y + 0.4, feet.z);
        let [x, y, z] = body.components().map(|value| value.floor() as i32);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let point = [x + dx, y + dy, z + dz];
                    let [x, y, z] = point;
                    let state = game.world.block(x, y, z);
                    let facts = game.res.facts().get(state);
                    if facts.name.as_ref() != crate::game::mechanics_redstone::BUTTON
                        || !blocks.state(state).is_some_and(|state| {
                            state
                                .properties
                                .get("powered")
                                .is_some_and(|powered| powered == "false")
                        })
                    {
                        continue;
                    }
                    let close = facts.outline.iter().any(|bounds| {
                        let local = [body.x - x as f64, body.y - y as f64, body.z - z as f64];
                        let distance: f64 = (0..3)
                            .map(|axis| {
                                let value = local[axis];
                                (value - value.clamp(bounds[axis], bounds[axis + 3])).powi(2)
                            })
                            .sum();
                        distance < 0.55 * 0.55
                    });
                    if close {
                        presses.insert(point);
                    }
                }
            }
        }
    }
    for [x, y, z] in presses {
        let state = game.world.block(x, y, z);
        game.with_level(|blocks, level, ticks| {
            blocks.use_without_item(
                level,
                ticks,
                state,
                BlockHit {
                    block: BlockPos::new(x, y, z),
                    location: Vec3::new(x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5),
                    direction: Direction::Up,
                    inside: false,
                },
                PlayerContext {
                    yaw: 0.0,
                    pitch: 0.0,
                    may_build: true,
                    can_eat: false,
                    game_master: false,
                    respawn_point: None,
                },
            );
        });
    }
}

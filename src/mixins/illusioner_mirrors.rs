fn draw_illusioner_mirrors(
    game: &Game<'_>,
    frame: &MobDrawFrame<'_>,
    range: &std::ops::Range<usize>,
    vertices: &mut Vec<Vertex>,
) -> core::ops::ControlFlow<()> {
    let draw_mirrored_model = |mob: &Mob, vertices: &mut Vec<Vertex>| {
        let frame = &frame.living;
        use sunrise_client::mobs::{
            illusioner::{Illusions, offsets},
            render::{FrameDraw, render_with_frame},
        };

        let center = glam::DVec3::new(mob.position.x, mob.position.y, mob.position.z);
        let (width, height, _) = mob.dims();
        let distance = (2.0 * width + height) / 3.0 * 64.0 * frame.scale;
        if game.hides_as_camera(mob.id)
            || !game.entity_section_visible(center, frame.now)
            || center.distance_squared(frame.camera) >= distance * distance
        {
            return;
        }
        let atlas = &game.gui.atlas;
        let texture = |name: &str| atlas.sprites.get(name).map(|r| [r.u0, r.v0, r.u1, r.v1]);
        let data = super::humanoid_setup_anim::HiddenLayersData {
            game,
            hidden_layers: super::stock_layer_mask::StockLayerMask::EMPTY,
        };
        let first = vertices.len();
        game.mark_motion(first, (1 << 32) | u64::from(mob.id));
        game.mark_entity(first, &mob.kind.id);
        game.rendered_mobs.set(game.rendered_mobs.get() + 1);
        // Stock starts the mirror spell with four zero offsets. Until its
        // first real shuffle, give the images a separated formation.
        let spread;
        let model = if offsets(mob, frame.alpha as f32).iter()
            .all(|at| at[0].abs() < 0.75 && at[2].abs() < 0.75)
        {
            let angle = f64::from(mob.id % 8) * std::f64::consts::FRAC_PI_8;
            let (sin, cos) = angle.sin_cos();
            let positions = [[-1.8, -1.4], [1.8, -1.4], [-1.8, 1.4], [1.8, 1.4]]
                .map(|[x, z]| [x * cos - z * sin, 0.0, x * sin + z * cos]);
            spread = {
                let mut mirrored = mob.clone();
                mirrored.extra.illusions = Some(Illusions { ticks: 0, offsets: [positions; 2] });
                mirrored
            };
            &spread
        } else {
            mob
        };
        render_with_frame(
            model,
            frame.alpha as f32,
            frame.camera,
            &texture,
            game.mob_packed_light(mob, frame.alpha),
            &data,
            &[],
            &mut FrameDraw::default(),
            vertices,
        );
        if let Some(color) = game.mob_outline(mob) {
            game.mark_outline(&vertices[first..], color);
        } else {
            game.cull_entity_vertices(vertices, first);
        }
    };

    let mut start = range.start;
    let mut handled = false;
    for (index, mob) in range.clone().zip(&game.mobs[range.clone()]) {
        if mob.species() != Species::Illusioner || !mob.is_invisible() {
            continue;
        }
        if start < index {
            if frame.precheck {
                game.mob_run::<true>(&frame.living, start..index, vertices);
            } else {
                game.mob_run::<false>(&frame.living, start..index, vertices);
            }
        }
        draw_mirrored_model(mob, vertices);
        start = index + 1;
        handled = true;
    }
    if !handled {
        return core::ops::ControlFlow::Continue(());
    }
    if start < range.end {
        if frame.precheck {
            game.mob_run::<true>(&frame.living, start..range.end, vertices);
        } else {
            game.mob_run::<false>(&frame.living, start..range.end, vertices);
        }
    }
    core::ops::ControlFlow::Break(())
}

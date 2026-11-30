//! Original wind-driven tumbleweeds. No code, model or texture from the reference mod.
use crate::{LEVEL, regions, world};
use mod_api::*;
const ID: &str = "strangely_charming:tumbleweed";
pub fn spawn(h: &mut dyn ServerHost, tick: u64) {
    if tick % 100 != 0 {
        return;
    }
    for p in h.players().server_players() {
        let (Some(level), Some(pos)) = (p.level(h), p.entity().position(h)) else {
            continue;
        };
        if level.dimension_id() != LEVEL
            || p.game_mode(h) == Some(GameMode::Spectator)
            || matches!(
                level.game_rule(h, "spawn_mobs"),
                Ok(Some(GameRuleValue::Bool(false)))
            )
        {
            continue;
        }
        let seed = level.seed(h).unwrap_or(0);
        let (x, z) = (pos[0].floor() as i32, pos[2].floor() as i32);
        if regions::at(seed, x, z) != 2 {
            continue;
        }
        let count = level
            .entities_in(
                h,
                [pos[0] - 80., pos[1] - 48., pos[2] - 80.],
                [pos[0] + 80., pos[1] + 48., pos[2] + 80.],
            )
            .unwrap_or_default()
            .iter()
            .filter(|e| e.kind(h).map(|k| k.id(h).owned_id()).as_deref() == Some(ID))
            .count();
        if count >= 6 {
            continue;
        }
        let n = regions::hash(seed ^ tick as i64, x, z);
        let angle = (n % 6283) as f64 / 1000.;
        let (a, b) = (
            x + (angle.cos() * 42.) as i32,
            z + (angle.sin() * 42.) as i32,
        );
        let y = world::ground(seed, a, b) + 1;
        if regions::at(seed, a, b) != 2
            || !level.is_loaded(h, [a, y, b])
            || level
                .block(h, [a, y, b])
                .is_none_or(|k| k.id(h).owned_id() != "minecraft:air")
        {
            continue;
        }
        if let Some(e) = level.spawn_mob(
            h,
            ID,
            [a as f64 + 0.5, y as f64, b as f64 + 0.5],
            SpawnReason::Natural,
        ) {
            if let Some(m) = h.mob(e) {
                m.set_no_ai(h, true);
            }
        }
    }
}
pub fn tick(h: &mut dyn ServerHost, e: EntityRef) {
    if let Some(m) = h.mob(e) {
        if m.no_ai(h) != Some(true) {
            m.set_no_ai(h, true);
        }
    }
    let (Some(p), Some(level)) = (e.position(h), e.level(h)) else {
        return;
    };
    let age = e.tick_count(h).unwrap_or(0);
    if age > 2400 {
        e.discard(h);
        return;
    }
    let pos = p.map(|v| v.floor() as i32);
    let water = level.block(h, pos).is_some_and(|b| {
        matches!(
            b.id(h).owned_id().as_str(),
            "minecraft:water" | "strangely_charming:strange_water" | "strangely_charming:rosewater"
        )
    });
    if water {
        e.set_velocity(h, [0.; 3]);
        return;
    }
    let old = e.velocity(h).unwrap_or([0.; 3]);
    let wind = crate::wind::sample(level.game_time(h).unwrap_or(0), p[0], p[2], 2);
    let speed = 0.12 + wind.speed * 0.16;
    let mut velocity = [
        old[0] * 0.92 + wind.vector[0] * speed * 0.08,
        (old[1] - 0.035).max(-0.5),
        old[2] * 0.92 + wind.vector[1] * speed * 0.08,
    ];
    let mut next = p;
    // NoAI deliberately has no vanilla travel. Sweep our small body against real block
    // collision shapes in substeps, then publish the resulting server position and motion.
    for axis in [1, 0, 2] {
        let steps = (velocity[axis].abs() / 0.15).ceil().max(1.) as usize;
        let delta = velocity[axis] / steps as f64;
        for _ in 0..steps {
            let mut trial = next;
            trial[axis] += delta;
            if clear(h, level, trial) {
                next = trial;
            } else {
                if axis != 1 {
                    let grounded = !clear(h, level, [next[0], next[1] - 0.2, next[2]]);
                    let raised = [next[0], next[1] + 1.001, next[2]];
                    let stepped = [trial[0], next[1] + 1.001, trial[2]];
                    if grounded && clear(h, level, raised) && clear(h, level, stepped) {
                        next = stepped;
                        velocity[1] = 0.;
                        continue;
                    }
                }
                velocity[axis] = if axis == 1 {
                    if delta < 0. { 0.16 } else { 0. }
                } else {
                    -velocity[axis] * 0.65
                };
                break;
            }
        }
    }
    if level.is_loaded(h, next.map(|v| v.floor() as i32)) {
        e.teleport_to(h, next, None);
        e.set_velocity(h, velocity);
    }
}
fn clear(h: &dyn ServerHost, l: LevelRef, p: [f64; 3]) -> bool {
    let min = [p[0] - 0.35, p[1] + 0.001, p[2] - 0.35];
    let max = [p[0] + 0.35, p[1] + 0.70, p[2] + 0.35];
    for x in min[0].floor() as i32..=max[0].floor() as i32 {
        for y in min[1].floor() as i32..=max[1].floor() as i32 {
            for z in min[2].floor() as i32..=max[2].floor() as i32 {
                let pos = [x, y, z];
                let Some(state) = l.block_state(h, pos) else {
                    return false;
                };
                let Some(boxes) = crate::dev_compat::block_shape(h, l, state, pos, BlockShapeKind::Collision) else {
                    return false;
                };
                for b in boxes {
                    if (0..3)
                        .all(|i| min[i] < pos[i] as f64 + b[i + 3] && max[i] > pos[i] as f64 + b[i])
                    {
                        return false;
                    }
                }
            }
        }
    }
    true
}

pub fn draw(
    e: &MobRender<'_>,
    camera_rotation: [f32; 2],
    d: &mut dyn BlockEntityDrawContext,
) -> bool {
    if e.kind != ID {
        return false;
    }
    let size = 0.72 + (e.id % 5) as f32 * 0.055;
    d.translate([0., size * 0.5, 0.]);
    d.rotate_about(
        [0., 1., 0.],
        e.body_yaw - camera_rotation[0] + 180.,
        [0.; 3],
    );
    d.rotate_about([1., 0., 0.], -camera_rotation[1], [0.; 3]);
    d.rotate_about([0., 0., 1.], e.age * 7., [0.; 3]);

    // One textured sprite faces the viewer while it rolls. Intersecting doubled quads
    // fought at their shared seam; this keeps the silhouette without coplanar surfaces.
    let r = size * 0.5;
    d.quad(
        "strangely_charming:entity/tumbleweed_tw",
        [[-r, r, 0.], [-r, -r, 0.], [r, -r, 0.], [r, r, 0.]],
        [0., 0., 16., 16.],
        0xffffff,
    );
    true
}

/// Vanilla dead bushes don't random-tick. Sample loaded surface columns with the
/// server RNG cadence instead; commit a replacement before uprooting its source.
pub fn bushes(h: &mut dyn ServerHost, tick: u64) {
    if tick % 20 != 0 {
        return;
    }
    let players = h.players().server_players();
    for p in &players {
        let (Some(l), Some(pos)) = (p.level(h), p.entity().position(h)) else {
            continue;
        };
        if l.dimension_id() != LEVEL {
            continue;
        }
        let seed = l.seed(h).unwrap_or(0);
        if regions::at(seed, pos[0] as i32, pos[2] as i32) != 2 {
            continue;
        }
        if l.entities_in(
            h,
            [pos[0] - 80., pos[1] - 40., pos[2] - 80.],
            [pos[0] + 80., pos[1] + 40., pos[2] + 80.],
        )
        .unwrap_or_default()
        .iter()
        .filter(|e| e.kind(h).map(|k| k.id(h).owned_id()).as_deref() == Some(ID))
        .count()
            >= 8
        {
            continue;
        }
        for sample in 0..12 {
            let n = regions::hash(seed ^ tick as i64, sample, p.uuid() as i32);
            if n % 4 != 0 {
                continue;
            }
            let x = pos[0] as i32 + (n % 97) as i32 - 48;
            let z = pos[2] as i32 + ((n >> 17) % 97) as i32 - 48;
            let y = world::ground(seed, x, z) + 1;
            let from = [x, y, z];
            if l.block(h, from)
                .is_none_or(|b| b.id(h).owned_id() != "minecraft:dead_bush")
            {
                continue;
            }
            let mut dest = None;
            for attempt in 0..24 {
                let roll = regions::hash(n as i64, attempt, 907);
                let a = (roll % 6283) as f64 / 1000.;
                let radius = 48. + ((roll >> 20) % 32) as f64;
                let x = (pos[0] + a.cos() * radius).floor() as i32;
                let z = (pos[2] + a.sin() * radius).floor() as i32;
                let q = [x, world::ground(seed, x, z) + 1, z];
                if regions::at(seed, x, z) != 2 || !l.is_loaded(h, q) {
                    continue;
                }
                if players
                    .iter()
                    .filter(|p| p.level(h) == Some(l))
                    .filter_map(|p| p.entity().position(h))
                    .any(|p| (p[0] - x as f64).hypot(p[2] - z as f64) < 40.)
                {
                    continue;
                }
                if l.block(h, q).is_some_and(|b| b.id(h).owned_id() == "minecraft:air")
                    && l.block(h, [x, q[1] - 1, z]).is_some_and(|b| {
                        matches!(
                            b.id(h).owned_id().as_str(),
                            "strangely_charming:olivine_sand"
                                | "minecraft:sand"
                                | "minecraft:red_sand"
                        )
                    })
                {
                    dest = Some(q);
                    break;
                }
            }
            let (Some(q), Some(air), Some(bush)) = (
                dest,
                h.block_state_id("minecraft:air"),
                h.block_state_id("minecraft:dead_bush"),
            ) else {
                continue;
            };
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            if l.set_block(h, q, bush, flags) != Ok(true) {
                continue;
            }
            if let Some(e) = l.spawn_mob(
                h,
                ID,
                [x as f64 + 0.5, y as f64, z as f64 + 0.5],
                SpawnReason::Event,
            ) {
                if l.set_block(h, from, air, flags) == Ok(true) {
                    if let Some(m) = h.mob(e) {
                        m.set_no_ai(h, true);
                    }
                    break;
                }
                e.discard(h);
            }
            let _ = l.set_block(h, q, air, flags);
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _, EntitySnapshot as _};

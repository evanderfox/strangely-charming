//! Stock server movement for the Blighted City's roof encounter.
use mod_api::*;

pub const MARKER: &str = "sc_roof_jumper";
const AIRBORNE: &str = "sc_roof_jumper_leap";

pub fn tick(host: &mut dyn ServerHost, entity: EntityRef) {
    if !entity.tags(host).is_some_and(|tags| tags.contains(MARKER)) {
        return;
    }
    let (Some(level), Some(at), Some(body)) =
        (entity.level(host), entity.position(host), host.living(entity))
    else { return };
    if level.dimension_id() != crate::LEVEL || body.alive(host) != Some(true) {
        return;
    }
    let feet = at.map(|part| part.floor() as i32);
    let leaping = entity.tags(host).is_some_and(|tags| tags.contains(AIRBORNE));
    let disabled = host.effect_key("minecraft:weakness")
        .is_some_and(|weakness| body.effect(host, weakness).is_some())
        || level.brightness(host, LightLayer::Block, feet).is_none_or(|light| light >= 5);
    if disabled {
        if leaping { entity.remove_tag(host, AIRBORNE); }
        return;
    }
    if entity.on_ground(host) != Some(true) {
        return;
    }
    if leaping {
        entity.remove_tag(host, AIRBORNE);
        if level.explode(host, Some(entity), at, 2.5, true,
                         ExplosionInteraction::Mob, ExplosionSettings::default()).is_ok() {
            entity.discard(host);
        }
        return;
    }
    let Some(seed) = level.seed(host) else { return };
    if feet[1] < 89 || crate::regions::at(seed, feet[0], feet[2]) != 3 {
        return;
    }
    let target = host.players().server_players().into_iter()
        .filter(|player| player.level(host) == Some(level)
            && matches!(player.game_mode(host), Some(GameMode::Survival | GameMode::Adventure)))
        .filter_map(|player| player.entity().position(host))
        .filter(|target| (75.0..=89.0).contains(&target[1]) && at[1] - target[1] >= 5.0)
        .map(|target| {
            let distance = (at[0] - target[0]).hypot(at[2] - target[2]);
            (target, distance)
        })
        .filter(|(_, distance)| (1.0..=18.0).contains(distance))
        .min_by(|left, right| left.1.total_cmp(&right.1));
    let Some((target, distance)) = target else { return };
    let dx = (target[0] - at[0]) / distance;
    let dz = (target[2] - at[2]) / distance;
    let edge = [(1.3, 1), (1.8, 2), (2.3, 3)].into_iter().all(|(ahead, depth)| {
        let pos = [(at[0] + dx * ahead).floor() as i32, feet[1] - depth,
                   (at[2] + dz * ahead).floor() as i32];
        level.block(host, pos).is_some_and(|block| block.id(host).owned_id() == "minecraft:air")
    });
    if !edge {
        return;
    }
    let speed = (0.5 + 0.025 * distance).min(0.95);
    if entity.set_velocity(host, [dx * speed, 0.58, dz * speed]) {
        entity.add_tag(host, AIRBORNE);
        let sound = [target[0] - dx * 3.0, target[1] + 1.5, target[2] - dz * 3.0];
        let _ = level.play_sound(host, "strangely_charming:entity.roof_jumper.descent",
                                   sound, SoundSource::Hostile, 1., 1., None);
    }
}

use crate::dev_compat::{OwnedResourceId as _};

//! Dry local storms and per-player charge, independent of global weather.
use mod_api::*;
use std::{
    collections::BTreeMap,
    sync::{Mutex, OnceLock},
};
#[derive(Default)]
struct Charge {
    elapsed: u64,
    last: u64,
}
static RODS: Mutex<Vec<(LevelRef, [i32; 3], u64)>> = Mutex::new(Vec::new());
static CHARGES: Mutex<BTreeMap<u128, Charge>> = Mutex::new(BTreeMap::new());
static STATIC: OnceLock<EffectKey> = OnceLock::new();
static SPARK: OnceLock<ParticleKey> = OnceLock::new();
pub fn register(r: &mut dyn Registrar) {
    STATIC.get_or_init(|| r.effect_key("strangely_charming:static"));
    SPARK.get_or_init(|| r.particle_key("minecraft:electric_spark"));
}
pub fn tick(h: &mut dyn ServerHost, tick: u64) {
    let Some(&effect) = STATIC.get() else {
        return;
    };
    RODS.lock().unwrap().retain(|&(l, q, due)| {
        if tick < due {
            return true;
        }
        if l.block(h, q)
            .is_some_and(|b| b.id(h).owned_id() == "minecraft:lightning_rod")
        {
            l.block_tick(h, q);
        }
        false
    });
    let mut visited = Vec::new();
    let mut charges = CHARGES.lock().unwrap();
    let players = h.players().server_players();
    charges.retain(|id, _| players.iter().any(|p| p.uuid() == *id));
    for p in players {
        let (Some(l), Some(at), Some(living)) =
            (p.level(h), p.entity().position(h), h.living(p.entity()))
        else {
            continue;
        };
        let seed = l.seed(h).unwrap_or(0);
        let thunder = crate::config::game().local_storms
            && l.dimension_id() == crate::LEVEL
            && crate::regions::at(seed, at[0] as i32, at[2] as i32) == 2;
        let armored = living.attribute_value(h, "minecraft:armor").is_some_and(|value| value > 0.);
        if thunder
            && armored
            && l.can_see_sky(h, at.map(|v| v.floor() as i32)) == Some(true)
            && living.alive(h) == Some(true)
            && p.game_mode(h) != Some(GameMode::Spectator)
        {
            if tick % 20 == 0 || living.effect(h, effect).is_none() {
                let gained = living.effect(h, effect).is_none();
                living.add_effect(h, &ActiveEffect::new(effect, 1200, 0, false, false, true));
                if gained { crate::loremaster::event(h, p, "gain_static", 1); }
            }
            // One spark every eight ticks: one quarter of the usual two-tick effect cadence.
            if tick % 8 == ((p.uuid() as u64) % 8) {
                if let Some(&key) = SPARK.get() {
                    l.send_particles(
                        h,
                        &ParticleOptions::simple(key),
                        None,
                        [at[0], at[1] + 0.9, at[2]],
                        [0.3, 0.5, 0.3],
                        0.015,
                        1,
                    );
                }
            }
            let charge = charges.entry(p.uuid()).or_default();
            if tick < charge.last || tick - charge.last > 2 {
                charge.elapsed = 0;
            }
            charge.last = tick;
            charge.elapsed += 1;
            // Forty seconds of warning, then an increasing per-second hazard. A strike
            // is guaranteed by three minutes; shelter or removing armor resets it.
            let seconds = charge.elapsed / 20;
            let weather =
                crate::wind::sample(l.game_time(h).unwrap_or(tick as i64), at[0], at[2], 2);
            let roll =
                crate::regions::hash(seed ^ tick as i64, p.uuid() as i32, (p.uuid() >> 64) as i32);
            if tick % 20 == 0
                && seconds >= 40
                && (seconds >= 180
                    || roll % 1000
                        < ((seconds - 39) as f64 * (1. + weather.thunder as f64)).min(180.) as u64)
            {
                let pos = at.map(|v| v.floor() as i32);
                // Vanilla findLightningTargetAround searches exposed lightning rods
                // within128 blocks. Only accept its rod result, not another living mob.
                let rod = l.lightning_target(h, pos).and_then(|q| {
                    let below = [q[0], q[1] - 1, q[2]];
                    l.block(h, below)
                        .filter(|b| b.id(h).owned_id() == "minecraft:lightning_rod")
                        .map(|_| below)
                });
                if let Some(q) = rod {
                    l.strike_lightning(
                        h,
                        [q[0] as f64 + 0.5, q[1] as f64 + 1., q[2] as f64 + 0.5],
                        true,
                    );
                    l.level_event(h, 3002, q, 1);
                    let facing = l.block_property(h, q, "facing").unwrap_or("up".into());
                    if let Some(state) = h.block_state_id(&format!(
                        "minecraft:lightning_rod[facing={facing},powered=true]"
                    )) {
                        let _ = l.set_block(
                            h,
                            q,
                            state,
                            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                        );
                        // The block's own scheduled tick restores its redstone state.
                        RODS.lock().unwrap().push((l, q, tick + 8));
                    }
                } else if l.strike_lightning(h, at, true) {
                    if let Some(name) = p.name(h).map(str::to_owned) {
                        h.commands().run_command(&format!(
                            "damage {name} 4 strangely_charming:static_lightning"
                        ));
                    }
                }
                charge.elapsed = 0;
            }
        } else {
            charges.remove(&p.uuid());
            if living.effect(h, effect).is_some() {
                let sheltered = thunder && armored && living.effect(h, effect).is_some()
                && l.can_see_sky(h, at.map(|v| v.floor() as i32)) == Some(false);
            living.remove_effect(h, effect);
            if sheltered { crate::loremaster::tracking::static_grounded(h, p); }
            }
        }
        if !thunder
            || tick % 600 != 0
            || visited
                .iter()
                .any(|v: &[f64; 3]| (v[0] - at[0]).hypot(v[2] - at[2]) < 128.)
        {
            continue;
        }
        if !crate::config::game().local_storms
            || crate::wind::sample(l.game_time(h).unwrap_or(tick as i64), at[0], at[2], 2).thunder
                < 0.25
        {
            continue;
        }
        visited.push(at);
        let n = crate::regions::hash(seed ^ tick as i64, at[0] as i32, at[2] as i32);
        let a = (n % 6283) as f64 / 1000.;
        let x = at[0] + a.cos() * 64.;
        let z = at[2] + a.sin() * 64.;
        if crate::regions::at(seed, x as i32, z as i32) == 2
            && l.is_loaded(h, [x as i32, 80, z as i32])
        {
            let y = crate::world::ground(seed, x as i32, z as i32) as f64 + 1.;
            l.strike_lightning(h, [x, y, z], true);
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _, OwnedEquipment as _};

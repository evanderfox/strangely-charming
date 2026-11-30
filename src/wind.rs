//! Original shared wind field. No Weather2/LivingWind code or assets are bundled.
//! Server and clients sample world time and coordinates; there is no per-player RNG.
use mod_api::*;
use std::sync::{
    Mutex,
    atomic::{AtomicU32, Ordering},
};
static EXPOSURE: AtomicU32 = AtomicU32::new(0x3f800000);
pub fn shelter() -> f32 {
    f32::from_bits(EXPOSURE.load(Ordering::Relaxed))
}
#[derive(Clone, Copy, Debug)]
pub struct Weather {
    pub vector: [f64; 2],
    pub speed: f64,
    pub sand: f32,
    pub thunder: f32,
}
fn blend(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
pub fn sample(time: i64, x: f64, z: f64, kind: usize) -> Weather {
    let epoch = time.div_euclid(7200);
    // Broad neighboring cells blend continuously, so crossing a chunk is not a gust.
    let a = crate::regions::hash(0x57494e44, epoch as i32, 0);
    let b = crate::regions::hash(0x57494e44, epoch as i32 + 1, 0);
    let t = blend(time.rem_euclid(7200) as f64 / 7200.);
    let angle = (a % 6283) as f64 / 1000.;
    let next = (b % 6283) as f64 / 1000.;
    let mut v = [
        angle.cos() * (1. - t) + next.cos() * t,
        angle.sin() * (1. - t) + next.sin() * t,
    ];
    let len = v[0].hypot(v[1]).max(0.01);
    v = v.map(|n| n / len);
    let phase = (time as f64 + x * 0.21 + z * 0.13).rem_euclid(9600.);
    let sand = (blend((phase - 2400.) / 400.) * (1. - blend((phase - 4800.) / 500.))) as f32;
    let thunder = (blend((phase - 6200.) / 400.) * (1. - blend((phase - 8800.) / 500.))) as f32;
    let base = [0.30, 0.52, 0.72, 0.22, 0.12][kind.min(4)];
    let gust = 0.83 + 0.17 * (time as f64 * 0.017 + x * 0.003).sin();
    Weather {
        vector: v,
        speed: (base
            + if kind == 2 {
                sand as f64 * 0.65 + thunder as f64 * 0.25
            } else {
                0.
            })
            * gust,
        sand: if kind == 2 { sand } else { 0. },
        thunder: if kind == 2 { thunder } else { 0. },
    }
}
/// A bounded upwind ray fan. Opaque roofs and walls protect; leaves leak some wind.
/// Re-evaluated every half second, so doors/building changes take effect promptly.
fn exposure(h: &dyn ClientHost, l: LevelRef, p: [f64; 3], v: [f64; 2]) -> f64 {
    let mut open = 0.;
    for offset in [-1.2, 0., 1.2] {
        let mut transmission: f64 = 1.;
        for d in [1., 2., 4., 7., 11.] {
            let q = [
                (p[0] - v[0] * d - v[1] * offset).floor() as i32,
                (p[1] + 0.5).floor() as i32,
                (p[2] - v[1] * d + v[0] * offset).floor() as i32,
            ];
            let Some(block) = l.block(h, q) else {
                transmission = 0.;
                break;
            };
            let id = block.id(h).owned_id();
            if id.ends_with("leaves") {
                transmission *= 0.65;
            } else if !matches!(
                id.as_str(),
                "minecraft:air"
                    | "minecraft:cave_air"
                    | "minecraft:short_grass"
                    | "minecraft:tall_grass"
                    | "minecraft:vine"
                    | "minecraft:dead_bush"
                    | "minecraft:fire"
                    | "minecraft:fern"
                    | "minecraft:large_fern"
                    | "minecraft:light"
            ) && !id.ends_with("_flower")
            {
                transmission = 0.;
                break;
            }
        }
        open += transmission;
    }
    let roof = l.can_see_sky(h, p.map(|v| v.floor() as i32)) == Some(true);
    (open / 3.) * if roof { 1. } else { 0.18 }
}
#[derive(Default)]
struct State {
    last: Option<i64>,
    shelter: f64,
    at: [f64; 3],
    next: i64,
    streak: Option<ParticleKey>,
    sand: Option<ParticleKey>,
    ash: Option<ParticleKey>,
}
#[derive(Default)]
pub struct Wind(Mutex<State>);
impl Wind {
    pub fn register(&self, r: &mut dyn Registrar) {
        let mut s = self.0.lock().unwrap();
        s.streak = Some(r.particle_key("strangely_charming:wind_streak"));
        s.sand = Some(r.particle_key("minecraft:dust_plume"));
        s.ash = Some(r.particle_key("minecraft:ash"));
    }
    pub fn tick(&self, h: &mut dyn ClientHost, underground: crate::underground::Context) {
        let mut s = self.0.lock().unwrap();
        if h.dimension() != crate::LEVEL {
            s.last = None;
            s.next = 0;
            return;
        }
        let (Some(clock), Some(p), Some(l)) = (
            h.clock(),
            h.camera_entity().and_then(|e| e.position(h)),
            h.level(crate::LEVEL),
        ) else {
            return;
        };
        if h.is_paused() || s.last == Some(clock.game_time) {
            return;
        }
        s.last = Some(clock.game_time);
        let kind = l
            .client_biome(h, [p[0] as i32, 64, p[2] as i32])
            .and_then(|b| crate::regions::NAMES.iter().position(|n| b.ends_with(n)))
            .unwrap_or(0);
        let w = sample(clock.game_time, p[0], p[2], kind);
        if clock.game_time >= s.next || (p[0] - s.at[0]).hypot(p[2] - s.at[2]) > 3. {
            s.next = clock.game_time + 10;
            s.at = p;
            s.shelter = exposure(h, l, p, w.vector);
            EXPOSURE.store((s.shelter as f32).to_bits(), Ordering::Relaxed);
        }
        if underground.thunderwaste_mine() || underground.roseveil_dungeon() || !crate::config::visual().wind_particles {
            return;
        }
        let gliding = gliding_in_wind(h);
        if kind != 2 && kind != 3 && !gliding { return; }
        let count = ((2. + w.speed * 5. + w.sand as f64 * 24.) * s.shelter).round() as u64;
        for i in 0..count.min(32) {
            let n = crate::regions::hash(clock.game_time ^ 0x818e, i as i32, 89);
            let q = [
                p[0] - 12. + (n % 240) as f64 / 10.,
                p[1] - 2. + ((n >> 13) % 85) as f64 / 10.,
                p[2] - 12. + ((n >> 30) % 240) as f64 / 10.,
            ];
            if !l
                .block(h, q.map(|v| v.floor() as i32))
                .is_some_and(|b| b.id(h).owned_id() == "minecraft:air")
            {
                continue;
            }
            let key = if kind == 3 {
                s.ash
            } else if kind == 2 && i % 3 != 0 {
                s.sand
            } else if gliding {
                s.streak
            } else {
                None
            };
            if let Some(key) = key {
                h.add_particle(
                    &ParticleOptions::simple(key),
                    q,
                    [
                        w.vector[0] * w.speed * 0.3,
                        0.008,
                        w.vector[1] * w.speed * 0.3,
                    ],
                );
            }
        }
    }
}
pub fn client_weather(h: &dyn ClientHost) -> Option<Weather> {
    if h.dimension() != crate::LEVEL {
        return None;
    }
    let p = h.camera_entity()?.position(h)?;
    let l = h.level(crate::LEVEL)?;
    let t = h.clock()?.game_time;
    let kind = l
        .client_biome(h, [p[0] as i32, 64, p[2] as i32])
        .and_then(|b| crate::regions::NAMES.iter().position(|n| b.ends_with(n)))?;
    let mut w = sample(t, p[0], p[2], kind);
    if !crate::config::storms() {
        w.sand = 0.;
        w.thunder = 0.;
    }
    Some(w)
}

use crate::dev_compat::{OwnedResourceId as _};

pub fn gliding_in_wind(h: &dyn ClientHost) -> bool {
    h.local_player().and_then(|p| h.living(p.entity()))
        .is_some_and(|living| crate::portable::has_wind_in_flight(h, living))
}

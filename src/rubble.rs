//! Materialize sparse worldgen rubble as client-ticking smoke sources.
use crate::regions::hash;
use mod_api::*;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, OnceLock},
};

pub const ID: &str = "strangely_charming:rubble";
pub const MARKER: &str = "strangely_charming:rubble_marker";
pub const BURNING: &str = "strangely_charming:burning_rubble";
pub const BURNING_MARKER: &str = "strangely_charming:burning_rubble_marker";
const SMOKE: &str = "strangely_charming:rubble_smoke";
const FOG: &str = "strangely_charming:rubble_fog";
const COLUMN: &str = "strangely_charming:burning_rubble_smoke";
const COVERAGE_LEVELS: u32 = 16;
const PLUME_SHAPES: u32 = 8;
// One prevailing wind in world coordinates, independent of block facing.
const WIND: [f64; 2] = [0.94, -0.34];
static CAMPFIRE: OnceLock<(BlockEntityTypeKey, BlockKey)> = OnceLock::new();
type Sites = [[i32; 2]; 16];
static RELIGHT: Mutex<Vec<(LevelDimension, [i32; 3], BlockState)>> = Mutex::new(Vec::new());

pub fn sites(seed: i64, [cx, cz]: [i32; 2]) -> Option<Sites> {
    let roll = hash(seed ^ 0x41c70, cx.div_euclid(4), cz.div_euclid(4));
    if cx.rem_euclid(4) != (roll & 3) as i32 || cz.rem_euclid(4) != ((roll >> 2) & 3) as i32 {
        return None;
    }
    Some(std::array::from_fn(|i| {
        [
            cx * 16 + 2 + (i % 4) as i32 * 3 + ((roll >> (8 + i)) % 3) as i32,
            cz * 16 + 2 + (i / 4) as i32 * 3 + ((roll >> (24 + i)) % 3) as i32,
        ]
    }))
}

#[derive(Default)]
pub struct Generated(Mutex<VecDeque<Sites>>);

impl Generated {
    pub fn clear(&self) {
        self.0.lock().unwrap().clear();
        RELIGHT.lock().unwrap().clear();
    }

    pub fn loaded(&self, h: &dyn ServerHost, e: &ChunkLoadEvent<'_>) {
        if e.dimension != crate::LEVEL {
            return;
        }
        let Some(seed) = h.level(crate::LEVEL).and_then(|level| level.seed(h)) else {
            return;
        };
        let [cx, cz] = e.chunk;
        if crate::city::inside(seed, cx * 16 + 8, cz * 16 + 8)
            && let Some(sites) = sites(seed, e.chunk)
        {
            self.0.lock().unwrap().push_back(sites);
        }
    }

    pub fn tick(&self, h: &mut dyn ServerHost) {
        let relights = std::mem::take(&mut *RELIGHT.lock().unwrap());
        for (dimension, pos, observed) in relights {
            let metadata = h.block_states();
            if observed.property(&metadata, "lit") == Ok(Some("false"))
                && observed.property(&metadata, "waterlogged") == Ok(Some("false"))
                && let Ok(lit) = observed.with(&metadata, "lit", "true")
                && let Some(level) = h.level(dimension.key().id())
                && level.block_state(h, pos) == Some(observed)
            {
                let _ = level.set_block(h, pos, lit, BlockUpdateFlags::CLIENTS);
            }
        }
        if self.0.lock().unwrap().is_empty() {
            return;
        }
        let (Some(level), Some(cold), Some(hot)) = (
            h.level(crate::LEVEL),
            h.block_state_id(ID),
            h.block_state_id(BURNING),
        ) else {
            return;
        };
        for _ in 0..4 {
            let Some(sites) = self.0.lock().unwrap().pop_front() else {
                break;
            };
            for [x, z] in sites {
                if !level.is_loaded(h, [x, 80, z]) {
                    break;
                }
                for y in 71..=132 {
                    let at = [x, y, z];
                    let state = match level.block(h, at).map(|block| block.id(h).owned_id()).as_deref() {
                        Some(MARKER) => cold,
                        Some(BURNING_MARKER) => hot,
                        _ => continue,
                    };
                    let _ = level.set_block(h, at, state, BlockUpdateFlags::CLIENTS);
                }
            }
        }
    }
}

struct Burning(BlockKey);
#[mod_api::sunrise_part]
impl BlockPart for Burning {
    fn on_block_state_change(&self, side: LevelSide<'_>, e: &mut OnBlockStateChangeEvent) {
        if !matches!(side, LevelSide::Server(_)) || e.new.block() != self.0 {
            return;
        }
        RELIGHT
            .lock()
            .unwrap()
            .push((e.dimension, [e.pos.x, e.pos.y, e.pos.z], e.new));
    }
}

struct Emitter;
#[mod_api::sunrise_part]
impl BlockPart for Emitter {}
#[mod_api::sunrise_part]
impl BlockEntityPart for Emitter {
    fn block_entity_client_tick(
        &self,
        e: &mut BlockEntityClientTickEvent<'_>,
    ) {
        let Some([x, y, z]) = e.subject.with_view(|view| view.position()) else { return };
        let h = e.subject.host();
        let at = [x as f64 + 0.5, y as f64 + 0.55, z as f64 + 0.5];
        let (Some(p), Some(t), Some(key)) = (
            h.camera_entity().and_then(|e| e.position(h)),
            h.level(h.dimension()).and_then(|l| l.game_time(h)),
            SMOKE_TYPE.get(),
        ) else {
            return;
        };
        if (t + x as i64 + z as i64).rem_euclid(4) != 0
            || p.into_iter()
                .zip(at)
                .map(|(p, a)| (p - a).powi(2))
                .sum::<f64>()
                > 88.0_f64.powi(2)
        {
            return;
        }
        let roll = hash(t, x, z);
        let drift = |n: u64| (n % 201) as f64 / 4500. - 0.022;
        h.add_particle(
            &key.options(()),
            at,
            [
                drift(roll),
                0.065 + ((roll >> 20) % 20) as f64 / 750.,
                drift(roll >> 9),
            ],
        );
        if (t + x as i64 + z as i64).rem_euclid(20) == 0
            && let Some(&fog) = FOG_TYPE.get()
        {
            let angle = (roll % 6283) as f64 / 1000.;
            let radius = 1.8 + ((roll >> 16) % 310) as f64 / 100.;
            h.add_particle(
                &fog.options(()),
                [
                    at[0] + angle.cos() * radius,
                    at[1] + 0.6 + ((roll >> 27) % 220) as f64 / 100.,
                    at[2] + angle.sin() * radius,
                ],
                [angle, 0., 0.],
            );
        }
    }
}

struct Plume;
struct PlumeParticle;
impl ParticleProvider for Plume {
    fn create_particle(&self, _: &mut ParticleSpawn<'_, ()>, _: &mut dyn ParticleTickView) -> Option<Box<dyn CustomParticle>> {
        Some(Box::new(PlumeParticle))
    }
}
impl CustomParticle for PlumeParticle {
    fn tick(&mut self, p: &mut dyn ParticleTickView, _: &dyn ParticleLevelView) {
        if !p.advance_age() { return; }
        let mut position = p.position();
        let velocity = p.velocity();
        let phase = p.age() as f32 / p.lifetime() as f32;
        let curl =
            (position[0] * 0.11 + position[2] * 0.17 + p.age() as f64 * 0.09).sin() * 0.014;
        position[0] += velocity[0] + curl;
        position[1] += velocity[1] * (1.0 - 0.27 * phase as f64);
        position[2] += velocity[2] - curl * 0.5;
        p.set_size(0.43 + phase * 1.24);
        p.set_sprite_index(usize::try_from((phase * 11.).round() as u32).unwrap_or(0));
        let soot = 0.06 + phase * 0.11;
        p.set_rgba([
            soot,
            soot,
            soot,
            (p.age() as f32 / 8.).min(1.) * (1. - phase).max(0.).powf(0.8) * 0.91,
        ]);
        p.set_position(position);
    }
}

struct SootFog;
struct SootFogParticle;
impl ParticleProvider for SootFog {
    fn create_particle(&self, _: &mut ParticleSpawn<'_, ()>, _: &mut dyn ParticleTickView) -> Option<Box<dyn CustomParticle>> {
        Some(Box::new(SootFogParticle))
    }
}
impl CustomParticle for SootFogParticle {
    fn tick(&mut self, p: &mut dyn ParticleTickView, _: &dyn ParticleLevelView) {
        if !p.advance_age() { return; }
        let mut position = p.position();
        let velocity = p.velocity();
        let progress = p.age() as f32 / p.lifetime() as f32;
        let t = f64::from(p.age()) * 0.022;
        let phase = velocity[0];
        position[0] += 0.006 + (t + phase).sin() * 0.013;
        position[2] += (t + phase).cos() * 0.014;
        position[1] += (t * 0.7 + phase).sin() * 0.006;
        p.set_sprite_index(usize::try_from((progress * 7.).round() as u32).unwrap_or(0));
        p.set_size(3.6 + 2.5 * progress);
        p.set_rgba([
            0.27,
            0.25,
            0.24,
            (progress * std::f32::consts::PI).sin().max(0.) * 0.31,
        ]);
        p.set_position(position);
    }
}

struct FireColumn;
struct FireColumnParticle([f64; 4]);
impl ParticleProvider for FireColumn {
    fn create_particle(&self, _: &mut ParticleSpawn<'_, ()>, _: &mut dyn ParticleTickView) -> Option<Box<dyn CustomParticle>> {
        Some(Box::new(FireColumnParticle([0.; 4])))
    }
}
impl CustomParticle for FireColumnParticle {
    fn tick(&mut self, p: &mut dyn ParticleTickView, _: &dyn ParticleLevelView) {
        if !p.advance_age() { return; }
        let age = f64::from(p.age());
        if p.age() <= 1 {
            let [x, y, z] = p.position();
            self.0 = [x, y, z, (x * 0.17 + z * 0.31).sin()];
        }
        let [source_x, source_y, source_z, phase] = self.0;
        let [x, pace, z] = p.velocity();
        // Keep the column upright for eight blocks before it starts fanning
        // into the wind. Keep rising while the bend gradually accelerates.
        let height = (age * 0.238 - age * age * 0.00030) * pace;
        let shear = (height - 8.).max(0.);
        let wind = shear * (0.07 + shear * 0.042);
        let spread = 0.14 + height * 0.036 + shear * shear * 0.0075;
        let curl = (age * 0.057 + phase * 4.).sin();
        p.set_position([
            source_x + wind * WIND[0] + (x + curl * 0.19) * spread,
            source_y + height,
            source_z + wind * WIND[1] + (z + curl * 0.25) * spread,
        ]);
        let f = p.age() as f32 / p.lifetime() as f32;
        let height = height as f32;
        p.set_size((0.53 + height * 0.081 + shear as f32 * 0.17) * (0.92 + x.abs() as f32 * 0.21));
        let soot = 0.028 + f.powf(1.5) * 0.24;
        let fade = ((1. - f) / 0.31).clamp(0., 1.);
        let coverage = (f * 50.).min(1.) * (0.74 - f * 0.34) * fade;
        let steps = (coverage * COVERAGE_LEVELS as f32).round() as u32;
        // A particle keeps its own mask pattern through its fade. Alpha only
        // gates visibility: every surviving texel is opaque and can write depth.
        let shape = (((x + 1.) * 49.) as u32 + ((z + 1.) * 87.) as u32) % PLUME_SHAPES;
        p.set_sprite_index(usize::try_from(shape * COVERAGE_LEVELS + steps.saturating_sub(1)).unwrap_or(0));
        p.set_rgba([
            soot,
            soot * 0.98,
            soot * 0.94,
            if steps == 0 { 0. } else { 1. },
        ]);
    }
}

pub fn register(r: &mut dyn Registrar) {
    SMOKE_TYPE.get_or_init(|| r.register_particle_type(SMOKE, false, ParticleMapCodec::unit(), ParticleStreamCodec::wire()));
    FOG_TYPE.get_or_init(|| r.register_particle_type(FOG, false, ParticleMapCodec::unit(), ParticleStreamCodec::wire()));
    COLUMN_TYPE.get_or_init(|| r.register_particle_type(COLUMN, false, ParticleMapCodec::unit(), ParticleStreamCodec::wire()));
    let burning = r.block_key(BURNING);
    let _ = CAMPFIRE.set((r.block_entity_type_key("minecraft:campfire"), burning));
    r.block_part(burning, Burning(burning));
    let kind = r.block_entity_type("rubble").blocks(&[ID]).build();
    r.block_entity_part(&kind, Emitter)
        .expect("register rubble smoke emitter");
}

pub fn campfire(e: &mut BlockEntityTypeAddBlocksEvent<'_>) {
    if let Some((kind, block)) = CAMPFIRE.get() {
        e.modify(*kind, &[*block]);
    }
}

pub fn particles(e: &mut RegisterParticleProvidersEvent<'_>) {
    if let Some(ty) = SMOKE_TYPE.get() { e.providers.register_sprite_set(*ty, |_| Plume); }
    if let Some(ty) = FOG_TYPE.get() { e.providers.register_sprite_set(*ty, |_| SootFog); }
    if let Some(ty) = COLUMN_TYPE.get() { e.providers.register_sprite_set(*ty, |_| FireColumn); }
}

pub fn smoke_group() -> ParticleGroup {
    ParticleGroup {
        blend: ParticleBlend::Opaque,
        particles: vec![COLUMN.into()],
    }
}

use crate::dev_compat::{OwnedResourceId as _};

static SMOKE_TYPE: OnceLock<ParticleType<()>> = OnceLock::new();

static FOG_TYPE: OnceLock<ParticleType<()>> = OnceLock::new();

static COLUMN_TYPE: OnceLock<ParticleType<()>> = OnceLock::new();

pub fn column_options() -> Option<ParticleOptions> {
    Some(COLUMN_TYPE.get()?.options(()))
}

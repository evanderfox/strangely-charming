//! Client-only atmosphere uses public music, sound and tint hooks.
use mod_api::*;
use std::sync::{Arc, Mutex, OnceLock};
static LILY: OnceLock<ColorResolver> = OnceLock::new();
struct LilyBiome;
impl BiomeColorResolver for LilyBiome {
    fn color(&self, biome: &str, _: &ResolverBiome, _: f64, _: f64) -> u32 {
        if biome == "strangely_charming:roseveil" {
            0xe99db4
        } else {
            0x208030
        }
    }
}
struct LilyTint;
impl BlockTintSource for LilyTint {
    fn color(&self, _: &BlockState, _: &dyn BlockMetadata) -> u32 {
        0xff71c35c
    }
    fn color_in_world(
        &self,
        _: &BlockState,
        _: &dyn BlockMetadata,
        l: &dyn BlockAndTintGetter,
        p: [i32; 3],
    ) -> u32 {
        0xff000000 | l.block_tint(p, *LILY.get().expect("registered lily resolver"))
    }
}
pub fn resolvers(e: &mut RegisterColorResolversEvent<'_>) {
    LILY.get_or_init(|| e.resolvers.register(Arc::new(LilyBiome)));
}
pub fn tints(e: &mut RegisterBlockTintSourcesEvent<'_>) {
    e.sources.register(
        vec![TintLayer::Source(Arc::new(LilyTint))],
        vec!["minecraft:lily_pad".into()],
    );
}
static WIND: OnceLock<EffectKey> = OnceLock::new();
static BREEZE: OnceLock<ParticleKey> = OnceLock::new();
static SAND: OnceLock<ParticleKey> = OnceLock::new();
static DEBRIS: OnceLock<[ParticleKey;2]> = OnceLock::new();
static GEYSER: OnceLock<ParticleKey> = OnceLock::new();
pub fn register(r: &mut dyn Registrar) {
    DEBRIS.get_or_init(||[r.particle_key("strangely_charming:weather_leaf"),r.particle_key("strangely_charming:weather_grass")]);
    BREEZE.get_or_init(|| r.particle_key("strangely_charming:wind_streak"));
    SAND.get_or_init(|| r.particle_key("strangely_charming:weather_sand"));
    FOG_TYPE.get_or_init(|| r.register_particle_type("strangely_charming:fog_bank", false, ParticleMapCodec::unit(), ParticleStreamCodec::wire()));
    WIND.get_or_init(|| r.effect_key("strangely_charming:strong_winds"));
    GEYSER.get_or_init(|| r.particle_key("minecraft:geyser"));
}
const CITY_TRACKS: [&str; 3] = [
    "strangely_charming:ambient.blighted_city_ambiance_1",
    "strangely_charming:ambient.blighted_city_ambiance_2",
    "strangely_charming:ambient.blighted_city_ambiance_long_1",
];
const CITY_ECHO: &str = "strangely_charming:ambient.blighted_city_echo";

#[derive(Default)]
struct CityAmbience {
    track: Option<SoundRef>,
    echo: Option<SoundRef>,
    echo_due: Option<i64>,
    next_at: i64,
    next_track: usize,
}

impl CityAmbience {
    fn stop(&mut self, h: &dyn ClientHost) {
        for sound in [self.track.take(), self.echo.take()].into_iter().flatten() {
            sound.stop(h);
        }
        self.echo_due = None;
        self.next_at = 0;
    }

    fn tick(&mut self, h: &dyn ClientHost, now: i64) {
        let charmonium = crate::config::visual().charmonium_ambience;
        if !charmonium && let Some(echo) = self.echo.take() {
            echo.stop(h);
        }
        if let Some(track) = self.track {
            match track.state(h) {
                Some(SoundState::Waiting) => return,
                Some(SoundState::Playing) => {
                    if charmonium && self.echo_due.is_some_and(|due| now >= due) {
                        self.echo_due = None;
                        let mut sound = SoundPlay::ui(CITY_ECHO).with_volume(0.35);
                        sound.source = SoundSource::Ambient;
                        self.echo = h.play_local_sound(&sound, 0);
                    }
                    return;
                }
                _ => {
                    self.stop(h);
                    // Count the gap from the end of the recording.
                    let roll = crate::regions::hash(now, self.next_track as i32, 657);
                    self.next_at = now + 400 + (roll % 201) as i64;
                }
            }
        }
        if now >= self.next_at {
            let mut sound = SoundPlay::ui(CITY_TRACKS[self.next_track]).with_volume(0.55);
            sound.source = SoundSource::Ambient;
            self.track = h.play_local_sound(&sound, 0);
            if self.track.is_some() {
                self.next_track = (self.next_track + 1) % CITY_TRACKS.len();
                // Keep the short Charmonium echo well inside the recording.
                self.echo_due = Some(now + 160);
            } else {
                self.next_at = now + 20;
            }
        }
    }
}

#[derive(Default)]
struct State {
    city: CityAmbience,
    wind: Option<SoundRef>,
    gust: Option<SoundRef>,
    next_gust: i64,
    retry_wind: i64,
    gust_until: i64,
    thunderwaste: bool,
    wind_variant: usize,
    next_thunder: i64,
    next_rose: i64,
    rose: Option<SoundRef>,
    rose_family: u64,
    last: Option<i64>,
    sequence: u64,
    next_vents: i64,
    vents: Vec<([f64; 3], u64)>,
    vent_sounds: Vec<SoundRef>,
}
#[derive(Default)]
pub struct Atmosphere(Mutex<State>);
impl Atmosphere {
    pub fn tick(&self, h: &mut dyn ClientHost, underground: crate::underground::Context) {
        let mut s = self.0.lock().unwrap();
        let Some(clock) = h.clock() else {
            s.city.stop(h);
            if let Some(v) = s.wind.take() {
                v.stop(h);
            }
            if let Some(v) = s.gust.take() {
                v.stop(h);
            }
            if let Some(v) = s.rose.take() {
                v.stop(h);
            }
            *s = State::default();
            return;
        };
        if h.is_paused() || s.last == Some(clock.game_time) {
            return;
        }
        let now = clock.game_time;
        if s.last.is_some_and(|previous| now < previous) {
            s.city.stop(h);
            for sound in [s.wind, s.gust, s.rose].into_iter().flatten() {
                sound.stop(h);
            }
            *s = State::default();
        }
        s.last = Some(now);
        let winds = WIND.get().is_some_and(|key| {
            h.local_player()
                .and_then(|p| h.living(p.entity()))
                .is_some_and(|l| l.effect(h, *key).is_some())
        });
        let roseveil_dungeon = underground.roseveil_dungeon();
        let thunderwaste_mine = underground.thunderwaste_mine();
        let flying_in_wind = winds && crate::wind::gliding_in_wind(h);
        let in_world = h.dimension() == crate::LEVEL;
        let camera = h.camera_entity().and_then(|e| e.position(h));
        let biome = if in_world {
            camera.and_then(|p| {
                h.level(crate::LEVEL)
                    .and_then(|l| l.client_biome(h, [p[0] as i32, 64, p[2] as i32]))
            })
        } else {
            None
        };
        // Zone ambience also works in Creative/Spectator, where server effects may be absent.
        let winds = (winds || in_world) && crate::config::visual().wind_audio && !roseveil_dungeon;
        let blighted_city = biome.as_deref() == Some("strangely_charming:blighted_city");
        if blighted_city {
            s.city.tick(h, now);
        } else {
            s.city.stop(h);
        }
        let thunderwaste = biome.as_deref() == Some("strangely_charming:thunderwaste");
        if thunderwaste != s.thunderwaste {
            if let Some(sound) = s.gust.take() {
                sound.fade(h, 0.0, 30);
            }
            s.thunderwaste = thunderwaste;
            s.next_gust = 0;
            s.gust_until = 0;
        }
        let shelter = if in_world { crate::wind::shelter() } else { 1. };
        if winds && !blighted_city {
            if s.gust.is_some_and(|sound| {
                !matches!(sound.state(h), Some(SoundState::Playing | SoundState::Waiting))
            }) {
                s.gust = None;
            }
            if s.next_gust == 0 {
                let roll = crate::regions::hash(now, s.sequence as i32, 83);
                s.next_gust = now + if thunderwaste { 200 + (roll % 401) as i64 } else { 160 };
                if thunderwaste {
                    s.wind_variant = ((roll >> 32) % 8) as usize;
                }
            }
            if now >= s.next_gust && (thunderwaste || s.gust.is_none()) {
                let n = crate::regions::hash(now, s.sequence as i32, 83);
                s.sequence += 1;
                let (event, volume) = if thunderwaste {
                    let event = format!(
                        "strangely_charming:ambient.thunderwaste_wind_{}",
                        s.wind_variant + 1
                    );
                    s.wind_variant = (s.wind_variant + 1) % 8;
                    s.next_gust = now + 200 + (n % 401) as i64;
                    s.gust_until = now + 66;
                    (event, 0.55)
                } else {
                    s.next_gust = now + 650 + (n % 701) as i64;
                    s.gust_until = now + 180;
                    let volume = match biome.as_deref() {
                        Some("strangely_charming:roseveil") => 0.12,
                        Some("strangely_charming:moonhollow") => 0.7,
                        _ => 0.4,
                    };
                    ("strangely_charming:ambient.thunderwaste_low_broad_gale".to_owned(), volume)
                };
                let gain = if thunderwaste { 0.15 + 0.85 * shelter } else { shelter };
                let mut sound = SoundPlay::ui(&event).with_volume(volume * gain);
                sound.source = SoundSource::Weather;
                if let Some(next) = h.play_local_sound(&sound, 0) {
                    if let Some(previous) = s.gust.replace(next) {
                        previous.fade(h, 0.0, 30);
                    }
                }
            }
        } else {
            if let Some(v) = s.gust.take() {
                if roseveil_dungeon { v.stop(h); } else { v.fade(h, 0., 40); }
            }
            s.next_gust = 0;
        }
        let surface_wind_particles = !thunderwaste_mine && !roseveil_dungeon && crate::config::visual().wind_particles;
        if in_world && flying_in_wind && surface_wind_particles && now % 12 == 0 {
            if let (Some(pos),Some(keys))=(camera,DEBRIS.get()){
                let n=crate::regions::hash(now,73,11);let wind=crate::wind::sample(now,pos[0],pos[2],if biome.as_deref()==Some("strangely_charming:thunderwaste"){2}else{0});
                h.add_particle(&ParticleOptions::simple(keys[(n%2)as usize]),[pos[0]-6.+(n%120)as f64/10.,pos[1]+0.2+((n>>18)%30)as f64/10.,pos[2]-6.+((n>>32)%120)as f64/10.],[wind.vector[0]*wind.speed*0.22,0.015,wind.vector[1]*wind.speed*0.22]);
            }
        }
        if thunderwaste && winds {
            if now < s.gust_until && now % 3 == 0 && surface_wind_particles {
                if let (Some(p), Some(l), Some(&streak), Some(&sand)) =
                    (camera, h.level(crate::LEVEL), BREEZE.get(), SAND.get())
                {
                    let n = crate::regions::hash(now, 71, 123);
                    let at = [
                        p[0] - 8. + (n % 160) as f64 / 10.,
                        p[1] + 0.3 + ((n >> 15) % 35) as f64 / 10.,
                        p[2] - 8. + ((n >> 30) % 160) as f64 / 10.,
                    ];
                    let wind = crate::wind::sample(now, p[0], p[2], 2);
                    if flying_in_wind {
                    h.add_particle(
                        &ParticleOptions::simple(streak),
                        at,
                        [
                            wind.vector[0] * wind.speed * 0.3,
                            0.015,
                            wind.vector[1] * wind.speed * 0.3,
                        ],
                    );
                    }
                    // Locate real nearby sand, not a plume hovering at eye height.
                    for y in ((p[1] as i32 - 8)..=p[1] as i32).rev() {
                        let q = [at[0] as i32, y, at[2] as i32];
                        if l.block(h, q).is_some_and(|b| {
                            matches!(
                                b.id(h).owned_id().as_str(),
                                "strangely_charming:olivine_sand"
                                    | "minecraft:sand"
                                    | "minecraft:red_sand"
                            )
                        }) {
                            h.add_particle(
                                &ParticleOptions::simple(sand),
                                [at[0], y as f64 + 1.05, at[2]],
                                [
                                    wind.vector[0] * wind.speed * 0.18,
                                    0.035,
                                    wind.vector[1] * wind.speed * 0.18,
                                ],
                            );
                            break;
                        }
                    }
                }
            }
            if s.wind.is_some_and(|v| {
                !matches!(v.state(h), Some(SoundState::Playing | SoundState::Waiting))
            }) {
                s.wind = None;
            }
            let charmonium = crate::config::visual().charmonium_ambience;
            if !charmonium && let Some(sound) = s.wind.take() {
                sound.stop(h);
            }
            if charmonium && s.wind.is_none() && now >= s.retry_wind {
                let mut sound = SoundPlay::ui("strangely_charming:ambient.thunderwaste_badlands")
                    .with_volume(0.01)
                    .looping(0);
                sound.source = SoundSource::Weather;
                s.retry_wind = now + 100; // Avoid a retry every frame if audio is unavailable/muted.
                s.wind = h.play_local_sound(&sound, 0);
            }
            if let Some(sound) = s.wind {
                // Sheltered players still hear the continuous bed underneath cave ambience.
                sound.fade(h, 0.36 * (0.22 + 0.78 * shelter), 20);
            }
            if s.next_thunder == 0 {
                s.next_thunder = now + 900;
            }
            if now >= s.next_thunder {
                let n = crate::regions::hash(now, s.sequence as i32, 293);
                s.sequence += 1;
                s.next_thunder = now + 1800 + (n % 1801) as i64;
                if let Some(p) = camera {
                    let a = (n % 6283) as f64 / 1000.;
                    let mut sound = SoundPlay::at(
                        "strangely_charming:ambient.thunderwaste_thunder",
                        SoundSource::Weather,
                        [p[0] + a.sin() * 70., p[1] + 24., p[2] + a.cos() * 70.],
                    )
                    .with_volume(0.34);
                    sound.attenuation = SoundAttenuation::None;
                    h.play_local_sound(&sound, 0);
                }
            }
        } else {
            if let Some(v) = s.wind.take() {
                v.fade(h, 0., 50);
            }
            s.next_thunder = 0;
            s.retry_wind = 0;
        }
        let roseveil_surface = !roseveil_dungeon && biome.as_deref() == Some("strangely_charming:roseveil");
        if roseveil_surface {
            if s.next_rose == 0 {
                s.next_rose = now + 80;
            }
            if s.rose.is_some_and(|v| {
                !matches!(v.state(h), Some(SoundState::Playing | SoundState::Waiting))
            }) {
                s.rose = None;
            }
            if now >= s.next_rose && s.rose.is_none() {
                let n = crate::regions::hash(now, s.sequence as i32, 557);
                s.sequence += 1;
                let family = (s.rose_family + 1 + n % 2) % 3;
                s.rose_family = family;
                s.next_rose = now + 233 + (n % 201) as i64;
                let event = [
                    "strangely_charming:ambient.roseveil_battle",
                    "strangely_charming:ambient.roseveil_harp",
                    "strangely_charming:ambient.roseveil_laugh",
                ][family as usize];
                if let Some(p) = camera {
                    let a = (n % 6283) as f64 / 1000.;
                    let mut sound = SoundPlay::at(
                        event,
                        SoundSource::Ambient,
                        [p[0] + a.sin() * 28., p[1] + 2., p[2] + a.cos() * 28.],
                    )
                    .with_volume(0.65);
                    sound.attenuation = SoundAttenuation::None;
                    s.rose = h.play_local_sound(&sound, 0);
                }
            }
        } else {
            s.next_rose = 0;
            if let Some(v) = s.rose.take() {
                if roseveil_dungeon { v.stop(h); } else { v.fade(h, 0., 40); }
            }
        }
        if now % 10 == 0 {
            if let Some(sound) = s.wind {
                sound.fade(h, 0.36 * shelter, 10);
            }
        }
        // Sample the received pond surfaces, not the private server seed (clients do not
        // receive it). A small cached grid keeps the vents deterministic and join-safe.
        s.vent_sounds.retain(|sound| {
            matches!(sound.state(h), Some(SoundState::Playing | SoundState::Waiting))
        });
        if roseveil_surface {
            if let (Some(p), Some(level), Some(key)) = (camera, h.level(crate::LEVEL), GEYSER.get())
            {
                // Sparse, large, soft sprites drift through the distance fog; at most60 live.
                if now % 4 == 0 {
                    let n = crate::regions::hash(0x517f, (now / 4) as i32, 19);
                    let angle = (n % 6283) as f64 / 1000.;
                    let radius = 10. + ((n >> 13) % 230) as f64 / 10.;
                    let at = [
                        p[0] + angle.cos() * radius,
                        p[1] - 1. + ((n >> 24) % 50) as f64 / 10.,
                        p[2] + angle.sin() * radius,
                    ];
                    if level
                        .client_biome(h, [at[0] as i32, 64, at[2] as i32])
                        .as_deref()
                        == Some("strangely_charming:roseveil")
                    {
                        if let Some(&kind) = FOG_TYPE.get() {
                            h.add_particle(
                                &kind.options(()),
                                at,
                                [0.035, 0.001, 0.012],
                            );
                        }
                    }
                }
                if now >= s.next_vents {
                    s.next_vents = now + 40;
                    s.vents.clear();
                    for gx in (p[0] as i32 - 48).div_euclid(16)..=(p[0] as i32 + 48).div_euclid(16)
                    {
                        for gz in
                            (p[2] as i32 - 48).div_euclid(16)..=(p[2] as i32 + 48).div_euclid(16)
                        {
                            let n = crate::regions::hash(0x848e, gx, gz);
                            let x = gx * 16 + 3 + (n % 10) as i32;
                            let z = gz * 16 + 3 + ((n >> 17) % 10) as i32;
                            if (x as f64 - p[0]).hypot(z as f64 - p[2]) > 48. {
                                continue;
                            }
                            for y in
                                ((p[1] as i32 - 32).max(-64)..=(p[1] as i32 + 16).min(319)).rev()
                            {
                                if level
                                    .block(h, [x, y, z])
                                    .is_some_and(|k| k.id(h).owned_id() == "strangely_charming:rosewater")
                                {
                                    if level
                                        .block(h, [x, y + 1, z])
                                        .is_some_and(|k| k.id(h).owned_id() == "minecraft:air")
                                    {
                                        s.vents.push((
                                            [x as f64 + 0.5, y as f64 + 0.9, z as f64 + 0.5],
                                            n,
                                        ));
                                    }
                                    break;
                                }
                            }
                        }
                    }
                }
                if now % 20 == 0 {
                    let State { vents, vent_sounds, .. } = &mut *s;
                    for &(at, n) in vents.iter() {
                        if (now / 20 + (n >> 30) as i64).rem_euclid(11) <= 2 {
                            h.add_particle(&ParticleOptions::geyser(*key, 3), at, [0.; 3]);
                            if (now / 20 + (n >> 30) as i64).rem_euclid(11) == 0 {
                                let sound = SoundPlay::at(
                                    "minecraft:block.potent_sulfur.geyser_eruption_active",
                                    SoundSource::Blocks,
                                    at,
                                )
                                .with_volume(3.0);
                                vent_sounds.extend(h.play_local_sound(&sound, 0));
                            }
                        }
                    }
                }
            }
        } else {
            s.vents.clear();
            s.next_vents = 0;
            if roseveil_dungeon {
                for sound in s.vent_sounds.drain(..) {
                    sound.stop(h);
                }
            }
        }
    }
}

struct FogBank;
struct FogBankParticle([f64; 4]);
impl ParticleProvider for FogBank {
    fn create_particle(&self, _: &mut ParticleSpawn<'_, ()>, _: &mut dyn ParticleTickView) -> Option<Box<dyn CustomParticle>> {
        Some(Box::new(FogBankParticle([0.; 4])))
    }
}
impl CustomParticle for FogBankParticle {
    fn tick(&mut self, p: &mut dyn ParticleTickView, _: &dyn ParticleLevelView) {
        if crate::underground::hide_rose_banks() {
            p.remove();
            return;
        }
        if !p.advance_age() { return; }
        let phase = p.age() as f32 / p.lifetime() as f32;
        if p.age() == 1 {
            let [x, y, z] = p.position();
            self.0 = [x, y, z, (x + z) * 0.17];
        }
        p.set_sprite_index(usize::try_from(((phase * 7.).round() as u32).min(7)).unwrap_or(0));
        p.set_size(7. + 5. * phase);
        let t = p.age() as f64 * 0.015;
        let phase_offset = self.0[3];
        let mut pos = p.position();
        // Neighboring banks curl around drifting centers; their edges wax and thin
        // independently instead of a uniform dark screen-distance wall.
        pos[0] = self.0[0] as f64 + t * 0.55 + (t + phase_offset).sin() * 2.2;
        pos[2] = self.0[2] as f64 + t * 0.25 + (t + phase_offset).cos() * 2.2;
        pos[1] = self.0[1] as f64 + (t * 0.6 + phase_offset).sin() * 0.45;
        p.set_position(pos);
        let ebb = (0.7 + 0.3 * (t * 1.7 + phase_offset).sin()) as f32;
        p.set_rgba([
            0.96,
            0.85,
            0.90,
            (std::f32::consts::PI * phase).sin().max(0.) * 0.18 * ebb,
        ]);
    }
}
pub fn particles(e: &mut RegisterParticleProvidersEvent<'_>) {
    if let Some(ty) = FOG_TYPE.get() { e.providers.register_sprite_set(*ty, |_| FogBank); }
}

use crate::dev_compat::{OwnedResourceId as _};

static FOG_TYPE: OnceLock<ParticleType<()>> = OnceLock::new();

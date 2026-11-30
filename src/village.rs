use mod_api::*;
use std::sync::{Arc, Mutex};

const OVERWORLD: &str = "minecraft:overworld";
const HEARTBEAT: i64 = 20;
const EVENT: &str = "charmonium:ambience.village.short";

fn channel() -> PayloadId {
    PayloadId("strangely_charming:village_ambience".into())
}

#[derive(Default)]
struct VillageState {
    server_sample: Option<(i64, bool)>,
    next_sound: Option<i64>,
    sound: Option<SoundRef>,
}

#[derive(Default)]
pub struct VillageAmbience {
    state: Arc<Mutex<VillageState>>,
}

struct VillageReceiver(Arc<Mutex<VillageState>>);

impl IPayloadHandler for VillageReceiver {
    fn handle(
        &self,
        bytes: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let Ok(host) = context.client_host() else { return Ok(()) };
        if let [active @ (0 | 1)] = bytes.0.as_slice()
            && host.dimension() == OVERWORLD
            && let Some(clock) = host.clock()
        {
            self.0.lock().unwrap().server_sample = Some((clock.game_time, *active == 1));
        }
        Ok(())
    }
}

impl VillageAmbience {
    pub fn register(&self, registrar: &mut dyn Registrar) {
        registrar
            .payload_handlers()
            .registrar("1")
            .optional()
            .play_to_client(channel(), Some(Arc::new(VillageReceiver(self.state.clone()))));
    }

    pub fn update(&self, host: &mut dyn ServerHost, level: LevelRef) {
        if level.dimension_id() != OVERWORLD
            || !level.game_time(host).is_some_and(|tick| tick % HEARTBEAT == 0)
        {
            return;
        }
        for player in host.players().server_players() {
            if player.level(host) != Some(level) {
                continue;
            }
            let Some(at) = player.entity().block_position(host) else { continue };
            let inside = level.is_village(host, at);
            let active = matches!(inside, Ok(true));
            let _ = player.send_payload(host, &channel(), PayloadBytes(vec![u8::from(active)]));
        }
    }

    pub fn tick(&self, host: &dyn ClientHost) {
        let mut state = self.state.lock().unwrap();
        let open_sky_at_daytime = host.clock().and_then(|clock| {
            let at = host.local_player()?.entity().block_position(host)?;
            let level = host.level(OVERWORLD)?;
            (host.dimension() == OVERWORLD
                && (1..12700).contains(&clock.day_time.rem_euclid(24000))
                && level.brightness(host, LightLayer::Sky, at) == Some(15))
                .then_some(clock.game_time)
        });
        let active_tick = open_sky_at_daytime.filter(|&now| {
            if !crate::config::visual().charmonium_ambience { return false; }
            state.server_sample.is_some_and(|(received, active)| {
                active && (0..HEARTBEAT * 3).contains(&now.saturating_sub(received))
            })
        });
        let Some(now) = active_tick else {
            if let Some(sound) = state.sound.take() {
                sound.stop(host);
            }
            state.next_sound = None;
            if host.clock().is_none() {
                state.server_sample = None;
            }
            return;
        };
        let next = *state.next_sound.get_or_insert(now + HEARTBEAT);
        if now >= next {
            let mut sound = SoundPlay::ui(EVENT).with_volume(0.04);
            sound.source = SoundSource::Ambient;
            state.sound = host.play_local_sound(&sound, 0);
            state.next_sound = Some(now + 320 + now.rem_euclid(181));
        }
    }
}

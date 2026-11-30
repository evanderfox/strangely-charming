use mod_api::*;
use std::sync::{Arc, Mutex};

const HEARTBEAT: i64 = 5;
const CREAK: &str = "charmonium:ambience.mineshaft.short";
const MINESHAFT: u8 = 1;
const THUNDERWASTE: u8 = 2;
const ROSEVEIL: u8 = 3;
const MOONHOLLOW: u8 = 4;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Context(u8);

impl Context {
    pub fn thunderwaste_mine(self) -> bool {
        self.0 == THUNDERWASTE
    }

    pub fn roseveil_dungeon(self) -> bool {
        self.0 == ROSEVEIL
    }
}

struct Sample {
    context: Context,
    dimension: String,
    received: i64,
}

static SAMPLE: Mutex<Option<Sample>> = Mutex::new(None);

fn channel() -> PayloadId {
    PayloadId("strangely_charming:underground_ambience".into())
}

struct Receiver;

impl IPayloadHandler for Receiver {
    fn handle(
        &self,
        bytes: PayloadBytes,
        payload: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if let Ok(host) = payload.client_host()
            && let Some((&kind, dimension)) = bytes.0.split_first()
            && kind <= MOONHOLLOW
            && dimension == host.dimension().as_bytes()
            && let Some(clock) = host.clock()
        {
            *SAMPLE.lock().unwrap() = Some(Sample {
                context: Context(kind),
                dimension: host.dimension().to_owned(),
                received: clock.game_time,
            });
        }
        Ok(())
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    registrar.payload_handlers().registrar("1").optional()
        .play_to_client(channel(), Some(Arc::new(Receiver)));
}

pub fn update(host: &mut dyn ServerHost, level: LevelRef) {
    if !level.game_time(host).is_some_and(|tick| tick % HEARTBEAT == 0) {
        return;
    }
    let dimension = level.dimension_id();
    for player in host.players().server_players() {
        if player.level(host) != Some(level) {
            continue;
        }
        let Some(at) = player.entity().block_position(host) else { continue };
        let kind = if dimension == crate::LEVEL {
            if let Some(roseveil) = crate::dungeons::ambience_at(at) {
                if roseveil { ROSEVEIL } else { MOONHOLLOW }
            } else if level.seed(host).is_some_and(|seed| crate::mines::contains(seed, at)) {
                THUNDERWASTE
            } else {
                0
            }
        } else if dimension == "minecraft:overworld"
            && ["minecraft:mineshaft", "minecraft:mineshaft_mesa"].into_iter().any(|id| {
                level.structures_with_piece_at(host, at, id).is_some_and(|ids| !ids.is_empty())
            })
        {
            MINESHAFT
        } else {
            0
        };
        let mut bytes = vec![kind];
        bytes.extend_from_slice(dimension.as_bytes());
        let _ = player.send_payload(host, &channel(), PayloadBytes(bytes));
    }
}

pub fn current(host: &dyn ClientHost) -> Context {
    let sample = SAMPLE.lock().unwrap();
    sample.as_ref().filter(|sample| {
        host.dimension() == sample.dimension
            && host.clock().is_some_and(|clock|
                (0..HEARTBEAT * 4).contains(&clock.game_time.saturating_sub(sample.received)))
    }).map_or(Context::default(), |sample| sample.context)
}

pub fn hide_rose_banks() -> bool {
    SAMPLE.lock().unwrap().as_ref().is_some_and(|sample| sample.context.roseveil_dungeon())
}

#[derive(Default)]
struct State {
    sound: Option<SoundRef>,
    next: Option<i64>,
}

#[derive(Default)]
pub struct Ambience(Mutex<State>);

impl Ambience {
    pub fn reset(&self, host: &dyn ClientHost) {
        *SAMPLE.lock().unwrap() = None;
        let mut state = self.0.lock().unwrap();
        if let Some(sound) = state.sound.take() {
            sound.stop(host);
        }
        state.next = None;
    }

    pub fn tick(&self, host: &dyn ClientHost, context: Context) {
        let mut state = self.0.lock().unwrap();
        let active = context.0 != 0 && crate::config::visual().charmonium_ambience;
        let Some(now) = host.clock().filter(|_| active).map(|clock| clock.game_time) else {
            if let Some(sound) = state.sound.take() {
                sound.stop(host);
            }
            state.next = None;
            return;
        };
        if host.is_paused() || now < *state.next.get_or_insert(now + 20) {
            return;
        }
        let mut sound = SoundPlay::ui(CREAK).with_volume(0.4);
        sound.source = SoundSource::Ambient;
        state.sound = host.play_local_sound(&sound, 0);
        state.next = Some(now + 320 + now.rem_euclid(181));
    }
}

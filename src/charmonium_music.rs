//! Charmonium's music pools and the two private dungeon entry cues.
use crate::{LEVEL, dungeons, landmarks, config};
use mod_api::*;
use std::sync::{Arc, Mutex};

const OVERWORLD: &str = "minecraft:overworld";
const NETHER: &str = "minecraft:the_nether";
const ICY: u8 = 1;
const RUIN: u8 = 2;
const COLD_BIOMES: &[&str] = &[
    "minecraft:snowy_plains", "minecraft:ice_spikes", "minecraft:snowy_taiga",
    "minecraft:snowy_beach", "minecraft:grove", "minecraft:snowy_slopes",
    "minecraft:frozen_peaks", "minecraft:jagged_peaks", "minecraft:frozen_ocean",
    "minecraft:deep_frozen_ocean", "minecraft:frozen_river",
];
pub const DISCS: [&str; 5] = [
    "strangely_charming:music_disc_there", "strangely_charming:music_disc_beneath",
    "strangely_charming:music_disc_mouse", "strangely_charming:music_disc_stone",
    "strangely_charming:music_disc_ghost",
];

static CONTEXT: Mutex<Option<(String, i64, u8)>> = Mutex::new(None);
static ENTRY: Mutex<Option<SoundRef>> = Mutex::new(None);

fn channel() -> PayloadId {
    PayloadId("strangely_charming:charmonium_music".into())
}

struct Receiver;
impl IPayloadHandler for Receiver {
    fn handle(
        &self, bytes: PayloadBytes, payload: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let Ok(host) = payload.client_host() else { return Ok(()) };
        match bytes.0.as_slice() {
            [4 | 5] if host.dimension() == LEVEL && config::visual().charmonium_music => {
                let (track, delay) = if bytes.0[0] == 4 {
                    ("charmonium:music.steinn", 0)
                } else {
                    ("charmonium:music.undir", 200)
                };
                let mut entry = ENTRY.lock().unwrap();
                if let Some(old) = entry.take() {
                    old.stop(host);
                }
                let mut sound = SoundPlay::ui(track);
                sound.source = SoundSource::Music;
                *entry = host.play_local_sound(&sound, delay);
            }
            [flags, dimension @ ..] if *flags <= ICY | RUIN
                && dimension == host.dimension().as_bytes() =>
            {
                if let Some(clock) = host.clock() {
                    *CONTEXT.lock().unwrap() =
                        Some((host.dimension().into(), clock.game_time, *flags));
                }
            }
            _ => {}
        }
        Ok(())
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    registrar.payload_handlers().registrar("1").optional()
        .play_to_client(channel(), Some(Arc::new(Receiver)));
}

pub fn reset(host: &dyn ClientHost) {
    *CONTEXT.lock().unwrap() = None;
    clear_entry(host);
}

pub fn clear_entry(host: &dyn ClientHost) {
    if let Some(sound) = ENTRY.lock().unwrap().take() {
        sound.stop(host);
    }
}

pub fn entrance(host: &mut dyn ServerHost, player: PlayerRef, roseveil: bool) {
    let _ = player.send_payload(host, &channel(), PayloadBytes(vec![if roseveil { 5 } else { 4 }]));
}

fn in_ruin(host: &dyn ServerHost, level: LevelRef, at: [i32; 3]) -> bool {
    if level.dimension_id() == LEVEL {
        if dungeons::inside(at) {
            return true;
        }
        let [x, y, z] = at;
        return (8..=35).contains(&y) && level.seed(host).is_some_and(|seed| {
            landmarks::vaults_near(seed, x, z, 34).iter().any(|site| {
                crate::structure_data::VAULT.split_once("\n--\n").is_some_and(|(_, columns)| {
                    // Exact authored column and explicit air, including its enclosed corridors.
                    let [dx, dy, dz] = std::array::from_fn(|i| at[i] - site.center[i]);
                    columns.lines().any(|line| {
                        let mut data = line.split_ascii_whitespace();
                        if data.next().and_then(|v| v.parse::<i32>().ok()) != Some(dx)
                            || data.next().and_then(|v| v.parse::<i32>().ok()) != Some(dz)
                        {
                            return false;
                        }
                        let Some(bottom) = data.next().and_then(|v| v.parse::<i32>().ok()) else {
                            return false;
                        };
                        usize::try_from(dy - bottom).ok().and_then(|i| data.nth(i))
                            .is_some_and(|state| state != "-1")
                    })
                })
            })
        });
    }
    level.dimension_id() == OVERWORLD
        && level.can_see_sky(host, at) == Some(false)
        && ["stronghold", "ancient_city", "trial_chambers", "trail_ruins"].into_iter().any(|name| {
            level.structures_with_piece_at(host, at, &format!("minecraft:{name}"))
                .is_some_and(|pieces| !pieces.is_empty())
        })
}

pub fn update(host: &mut dyn ServerHost, tick: u64) {
    if tick % 20 != 0 {
        return;
    }
    for player in host.players().server_players() {
        let Some(level) = player.level(host) else { continue };
        let Some(at) = player.entity().block_position(host) else { continue };
        let dimension = level.dimension_id();
        let icy = dimension == OVERWORLD && level_biome_at(host, level, at);
        let flags = u8::from(icy) * ICY | u8::from(in_ruin(host, level, at)) * RUIN;
        let mut bytes = vec![flags];
        bytes.extend_from_slice(dimension.as_bytes());
        let _ = player.send_payload(host, &channel(), PayloadBytes(bytes));
    }
}

fn level_biome_at(host: &dyn ServerHost, level: LevelRef, at: [i32; 3]) -> bool {
    level.biome_at(host, at).is_some_and(|biome| {
        COLD_BIOMES.contains(&biome.as_str())
            || level.biome_in_tag(host, &biome, "c:is_icy") == Some(true)
    })
}

pub fn music(host: &dyn ClientHost, event: &mut MusicEvent<'_>) {
    let Some(clock) = host.clock() else { return };
    let dimension = host.dimension();
    let mut entry = ENTRY.lock().unwrap();
    if let Some(sound) = *entry {
        if dimension == LEVEL && config::visual().charmonium_music
            && matches!(sound.state(host), Some(SoundState::Waiting | SoundState::Playing))
        {
            *event.music = None;
            event.volume = 0.;
            return;
        }
        sound.stop(host);
        *entry = None;
    }
    let flags = CONTEXT.lock().unwrap().as_ref()
        .filter(|(sample, when, _)| sample == dimension && (0..80).contains(&(clock.game_time - when)))
        .map_or(0, |(_, _, flags)| *flags);
    if config::visual().charmonium_music {
        if flags & RUIN != 0 {
            *event.music = Some(Music::new("charmonium:music.ruin", 1200, 2400, false));
            return;
        }
        let pool = match dimension {
            OVERWORLD if flags & ICY != 0 => Some("icy"),
            OVERWORLD => Some("overworld"),
            NETHER if host.local_player().and_then(|p| p.entity().block_position(host))
                .is_some_and(|at| at[1] < 48) => Some("nether"),
            _ => None,
        };
        if let (Some(pool), Some(music)) = (pool, event.music.as_mut())
            && let Some(vanilla) = music.sound.strip_prefix("minecraft:music.")
            && !matches!(vanilla, "menu" | "credits" | "dragon" | "end")
        {
            music.sound = format!("charmonium:music.pool.{pool}.{vanilla}");
            // Crossing a biome or Y48 merely changes the next roll.
            music.replace_current_music = false;
        }
    }
    if dimension == LEVEL {
        *event.music = None;
        event.volume = 0.;
    }
}

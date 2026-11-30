//! Flat, commented TOML feature controls through Sunrise's native config lifecycle.
use mod_api::*;
use mod_serde::{Deserialize, Serialize};
use std::sync::{
    LazyLock, RwLock,
    atomic::{AtomicBool, Ordering},
};
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default, crate = "mod_serde")]
pub struct Gameplay {
    pub pearl_research: bool,
    pub loremaster_quests: bool,
    pub rune_chisel: bool,
    pub runic_gateways: bool,
    pub mishaps: bool,
    pub unknown_portal_mishaps: bool,
    pub circle_restoration: bool,
    pub enlightenment_emerald: bool,
    pub return_ruby: bool,
    pub crystallized_slime: bool,
    pub biome_wildlife: bool,
    pub local_storms: bool,
    pub rune_circle_frequency: u32,
}
impl Default for Gameplay {
    fn default() -> Self {
        Self {
            pearl_research: true,
            loremaster_quests: true,
            rune_chisel: true,
            runic_gateways: true,
            mishaps: true,
            unknown_portal_mishaps: true,
            circle_restoration: true,
            enlightenment_emerald: true,
            return_ruby: true,
            crystallized_slime: true,
            biome_wildlife: true,
            local_storms: true,
            rune_circle_frequency: 100,
        }
    }
}
#[derive(Clone, Copy)]
pub struct Visual {
    pub wind_particles: bool,
    pub wind_audio: bool,
    pub charmonium_ambience: bool,
    pub charmonium_music: bool,
    pub destination_portals: bool,
    pub legendary_tooltip_frames: bool,
}
impl Default for Visual {
    fn default() -> Self {
        Self {
            wind_particles: true,
            wind_audio: true,
            charmonium_ambience: true,
            charmonium_music: true,
            destination_portals: true,
            legendary_tooltip_frames: true,
        }
    }
}
static GAME: LazyLock<RwLock<Gameplay>> = LazyLock::new(|| RwLock::new(Gameplay::default()));
static CLIENT: LazyLock<RwLock<Visual>> = LazyLock::new(|| RwLock::new(Visual::default()));
static REMOTE: LazyLock<RwLock<Gameplay>> = LazyLock::new(|| RwLock::new(Gameplay::default()));
static DIRTY: AtomicBool = AtomicBool::new(false);
pub fn game() -> Gameplay {
    *GAME.read().unwrap()
}
pub fn visual() -> Visual {
    *CLIENT.read().unwrap()
}
pub fn charmonium_sound_enabled(id: &str) -> bool {
    match id.split_once(':') {
        Some(("charmonium", path)) if path.starts_with("music.") => visual().charmonium_music,
        Some(("charmonium", _)) => visual().charmonium_ambience,
        Some(("strangely_charming", path)) if matches!(path,
            "ambient.thunderwaste_badlands" | "ambient.briar_wildlife"
            | "ambient.moonhollow_bed" | "ambient.moonhollow_echoes"
            | "ambient.blighted_city_echo") || path.starts_with("ambient.thunderwaste_wind_") =>
        {
            visual().charmonium_ambience
        }
        _ => true,
    }
}

pub fn receive(v: Gameplay) {
    *REMOTE.write().unwrap() = v;
}
pub fn pearl_research_enabled() -> bool {
    REMOTE.read().unwrap().pearl_research
}
pub fn storms() -> bool {
    REMOTE.read().unwrap().local_storms
}
const SERVER: &str = r#"# Changes to generation affect only newly generated chunks.
# Pearls can teach unknown glyphs at natural rune blocks.
pearl_research = true
# Quest scrolls reward items or unknown glyphs through any Loremaster.
loremaster_quests = true
# Learned glyphs can be carved onto eligible blocks.
rune_chisel = true
# Flint and steel activates runic portal frames.
runic_gateways = true
# Disable all rune travel mishaps. A mishap roll then has no effect.
mishaps = true
# Allow unknown portals to misdirect players while mishaps are on.
unknown_portal_mishaps = true
# Restoration Pearls rebuild damaged natural circles.
circle_restoration = true
# Using an Enlightenment Emerald unlocks recipes once.
enlightenment_emerald = true
# Return Rubies return to the origin of the latest logged trip.
return_ruby = true
# Crystallized Slime detects vanilla slime chunks on use.
crystallized_slime = true
# Spawn Briar Ritual patrols and retinues and Thunderwaste husks.
biome_wildlife = true
# Thunderwaste has local sandstorms and increased thunder activity.
local_storms = true
# Natural circles from 0 to 100 percent; only affects newly generated chunks.
rune_circle_frequency = 100
"#;
const CLIENT_DEFAULT: &str = r#"# Wind carries ambient particles around the Outerlands.
wind_particles = true
# Existing wind recordings play with shelter and Weather-volume control.
wind_audio = true
# Play Charmonium environmental sounds, including villages.
charmonium_ambience = true
# Allow Charmonium music tracks when their sound events are available.
charmonium_music = true
# Active portals display the destination artwork and moving particles.
destination_portals = true
# Frame legendary item tooltips with artwork from their discovery biome.
legendary_tooltip_frames = true
"#;
const TRANSPOSITION_FILE: &str = "strangely_charming-transposition.json";
const TRANSPOSITION_DEFAULT: &str = r##"{
  "blacklist": [
    "minecraft:bedrock",
    "minecraft:command_block",
    "minecraft:chain_command_block",
    "minecraft:repeating_command_block",
    "minecraft:end_portal_frame",
    "#strangely_charming:protected_runes"
  ]
}
"##;
#[derive(Deserialize)]
#[serde(crate = "mod_serde")]
struct Transposition {
    blacklist: Vec<String>,
}
static TRANSPOSITION: LazyLock<RwLock<Transposition>> = LazyLock::new(|| {
    RwLock::new(mod_json::from_str(TRANSPOSITION_DEFAULT).expect("valid default transposition config"))
});

pub fn blocks_transposition(h: &dyn Host, block: BlockKey, id: &str) -> bool {
    crate::progression::glyph(id).is_some()
        || TRANSPOSITION.read().unwrap().blacklist.iter().any(|entry| {
            if let Some(tag) = entry.strip_prefix('#') {
                crate::dev_compat::block_in_tag(h, block, tag) == Some(true)
            } else {
                entry == id
            }
        })
}

pub fn register(r: &mut dyn Registrar) {
    for (kind, file, defaults) in [
        (ConfigKind::Common, crate::legendary_names::FILE, crate::legendary_names::SOURCE),
        (ConfigKind::Server, TRANSPOSITION_FILE, TRANSPOSITION_DEFAULT),
        (ConfigKind::Server, "strangely_charming-progression.toml", SERVER),
        (ConfigKind::Client, "strangely_charming-weather.toml", CLIENT_DEFAULT),
    ] {
        r.register_config(ConfigSpec::new(kind, defaults).file(file),
            Some(std::sync::Arc::new(|event, config| {
                if !matches!(event, ConfigEvent::Unloading(_)) { loading(config); }
                Ok(())
            })),
        ).expect("register Strangely Charming configuration");
    }
}
fn pairs(text: &str) -> Result<Vec<(&str, &str)>, ()> {
    let mut v = vec![];
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((k, value)) = line.split_once('=') else {
            return Err(());
        };
        v.push((k.trim(), value.trim()));
    }
    Ok(v)
}
pub fn parse_game(text: &str) -> Result<Gameplay, ()> {
    let mut v = Gameplay::default();
    for (k, value) in pairs(text)? {
        if k == "rune_circle_frequency" {
            v.rune_circle_frequency = value.parse::<u32>().ok().filter(|n| *n <= 100).ok_or(())?;
            continue;
        }
        let field = match k {
            "pearl_research" => &mut v.pearl_research,
            "loremaster_quests" => &mut v.loremaster_quests,
            "rune_chisel" => &mut v.rune_chisel,
            "runic_gateways" => &mut v.runic_gateways,
            "mishaps" => &mut v.mishaps,
            "unknown_portal_mishaps" => &mut v.unknown_portal_mishaps,
            "circle_restoration" => &mut v.circle_restoration,
            "emerald_conversion" => continue, // Older configurations may still contain this retired option.
            "enlightenment_emerald" => &mut v.enlightenment_emerald,
            "return_ruby" => &mut v.return_ruby,
            "crystallized_slime" => &mut v.crystallized_slime,
            "biome_wildlife" => &mut v.biome_wildlife,
            "local_storms" => &mut v.local_storms,
            _ => return Err(()),
        };
        *field = value.parse().map_err(|_| ())?;
    }
    Ok(v)
}
pub fn loading(c: &ConfigSnapshot) {
    if c.mod_id != "strangely_charming" {
        return;
    }
    if c.file.as_os_str() == crate::legendary_names::FILE {
        crate::legendary_names::load(&c.text);
        return;
    }
    if c.file.as_os_str() == TRANSPOSITION_FILE {
        match mod_json::from_str(&c.text) {
            Ok(value) => *TRANSPOSITION.write().unwrap() = value,
            Err(error) => eprintln!("SC: invalid {TRANSPOSITION_FILE}: {error}"),
        }
        return;
    }
    let result = if c.kind == ConfigKind::Server {
        parse_game(&c.text).map(|v| {
            *GAME.write().unwrap() = v;
            DIRTY.store(true, Ordering::Relaxed);
        })
    } else if c.kind == ConfigKind::Client {
        (|| {
            let mut v = Visual::default();
            for (k, value) in pairs(&c.text)? {
                let field = match k {
                    "wind_particles" => &mut v.wind_particles,
                    "wind_audio" => &mut v.wind_audio,
                    "charmonium_ambience" => &mut v.charmonium_ambience,
                    "charmonium_music" => &mut v.charmonium_music,
                    "destination_portals" => &mut v.destination_portals,
                    "legendary_tooltip_frames" => &mut v.legendary_tooltip_frames,
                    _ => return Err(()),
                };
                *field = value.parse().map_err(|_| ())?;
            }
            *CLIENT.write().unwrap() = v;
            Ok(())
        })()
    } else {
        return;
    };
    if result.is_err() {
        eprintln!(
            "SC: invalid {}; retaining previous feature controls",
            c.file.display()
        );
    }
}
pub fn sync(h: &mut dyn ServerHost) {
    if DIRTY.swap(false, Ordering::Relaxed) {
        for p in h.players().server_players() {
            crate::progression::sync(h, p, false);
        }
    }
}

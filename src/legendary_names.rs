//! Shared and biome-specific text for the server's newly rolled legendary gear.
use crate::regions;
use mod_api::*;
use std::sync::{LazyLock, RwLock};

pub const FILE: &str = "strangely_charming-legendaries.txt";
pub const SOURCE: &str = r#####"# Strangely Charming legendary names and flavor text
# Add one possibility per line. Lines beginning with # are comments.
# A name reads: prefix, gear name, suffix. Include "of", "from", or "under" in a suffix if needed.
# The names sections contain complete names such as Farhaven.
# Flavor lines get quotation marks automatically. Keep them short enough for a tooltip.
# Shared entries may roll in any biome. Biome sections give their own entries extra weight.
# Save the file and restart the game or server to use it. Existing items keep their names and quotes.

[shared.prefixes]
Oathbound
Wayfarer's
Runewrought
Exile's
Unforgotten
Far-Walker's
Gilded
Keeper's

[shared.suffixes]
of the Long Road
of the Last Crossing
of Old Promises
of the Unlit Door
under Distant Stars
from the First Map
of the Nine Echoes
of the Unwritten Name

[shared.flavor]
The road remembers more than the map.
Every door opens in two directions.
Carry it back, if there is a back.
We marked the passage in stone.
Nobody remembers who carried it first.
Some things deserve to be found twice.
A glyph is a promise made to a place.
They crossed with less than this.

[briar_fields.prefixes]
Thornbound
Redbark
Canopy-Worn
Ruby-Tempered
Petal-Forged
Briarwarden's
Skycarved
Bloodleaf

[briar_fields.suffixes]
of the Thorn Court
of the Red Canopy
of the Hanging Vault
of the Briar Crown
beneath the Eight Arches
of the Cyan Cascade
from the Temple in the Sky
of the Unfallen Keel

[briar_fields.flavor]
The roots still reach for earth.
Under every arch lies a second sky.
The stream ends where the air begins.
Bury the key where the briars grow.
The Crown fell. Its island did not.
Wind reads the stones in any order.
Even red leaves remember rain.
We found the vault by its roots.

[moonhollow.prefixes]
Moonworn
Calcite-Bound
Ashen
Pale Sentinel's
Moonset
Hollowforged
Ivory
Silent

[moonhollow.suffixes]
of the Pale Moon
of the Silent Keep
of the Still Night
of the Glass Mere
of the White Stair
beneath the Quiet Crescent
of the Ashen Court
from the East Tower

[moonhollow.flavor]
The keep was lit by the moon alone.
Even the echoes came back cold.
Only the pale branches turned upward.
The castle counted nights in silence.
The east tower still expects a reply.
The ash kept the shape of a footstep.
Somewhere, a bell forgot to ring.
The lake gave the moon back whole.

[thunderwaste.prefixes]
Stormstruck
Gale-Hewn
Olivine
Hoodoo-Worn
Sandswept
Copperbright
Sky-Splintered
Fulgurite

[thunderwaste.suffixes]
of the Sundering Gale
of the Thunder March
of the Yellow Spire
of the Open Sky
under the Broken Arch
of the Distant Thunder
from the Windward Mine
of Dust and Lightning

[thunderwaste.flavor]
The cloud came without rain.
When the storm speaks, stand low.
We counted the bolts by their shadows.
The stone had already heard thunder.
The wind never learned our names.
The tall ones sway in their dreams.
The sand buried the road by dusk.
A blue spark, then a yellow sky.

[blighted_city.prefixes]
Sootmarked
Sewer-Worn
Blackened
Watchman's
Rubble-Hewn
Ashfall
Rebarred
Smoke-Scarred

[blighted_city.suffixes]
of the Last Watch
of the Broken Citadel
of the Ashen Road
of the Fallen District
of the Empty Intersection
from the Last Water Tower
beneath the Manhole
of the Unlit Street

[blighted_city.flavor]
The last lantern burned past dawn.
Leave the road when the rooftops move.
The watch never sent an all-clear.
Someone barred the door from outside.
There were footprints in the new ash.
Smoke told us which way the wind blew.
Even the sewers were too quiet.
The road paint led to nowhere.

[roseveil.prefixes]
Mistbound
Roseglass
Petalfall
Veiled
Siren-Worn
Blossom-Drowned
Spell-Beguiled
Briarless

[roseveil.suffixes]
of the Veiled Lily
of the Drowned Rose
of the False Dawn
of the Silent Spring
of the Fading Harp
beneath the Petal Mist
of the Unnamed Fountain
from the Shrine at Dusk

[roseveil.flavor]
There was music beyond the fog.
It sounded like someone you knew.
The water was warm enough to forget.
I think I came here with a friend.
The shore was nearer yesterday.
Follow the silence to the shrine.
The rose opened after we left.
The echo answered in another voice.

[shared.names]
Farhaven
Waymark
Neverlost
Worldwake
Oathkeeper
Wayglass

[briar_fields.names]
Thornwake
Briarbind
Skyroot
Redfall
Archecho
Petalgrave

[moonhollow.names]
Palesong
Moonrest
Ashwake
Stillwater
Quietus
Crescent

[thunderwaste.names]
Fulgurite
Thundercleft
Galeshard
Dustwaker
Striker
Stormglass

[blighted_city.names]
Afterlight
Ashwatch
Blackout
Ruinfall
Sootline
Cinderwatch

[roseveil.names]
Mistwhisper
Rosewake
Lullaby
Gloaming
Hushbloom
Spellrose
"#####;
const FIELDS: [&str; 4] = ["prefixes", "suffixes", "flavor", "names"];

type Catalog = [[Vec<String>; 4]; 6];

static DEFAULT: LazyLock<Catalog> =
    LazyLock::new(|| parse(SOURCE).expect("default legendary names"));
static CURRENT: RwLock<Option<Catalog>> = RwLock::new(None);


fn parse(source: &str) -> Result<Catalog, usize> {
    let mut table: Catalog = Default::default();
    let mut section = None;
    for (index, line) in source.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(header) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            let (group, field) = header.split_once('.').ok_or(index + 1)?;
            let biome = if group == "shared" {
                0
            } else {
                1 + regions::NAMES
                    .iter()
                    .position(|&name| name == group)
                    .ok_or(index + 1)?
            };
            section = Some((
                biome,
                FIELDS
                    .iter()
                    .position(|&name| name == field)
                    .ok_or(index + 1)?,
            ));
        } else {
            let (group, field) = section.ok_or(index + 1)?;
            table[group][field].push(line.to_owned());
        }
    }
    Ok(table)
}

pub fn load(source: &str) {
    match parse(source) {
        Ok(catalog) => *CURRENT.write().unwrap() = Some(catalog),
        Err(line) => eprintln!("SC: invalid legendary catalog entry in {FILE} on line {line}"),
    }
}

pub fn roll(biome: usize, noun: &str, random: u64) -> String {
    let current = CURRENT.read().unwrap();
    let catalog = current.as_ref().unwrap_or(&DEFAULT);
    let pick = |field: usize, random: u64| {
        let regional = &catalog[biome + 1][field];
        let shared = &catalog[0][field];
        let entries = if regional.is_empty() || (!shared.is_empty() && random % 3 == 0) {
            shared
        } else {
            regional
        };
        (!entries.is_empty()).then(|| &entries[(random >> 16) as usize % entries.len()])
    };

    if random.rotate_right(11) % 5 == 0 {
        if let Some(name) = pick(3, random.rotate_right(32)) {
            return name.clone();
        }
    }
    [
        pick(0, random).map(String::as_str),
        Some(noun),
        pick(1, random.rotate_right(21)).map(String::as_str),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ")
}

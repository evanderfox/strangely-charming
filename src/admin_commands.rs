//! Register and describe the same command routes for both editions.
use mod_api::*;

struct Route {
    path: &'static str,
    previous: &'static str,
    help: &'static str,
}

const COMMON: &[Route] = &[
    Route { path: "quest complete", previous: "scquest complete", help: "Complete your active quest for testing." },
    Route { path: "runes learn-all", previous: "scrunes learnall", help: "Learn all 26 glyphs." },
    Route { path: "runes forget-all", previous: "scrunes forgetall", help: "Clear your learned glyphs for testing." },
    Route { path: "test landing end", previous: "sc_landing_test end", help: "Simulate a void target and build an End stone islet." },
    Route { path: "test landing nether", previous: "sc_landing_test nether", help: "Simulate an unsafe Nether target and build a netherrack pillar." },
    Route { path: "test landing end-reserved", previous: "sc_landing_test end-reserved", help: "Test the reserved End landing." },
    Route { path: "test landing nether-reserved", previous: "sc_landing_test nether-reserved", help: "Test the reserved Nether landing." },
    Route { path: "runes locate", previous: "scrunes locate", help: "Find a rune circle in loaded terrain." },
];

const OUTERLANDS: &[Route] = &[
    Route { path: "travel enter", previous: "scouterlands enter", help: "Enter the Outerlands." },
    Route { path: "travel return", previous: "scouterlands return", help: "Return to the Overworld." },
    Route { path: "travel temple", previous: "scouterlands temple", help: "Visit a Briar Fields temple." },
    Route { path: "travel circle", previous: "scouterlands circle", help: "Visit a rune circle." },
    Route { path: "travel survey", previous: "scouterlands survey", help: "Run the terrain survey." },
    Route { path: "travel routes", previous: "scouterlands routes", help: "Show the Briar Fields routes." },
    Route { path: "travel biomes", previous: "scouterlands biomes", help: "Show the five Outerlands biomes." },
    Route { path: "travel briar_fields", previous: "scouterlands briar_fields", help: "Visit Briar Fields." },
    Route { path: "travel moonhollow", previous: "scouterlands moonhollow", help: "Visit Moonhollow." },
    Route { path: "travel thunderwaste", previous: "scouterlands thunderwaste", help: "Visit Thunderwaste." },
    Route { path: "travel blighted_city", previous: "scouterlands blighted_city", help: "Visit Blighted City." },
    Route { path: "travel roseveil", previous: "scouterlands roseveil", help: "Visit Roseveil." },
    Route { path: "travel mineshaft", previous: "scouterlands mineshaft", help: "Visit a Thunderwaste mineshaft." },
    Route { path: "travel sewer", previous: "scouterlands sewer", help: "Visit the Blighted City sewers." },
    Route { path: "travel reservoir", previous: "scouterlands reservoir", help: "Visit a sewer reservoir." },
    Route { path: "travel manor", previous: "scouterlands moonhollow_manor", help: "Visit Moonhollow Manor." },
    Route { path: "locate manor", previous: "find structure moonhollow_manor", help: "Report Moonhollow Manor coordinates." },
    Route { path: "loot legendary", previous: "scouterlands legendary", help: "Roll a legendary item. Optionally append a biome ID." },
    Route { path: "test loremaster", previous: "scouterlands lorecheck", help: "Inspect nearby Loremasters." },
    Route { path: "test canvas", previous: "scouterlands canvas", help: "Open the building canvas." },
    Route { path: "test runewall", previous: "scouterlands runewall", help: "Open the rune material wall." },
    Route { path: "test labyrinth", previous: "scouterlands labyrinth_gallery", help: "Open the labyrinth gallery." },
    Route { path: "test ritual", previous: "scouterlands ritual", help: "Open the Ritual mob gallery. Append a pose to preview it." },
    Route { path: "arena", previous: "arena", help: "Visit the arena. Use arena 1–8, optionally followed by sword, bow or both." },
    Route { path: "arena stop", previous: "arena stop", help: "Stop the current bout." },
    Route { path: "sound", previous: "scambience", help: "Toggle the ambient sound file display." },
];

fn routes(outerlands: bool) -> impl Iterator<Item = &'static Route> {
    COMMON.iter().chain(OUTERLANDS.iter().filter(move |route| {
        outerlands || !(route.path.starts_with("test ") && route.path != "test loremaster" || route.path.starts_with("arena"))
    }))
}

fn variants(outerlands: bool) -> Vec<(String, String)> {
    let mut paths = Vec::new();
    for id in ["briar_fields", "moonhollow", "thunderwaste", "blighted_city", "roseveil"] {
        paths.push((format!("loot legendary {id}"), format!("scouterlands legendary {id}")));
    }
    if !outerlands { return paths; }
    for pose in ["idle", "walk", "attack1", "attack2", "hit", "death", "reset"] {
        paths.push((format!("test ritual {pose}"), format!("scouterlands ritual_{pose}")));
    }
    for number in 1..=8 {
        paths.push((format!("arena {number}"), format!("arena {number}")));
        for weapon in ["sword", "bow", "both"] {
            paths.push((format!("arena {number} {weapon}"), format!("arena {number} {weapon}")));
        }
    }
    paths
}

pub fn register(e: &mut RegisterCommandsEvent<'_>, outerlands: bool, execute: fn(&mut dyn ServerHost, &CommandSource, &CommandInvocation) -> Result<i32, Box<Text>>) {
    for path in ["charm", "charm help"] {
        e.commands.push(Command::op(path, 0).executes(execute));
    }
    for entry in routes(outerlands) {
        e.commands.push(Command::op(&format!("charm {}", entry.path), level(entry.path)).executes(execute));
    }
    for (path, _) in variants(outerlands) {
        e.commands.push(Command::op(&format!("charm {path}"), 2).executes(execute));
    }
}

fn level(path: &str) -> u8 {
    if path == "sound" { 0 } else { 2 }
}

pub fn resolve(h: &mut dyn ServerHost, source: &CommandSource, input: &CommandInvocation, outerlands: bool) -> Option<CommandInvocation> {
    let path = input.literals.get(1..)?.join(" ");
    let permission = source.permission().level();
    if path.is_empty() || path == "help" {
        let _ = h.commands().feedback(Text::literal("Strangely Charming commands"), false);
        for route in routes(outerlands).filter(|r| permission >= level(r.path)) {
            let _ = h.commands().feedback(Text::literal(format!("/charm {} · {}", route.path, route.help)), false);
        }
        return None;
    }
    let previous = routes(outerlands).find(|route| route.path == path && permission >= level(route.path))
        .map(|route| route.previous.to_owned())
        .or_else(|| (permission >= 2).then(|| variants(outerlands).into_iter()
            .find_map(|(next, previous)| (next == path).then_some(previous))).flatten())?;
    let mut invocation = input.clone();
    invocation.literals = previous.split_whitespace().map(str::to_owned).collect();
    Some(invocation)
}

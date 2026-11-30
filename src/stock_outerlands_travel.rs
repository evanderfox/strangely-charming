//! Operator shortcuts use the same research gate as survival portals.
use crate::{LEVEL, castle, gateway, landmarks, mines, progression, regions, runic_sites, sewers, terrain, world};
use mod_api::*;

pub fn locate_manor(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some((seed, [x, _, z])) = location(host, player) else { return };
    if let Some(site) = castle::nearest(seed, x, z) {
        progression::msg(host, player, &format!(
            "Moonhollow Manor at X {}, Y {}, Z {} in the Outerlands.", site.x, site.y, site.z
        ));
    } else {
        progression::msg(host, player, "No Moonhollow Manor found nearby.");
    }
}

fn location(host: &dyn ServerHost, player: PlayerRef) -> Option<(i64, [i32; 3])> {
    let level = player.level(host)?;
    Some((level.seed(host)?, player.entity().block_position(host)?))
}

pub fn route(host: &mut dyn ServerHost, player: PlayerRef, mode: &str) {
    let Some((seed, [x, y, z])) = location(host, player) else { return };
    if mode == "survey" {
        let Some(level) = player.level(host) else { return };
        let biome = level.biome_at(host, [x, y, z]).unwrap_or_else(|| "Unknown".into());
        progression::msg(host, player, &format!("{biome} at {x}, {y}, {z}."));
        return;
    }
    if mode == "biomes" {
        for (kind, label) in regions::LABELS.iter().enumerate() {
            let [bx, bz] = regions::preview(seed, kind, x, z);
            progression::msg(host, player, &format!("{label} at {bx}, {bz}."));
        }
        return;
    }
    if mode == "routes" {
        let [cx, _, cz] = landmarks::local_circle(seed, x, z).center;
        for (direction, route) in ["N", "NE", "E", "SE", "S", "SW", "W", "NW"]
            .into_iter().zip(landmarks::ROUTES)
        {
            if let Some(destination) = landmarks::destination(route, seed, cx, cz) {
                let [dx, dy, dz] = destination.landing();
                progression::msg(host, player, &format!("{direction} {} at {dx}, {dy}, {dz}.", route.name()));
            }
        }
        return;
    }
    if mode == "return" {
        if !crate::temple_exit::command_return(host, player) {
            progression::msg(host, player, "Could not find a safe return point.");
        }
        return;
    }
    let target = match mode {
        "enter" => Some([8, 61, 8]),
        "temple" => Some(terrain::SANCTUM),
        "circle" => {
            let inside = player.level(host).is_some_and(|level| level.dimension_id() == LEVEL);
            if inside && regions::at(seed, x, z) == 4 {
                progression::msg(host, player, "Roseveil has no rune circles.");
                return;
            }
            Some(if inside {
                runic_sites::nearest(seed, x, z).unwrap_or(terrain::FIRST_CIRCLE)
            } else {
                terrain::FIRST_CIRCLE
            })
        }
        "mineshaft" => mines::nearest(seed, x, z).map(|mine| {
            let [mx, my, mz] = mine.camps()[1];
            [mx, my, mz - 4]
        }),
        "moonhollow_manor" => castle::nearest(seed, x, z)
            .map(|manor| [manor.x, manor.y + 1, manor.z - 28]),
        "sewer" | "reservoir" => {
            let reservoir = mode == "reservoir";
            sewers::nearest(seed, x, z, reservoir).or_else(|| {
                let [bx, bz] = regions::preview(seed, 3, x, z);
                sewers::nearest(seed, bx, bz, reservoir)
            })
        }
        _ => regions::NAMES.iter().position(|name| *name == mode).map(|kind| {
            let [bx, bz] = regions::preview(seed, kind, x, z);
            [bx, world::ground(seed, bx, bz) + 2, bz]
        }),
    };
    let Some([tx, ty, tz]) = target else {
        progression::msg(host, player, "No matching destination found nearby.");
        return;
    };
    if !gateway::research_allows_entry(host, player) { return; }
    let command = format!("execute in {LEVEL} run tp @s {} {ty} {}", tx as f64 + 0.5, tz as f64 + 0.5);
    if !player.entity().run_command(host, &command, PermissionLevel::Gamemasters, true) {
        progression::msg(host, player, "Could not travel to the destination.");
    }
}

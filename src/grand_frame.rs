//! Materials, placement, and inspection of an unlit Outerlands frame.
use crate::dev_compat::{OwnedInventory as _, OwnedResourceId as _};
use crate::gateway::Gate;
use crate::progression::{self as research, Place};
use mod_api::*;
use std::collections::BTreeSet;

pub(crate) const SIZE: i32 = 9;
pub(crate) const HEIGHT: i32 = 7;
const REQUIRED_STONE: usize = 26;
const COOLDOWN: i64 = 5 * 60 * 20;
pub(crate) const SHAPE: [&[u8; 9]; 7] = [
    b"   ###   ",
    b" M##P##M ",
    b" ##PPP## ",
    b"##PPPPP##",
    b" ##PPP## ",
    b" M##P##M ",
    b"   ###   ",
];

pub(crate) fn slots(kind: u8) -> impl Iterator<Item = (i32, i32)> {
    SHAPE.iter().rev().enumerate().flat_map(move |(y, row)| {
        row.iter().enumerate().filter_map(move |(x, &material)| {
            (material == kind).then_some((x as i32, y as i32))
        })
    })
}

pub(crate) fn geometry(dimension: &str, base: [i32; 3], axis: usize, reverse: bool) -> Gate {
    Gate {
        dimension: dimension.into(),
        base,
        axis,
        reverse,
        size: SIZE,
        glyphs: Vec::new(),
        target: Place::default(),
        grand: true,
        sculpted: true,
        unknown: false,
    }
}

pub(crate) fn corners(gate: &Gate) -> impl Iterator<Item = [i32; 3]> + '_ {
    slots(b'M').map(|(x, y)| gate.at(x, y))
}

pub(crate) fn opening(gate: &Gate) -> impl Iterator<Item = [i32; 3]> + '_ {
    slots(b'P').map(|(x, y)| gate.at(x, y))
}

fn moonstone(id: &str) -> bool {
    id.starts_with("strangely_charming:moonstone_")
}

struct Materials {
    corners: Vec<BlockState>,
    stone: Vec<BlockState>,
    debits: Vec<(u32, Option<ItemStack>)>,
}

fn materials(h: &dyn Host, player: PlayerRef) -> Result<Materials, String> {
    if player.game_mode(h) == Some(GameMode::Creative) {
        let stone = h.block_state_id("minecraft:stone").ok_or("Stone is unavailable.")?;
        let corners = ["white", "red", "blue", "yellow"].into_iter()
            .map(|color| h.block_state_id(&format!("strangely_charming:moonstone_{color}")))
            .collect::<Option<Vec<_>>>()
            .ok_or("Moonstone is unavailable.")?;
        return Ok(Materials { corners, stone: vec![stone; REQUIRED_STONE], debits: vec![] });
    }
    let level = player.level(h).ok_or("Your level is unavailable.")?;
    let position = player.entity().position(h).ok_or("Your position is unavailable.")?.map(|v| v.floor() as i32);
    let mut colors = BTreeSet::new();
    let mut result = Materials { corners: vec![], stone: vec![], debits: vec![] };
    for (slot, stack) in player.inventory_slots(h).unwrap_or_default() {
        if slot >= 36 && slot != 40 { continue; }
        if stack.count() == 0 { continue; }
        let id = stack.item().id(h).owned_id();
        let Some(state) = h.block_state_id(&id) else { continue; };
        let cost = if moonstone(&id) {
            if result.corners.len() == 4 || !colors.insert(id) { continue; }
            result.corners.push(state);
            1
        } else if result.stone.len() < REQUIRED_STONE && crate::inscription::material(h, level, position, state).is_some() {
            let amount = stack.count().min((REQUIRED_STONE - result.stone.len()) as u32);
            result.stone.extend((0..amount).map(|_| state));
            amount
        } else {
            continue;
        };
        result.debits.push((slot, stack.shrink(cost)));
    }
    if result.corners.len() != 4 {
        return Err("You need four different colors of Moonstone for the diagonals.".into());
    }
    if result.stone.len() != REQUIRED_STONE {
        return Err(format!("You need 26 carvable blocks for the frame. You have {}.", result.stone.len()));
    }
    Ok(result)
}

fn eligible(h: &dyn ServerHost, player: PlayerRef) -> Result<(research::Research, i64), String> {
    if !crate::config::game().runic_gateways || player.may_build(h) != Some(true) {
        return Err("You cannot place an Outerlands frame here.".into());
    }
    let data = research::read(h, player).ok_or("Could not load your runic research.")?;
    if data.known != research::ALL {
        return Err("Learn all 26 glyphs before placing an Outerlands frame.".into());
    }
    if research::count(h, player, "strangely_charming:strangely_charming_journal") == 0 {
        return Err("Keep your journal with you to place the frame.".into());
    }
    let now = h.level("minecraft:overworld")
        .and_then(|level| level.game_time(h))
        .ok_or("The world clock is unavailable.")?;
    if now < data.grand_frame_ready {
        let seconds = (data.grand_frame_ready - now + 19) / 20;
        return Err(format!("You can place another Outerlands frame in {}:{:02}.", seconds / 60, seconds % 60));
    }
    Ok((data, now))
}

pub(crate) fn can_preview(h: &dyn ServerHost, player: PlayerRef) -> Result<(), String> {
    eligible(h, player)?;
    materials(h, player)?;
    Ok(())
}

pub(crate) fn place(h: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, gate: &Gate) -> Result<(), String> {
    let (mut data, now) = eligible(h, player)?;
    let palette = materials(h, player)?;
    let blocked: Vec<_> = gate.ring().into_iter().chain(corners(gate)).chain(opening(gate))
        .filter(|&pos| !crate::frame_builder::free(h, level, pos)).collect();
    if !blocked.is_empty() {
        crate::frame_builder::show_errors(h, player, level, &blocked);
        return Err("The Outerlands frame needs a clear nine-by-seven space.".into());
    }
    let blocks: Vec<_> = gate.ring().into_iter().zip(palette.stone)
        .chain(corners(gate).zip(palette.corners))
        .map(|(pos, new)| Some((pos, level.block_state(h, pos)?, new)))
        .collect::<Option<_>>().ok_or("This part of the world is still loading.")?;
    data.grand_frame_ready = now.saturating_add(COOLDOWN);
    let mut placed = 0;
    let result: Result<(), TransactionError<()>> = h.transaction(|h, _| {
        for (slot, remainder) in palette.debits {
            player.set_inventory_slot(h, slot, remainder).map_err(|_| ())?;
        }
        if !research::write_player(h, player, &data) { return Err(()); }
        for &(pos, _, state) in &blocks {
            if !level.set_block(h, pos, state, BlockUpdateFlags::CLIENTS).is_ok_and(|changed| changed) { return Err(()); }
            placed += 1;
        }
        Ok(())
    });
    if result.is_err() {
        // Block writes sit outside the inventory transaction on this SDK.
        for &(pos, old, _) in blocks.iter().take(placed).rev() {
            let _ = level.set_block(h, pos, old, BlockUpdateFlags::CLIENTS);
        }
        return Err("Could not place the frame. Your materials were kept.".into());
    }
    research::publish(h, player, &data);
    player.entity().play_sound(h, "minecraft:block.amethyst_block.place", 0.8, 1.);
    Ok(())
}

pub(crate) fn missing_names(mask: u32, names: &[String]) -> Option<String> {
    let count = (research::ALL & !mask).count_ones();
    if !(1..=3).contains(&count) { return None; }
    Some((0..26).filter(|&i| mask & (1 << i) == 0)
        .map(|i| names.get(i).map(String::as_str).unwrap_or(research::NAMES[i]))
        .collect::<Vec<_>>().join(", "))
}

pub(crate) struct Inspection {
    pub score: usize,
    pub glyphs: Vec<Option<u8>>,
    pub issue: Option<(String, Vec<[i32; 3]>)>,
}

pub(crate) fn inspect(h: &dyn Host, level: LevelRef, gate: &Gate, face: &str, names: &[String]) -> Option<Inspection> {
    let mut colors = BTreeSet::new();
    let mut wrong_corners = vec![];
    let mut corner_count = 0;
    for pos in corners(gate) {
        let id = level.block(h, pos).map(|b| b.id(h).owned_id()).unwrap_or_default();
        if moonstone(&id) {
            corner_count += 1;
            if colors.insert(id) { continue; }
        }
        wrong_corners.push(pos);
    }

    let mut glyphs = vec![];
    let mut mask = 0u32;
    let mut duplicates = vec![];
    let mut facing = vec![];
    let mut plain = vec![];
    let mut missing = vec![];
    for pos in gate.ring() {
        let state = level.block_state(h, pos);
        let id = state.map(|state| state.block().id(h).owned_id()).unwrap_or_default();
        let glyph = research::glyph(&id);
        if let Some(g) = glyph {
            if mask & (1 << g) != 0 { duplicates.push(pos); }
            mask |= 1 << g;
            if level.block_property(h, pos, "facing").as_deref().is_some_and(|f| f != face) {
                facing.push(pos);
            }
        } else if state.is_some_and(|state| crate::inscription::material(h, level, pos, state).is_some()) {
            plain.push(pos);
        } else {
            missing.push(pos);
        }
        glyphs.push(glyph);
    }
    let filled = REQUIRED_STONE - missing.len();
    let known = mask.count_ones() as usize;
    // Avoid suggesting a portal around ordinary stone or a lone inscribed block.
    if !(corner_count >= 2 && filled >= 8 || known >= 13) { return None; }

    let issue = if !wrong_corners.is_empty() {
        Some(("Place four different colors of Moonstone, one in each corner.".into(), wrong_corners))
    } else if !missing.is_empty() {
        Some(("Fill the highlighted gaps with carvable blocks.".into(), missing))
    } else if !duplicates.is_empty() {
        Some(("Each of the 26 glyphs must appear exactly once. Replace the highlighted duplicates.".into(), duplicates))
    } else if known < 26 {
        let count = 26 - known;
        let message = if let Some(names) = missing_names(mask, names) {
            format!("Missing glyphs: {names}. Carve them on the highlighted stones.")
        } else {
            format!("Carve {count} more distinct glyphs on the highlighted stones.")
        };
        Some((message, plain))
    } else if !facing.is_empty() {
        Some(("Carve all glyphs on the same side of the frame.".into(), facing))
    } else {
        None
    };
    Some(Inspection { score: corner_count * 5 + filled, glyphs, issue })
}

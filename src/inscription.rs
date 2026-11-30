//! Knowledge-gated inscriptions preserve a block's material and portable identity.
use mod_api::*;
use std::{
    collections::BTreeMap,
    sync::{LazyLock, Mutex},
};
static SELECTED: LazyLock<Mutex<BTreeMap<u128, u8>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));
const PREFIX: &str = "strangely_charming:";
const ELIGIBLE: &str = "strangely_charming:rune_carving_eligible";
const CHISEL: &str = "strangely_charming:rune_chisel";
pub const NEED_CHISEL: &str = "You must use a chisel to inscribe runes.";
const INVALID: &str = "That block cannot be carved. Check the journal to see what can.";
include!("rune_preview_masks.rs");

pub fn is_carved(id: &str) -> bool {
    id.strip_prefix(PREFIX).is_some_and(|name| {
        name.starts_with("inscribed_")
            || name.starts_with("runic_amethyst_")
            || name.starts_with("runestone_amethyst_")
    })
}

pub fn break_speed(h: &dyn Host, player: u32, pos: [i32; 3], creative: bool) -> Flow {
    if creative { return Flow::Continue; }
    let Some(player) = h.entity(player) else { return Flow::Continue };
    if player.level(h).and_then(|level| level.block(h, pos))
        .is_some_and(|block| {
            let id = block.id(h).owned_id();
            is_carved(&id) || crate::experimentation::circle_glyph(&id).is_some()
        })
        && !h.living(player).and_then(|living| living.hand_item(h, Hand::Main))
            .is_some_and(|stack| stack.item().id(h).owned_id() == "strangely_charming:runebreaker")
    {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

pub fn material(h: &dyn Host, level: LevelRef, at: [i32; 3], state: BlockState) -> Option<String> {
    let block = state.block();
    if crate::dev_compat::block_in_tag(h, block, ELIGIBLE) != Some(true)
        || crate::dev_compat::block_shape(h, level, state, at, BlockShapeKind::Outline)?.as_slice() != [[0., 0., 0., 1., 1., 1.]]
    {
        return None;
    }
    let id = block.id(h).owned_id();
    let material = match id.as_str() {
        "minecraft:stone" => "stone".into(),
        "minecraft:yellow_terracotta" => "terracotta".into(),
        "minecraft:polished_tuff" => "tuff".into(),
        "minecraft:calcite" => "calcite".into(),
        "minecraft:amethyst_block" => "amethyst".into(),
        "strangely_charming:temple_ashlar_bricks" => "ashlar".into(),
        _ => {
            let (namespace, name) = id.split_once(':')?;
            match namespace {
                "minecraft" => format!("base_{name}"),
                "strangely_charming" if name.ends_with("_rune_surface") => name.into(),
                "strangely_charming" => format!("base_{namespace}_{name}"),
                _ => return None,
            }
        }
    };
    h.block_state_id(&format!("{PREFIX}inscribed_{material}_0"))?;
    Some(material)
}
pub fn select(h: &mut dyn ServerHost, p: PlayerRef, g: u8) {
    let result: Result<(), TransactionError<()>> = h.transaction(|h, _| {
        let slots = p.inventory_slots(h).ok_or(())?;
        let (slot, chisel) = slots.iter().filter(|(slot, stack)| {
            (*slot < 36 || *slot == 40) && stack.item().id(h).owned_id() == CHISEL
        }).min_by_key(|(slot, _)| *slot).ok_or(())?;
        let selected = if *slot < 9 {
            *slot
        } else {
            let first = slots.iter().find(|(slot, _)| *slot == 0)
                .map(|(_, stack)| stack.clone());
            p.set_inventory_slot(h, *slot, first).map_err(|_| ())?;
            p.set_inventory_slot(h, 0, Some(chisel.clone())).map_err(|_| ())?;
            0
        };
        if !p.set_selected_slot(h, selected as usize) { return Err(()); }
        Ok(())
    });
    if result.is_err() {
        crate::progression::msg(h, p, NEED_CHISEL);
        return;
    }
    SELECTED.lock().unwrap().insert(p.uuid(), g);
    crate::progression::sync(h, p, false);
}
pub fn selected(p: u128) -> Option<u8> {
    SELECTED.lock().unwrap().get(&p).copied()
}
pub fn cancel(p: u128) {
    SELECTED.lock().unwrap().remove(&p);
}
pub fn holding_chisel(h: &dyn Host, player: PlayerRef) -> bool {
    h.living(player.entity())
        .and_then(|living| living.hand_item(h, Hand::Main))
        .is_some_and(|stack| stack.item().id(h).owned_id() == CHISEL)
}

const REACH: &str = "minecraft:block_interaction_range";
static REACH_MOD: LazyLock<Identifier> = LazyLock::new(||
    Identifier::parse("strangely_charming:chisel_reach").unwrap());

pub fn open_research(h: &mut dyn ServerHost, player: PlayerRef) -> bool {
    if !crate::config::game().rune_chisel || selected(player.uuid()).is_some() {
        return false;
    }
    if crate::progression::count(h, player, "strangely_charming:strangely_charming_journal") == 0 {
        crate::progression::msg(h, player, "Bring your journal to choose a glyph.");
        return true;
    }
    crate::progression::sync(h, player, false);
    let _ = player.send_payload(h, &PayloadId("strangely_charming:research".into()),
        PayloadBytes(br#"{"open_research":true}"#.to_vec()));
    true
}

pub fn player_tick(h: &mut dyn ServerHost, player: PlayerRef) {
    if selected(player.uuid()).is_some() && !holding_chisel(h, player) {
        cancel(player.uuid());
        crate::progression::sync(h, player, false);
    }
    let Some(living) = h.living(player.entity()) else { return; };
    if selected(player.uuid()).is_some() {
        living.add_attribute_modifier(h, REACH,
            AttributeModifier::new(REACH_MOD.clone(), 4., AttributeOperation::AddValue),
            ModifierLifetime::Transient);
    } else {
        living.remove_attribute_modifier(h, REACH, &REACH_MOD);
    }
}

pub fn clicked(h: &mut dyn ServerHost, p: PlayerRef, e: &BlockClick<'_>) -> bool {
    if !crate::config::game().rune_chisel {
        return false;
    }
    let Some(g) = selected(p.uuid()) else { return false };
    let Some(l) = p.level(h) else { return false };
    if !holding_chisel(h, p) {
        cancel(p.uuid());
        crate::progression::sync(h, p, false);
        return false;
    }
    if !e.stack.is_some_and(|s| s.item().id(h).owned_id() == CHISEL) || e.hand != Hand::Main {
        return false;
    }
    if l.block(h, e.pos).is_some_and(|b| {
        let id = b.id(h).owned_id();
        is_carved(&id) || crate::experimentation::circle_glyph(&id).is_some()
    }) {
        crate::progression::msg(h, p, "This block has already been inscribed!");
        return true;
    }
    let Some(mat) = l.block_state(h, e.pos).and_then(|state| material(h, l, e.pos, state)) else {
        crate::progression::msg(h, p, INVALID);
        return true;
    };
    if !crate::progression::read(h, p).is_some_and(|d| crate::progression::learned(&d, g)) {
        return false;
    }
    if e.hit.face[1] != 0 {
        crate::progression::msg(h, p, "Carve a vertical side of this block.");
        return true;
    }
    let face = match e.hit.face {
        [1, 0, 0] => "east",
        [-1, 0, 0] => "west",
        [0, 0, 1] => "south",
        _ => "north",
    };
    let prefix = format!("strangely_charming:inscribed_{mat}_{g}");
    let rotated = l.block_property(h, e.pos, "axis")
        .and_then(|axis| h.block_state_id(&format!("{prefix}[facing={face},axis={axis}]")));
    let base = h.block_state_id(&format!("{prefix}[facing={face}]"));
    let state = rotated.or(base);
    if let Some(s) = state {
        if l.set_block(
            h,
            e.pos,
            s,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        )
        .is_ok()
        {
            l.play_sound(
                h, "strangely_charming:item.chisel", e.pos.map(|v| f64::from(v) + 0.5),
                SoundSource::Blocks, 0.8, 1.0, None,
            );
            crate::loremaster::tracking::carved(h, p, l.dimension_id(), e.pos, g, &mat);
            crate::onboarding::milestone(h, p, "graffiti_artist");
        }
    }
    true
}

pub fn draw(h: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    if h.mod_screen().is_some() {
        return;
    }
    let Some(glyph) = crate::journal::inscribing() else { return };
    let Some(CrosshairTarget::Block { pos, hit, .. }) = h.crosshair_target() else { return };
    let at = [pos.x, pos.y, pos.z];
    if hit.face[1] != 0 || h.level(h.dimension())
        .and_then(|level| level.block_state(h, at).and_then(|state| material(h, level, at, state)))
        .is_none()
    {
        return;
    }
    let world = |u: f64, v: f64| {
        let [x, y, z] = at.map(f64::from);
        match hit.face {
            [1, 0, 0] => [x + 1.004, y + v, z + 1. - u],
            [-1, 0, 0] => [x - 0.004, y + v, z + u],
            [0, 0, 1] => [x + u, y + v, z + 1.004],
            _ => [x + 1. - u, y + v, z - 0.004],
        }
    };
    let mut quads = Vec::new();
    let (width, rows) = MASKS[glyph as usize];
    let step = 0.5 / width.max(rows.len()) as f64;
    let left = (1. - width as f64 * step) / 2.;
    let top = (1. + rows.len() as f64 * step) / 2.;
    for (row, bits) in rows.iter().enumerate() {
        for column in 0..width {
            if bits & (1 << (width - 1 - column)) == 0 { continue; }
            let u = left + column as f64 * step;
            let v = top - row as f64 * step;
            let (right, bottom) = (u + step, v - step);
            quads.push(WorldQuad::new(
                [world(u, bottom), world(right, bottom), world(right, v), world(u, v)],
                0x998d61ff, WorldDepth::Tested,
            ));
        }
    }
    let _ = event.draw.quads(&quads);
}

pub fn hud(h: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
    if h.hud_mode() != HudMode::AllVisible || h.mod_screen().is_some() { return; }
    let Some(glyph) = crate::journal::inscribing() else { return };
    let name = crate::journal::rune_name(glyph);
    let text = format!("Now inscribing \"{name}\". Press Esc to cancel.");
    crate::status_text::centered(event.draw, &text, 8., 1., 1.);
}

use crate::dev_compat::{OwnedResourceId as _, OwnedInventory as _, OwnedEquipment as _};

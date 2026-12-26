//! Player-owned Gazetteer and transferable Location Paper.
use crate::progression::{self as p, Place};
use mod_api::*;
use mod_serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{LazyLock, Mutex},
};
const JOURNAL: &str = "strangely_charming:strangely_charming_journal";
const PAGE: &str = "strangely_charming:location_paper";
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, crate = "mod_serde")]
struct Book {
    id: String,
    locations: Vec<Place>,
}
static IMPORT: LazyLock<Mutex<BTreeMap<u128, (u32, ItemStack)>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));
pub fn reset() {
    IMPORT.lock().unwrap().clear();
}
fn custom(s: &ItemStack) -> Compound {
    match s
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
    {
        Some(Tag::Compound(v)) => v.clone(),
        _ => Compound::default(),
    }
}
fn decode<T: mod_serde::de::DeserializeOwned>(s: &ItemStack, key: &str) -> Option<T> {
    let d = custom(s);
    let Tag::String(v) = d.get(&key.into())? else {
        return None;
    };
    mod_json::from_str(&v.to_string_lossy()).ok()
}
fn embed<T: Serialize>(s: &mut ItemStack, key: &str, v: &T) -> bool {
    let mut d = custom(s);
    let Ok(v) = mod_json::to_string(v) else {
        return false;
    };
    d.insert(key.into(), Tag::String(v.as_str().into()));
    s.apply_components(&[("minecraft:custom_data".into(), Tag::Compound(d))].into())
        .is_ok()
}
fn book(s: &ItemStack) -> Book {
    decode(s, "sc_journal").unwrap_or_default()
}
pub fn open(h: &mut dyn ServerHost, p: PlayerRef, _: Hand) {
    let Some(mut data) = p::read(h, p) else { return };
    let mut changed = false;
    // Import old page sets once per physical journal. Keep the component until all
    // of its locations fit so a full Gazetteer never discards legacy pages.
    for (slot, mut stack) in p.inventory_slots(h).unwrap_or_default() {
        if stack.item().id(h).owned_id() != JOURNAL { continue; }
        let legacy = book(&stack);
        if legacy.locations.is_empty() { continue; }
        let mut remaining = Vec::new();
        for mut at in legacy.locations {
            if !p::valid_dim(&at.dimension) { remaining.push(at); continue; }
            if let Some(previous) = data.locations.iter_mut()
                .find(|v| v.pos == at.pos && v.dimension == at.dimension)
            {
                if !at.id.is_empty() && previous.id == at.id
                    && (previous.name != at.name || previous.notes != at.notes || previous.color != at.color)
                {
                    *previous = at;
                    changed = true;
                }
                continue;
            }
            if data.locations.len() >= 30 { remaining.push(at); continue; }
            if at.id.is_empty() { at.id = new_id(p, data.next_serial); }
            data.next_serial = data.next_serial.saturating_add(1);
            data.locations.push(at);
            changed = true;
        }
        if changed && !p::save(h, p, &data) { return; }
        let mut component = custom(&stack);
        component.remove(&"sc_journal".into());
        if !remaining.is_empty() {
            let rest = Book { id: legacy.id, locations: remaining };
            if !embed(&mut stack, "sc_journal", &rest) { continue; }
        } else if stack.apply_components(&[("minecraft:custom_data".into(), Tag::Compound(component))].into()).is_err() {
            continue;
        }
        let _ = p.set_inventory_slot(h, slot, Some(stack));
    }
}
fn blank_compass(h: &dyn ServerHost, p: PlayerRef) -> Option<(u32, ItemStack)> {
    p.inventory_slots(h)?.into_iter().find(|(_, stack)| {
        stack.item().id(h).owned_id() == "minecraft:compass"
            && !stack.components().is_some_and(|patch| {
                patch.as_nbt().contains_key(&"minecraft:lodestone_tracker".into())
            })
    })
}
pub fn copy(h: &mut dyn ServerHost, p: PlayerRef, at: &Place, medium: &str) {
    if medium == crate::totems::RETURNING {
        crate::totems::journal_return(h, p, &at.dimension, at.pos);
        return;
    }
    if !["minecraft:paper", "minecraft:map", "minecraft:compass"].contains(&medium)
        || p::count(h, p, medium) == 0
    {
        return;
    }
    if medium == "minecraft:compass" && blank_compass(h, p).is_none() {
        p::msg(h, p, "You need a compass that isn't already set to a location.");
        return;
    }
    let ok = h.transaction(|h, _| {
        (|| -> Option<()> {
        if medium == "minecraft:compass" {
            let (slot, stack) = blank_compass(h, p)?;
            let mut s = stack.clone().shrink(stack.count() - 1)?;
            let target: Compound = [
                (
                    "dimension".into(),
                    Tag::String(at.dimension.as_str().into()),
                ),
                ("pos".into(), Tag::IntArray(at.pos.to_vec())),
            ]
            .into();
            let data: Compound = [
                ("target".into(), Tag::Compound(target)),
                ("tracked".into(), Tag::Byte(0)),
            ]
            .into();
            s.apply_components(
                &[
                    ("minecraft:lodestone_tracker".into(), Tag::Compound(data)),
                    (
                        "minecraft:custom_name".into(),
                        Tag::String(at.name.as_str().into()),
                    ),
                ]
                .into(),
            )
            .ok()?;
            if let Some(rest) = stack.shrink(1) {
                p.set_inventory_slot(h, slot, Some(rest)).ok()?;
                if p.give_stack(h, s).ok()?.is_some() { return None; }
            } else {
                p.set_inventory_slot(h, slot, Some(s)).ok()?;
            }
            return Some(());
        }
        let id = if medium == "minecraft:paper" {
            PAGE
        } else {
            "minecraft:filled_map"
        };
        let key = h.item_key(&Identifier::parse(id).ok()?)?;
        let mut s = ItemStack::of(key);
        if medium == "minecraft:paper" {
            if !embed(&mut s, "sc_location", at) {
                return None;
            }
            s.apply_components(
                &[(
                    "minecraft:custom_name".into(),
                    Tag::String(format!("Location Paper: {}", at.name).as_str().into()),
                )]
                .into(),
            )
            .ok()?;
        } else {
            let level = h.level(&at.dimension)?;
            let map = crate::gazetteer_map::allocate(h, level, at.pos)?;
            let mark: Compound = [
                ("type".into(), Tag::String("minecraft:red_x".into())),
                ("x".into(), Tag::Double((at.pos[0] as f64).to_bits())),
                ("z".into(), Tag::Double((at.pos[2] as f64).to_bits())),
                ("rotation".into(), Tag::Float(180f32.to_bits())),
            ]
            .into();
            s.apply_components(
                &[
                    ("minecraft:map_id".into(), Tag::Int(map)),
                    (
                        "minecraft:map_decorations".into(),
                        Tag::Compound([("+".into(), Tag::Compound(mark))].into()),
                    ),
                    (
                        "minecraft:custom_name".into(),
                        Tag::String(at.name.as_str().into()),
                    ),
                ]
                .into(),
            )
            .ok()?;
        }
        if !p::consume(h, p, medium, 1) {
            return None;
        }
        p.give_stack(h, s).ok()?;
        Some(())
        })().ok_or(())
    }).is_ok();
    if ok {
        crate::loremaster::tracking::copied(h, p, at, medium);
    } else {
        p::msg(h, p, "Could not copy this location. Your items were kept.");
    }
}
pub fn use_paper(h: &mut dyn ServerHost, p: PlayerRef, hand: Hand, s: &ItemStack) -> bool {
    if s.item().id(h).owned_id() != PAGE {
        return false;
    }
    if decode::<Place>(s, "sc_location").is_none() {
        return true;
    }
    if p::count(h, p, JOURNAL) == 0 {
        p::msg(h, p, "You need a Strangely Charming Journal to record this location.");
        return true;
    }
    open(h, p, hand);
    let slot = if hand == Hand::Off {
        40
    } else {
        p.selected_slot(h).unwrap_or(0) as u32
    };
    IMPORT.lock().unwrap().insert(p.uuid(), (slot, s.clone()));
    if let Ok(b) = mod_json::to_vec(&mod_json::json!({"import":true})) {
        let _ = p.send_payload(
            h,
            &PayloadId("strangely_charming:research".into()),
            PayloadBytes(b),
        );
    }
    true
}
pub fn import(h: &mut dyn ServerHost, p: PlayerRef) {
    if p::count(h,p,JOURNAL)==0{p::msg(h,p,"you need a strangely charming journal to record this location");return;}
    let Some((slot, expected)) = IMPORT.lock().unwrap().remove(&p.uuid()) else {
        return;
    };
    if !p
        .inventory_slots(h)
        .unwrap_or_default()
        .iter()
        .any(|(n, s)| *n == slot && s == &expected)
    {
        return;
    }
    let Some(at) = decode::<Place>(&expected, "sc_location") else {
        return;
    };
    let Some(mut d) = p::read(h, p) else { return };
    if d.locations
        .iter()
        .any(|v| v.pos == at.pos && v.dimension == at.dimension)
    {
        p::msg(
            h,
            p,
            "you cannot have two locations at the same coordinates",
        );
        return;
    }
    if d.locations.len() >= 30 {
        p::msg(h, p, "This journal already has thirty locations.");
        return;
    }
    let mut at = at;
    if at.id.is_empty() { at.id = new_id(p, d.next_serial); }
    d.next_serial = d.next_serial.saturating_add(1);
    d.locations.push(at);
    let ok = h.transaction(|h, _| {
        (p::write_player(h, p, &d)
        && p.set_inventory_slot(h, slot, expected.clone().shrink(1))
            .is_ok()).then_some(()).ok_or(())
    }).is_ok();
    if ok {
        p::publish(h, p, &d);
        p::sync(h, p, false);
    }
}
pub fn has_book_data(s: &ItemStack) -> bool {
    !book(s).id.is_empty()
}
pub fn location(s: &ItemStack) -> Option<Place> {
    decode(s, "sc_location")
}
pub fn new_id(p: PlayerRef, serial: u64) -> String {
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |v| v.as_nanos());
    format!(
        "{:032x}",
        p.uuid() ^ time.rotate_left(23) ^ (serial as u128).rotate_left(59)
    )
}

use crate::dev_compat::{OwnedResourceId as _, OwnedInventory as _};

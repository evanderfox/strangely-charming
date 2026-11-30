//! The client sends only the hovered inventory slot; the server supplies its actual stack.
use mod_api::*;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const CHANNEL: &str = "strangely_charming:share_item";
static PENDING: Mutex<Option<(u8, String)>> = Mutex::new(None);
static LAST: Mutex<BTreeMap<u128, Instant>> = Mutex::new(BTreeMap::new());

fn channel() -> PayloadId {
    PayloadId(CHANNEL.into())
}

pub fn reset() {
    LAST.lock().unwrap().clear();
}

pub fn queue(slot: u8, expected_item: &str) {
    *PENDING.lock().unwrap() = Some((slot, expected_item.into()));
}

pub fn tick(h: &mut dyn ClientHost) {
    if let Some((slot, expected)) = PENDING.lock().unwrap().take() {
        let mut bytes = vec![slot];
        bytes.extend_from_slice(expected.as_bytes());
        let _ = h.send_payload_to_server(&channel(), PayloadBytes(bytes));
    }
}

pub fn register(r: &mut dyn Registrar) {
    r.payload_handlers()
        .registrar("1")
        .play_to_server(channel(), Arc::new(Share));
}

struct Share;
impl IPayloadHandler for Share {
    fn handle(
        &self,
        request: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let Some((&slot, expected)) = request.0.split_first() else {
            return Ok(());
        };
        if slot > 40 || expected.len() > 256 {
            return Ok(());
        }
        let Ok(expected) = std::str::from_utf8(expected) else {
            return Ok(());
        };
        let Ok(player) = context.player() else {
            return Ok(());
        };
        let Ok(h) = context.server_host() else {
            return Ok(());
        };
        let Some(name) = player.name(h).map(str::to_owned) else {
            return Ok(());
        };
        let Some((_, stack)) = player
            .inventory_slots(h)
            .unwrap_or_default()
            .into_iter()
            .find(|(index, stack)| *index == u32::from(slot) && stack.item().id(h).owned_id() == expected)
        else {
            return Ok(());
        };
        {
            let mut sent = LAST.lock().unwrap();
            sent.retain(|_, last| last.elapsed() < Duration::from_secs(2));
            if sent.contains_key(&player.uuid()) {
                return Ok(());
            }
            sent.insert(player.uuid(), Instant::now());
        }

        let mut components = stack
            .components()
            .map(|c| c.as_nbt().clone())
            .unwrap_or_default();
        let damage = stack.damage();
        if damage != 0 {
            components.insert("minecraft:damage".into(), Tag::Int(damage as i32));
        }
        let stock = || {
            let (namespace, path) = expected.split_once(':').unwrap_or(("minecraft", expected));
            let kind = if h.block_key(expected).is_some() {
                "block"
            } else {
                "item"
            };
            Text::translate(format!("{kind}.{namespace}.{path}"), Vec::new())
        };
        let custom_name = components
            .get(&"minecraft:custom_name".into())
            .or_else(|| components.get(&"minecraft:item_name".into()));
        if player.text_filtering(h) == Some(true)
            && (custom_name.is_some() || components.contains_key(&"minecraft:lore".into()))
        {
            return Ok(());
        }
        let mut label = match custom_name {
            Some(Tag::String(text)) => Text::literal(text.to_string_lossy()),
            Some(Tag::Compound(name)) => {
                let mut text = match name.get(&"text".into()) {
                    Some(Tag::String(value)) => Text::literal(value.to_string_lossy()),
                    _ => stock(),
                };
                if let Some(Tag::String(color)) = name.get(&"color".into()) {
                    text.style.color = Some(color.to_string_lossy().into());
                }
                if let Some(Tag::Int(color)) = name.get(&"shadow_color".into()) {
                    text.style.shadow_color = Some(*color as u32);
                }
                text.style.italic = match name.get(&"italic".into()) {
                    Some(Tag::Byte(value)) => Some(*value != 0),
                    _ => Some(true),
                };
                text
            }
            _ => stock(),
        };
        let rarity = match components.get(&"minecraft:rarity".into()) {
            Some(Tag::String(value)) if value.to_string_lossy() == "epic" => "light_purple",
            Some(Tag::String(value)) if value.to_string_lossy() == "rare" => "aqua",
            Some(Tag::String(value)) if value.to_string_lossy() == "uncommon" => "yellow",
            _ if components.contains_key(&"minecraft:enchantments".into()) => "aqua",
            _ => "white",
        };
        let mut span = Text::literal("[");
        span.style.color = label.style.color.clone().or_else(|| Some(rarity.into()));
        span.style.hover = Some(TextHover::Item {
            id: expected.into(),
            count: stack.count(),
            components: (!components.is_empty()).then_some(Tag::Compound(components)),
        });
        label.style.hover = None;
        let link = span.append(label).append(Text::literal("]"));
        let _ = h
            .messages()
            .broadcast(Text::literal(format!("<{name}> ")).append(link));
        Ok(())
    }
}

use crate::dev_compat::{OwnedResourceId as _, OwnedInventory as _};

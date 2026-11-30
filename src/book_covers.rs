use mod_api::{ItemStack, Tag};

pub const PROPERTY: &str = "strangely_charming:book_cover";
include!("book_cover_keys.rs");

pub fn select(stack: &ItemStack) -> Option<String> {
    let Some(Tag::Compound(stored)) = stack.components().and_then(|components| {
        components
            .as_nbt()
            .get(&"minecraft:stored_enchantments".into())
    }) else {
        return None;
    };
    let stored = match stored.get(&"levels".into()) {
        Some(Tag::Compound(levels)) => levels,
        _ => stored,
    };
    let mut best = None;
    for id in COVERS {
        let level = match stored.get(&(*id).into()) {
            Some(Tag::Int(level)) => *level,
            Some(Tag::Short(level)) => i32::from(*level),
            Some(Tag::Byte(level)) => i32::from(*level),
            _ => continue,
        };
        if level <= 0 {
            continue;
        }
        // With several enchantments, prefer an authored Strangely Charming
        // cover, then the highest level. Stable case order breaks ties.
        let priority = (id.starts_with("strangely_charming:"), level);
        if best.is_none_or(|(score, _)| priority > score) {
            best = Some((priority, id));
        }
    }
    best.map(|(_, id)| (*id).into())
}

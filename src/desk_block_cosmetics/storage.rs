//! The cosmetics of an ordinary placed block belong to its chunk, even
//! when the block itself has no block entity.
use super::{Game, GameLevel};
use strangely_charming::desk_block_data::{PLACED, RECENT, Removed};
use mod_api::Holder;
use sunrise_client::{item_data, items::ItemStack, world::World};
use sunrise_core::{
    nbt::{Compound, Tag},
    position::BlockPos,
};

const NS: &str = "strangely_charming";
const LIVE: &str = "placed_block_cosmetics";
const REMOVED: &str = "removed_block_cosmetics";
const NAME: &str = "minecraft:custom_name";
const LORE: &str = "minecraft:lore";
const STYLE: &str = "minecraft:tooltip_style";
const CUSTOM_DATA: &str = "minecraft:custom_data";
const FRAME: &str = "sc_desk_frame";

fn chunk_of(pos: BlockPos) -> (i32, i32) {
    (pos.x >> 4, pos.z >> 4)
}

fn slot(pos: BlockPos) -> sunrise_core::nbt::JavaString {
    format!("{},{},{}", pos.x & 15, pos.y, pos.z & 15)
        .as_str()
        .into()
}

fn has_attachment(world: &World, chunk: (i32, i32), name: &str) -> bool {
    world
        .chunks
        .get(&chunk)
        .and_then(|chunk| chunk.saved.as_ref())
        .is_some_and(|saved| {
            saved
                .attachments
                .entry(NS, name)
                .is_ok_and(|entry| entry.is_some())
        })
}

fn cosmetics(item: &ItemStack, block: &str) -> Option<Compound> {
    let Tag::Compound(source) = item_data::components_tag(item.damage, item.data())? else {
        return None;
    };
    // Legacy Desk names and lore use the standard item components. Retain these
    // even on stacks made before this placement feature existed.
    let mut fields = Compound::new();
    for key in [NAME, LORE] {
        if let Some(value) = source.get(&key.into()) {
            fields.insert(key.into(), value.clone());
        }
    }
    if let Some(Tag::Compound(data)) = source.get(&CUSTOM_DATA.into())
        && let Some(Tag::String(frame)) = data.get(&FRAME.into())
        && strangely_charming::writing_desk::is_frame(&frame.to_string_lossy())
    {
        fields.insert(FRAME.into(), Tag::String(frame.clone()));
    } else if let Some(Tag::String(style)) = source.get(&STYLE.into())
        && let Some(frame) = style.to_string_lossy().strip_prefix("strangely_charming:")
        && strangely_charming::writing_desk::is_frame(frame)
    {
        fields.insert(FRAME.into(), Tag::String(frame.into()));
    }
    if fields.is_empty() {
        return None;
    }
    fields.insert("block".into(), Tag::String(block.into()));
    fields.insert("item".into(), Tag::String(item.item.as_ref().into()));
    Some(fields)
}

pub(super) fn placed(game: &mut Game<'_>, item: &ItemStack, pos: BlockPos) {
    if game.remote.is_some() || item.data().is_none() {
        return;
    }
    let world = &mut game.world;
    let state = world.block(pos.x, pos.y, pos.z);
    let block = &game.res.facts().get(state).name;
    let Some(entry) = cosmetics(item, block) else {
        return;
    };
    let chunk = chunk_of(pos);
    let holder = Holder::Chunk([chunk.0, chunk.1]);
    let Some(key) = PLACED.get() else { return };
    let Ok(mut entries) = key.get(game, holder, Clone::clone) else {
        return;
    };
    entries.insert(slot(pos), Tag::Compound(entry));
    if key.set(game, holder, entries).is_ok() {
        game.world.modified.insert(chunk);
    }
}

fn take_live(level: &mut GameLevel<'_>, pos: BlockPos) -> Option<Tag> {
    let chunk = chunk_of(pos);
    if !has_attachment(level.world, chunk, LIVE) {
        return None;
    }
    let holder = Holder::Chunk([chunk.0, chunk.1]);
    let key = PLACED.get()?;
    let mut entries = key.get_existing_in(level, holder, |current| current.cloned()).ok()??;
    let removed = entries.remove(&slot(pos))?;
    if entries.is_empty() {
        key.remove_in(level, holder).ok()?;
    } else {
        key.set_in(level, holder, entries).ok()?;
    }
    level.world.modified.insert(chunk);
    Some(removed)
}

fn edit_recent<R>(
    level: &mut GameLevel<'_>,
    pos: BlockPos,
    insert: bool,
    edit: impl FnOnce(&mut Compound) -> R,
) -> Option<R> {
    let chunk = chunk_of(pos);
    if !insert && !has_attachment(level.world, chunk, REMOVED) {
        return None;
    }
    let tick = level.world.game_time;
    let holder = Holder::Chunk([chunk.0, chunk.1]);
    let key = RECENT.get()?;
    let mut recent = key
        .get_existing_in(level, holder, |current| current.cloned())
        .ok()?
        .filter(|recent| recent.tick == tick)
        .unwrap_or(Removed {
            tick,
            entries: Compound::new(),
        });
    let value = edit(&mut recent.entries);
    if recent.entries.is_empty() {
        key.remove_in(level, holder).ok()?;
    } else {
        key.set_in(level, holder, recent).ok()?;
    }
    Some(value)
}

pub(super) fn replaced(level: &mut GameLevel<'_>, pos: BlockPos) {
    // Some break paths roll loot after removal. Only the deferred drop from
    // this tick can claim the record. Any intervening replacement clears it.
    let entry = take_live(level, pos);
    edit_recent(level, pos, entry.is_some(), |recent| {
        let key = slot(pos);
        if let Some(entry) = entry {
            recent.insert(key, entry);
        } else {
            recent.remove(&key);
        }
    });
}

pub(super) fn recover(level: &mut GameLevel<'_>, pos: BlockPos, block: &str) -> Option<Compound> {
    let recent = edit_recent(level, pos, false, |entries| entries.remove(&slot(pos))).flatten();
    let Tag::Compound(entry) = recent.or_else(|| take_live(level, pos))? else {
        return None;
    };
    let Tag::String(original) = entry.get(&"block".into())? else {
        return None;
    };
    (original.to_string_lossy() == block).then_some(entry)
}

pub(super) fn restore(item: &mut ItemStack, entry: &Compound) {
    let mut patch = match item_data::components_tag(item.damage, item.data()) {
        Some(Tag::Compound(values)) => values,
        _ => Compound::new(),
    };
    for key in [NAME, LORE] {
        if let Some(value) = entry.get(&key.into()) {
            patch.insert(key.into(), value.clone());
        }
    }
    if let Some(Tag::String(frame)) = entry.get(&FRAME.into()) {
        let style = format!("{NS}:{}", frame.to_string_lossy());
        patch.insert(STYLE.into(), Tag::String(style.as_str().into()));
        let mut data = match patch.remove(&CUSTOM_DATA.into()) {
            Some(Tag::Compound(data)) => data,
            _ => Compound::new(),
        };
        data.insert(FRAME.into(), Tag::String(frame.clone()));
        patch.insert(CUSTOM_DATA.into(), Tag::Compound(data));
    }
    (item.damage, item.extra) = item_data::decode_components(Some(&Tag::Compound(patch)));
}

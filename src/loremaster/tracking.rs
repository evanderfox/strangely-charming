//! Quest evidence collected from committed gameplay and the mod's own actions.
use super::{active, tracked_quest, event, increment, step, token, update};
use crate::progression::{self as p, Place, Quest};
use mod_api::*;
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{LazyLock, Mutex},
};

type Pos = [i32; 3];

#[derive(Default)]
struct Live {
    root: Option<PathBuf>,
    chests: BTreeMap<String, String>,
    new_chests: Vec<(String, Pos, Option<u32>, String, Option<u128>)>,
    dirty_chests: bool,
    furnace: BTreeMap<(String, Pos), u32>,
    open_furnace: BTreeMap<u128, Pos>,
    walk: BTreeMap<u128, ([f64; 3], f64)>,
    pending_placements: Vec<(u128, Pos)>,
    pending_breeds: BTreeMap<u32, u128>,
    pending_spawn: BTreeMap<u128, (String, Pos)>,
    pending_book: BTreeMap<u128, Vec<String>>,
    pending_fish: BTreeMap<u128, u32>,
    pending_cart: BTreeMap<u128, u32>,
    pending_kills: BTreeMap<u32, u128>,
    pending_bucket: BTreeMap<u128, u32>,
    lamps: BTreeMap<u128, (Pos, u64)>,
    last_tick: u64,
}
static LIVE: LazyLock<Mutex<Live>> = LazyLock::new(|| Mutex::new(Live::default()));

pub fn start(h: &dyn ServerHost) {
    let root = h
        .world_dir()
        .map(|p| p.join("strangely_charming/quest-chests.json"));
    let chests = root
        .as_ref()
        .and_then(|file| fs::read(file).ok())
        .and_then(|bytes| mod_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    *LIVE.lock().unwrap() = Live {
        root,
        chests,
        ..Live::default()
    };
}

pub fn logout(player: u128) {
    let mut live = LIVE.lock().unwrap();
    live.walk.remove(&player);
    live.open_furnace.remove(&player);
    live.pending_placements
        .retain(|(owner, _)| *owner != player);
    live.pending_breeds.retain(|_, owner| *owner != player);
    live.pending_spawn.remove(&player);
    live.pending_book.remove(&player);
    live.pending_fish.remove(&player);
    live.pending_cart.remove(&player);
    live.pending_bucket.remove(&player);
    live.lamps.remove(&player);
    live.pending_kills.retain(|_, owner| *owner != player);
}

fn put(q: &mut Quest, key: &str, value: String) -> bool {
    if q.facts.get(key) == Some(&value) {
        return false;
    }
    q.facts.insert(key.into(), value);
    true
}
fn pos_key(dim: &str, pos: Pos) -> String {
    format!("{dim}|{}|{}|{}", pos[0], pos[1], pos[2])
}
fn pos_from(key: &str) -> Option<(&str, Pos)> {
    let mut parts = key.split('|');
    Some((
        parts.next()?,
        [
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
        ],
    ))
}
fn near(a: Pos, b: Pos, horizontal: i32, vertical: i32) -> bool {
    a[0].abs_diff(b[0]) <= horizontal as u32
        && a[2].abs_diff(b[2]) <= horizontal as u32
        && a[1].abs_diff(b[1]) <= vertical as u32
}
fn outerlands(h: &dyn ServerHost, at: &Place, biome: usize) -> Option<i64> {
    if at.dimension != crate::LEVEL {
        return None;
    }
    let seed = h.level(crate::LEVEL)?.seed(h)?;
    (crate::regions::at(seed, at.pos[0], at.pos[2]) == biome).then_some(seed)
}

pub fn crafted(h: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack) {
    let item = stack.item().id(h).owned_id();
    update(h, player, |_, q| {
        let mut changed = increment(q, &format!("craft:{item}"), stack.count(), None);
        if q.kind == "bed_before_dark" && item.ends_with("_bed") {
            changed |= token(q, "bed_colors", &item, 16);
            changed |= increment(q, "craft_bed", 1, None);
        }
        if q.kind == "window_of_ones_own" {
            if let Some(color) = item
                .strip_prefix("minecraft:")
                .and_then(|id| id.strip_suffix("_stained_glass"))
            {
                changed |= token(q, "glass_colors", color, 16);
            } else if let Some(color) = item
                .strip_prefix("minecraft:")
                .and_then(|id| id.strip_suffix("_stained_glass_pane"))
                && q.seen
                    .get("glass_colors")
                    .is_some_and(|colors| colors.iter().any(|known| known == color))
            {
                changed |= increment(q, "glass_pair", 1, Some(color));
            }
        }
        if q.kind == "smoke_before_honey" && item.ends_with("_candle") {
            changed |= increment(q, "craft:minecraft:candle", stack.count(), None);
        }
        changed
    });
}

pub fn placement(h: &mut dyn ServerHost, player: PlayerRef, pos: Pos) {
    let Some(level) = player.level(h) else { return };
    let Some(item) = level.block(h, pos).map(|block| block.id(h).owned_id()) else {
        return;
    };
    let key = pos_key(level.dimension_id(), pos);
    update(h, player, |_, q| match q.kind.as_str() {
        "bed_before_dark"
            if q.seen
                .get("bed_colors")
                .is_some_and(|colors| colors.contains(&item)) =>
        {
            token(q, "beds", &key, 32)
        }
        "lamp_in_the_wreckage"
            if matches!(
                item.as_str(),
                "minecraft:sculk_sensor"
                    | "minecraft:calibrated_sculk_sensor"
                    | "minecraft:redstone_lamp"
            ) =>
        {
            token(q, "sculk_blocks", &key, 48)
        }
        _ => false,
    });
}

pub fn placement_intent(player: u128, pos: Pos) {
    LIVE.lock().unwrap().pending_placements.push((player, pos));
}
pub fn breed_intent(parent: u32, player: u128) {
    LIVE.lock().unwrap().pending_breeds.insert(parent, player);
}
pub fn bred(h: &mut dyn ServerHost, parent: u32, child: Option<u32>) {
    let player = LIVE.lock().unwrap().pending_breeds.remove(&parent);
    if child.is_some()
        && let Some(p) = player.and_then(|id| h.player(id))
    {
        event(h, p, "breed_sheep", 1);
    }
}
pub fn nonce() -> String {
    format!("{:016x}{:016x}", super::random(), super::random())
}

pub fn spawn_intent(player: u128, dim: &str, at: Pos) {
    LIVE.lock()
        .unwrap()
        .pending_spawn
        .insert(player, (dim.into(), at));
}

pub fn book_stamp(stack: &ItemStack) -> Option<String> {
    let component = stack
        .components()?
        .as_nbt()
        .get(&"minecraft:written_book_content".into())?;
    let id = format!("{component:?}")
        .bytes()
        .fold(0xcbf29ce484222325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
    Some(format!("{id:016x}"))
}
pub fn signing(h: &dyn ServerHost, player: PlayerRef) {
    if active(h, player, "written_record").is_none() {
        return;
    }
    let before = player
        .inventory_slots(h)
        .unwrap_or_default()
        .iter()
        .filter_map(|(_, stack)| book_stamp(stack))
        .collect();
    LIVE.lock()
        .unwrap()
        .pending_book
        .insert(player.uuid(), before);
}

pub fn fish(h: &dyn ServerHost, player: PlayerRef, drops: &[ItemStack]) {
    if active(h, player, "river_rations").is_none() {
        return;
    }
    let total = drops
        .iter()
        .filter(|stack| {
            matches!(
                stack.item().id(h).owned_id().as_str(),
                "minecraft:cod" | "minecraft:salmon"
            )
        })
        .map(|stack| stack.count())
        .sum();
    if total > 0 {
        LIVE.lock()
            .unwrap()
            .pending_fish
            .insert(player.uuid(), total);
    }
}

pub fn stat(h: &mut dyn ServerHost, player: PlayerRef, kind: &str, id: &str, amount: u32) {
    match (kind, id) {
        ("minecraft:used", "minecraft:trial_key") => event(h, player, "trial_key", amount),
        ("minecraft:used", "minecraft:ominous_trial_key") => {
            event(h, player, "ominous_trial_key", amount)
        }
        ("minecraft:custom", "minecraft:fish_caught") => {
            let pending = LIVE.lock().unwrap().pending_fish.remove(&player.uuid());
            if let Some(total) = pending {
                event(h, player, "fish", amount.min(total));
                if total > amount {
                    LIVE.lock()
                        .unwrap()
                        .pending_fish
                        .insert(player.uuid(), total - amount);
                }
            }
        }
        _ => {}
    }
}

pub fn loot_drops(h: &mut dyn ServerHost, ctx: &LootDrops<'_>, drops: &[ItemStack]) {
    let Some(player) = ctx.player.and_then(|id| h.player(id)) else {
        return;
    };
    let tool = ctx.tool.map(|stack| stack.item().id(h).owned_id());
    if ctx
        .entity
        .is_some_and(|(_, kind)| kind == "minecraft:sheep")
        && ctx.damage_source.is_none()
        && let Some(color) = drops
            .iter()
            .map(|stack| stack.item().id(h).owned_id())
            .find(|item| item.ends_with("_wool"))
    {
        update(h, player, |h, q| {
            increment(q, "shear_color", 1, Some(&color))
        });
    }
    let block = ctx.block.and_then(|(pos, _)| {
        if ctx.used {
            h.level(ctx.dimension)?.block(h, pos).map(|key| key.id(h).owned_id())
        } else {
            None
        }
    });
    if ctx.table == "minecraft:blocks/amethyst_cluster"
        && !drops.is_empty()
        && tool.as_deref() == Some("strangely_charming:runebreaker")
    {
        event(h, player, "cluster", 1);
    }
    if let Some(block) = block.as_deref() {
        if matches!(
            block,
            "minecraft:suspicious_sand" | "minecraft:suspicious_gravel"
        ) && let Some(sherd) = drops
            .iter()
            .map(|stack| stack.item().id(h).owned_id())
            .find(|id| id.ends_with("_pottery_sherd"))
        {
            update(h, player, |_, q| {
                if increment(q, "brush_sherd", 1, None) {
                    put(q, "sherd", sherd);
                    true
                } else {
                    false
                }
            });
        }
    }
}

pub fn smelt(h: &dyn ServerHost, at: Pos, input: &str, output: &str) {
    if output != "minecraft:glass" {
        return;
    }
    let from_olivine = input == "strangely_charming:olivine_sand";
    // The engine invokes the furnace callback in the level currently in place.
    let dim = [
        super::OVERWORLD,
        "minecraft:the_end",
        "minecraft:the_nether",
        crate::LEVEL,
    ]
    .into_iter()
    .find(|dim| h.level(dim).is_some_and(|l| l.in_place(h)));
    let Some(dim) = dim else { return };
    let mut live = LIVE.lock().unwrap();
    let key = (dim.to_string(), at);
    if from_olivine {
        if live.furnace.len() >= 4096 && !live.furnace.contains_key(&key) {
            return;
        }
        let entry = live.furnace.entry(key).or_default();
        *entry = entry.saturating_add(1).min(64);
    } else {
        live.furnace.remove(&key);
    }
}

pub fn furnace_opened(player: u128, kind: &str, at: Option<Pos>) {
    let mut live = LIVE.lock().unwrap();
    match at {
        Some(at) if matches!(kind, "minecraft:furnace" | "minecraft:blast_furnace" | "minecraft:smoker") => {
            live.open_furnace.insert(player, at);
        }
        _ => { live.open_furnace.remove(&player); }
    }
}

pub fn smelted(host: &mut dyn ServerHost, player: PlayerRef, item: &str, amount: u32) {
    let at = LIVE.lock().unwrap().open_furnace.get(&player.uuid()).copied();
    if let Some(at) = at {
        extracted(host, player, at, item, amount);
    }
}

pub fn extracted(h: &mut dyn ServerHost, player: PlayerRef, at: Pos, item: &str, amount: u32) {
    // Credit the player who takes these ingots from the actual result slot.
    // Smelting itself has no player identity, even when a player fed the input.
    if item == "minecraft:iron_ingot" {
        event(h, player, "iron_furnace", amount);
        return;
    }
    if item != "minecraft:glass" {
        return;
    }
    let Some(level) = player.level(h) else { return };
    let dim = level.dimension_id();
    if dim != crate::LEVEL
        || !level.seed(h).is_some_and(|seed| crate::regions::at(seed, at[0], at[2]) == 2)
    {
        return;
    }
    let key = (dim.to_string(), at);
    let count = {
        let mut live = LIVE.lock().unwrap();
        let Some(remaining) = live.furnace.get_mut(&key) else { return };
        let count = (*remaining).min(amount);
        *remaining -= count;
        if *remaining == 0 {
            live.furnace.remove(&key);
        }
        count
    };
    event(h, player, "olivine_furnace", count);
}

pub fn death_intent(entity: u32, player: u128) {
    LIVE.lock().unwrap().pending_kills.insert(entity, player);
}

pub fn death(h: &mut dyn ServerHost, entity: EntityRef, fallback: u32) {
    let cause = LIVE.lock().unwrap().pending_kills.remove(&entity.id());
    let Some(player) = cause.and_then(|id| h.player(id)).or_else(|| {
        h.players()
            .server_players()
            .into_iter()
            .find(|p| p.entity().id() == fallback)
    }) else {
        return;
    };
    let Some(kind) = entity.kind(h).map(|kind| kind.id(h).owned_id()) else {
        return;
    };
    event(h, player, &format!("kill:{kind}"), 1);
    if matches!(
        kind.as_str(),
        "minecraft:zombie" | "minecraft:zombie_villager" | "minecraft:husk"
    ) {
        event(h, player, "legacy_zombie", 1);
    }
    let (Some(level), Some(pos)) = (entity.level(h), entity.block_position(h)) else {
        return;
    };
    let Some(seed) = level
        .seed(h)
        .filter(|_| level.dimension_id() == crate::LEVEL)
    else {
        return;
    };
    let hit = crate::expeditions::rooms(seed, pos[0], pos[2])
        .into_iter()
        .filter(|room| room.kind < 4 && near(room.at, pos, 10, 4))
        .min_by_key(|room| {
            (room.at[0] - pos[0]).abs() + (room.at[1] - pos[1]).abs() + (room.at[2] - pos[2]).abs()
        });
    if let Some(room) = hit {
        if kind == "minecraft:illusioner" && room.kind == 3 {
            event(h, player, "castle_guardian", 1);
        } else if kind == "minecraft:illusioner" && room.kind == 2 {
            let marker = pos_key(crate::LEVEL, room.at);
            update(h, player, |h, q| {
                if increment(q, "castle_patrol", 1, None) {
                    put(q, "patrol_floor", marker);
                    true
                } else {
                    false
                }
            });
        } else if room.kind == 0 && kind.starts_with("strangely_charming:kobold_") {
            let marker = pos_key(crate::LEVEL, room.at);
            update(h, player, |_, q| {
                if q.kind != "camp_under_stone" || q.facts.get("camp").is_some_and(|v| *v != marker)
                {
                    return false;
                }
                let first = put(q, "camp", marker);
                increment(q, "camp_kobold", 1, None) || first
            });
        }
    }
    if kind.starts_with("strangely_charming:ritual_test_") {
        let vault = crate::landmarks::vaults_near(seed, pos[0], pos[2], 20)
            .into_iter()
            .any(|site| near(site.center, pos, 14, 8));
        if vault {
            event(h, player, "vault_ritual", 1);
        }
        for site_kind in [
            crate::landmarks::Kind::Sanctuary,
            crate::landmarks::Kind::Shrine,
        ] {
            if let Some(site) = crate::landmarks::destination(site_kind, seed, pos[0], pos[2])
                && near(site.center, pos, 22, 20)
                && entity
                    .tags(h)
                    .is_some_and(|tags| tags.contains("sc_briar_retinue"))
            {
                let marker = pos_key(crate::LEVEL, site.center);
                let action = if kind.ends_with("ritual_priest") || kind.ends_with("blood_shaman") {
                    "retinue_leader"
                } else {
                    "retinue_escort"
                };
                update(h, player, |_, q| {
                    if q.kind != "empty_pulpit"
                        || q.facts.get("retinue").is_some_and(|v| *v != marker)
                    {
                        return false;
                    }
                    let first = put(q, "retinue", marker);
                    increment(q, action, 1, None) || first
                });
            }
        }
    }
    if kind == "strangely_charming:seduced_adventurer" {
        update(h, player, |h, q| {
            if q.kind != "face_in_the_fog" || step(q, "rose_repair") == 0 {
                return false;
            }
            let owns = player
                .inventory_slots(h)
                .unwrap_or_default()
                .into_iter()
                .any(|(_, stack)| {
                    super::custom_string(&stack, "sc_quench").as_ref()
                        == q.facts.get("repaired_totem")
                });
            owns && increment(q, "rose_adventurer", 1, None)
        });
    }
}

fn watched_chest(table: &str) -> bool {
    matches!(
        table,
        "minecraft:chests/buried_treasure"
            | "minecraft:chests/abandoned_mineshaft"
            | "minecraft:chests/stronghold_library"
            | "minecraft:chests/ancient_city"
            | "minecraft:chests/end_city_treasure"
            | "strangely_charming:chests/overgrown_vault"
            | "strangely_charming:chests/castle_cache"
            | "strangely_charming:chests/castle_treasure"
    )
}
pub fn loot_filled(ctx: &ContainerLootFilled<'_>) {
    if !watched_chest(ctx.table) {
        return;
    }
    let pos = ctx
        .block
        .unwrap_or_else(|| ctx.origin.map(|n| n.floor() as i32));
    let mut live = LIVE.lock().unwrap();
    if ctx.entity.is_none() {
        live.chests
            .insert(pos_key(ctx.dimension, pos), ctx.table.into());
        live.dirty_chests = true;
    }
    live.new_chests.push((
        ctx.dimension.into(),
        pos,
        ctx.entity,
        ctx.table.into(),
        ctx.opener,
    ));
}

pub fn cart_interaction(player: PlayerRef, entity: EntityRef) {
    LIVE.lock()
        .unwrap()
        .pending_cart
        .insert(player.uuid(), entity.id());
}

pub fn open_container(h: &mut dyn ServerHost, player: PlayerRef, dim: &str, pos: Option<Pos>) {
    let cart = LIVE.lock().unwrap().pending_cart.remove(&player.uuid());
    let key = if let Some(pos) = pos {
        pos_key(dim, pos)
    } else if let Some(uuid) = cart
        .and_then(|id| h.entity(id))
        .and_then(|entity| entity.uuid(h))
    {
        format!("cart:{uuid:032x}")
    } else {
        return;
    };
    let table = LIVE.lock().unwrap().chests.get(&key).cloned();
    if let Some(table) = table {
        chest(h, player, &table, &key);
    }
}

fn has_map(h: &dyn Host, player: PlayerRef, pos: Pos) -> bool {
    player.inventory_slots(h).unwrap_or_default().into_iter().any(|(_, stack)| {
        let Some(Tag::Compound(marks)) = stack.components().and_then(|c| c.as_nbt().get(&"minecraft:map_decorations".into())) else { return false };
        marks.iter().any(|(_, mark)| {
            let Tag::Compound(mark) = mark else { return false };
            matches!(mark.get(&"type".into()), Some(Tag::String(kind)) if kind.to_string_lossy() == "minecraft:red_x")
                && matches!((mark.get(&"x".into()), mark.get(&"z".into())),
                    (Some(Tag::Double(x)), Some(Tag::Double(z))) if (f64::from_bits(*x) - f64::from(pos[0])).abs() <= 12.
                        && (f64::from_bits(*z) - f64::from(pos[2])).abs() <= 12.)
        })
    })
}
fn chest(h: &mut dyn ServerHost, player: PlayerRef, table: &str, key: &str) {
    let mapped = table == "minecraft:chests/buried_treasure"
        && pos_from(key).is_some_and(|(_, pos)| has_map(h, player, pos));
    update(h, player, |_, q| match table {
        "minecraft:chests/buried_treasure" if mapped => increment(q, "mapped_treasure", 1, None),
        "minecraft:chests/abandoned_mineshaft" if key.starts_with("cart:") => {
            increment(q, "mineshaft_cart", 1, Some(key))
        }
        "minecraft:chests/stronghold_library" => increment(q, "library_chest", 1, None),
        "minecraft:chests/ancient_city" => increment(q, "ancient_city_chest", 1, None),
        "minecraft:chests/end_city_treasure" if increment(q, "end_city_chest", 1, None) => {
            put(q, "end_city_chest", key.into())
        }
        "strangely_charming:chests/overgrown_vault" => increment(q, "briar_vault_chest", 1, None),
        "strangely_charming:chests/castle_cache" | "strangely_charming:chests/castle_treasure" => {
            if let (Some((_, patrol)), Some((_, cache))) = (
                q.facts.get("patrol_floor").and_then(|s| pos_from(s)),
                pos_from(key),
            ) && near(patrol, cache, 64, 60)
                && patrol[1].abs_diff(cache[1]) >= 7
            {
                increment(q, "other_castle_floor", 1, None)
            } else {
                false
            }
        }
        _ => false,
    });
}

pub fn copied(h: &mut dyn ServerHost, player: PlayerRef, saved: &Place, item: &str) {
    update(h, player, |h, q| {
        if item == "minecraft:paper"
            && q.seen
                .get("new_records")
                .is_some_and(|entries| entries.contains(&saved.id))
        {
            increment(q, "copy_new_record", 1, None)
        } else if item == "minecraft:compass" && q.kind == "needle_remembers" {
            token(q, "compass_places", &saved.id, 30)
        } else {
            false
        }
    });
}

pub fn navigate(h: &mut dyn ServerHost, player: PlayerRef, destination: &Place) {
    let Some(from) = p::place(h, player) else {
        return;
    };
    let horizontal = f64::from(from.pos[0] - destination.pos[0])
        .hypot(f64::from(from.pos[2] - destination.pos[2]));
    if from.dimension != destination.dimension || horizontal < 200.0 {
        return;
    }
    update(h, player, |h, q| {
        if q.kind == "needle_remembers"
            && q.seen
                .get("compass_places")
                .is_some_and(|ids| ids.contains(&destination.id))
        {
            put(
                q,
                "nav_target",
                pos_key(&destination.dimension, destination.pos),
            )
        } else {
            false
        }
    });
}

pub fn cancel_navigation(h: &mut dyn ServerHost, player: PlayerRef) {
    update(h, player, |h, q| {
        q.kind == "needle_remembers" && q.facts.remove("nav_target").is_some()
    });
}

pub fn carved(
    h: &mut dyn ServerHost,
    player: PlayerRef,
    dim: &str,
    pos: Pos,
    glyph: u8,
    material: &str,
) {
    let glyph = glyph.to_string();
    update(h, player, |h, q| {
        let mut changed = increment(q, "carve", 1, None);
        if q.kind == "second_line" {
            let learning = q
                .facts
                .get("learning_slots")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(2);
            if q.seen.get("study_glyphs").map_or(0, Vec::len) < 2 - learning
                && !q
                    .seen
                    .get("study_material")
                    .is_some_and(|values| values.iter().any(|v| v == material))
                && token(q, "study_glyphs", &glyph, 2)
            {
                token(q, "study_material", material, 2);
                changed |= increment(q, "research_or_carve", 1, None);
            }
        }
        if q.kind == "stone_archive" && step(q, "archive_carving") < 4 {
            let marker = pos_key(dim, pos);
            let near_first = q
                .facts
                .get("archive_site")
                .and_then(|first| pos_from(first))
                .is_none_or(|(d, origin)| d == dim && near(origin, pos, 16, 12));
            if near_first
                && !q
                    .seen
                    .get("archive_material")
                    .is_some_and(|values| values.iter().any(|v| v == material))
                && !q
                    .seen
                    .get("archive_positions")
                    .is_some_and(|values| values.contains(&marker))
                && token(q, "archive_glyphs", &glyph, 4)
            {
                token(q, "archive_positions", &marker, 4);
                token(q, "archive_material", material, 4);
                q.facts.entry("archive_site".into()).or_insert(marker);
                changed |= increment(q, "archive_carving", 1, None);
            }
        }
        changed
    });
}

pub fn learned(h: &mut dyn ServerHost, player: PlayerRef, glyph: u8) {
    update(h, player, |h, q| {
        let learning = q
            .facts
            .get("learning_slots")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(2);
        q.kind == "second_line"
            && token(q, "new_glyphs", &glyph.to_string(), learning)
            && increment(q, "research_or_carve", 1, None)
    });
}

pub fn diagram(h: &mut dyn ServerHost, player: PlayerRef, stamp: &str, built: bool) {
    update(h, player, |h, q| {
        if q.kind != "plans_for_another_hand" {
            return false;
        }
        if built {
            q.seen
                .get("diagrams")
                .is_some_and(|stamps| stamps.iter().any(|v| v == stamp))
                && increment(q, "own_diagram_built", 1, None)
        } else {
            token(q, "diagrams", stamp, 32)
        }
    });
}

pub fn recorded(h: &mut dyn ServerHost, player: PlayerRef, saved: &Place) {
    let Some(level) = h.level(&saved.dimension) else {
        return;
    };
    let biome = level.biome_at(h, saved.pos);
    let seed = level.seed(h);
    update(h, player, |h, q| {
        let mut changed = biome
            .as_ref()
            .is_some_and(|id| increment(q, &format!("record:{id}"), 1, None));
        match q.kind.as_str() {
            "surveyors_duplicate" => changed |= token(q, "new_records", &saved.id, 30),
            "stone_archive" => {
                if step(q, "archive_carving") == 4
                    && q.facts
                        .get("archive_site")
                        .and_then(|s| pos_from(s))
                        .is_some_and(|(dim, pos)| {
                            dim == saved.dimension && near(pos, saved.pos, 16, 12)
                        })
                {
                    changed |= increment(q, "archive_record", 1, None);
                }
            }
            "outer_isle_almanac" | "high_road" => {
                let (fact, action, radius) = if q.kind == "high_road" {
                    ("hoodoo_arrival", "hoodoo_landing", 6)
                } else {
                    ("end_city_chest", "end_city_record", 64)
                };
                if q.facts
                    .get(fact)
                    .and_then(|s| pos_from(s))
                    .is_some_and(|(dim, pos)| {
                        dim == saved.dimension && near(pos, saved.pos, radius, radius)
                    })
                {
                    changed |= increment(q, action, 1, None);
                }
            }
            _ => {}
        }
        if saved.dimension == crate::LEVEL
            && let Some(seed) = seed
        {
            let [x, y, z] = saved.pos;
            match q.kind.as_str() {
                "whitewood_on_the_wastes" if crate::regions::at(seed, x, z) == 1 => {
                    for dx in -4..=4 {
                        for dz in -4..=4 {
                            if level
                                .block(h, [x + dx, y + 4, z + dz])
                                .is_some_and(|block| {
                                    block.id(h).owned_id() == "minecraft:stripped_pale_oak_wood"
                                })
                                && level
                                    .block(h, [x + dx, y + 7, z + dz])
                                    .is_some_and(|block| {
                                        block.id(h).owned_id() == "minecraft:stripped_pale_oak_wood"
                                    })
                            {
                                return increment(q, "dead_oak_record", 1, None);
                            }
                        }
                    }
                }
                "streets_after_the_fall" => {
                    if let Some(ruin) = crate::city::quest_ruin(seed, x, z) {
                        changed |= increment(q, "different_ruin", 1, Some(ruin));
                    }
                }
                "two_pools_in_the_mist" => {
                    if let Some((a, b)) = pond(seed, saved.pos) {
                        changed |= increment(q, "different_pond", 1, Some(&format!("{a},{b}")));
                    }
                }
                _ => {}
            }
        }
        changed
    });
}

fn pond(seed: i64, [x, y, z]: Pos) -> Option<(i32, i32)> {
    for dx in -1..=1 {
        for dz in -1..=1 {
            if let Some(pond) =
                crate::scenery::pond(seed, x.div_euclid(96) + dx, z.div_euclid(96) + dz)
                && pond.kind == 4
                && x.abs_diff(pond.x) <= (pond.rx + 3) as u32
                && z.abs_diff(pond.z) <= (pond.rz + 3) as u32
                && y.abs_diff(pond.level) <= 5
            {
                return Some((pond.x, pond.z));
            }
        }
    }
    None
}

pub fn portal_lit(h: &mut dyn ServerHost, player: PlayerRef, dim: &str, pos: Pos) {
    update(h, player, |_, q| {
        q.kind == "twelve_faces" && token(q, "new_portals", &pos_key(dim, pos), 32)
    });
}

pub enum TripOrigin {
    Circle {
        anchor: Pos,
        rune_pearl: bool,
        hoodoo: bool,
    },
    Portal {
        anchor: Pos,
        grand: bool,
    },
}
pub fn travelled(
    h: &mut dyn ServerHost,
    player: PlayerRef,
    from: &Place,
    to: &Place,
    route: &TripOrigin,
) {
    let arrived = pos_key(&to.dimension, to.pos);
    update(h, player, |h, q| match *route {
        TripOrigin::Circle {
            anchor,
            rune_pearl,
            hoodoo,
        } => {
            let mut changed = false;
            if rune_pearl
                && from.dimension == super::OVERWORLD
                && step(q, "craft:strangely_charming:rune_pearl") >= 2
            {
                changed |= increment(q, "pearl_overworld", 1, None);
            }
            if rune_pearl && hoodoo && increment(q, "hoodoo_pearl", 1, None) {
                changed |= put(q, "hoodoo_arrival", arrived.clone());
            }
            if q.kind == "roads_older_than_maps"
                && from.dimension == super::OVERWORLD
                && !q
                    .seen
                    .get("circle_destinations")
                    .is_some_and(|entries| entries.contains(&arrived))
                && increment(
                    q,
                    "different_circle",
                    1,
                    Some(&pos_key(&from.dimension, anchor)),
                )
            {
                token(q, "circle_destinations", &arrived, 3);
                changed = true;
            }
            changed
        }
        TripOrigin::Portal { anchor, grand } => {
            let mut changed = false;
            if !grand
                && q.seen
                    .get("new_portals")
                    .is_some_and(|gates| gates.contains(&pos_key(&from.dimension, anchor)))
            {
                changed |= increment(q, "new_portal_trip", 1, None);
            }
            if from.dimension == super::OVERWORLD && to.dimension == "minecraft:the_nether" {
                changed |= increment(q, "portal_to_nether", 1, None);
            } else if from.dimension == "minecraft:the_nether"
                && to.dimension == super::OVERWORLD
                && step(q, "portal_to_nether") == 1
            {
                changed |= increment(q, "portal_from_nether", 1, None);
            }
            changed
        }
    });
}

pub fn xp_exchange(
    h: &mut dyn ServerHost,
    player: PlayerRef,
    stamp: &str,
    banked: u32,
    released: u32,
) {
    update(h, player, |h, q| {
        if q.kind != "borrowed_experience" {
            return false;
        }
        if banked > 0 && q.facts.get("totem").is_none_or(|v| v != stamp) {
            q.steps.remove("xp_banked");
            q.steps.remove("xp_released");
            put(q, "totem", stamp.into());
        }
        if q.facts.get("totem").is_none_or(|v| v != stamp) {
            return false;
        }
        let bank = increment(q, "xp_banked", banked, None);
        let release = if step(q, "xp_banked") >= 100 {
            increment(q, "xp_released", released, None)
        } else {
            false
        };
        bank || release
    });
}

pub fn stinky_washed(h: &mut dyn ServerHost, player: PlayerRef) {
    update(h, player, |h, q| {
        step(q, "red_fruit") > 0 && increment(q, "wash_stinky", 1, None)
    });
}

pub fn ate_fruit(h: &mut dyn ServerHost, player: PlayerRef) {
    if p::place(h, player).is_some_and(|pos| outerlands(h, &pos, 0).is_some()) {
        event(h, player, "red_fruit", 1);
    }
}

pub fn static_grounded(h: &mut dyn ServerHost, player: PlayerRef) {
    update(h, player, |_, q| {
        step(q, "gain_static") > 0 && increment(q, "ground_static", 1, None)
    });
}

pub fn rose_repair(h: &mut dyn ServerHost, player: PlayerRef, stamp: &str) {
    update(h, player, |h, q| {
        if q.kind != "face_in_the_fog" {
            return false;
        }
        put(q, "repaired_totem", stamp.into()) | increment(q, "rose_repair", 1, None)
    });
}

pub fn game_event(h: &mut dyn ServerHost, player: PlayerRef, name: &str, pos: Pos) {
    if name == "minecraft:block_change"
        && active(h, player, "bell_at_daybreak").is_some()
        && player
            .level(h)
            .and_then(|level| level.block(h, pos))
            .is_some_and(|block| block.id(h).owned_id() == "minecraft:bell")
    {
        event(h, player, "ring_bell", 1);
    }
    if name == "minecraft:step" && active(h, player, "lamp_in_the_wreckage").is_some() {
        let mut live = LIVE.lock().unwrap();
        let tick = live.last_tick;
        live.lamps.insert(player.uuid(), (pos, tick));
    }
    if name != "minecraft:fluid_pickup" {
        return;
    }
    if let Some(level) = player.level(h)
        && let Some(block) = level.block(h, pos)
        && matches!(
            block.id(h).owned_id().as_str(),
            "minecraft:beehive" | "minecraft:bee_nest"
        )
        && smoked(h, level, pos)
    {
        event(h, player, "smoked_honey", 1);
    }
}

fn smoked(h: &dyn Host, level: LevelRef, pos: Pos) -> bool {
    let lit = |y| {
        level.block(h, [pos[0], y, pos[2]]).is_some_and(|block| {
            matches!(
                block.id(h).owned_id().as_str(),
                "minecraft:campfire" | "minecraft:soul_campfire"
            ) && level
                .block_property(h, [pos[0], y, pos[2]], "lit")
                .as_deref()
                == Some("true")
        })
    };
    for dy in 1..=5 {
        let y = pos[1] - dy;
        if lit(y) {
            return true;
        }
        if {
            let at = [pos[0], y, pos[2]];
            level
                .block_state(h, at)
                .and_then(|state| crate::dev_compat::block_shape(h, level, state, at, BlockShapeKind::Collision))
        }
        .is_some_and(|boxes| {
            boxes
                .iter()
                .any(|b| b[0] < 0.625 && b[3] > 0.375 && b[2] < 0.625 && b[5] > 0.375)
        }) {
            return lit(y - 1);
        }
    }
    false
}

fn lamp(h: &dyn ServerHost, player: PlayerRef, q: &Quest, pos: Pos, tick: u64) -> bool {
    let Some((at, start)) = LIVE.lock().unwrap().lamps.get(&player.uuid()).copied() else {
        return false;
    };
    if tick.saturating_sub(start) > 22 || !near(pos, at, 12, 12) {
        return false;
    }
    let Some(level) = player.level(h).filter(|l| l.dimension_id() == crate::LEVEL) else {
        return false;
    };
    let Some(seed) = level.seed(h) else {
        return false;
    };
    let Some(blocks) = q.seen.get("sculk_blocks") else {
        return false;
    };
    for sensor in blocks {
        let Some((dim, sensor)) = pos_from(sensor) else {
            continue;
        };
        if dim != crate::LEVEL
            || crate::regions::at(seed, sensor[0], sensor[2]) != 3
            || !near(sensor, at, 8, 8)
        {
            continue;
        }
        let active = level.block(h, sensor).is_some_and(|b| {
            matches!(
                b.id(h).owned_id().as_str(),
                "minecraft:sculk_sensor" | "minecraft:calibrated_sculk_sensor"
            ) && level
                .block_property(h, sensor, "sculk_sensor_phase")
                .as_deref()
                == Some("active")
        });
        if !active {
            continue;
        }
        for delta in [
            [1, 0, 0],
            [-1, 0, 0],
            [0, 1, 0],
            [0, -1, 0],
            [0, 0, 1],
            [0, 0, -1],
        ] {
            let pos = std::array::from_fn(|i| sensor[i] + delta[i]);
            if blocks.contains(&pos_key(crate::LEVEL, pos))
                && level.block(h, pos).is_some_and(|b| {
                    b.id(h).owned_id() == "minecraft:redstone_lamp"
                        && level.block_property(h, pos, "lit").as_deref() == Some("true")
                })
            {
                return true;
            }
        }
    }
    false
}

pub fn bucket_before(h: &dyn ServerHost, player: PlayerRef, pos: Pos) {
    if active(h, player, "water_that_falls").is_some()
        && let Some(mut here) = p::place(h, player)
    {
        here.pos = pos;
        if outerlands(h, &here, 0).is_some()
            && player
                .level(h)
                .and_then(|l| l.fluid_state(h, pos))
                .is_some_and(|fluid| fluid.fluid.id(h).owned_id() == "strangely_charming:strange_water")
        {
            LIVE.lock().unwrap().pending_bucket.insert(
                player.uuid(),
                p::count(h, player, "strangely_charming:strange_water_bucket"),
            );
        }
    }
}

pub fn tick(h: &mut dyn ServerHost, tick: u64) {
    let (chests, spawn, books, buckets, placed) = {
        let mut live = LIVE.lock().unwrap();
        live.last_tick = tick;
        live.pending_fish.clear();
        live.pending_cart.clear();
        live.pending_kills.clear();
        (
            std::mem::take(&mut live.new_chests),
            std::mem::take(&mut live.pending_spawn),
            std::mem::take(&mut live.pending_book),
            std::mem::take(&mut live.pending_bucket),
            std::mem::take(&mut live.pending_placements),
        )
    };
    for (dim, pos, cart, table, opener) in chests {
        let key = if let Some(cart) = cart {
            let Some(uuid) = h.entity(cart).and_then(|ent| ent.uuid(h)) else {
                continue;
            };
            let key = format!("cart:{uuid:032x}");
            let mut live = LIVE.lock().unwrap();
            live.chests.insert(key.clone(), table.clone());
            live.dirty_chests = true;
            key
        } else {
            pos_key(&dim, pos)
        };
        if let Some(player) = opener.and_then(|id| h.player(id)) {
            chest(h, player, &table, &key);
        }
    }
    for (id, pos) in placed {
        if let Some(player) = h.player(id) {
            placement(h, player, pos);
        }
    }
    for (id, (dim, pos)) in spawn {
        let Some(player) = h.player(id) else { continue };
        if player.respawn_config(h).flatten().is_some_and(|point| {
            point.position.pos() == BlockPos::new(pos[0], pos[1], pos[2])
                && point.position.dimension().to_string() == dim
        }) {
            let marker = pos_key(&dim, pos);
            update(h, player, |h, q| {
                q.seen.get("beds").is_some_and(|beds| {
                    beds.iter().any(|key| {
                        pos_from(key).is_some_and(|(d, at)| d == dim && near(at, pos, 1, 0))
                    })
                }) && increment(q, "bed_spawn", 1, Some(&marker))
            });
        }
    }
    for (id, before) in books {
        if let Some(player) = h.player(id)
            && let Some(stamp) = player
                .inventory_slots(h)
                .unwrap_or_default()
                .iter()
                .filter_map(|(_, stack)| book_stamp(stack))
                .find(|stamp| !before.contains(stamp))
        {
            update(h, player, |h, q| {
                if increment(q, "sign_book", 1, None) {
                    put(q, "signed_book", stamp);
                    true
                } else {
                    false
                }
            });
        }
    }
    for (id, before) in buckets {
        if let Some(player) = h.player(id)
            && p::count(h, player, "strangely_charming:strange_water_bucket") > before
        {
            event(h, player, "briar_bucket", 1);
        }
    }
    if tick % 20 == 0 {
        flush_chests();
    }
    for player in h.players().server_players() {
        tick_player(h, player, tick);
    }
}

fn flush_chests() {
    let mut live = LIVE.lock().unwrap();
    if !live.dirty_chests {
        return;
    }
    if let Some(path) = live.root.as_ref()
        && let Ok(data) = mod_json::to_vec(&live.chests)
    {
        let temporary = path.with_extension("tmp");
        let result = fs::create_dir_all(path.parent().unwrap())
            .and_then(|()| fs::write(&temporary, data))
            .and_then(|()| fs::rename(temporary, path));
        if result.is_ok() {
            live.dirty_chests = false;
        }
    }
}
pub fn stop() {
    flush_chests();
}

fn tick_player(h: &mut dyn ServerHost, player: PlayerRef, tick: u64) {
    let Some(q) = tracked_quest(h, player) else {
        LIVE.lock().unwrap().walk.remove(&player.uuid());
        return;
    };
    if q.ready {
        return;
    }
    let Some(here) = p::place(h, player) else {
        return;
    };
    match q.kind.as_str() {
        "needle_remembers"
            if q.facts
                .get("nav_target")
                .and_then(|s| pos_from(s))
                .is_some_and(|(dim, pos)| dim == here.dimension
                    && pos[1].abs_diff(here.pos[1]) <= 4
                    && f64::from(pos[0] - here.pos[0]).hypot(f64::from(pos[2] - here.pos[2])) <= 5.0) =>
        {
            event(h, player, "compass_arrival", 1)
        }
        "road_through_the_ash" => {
            let Some(seed) = outerlands(h, &here, 1) else {
                LIVE.lock().unwrap().walk.remove(&player.uuid());
                return;
            };
            let entity = player.entity();
            let on_foot = entity.on_ground(h) == Some(true) && entity.vehicle(h).is_none();
            if let Some(at) = entity.position(h) {
                let count = {
                    let mut live = LIVE.lock().unwrap();
                    let sample = live.walk.entry(player.uuid()).or_insert((at, 0.));
                    let distance = (sample.0[0] - at[0]).hypot(sample.0[2] - at[2]);
                    sample.0 = at;
                    if on_foot && distance <= 5. {
                        sample.1 += distance;
                    }
                    let result = sample.1.floor() as u32;
                    if tick % 20 == 0 {
                        sample.1 -= result as f64;
                        result
                    } else {
                        0
                    }
                };
                if count > 0 {
                    event(h, player, "moonhollow_walk", count);
                }
            }
            if crate::castle::nearest(seed, here.pos[0], here.pos[2])
                .is_some_and(|castle| near(here.pos, [castle.x, castle.y, castle.z], 20, 60))
            {
                event(h, player, "reach_castle", 1);
            }
        }
        "second_manhole" => sewer(h, player, &here),
        "lamp_in_the_wreckage" if lamp(h, player, &q, here.pos, tick) => {
            event(h, player, "sculk_lamp", 1)
        }
        "two_pools_in_the_mist" if outerlands(h, &here, 4).is_none() => {
            update(h, player, |_, q| {
                q.steps.remove("different_pond").is_some()
                    | q.seen.remove("different_pond").is_some()
            });
        }
        _ => {}
    }
}

fn sewer(h: &mut dyn ServerHost, player: PlayerRef, here: &Place) {
    let Some(seed) = outerlands(h, here, 3) else {
        return;
    };
    let [x, y, z] = here.pos;
    let [gx, gz] = [(x - 8).div_euclid(32), (z - 8).div_euclid(32)];
    update(h, player, |h, q| {
        let manhole = crate::sewers::manhole(seed, gx, gz)
            && (x - (gx * 32 + 8)).abs() <= 4
            && (z - (gz * 32 + 8)).abs() <= 4;
        let mut changed = false;
        if manhole {
            let key = format!("{gx},{gz}");
            if y >= 68 {
                if step(q, "cross_reservoir") != 0
                    && q.facts
                        .get("entry_manhole")
                        .is_some_and(|first| *first != key)
                {
                    changed |= increment(q, "sewer_exit", 1, None);
                } else if step(q, "sewer_entry") == 0 {
                    changed |= put(q, "surface_manhole", key);
                }
            } else if y <= 63
                && q.facts.get("surface_manhole") == Some(&key)
                && increment(q, "sewer_entry", 1, None)
            {
                changed |= put(q, "entry_manhole", key);
            }
        }
        if y <= 65
            && step(q, "sewer_entry") != 0
            && step(q, "cross_reservoir") == 0
            && crate::sewers::reservoir(seed, gx, gz)
        {
            let center = [gx * 32 + 8, 61, gz * 32 + 8];
            let side = if x < center[0] - 5 {
                Some("west")
            } else if x > center[0] + 5 {
                Some("east")
            } else if z < center[2] - 5 {
                Some("north")
            } else if z > center[2] + 5 {
                Some("south")
            } else {
                None
            };
            let room = pos_key(crate::LEVEL, center);
            if q.facts.get("reservoir") != Some(&room) {
                changed |= put(q, "reservoir", room);
                changed |= q.facts.remove("reservoir_side").is_some();
                changed |= q.facts.remove("reservoir_water").is_some();
            }
            if let Some(side) = side {
                if let Some(start) = q.facts.get("reservoir_side") {
                    if q.facts.contains_key("reservoir_water")
                        && matches!(
                            (start.as_str(), side),
                            ("west", "east")
                                | ("east", "west")
                                | ("north", "south")
                                | ("south", "north")
                        )
                    {
                        changed |= increment(q, "cross_reservoir", 1, None);
                    }
                } else {
                    changed |= put(q, "reservoir_side", side.into());
                }
            } else if h
                .level(crate::LEVEL)
                .and_then(|l| l.fluid_state(h, here.pos))
                .is_some()
            {
                changed |= put(q, "reservoir_water", "yes".into());
            }
        }
        changed
    });
}

pub fn circle_route(
    h: &dyn ServerHost,
    p: PlayerRef,
    at: Pos,
    rune_pearl: bool,
) -> Option<TripOrigin> {
    let kind = tracked_quest(h, p).filter(|q| !q.ready)?.kind;
    if !matches!(
        kind.as_str(),
        "safer_throw" | "roads_older_than_maps" | "high_road"
    ) {
        return None;
    }
    let level = p.level(h)?;
    let seed = level.seed(h)?;
    let [x, y, z] = at;
    let (a, base, b, hoodoo) = if level.dimension_id() == crate::LEVEL {
        let (a, base, b, _) = crate::terrain::circle(seed, x, z);
        let hoodoo = crate::regions::at(seed, a, b) == 2
            && crate::hoodoos::circle_host(seed, a, b).is_some();
        (a, base, b, hoodoo)
    } else {
        (
            x.div_euclid(16) * 16 + 7,
            y - 3,
            z.div_euclid(16) * 16 + 7,
            false,
        )
    };
    crate::terrain::RING
        .iter()
        .any(|&(dx, dz)| [a + dx, base + 3, b + dz] == at)
        .then_some(TripOrigin::Circle {
            anchor: [a, base, b],
            rune_pearl,
            hoodoo,
        })
}

pub fn bathing(h: &mut dyn ServerHost, p: PlayerRef, tier: i32) {
    let in_pond = p::place(h, p)
        .and_then(|at| outerlands(h, &at, 4).and_then(|seed| pond(seed, at.pos)))
        .is_some();
    update(h, p, |_, q| {
        if q.kind == "pink_bath" {
            put(
                q,
                "bath_tier",
                if in_pond {
                    tier.to_string()
                } else {
                    "0".into()
                },
            )
        } else if q.kind == "fountain_out" && in_pond && tier == 4 {
            put(q, "reached_peak", "yes".into())
        } else {
            false
        }
    });
}
pub fn bath_exit(h: &mut dyn ServerHost, p: PlayerRef) {
    update(h, p, |_, q| {
        q.kind == "pink_bath"
            && q.facts.remove("bath_tier").is_some_and(|tier| {
                if matches!(tier.as_str(), "1" | "2" | "3") {
                    increment(q, "leave_pink_bath", 1, None);
                }
                true
            })
    });
}
pub fn labyrinth_return(h: &mut dyn ServerHost, p: PlayerRef) {
    update(h, p, |_, q| {
        q.facts.contains_key("reached_peak") && increment(q, "labyrinth_finish", 1, None)
    });
}

use crate::dev_compat::{OwnedResourceId as _, OwnedInventory as _};

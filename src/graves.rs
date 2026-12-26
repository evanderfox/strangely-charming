//! Server-owned gravestone inventory. The claim receipt travels with the inventory in player data.
use mod_api::*;
use mod_serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

mod claims;
pub use claims::{load, settle};

pub const MODELS: [&str; 3] = [
    "strangely_charming:short_tombstone",
    "strangely_charming:ornate_tombstone",
    "strangely_charming:tall_tombstone",
];
const PROTECTION_SECONDS: u64 = 2 * 60 * 60;
const RECEIPTS: &str = "strangely_charming:grave_claims";
const DEATH: &str = "strangely_charming:death";

#[derive(Deserialize, Serialize)]
#[serde(crate = "mod_serde")]
struct Grave {
    owner: String,
    token: String,
    #[serde(default)]
    owner_name: String,
    #[serde(default)]
    created: u64,
    items: Vec<(Option<u32>, Vec<u8>)>,
}

/// The last death, kept in player data so that quitting on the death screen does not lose it.
#[derive(Default, Deserialize, Serialize)]
#[serde(default, crate = "mod_serde")]
struct Death {
    from: Option<(crate::progression::Place, bool)>,
    grave: Option<([i32; 3], String, String)>,
}

thread_local! {
    static SLOTS: RefCell<Option<(u128, Vec<(u32, ItemStack)>)>> = const { RefCell::new(None) };
    static DEATHS: RefCell<BTreeMap<u128, (crate::progression::Place, bool)>> = const { RefCell::new(BTreeMap::new()) };
    static LOCATIONS: RefCell<BTreeMap<u128, ([i32; 3], String, String)>> = const { RefCell::new(BTreeMap::new()) };
}

pub fn remember(host: &dyn Host, owner: u128) {
    let slots = host.player(owner).and_then(|p| p.inventory_slots(host));
    SLOTS.with_borrow_mut(|saved| *saved = slots.map(|slots| (owner, slots)));
}

fn file(host: &dyn ServerHost, level: LevelRef, [x, y, z]: [i32; 3]) -> Option<PathBuf> {
    let dimension = level.dimension_id();
    let encoded: String = dimension.bytes().map(|b| format!("{b:02x}")).collect();
    Some(
        host.world_dir()?
            .join("strangely_charming/sunrise-graves")
            .join(encoded)
            .join(format!("{x}_{y}_{z}.json")),
    )
}

fn save(path: &Path, value: &impl Serialize) -> std::io::Result<()> {
    std::fs::create_dir_all(path.parent().expect("grave folder"))?;
    let temporary = path.with_extension("pending");
    // A crash can leave this file behind. It must not block a later grave here.
    let mut file = std::fs::File::create(&temporary)?;
    let result = (|| {
        mod_json::to_writer(&mut file, value)?;
        file.flush()?;
        file.sync_all()?;
        std::fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temporary);
    }
    result
}

fn safe_site(host: &dyn ServerHost, level: LevelRef, pos @ [x, y, z]: [i32; 3]) -> bool {
    let Some(floor) = level.block_state(host, [x, y - 1, z]) else {
        return false;
    };
    let open = |p| {
        level.block(host, p).is_some_and(|block| {
            matches!(
                block.id(host).owned_id().as_str(),
                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
            )
        })
    };
    open(pos)
        && open([x, y + 1, z])
        && host.block_states().is_solid_render(floor) == Some(true)
        && floor.block().id(host).owned_id() != "minecraft:magma_block"
        && file(host, level, pos).is_some_and(|path| !path.exists())
}

fn site(host: &dyn ServerHost, level: LevelRef, [x, y, z]: [i32; 3]) -> Option<[i32; 3]> {
    let columns: Vec<_> = (0i32..=12)
        .flat_map(|radius| {
            (-radius..=radius).flat_map(move |dx| {
                (-radius..=radius)
                    .filter(move |dz| dx.abs().max(dz.abs()) == radius)
                    .map(move |dz| (x + dx, z + dz))
            })
        })
        .collect();
    for &(x, z) in &columns {
        for dy in [0, 1, -1, 2, -2, 3, -3, 4, -4, 6, -6, 8, -8, 12, -12] {
            let pos = [x, y + dy, z];
            if safe_site(host, level, pos) {
                return Some(pos);
            }
        }
    }
    if level.dimension_id() == "minecraft:the_nether" {
        return None;
    }
    use std::ops::ControlFlow::{Break, Continue};
    let mut site = None;
    level.visit_surface_heights(host, &columns, Heightmap::MotionBlockingNoLeaves, &mut |(x, z), y| {
        if let Some(y) = y {
            let pos = [x, y, z];
            if safe_site(host, level, pos) {
                site = Some(pos);
                return Break(());
            }
        }
        Continue(())
    }).ok()?;
    site
}

fn persisted(host: &dyn ServerHost, player: PlayerRef) -> Compound {
    match player.persistent_data(host).and_then(|root| root.get(&"PlayerPersisted".into())) {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::new(),
    }
}

fn saved_death(persisted: &Compound) -> Option<Death> {
    let Tag::String(text) = persisted.get(&DEATH.into())? else { return None };
    mod_json::from_slice(text.to_string_lossy().as_bytes()).ok()
}

fn keep_death(host: &mut dyn ServerHost, player: PlayerRef, update: impl FnOnce(&mut Death)) {
    let mut persisted = persisted(host, player);
    let mut death = saved_death(&persisted).unwrap_or_default();
    update(&mut death);
    let Ok(text) = mod_json::to_string(&death) else { return };
    persisted.insert(DEATH.into(), Tag::String(text.as_str().into()));
    let _ = player.set_persistent_data_key(host, &"PlayerPersisted".into(), Some(&Tag::Compound(persisted)));
}

fn take_death(host: &mut dyn ServerHost, player: PlayerRef) -> Death {
    let mut persisted = persisted(host, player);
    let death = saved_death(&persisted).unwrap_or_default();
    if persisted.remove(&DEATH.into()).is_some() {
        let _ = player.set_persistent_data_key(host, &"PlayerPersisted".into(), Some(&Tag::Compound(persisted)));
    }
    death
}

pub fn died(host: &mut dyn ServerHost, owner: u128) {
    use crate::progression;
    let Some(player) = host.player(owner) else { return; };
    let Some(place) = progression::place(host, player) else { return; };
    let death = match progression::active_portal_grave(host, player) {
        Some(grave) => (grave.outside, true),
        None => (place, false),
    };
    keep_death(host, player, |saved| saved.from = Some(death.clone()));
    DEATHS.with_borrow_mut(|deaths| deaths.insert(owner, death));
}

pub fn respawn(host: &mut dyn ServerHost, player: PlayerRef) {
    let saved = take_death(host, player);
    let grave = LOCATIONS.with_borrow_mut(|sites| sites.remove(&player.uuid())).or(saved.grave);
    if let Some(([x, y, z], dimension, _)) = &grave
        && player.level(host).is_some_and(|level| level.dimension_id() == dimension.as_str())
    {
        let place = dimension.strip_prefix("minecraft:").unwrap_or(dimension);
        player.action_bar(
            host,
            Text::literal(format!("Your grave is in {place} at {x}, {y}, {z}.")),
        );
    }
    if let Some((from, unknown_portal)) = DEATHS.with_borrow_mut(|deaths| deaths.remove(&player.uuid())).or(saved.from) {
        if let Some(to) = crate::progression::place(host, player) {
            let waypoint = grave.map(|(pos, dimension, token)| crate::progression::GraveWaypoint {
                at: crate::progression::Place { pos, dimension, name: "your grave".into(), ..Default::default() },
                token,
                approached: false,
            });
            crate::progression::log_death(host, player, from, to, waypoint, unknown_portal);
        }
    }
}

pub fn reset() {
    SLOTS.with_borrow_mut(|saved| *saved = None);
    LOCATIONS.with_borrow_mut(BTreeMap::clear);
    DEATHS.with_borrow_mut(BTreeMap::clear);
    claims::reset();
}

pub fn capture(host: &mut dyn ServerHost, owner: u128, at: [f64; 3], items: &[ItemStack]) -> bool {
    if items.is_empty() {
        return false;
    }
    attempt_capture(host, owner, at, items).is_some()
}

fn write_grave_block(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    id: &str,
    keep: bool,
) -> bool {
    let Some(state) = host.block_state_id(id) else { return false; };
    match level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS) {
        Ok(changed) => changed,
        Err(LevelWriteError::Unavailable) => {
            // The typed setter is scoped to the current level on this Dev.
            // The dimension-aware command keeps writes on the stock server path.
            let [x, y, z] = pos;
            let mode = if keep { " keep" } else { "" };
            host.commands().run_command(&format!(
                "execute in {} run setblock {x} {y} {z} {id}{mode}", level.dimension_id()
            ));
            level.block(host, pos).is_some_and(|block| block.id(host).owned_id() == id)
        }
        Err(_) => false,
    }
}

fn attempt_capture(
    host: &mut dyn ServerHost,
    owner: u128,
    at: [f64; 3],
    items: &[ItemStack],
) -> Option<()> {
    let player = host.player(owner)?;
    let (level, near) = if let Some(grave) = crate::progression::active_portal_grave(host, player) {
        (host.level(&grave.outside.dimension)?, grave.outside.pos)
    } else {
        let [x, y, z] = at.map(|v| v.floor() as i32);
        (player.level(host)?, [x, y - 1, z])
    };
    let pos = site(host, level, near)?;
    let path = file(host, level, pos)?;
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let model = MODELS[(time % 3) as usize];
    let air = level.block(host, pos)?.id(host).owned_id();
    let mut original = SLOTS
        .with_borrow_mut(Option::take)
        .filter(|(who, _)| *who == owner)
        .map(|(_, slots)| slots)
        .unwrap_or_default();
    let items = items
        .iter()
        .map(|item| {
            let slot = original
                .iter()
                .position(|(_, before)| before == item)
                .map(|index| original.remove(index).0);
            let bytes = Vec::<u8>::try_from(&Tag::Compound(item.to_nbt(host)?)).ok()?;
            Some((slot, bytes))
        })
        .collect::<Option<Vec<_>>>()?;
    let grave = Grave {
        owner: format!("{owner:032x}"),
        token: format!("g{time:x}"),
        owner_name: player.name(host).map(str::to_owned).unwrap_or_else(|| "Unknown adventurer".into()),
        created: (time / 1_000_000_000) as u64,
        items,
    };
    if !write_grave_block(host, level, pos, model, true) {
        return None;
    }
    if let Err(error) = save(&path, &grave) {
        let _ = write_grave_block(host, level, pos, &air, false);
        eprintln!("Strangely Charming grave write: {error}");
        return None;
    }
    let location = (pos, level.dimension_id().to_owned(), grave.token);
    keep_death(host, player, |saved| saved.grave = Some(location.clone()));
    LOCATIONS.with_borrow_mut(|sites| sites.insert(owner, location));
    Some(())
}

pub fn drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) {
    if event.cancelled {
        return;
    }
    let (Some(owner), Some(first)) = (event.player, event.drops.first()) else {
        return;
    };
    let at = first.position;
    let items: Vec<_> = event.drops.iter().map(|drop| drop.stack.clone()).collect();
    if capture(host, owner, at, &items) {
        event.drops.clear();
    }
}

pub fn marker(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .block(host, pos)
        .is_some_and(|block| MODELS.contains(&block.id(host).owned_id().as_str()))
}

fn read(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<Grave> {
    let bytes = std::fs::read(file(host, level, pos)?).ok()?;
    let mut grave: Grave = mod_json::from_slice(&bytes).ok()?;
    if grave.created == 0 {
        grave.created = u128::from_str_radix(grave.token.strip_prefix('g')?, 16)
            .ok().map_or(0, |nanos| (nanos / 1_000_000_000) as u64);
    }
    Some(grave)
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

pub fn details(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<(String, u64)> {
    let grave = read(host, level, pos)?;
    let owner = if grave.owner_name.is_empty() {
        u128::from_str_radix(&grave.owner, 16).ok()
            .and_then(|uuid| host.player(uuid))
            .and_then(|player| player.name(host).map(str::to_owned))
            .unwrap_or_else(|| "Unknown adventurer".into())
    } else {
        grave.owner_name
    };
    Some((owner, grave.created))
}

pub fn protection(created: u64) -> u64 {
    created.saturating_add(PROTECTION_SECONDS).saturating_sub(now())
}

const GRAVE_VEIL: i32 = 16;

pub fn utc_stamp(timestamp: u64) -> String {
    let days = (timestamp / 86_400) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = era * 400 + yoe + i64::from(month <= 2);
    let hours = timestamp / 3600 % 24;
    let minutes = timestamp / 60 % 60;
    format!("{year:04}-{month:02}-{day:02} · {hours:02}:{minutes:02} UTC")
}

pub fn short_date(timestamp: u64) -> String {
    let stamp = utc_stamp(timestamp);
    format!("{}-{}-{}", &stamp[5..7], &stamp[8..10], &stamp[2..4])
}

pub fn may_break(host: &dyn ServerHost, pos: [i32; 3]) -> bool {
    let Some(player) = host.players().acting_player() else { return false };
    let Some(level) = player.level(host) else { return false };
    player.game_mode(host) == Some(GameMode::Creative) && read(host, level, pos).is_none()
}

pub fn use_grave(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3]) -> bool {
    let Some(level) = player.level(host) else { return false };
    if !marker(host, level, pos) { return false; }
    let Some(path) = file(host, level, pos) else { return false };
    if !claims::ready(host, &path) {
        player.action_bar(host, Text::literal("This grave is still protected."));
        return true;
    }
    if !marker(host, level, pos) { return true; }
    let Some(grave) = read(host, level, pos) else { return false };
    if grave.owner != format!("{:032x}", player.uuid()) && protection(grave.created) != 0 {
        player.action_bar(host, Text::literal("This grave is still protected."));
    } else if let Some(message) = claim(host, player, level, pos, &path, grave) {
        player.action_bar(host, Text::literal(message));
    }
    true
}

fn clear_marker(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Result<(), ()> {
    let air = host.block_state_id("minecraft:air").ok_or(())?;
    if level.set_block(host, pos, air, BlockUpdateFlags::CLIENTS) != Ok(true) {
        return Err(());
    }
    Ok(())
}

fn claim(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3], path: &Path, grave: Grave) -> Option<&'static str> {
    let mut persisted = persisted(host, player);
    let mut claims = claims::receipts(host, player);
    if claims.contains_key(&grave.token.as_str().into()) {
        if clear_marker(host, level, pos).is_ok() {
            let _ = std::fs::remove_file(path);
        }
        return None;
    }
    let Some(current) = player.inventory_slots(host) else {
        return Some("Your gear is still in the grave.");
    };
    let mut occupied = [false; 43];
    for (slot, _) in current {
        if let Some(value) = occupied.get_mut(slot as usize) {
            *value = true;
        }
    }
    let mut gear = Vec::new();
    // Reserve the original slots before assigning items whose slots are occupied.
    let mut remaining = Vec::new();
    for (original, data) in grave.items {
        let Ok(Tag::Compound(encoded)) = Tag::try_from(data) else {
            return Some("The grave could not read an item. Your gear is still safe.");
        };
        let Some(item) = ItemStack::from_nbt(host, &encoded) else {
            return Some("An item is missing from the game registry. Your gear is still safe.");
        };
        if let Some(slot) = original.filter(|slot| occupied.get(*slot as usize) == Some(&false)) {
            occupied[slot as usize] = true;
            gear.push((slot, item));
        } else {
            remaining.push(item);
        }
    }
    for item in remaining {
        let Some(slot) = (0..36).find(|slot| !occupied[*slot]) else {
            return Some("Make more room in your inventory to recover your gear.");
        };
        occupied[slot] = true;
        gear.push((slot as u32, item));
    }
    claims.insert(grave.token.as_str().into(), Tag::Byte(1));
    persisted.insert(RECEIPTS.into(), Tag::Compound(claims));
    // The gear stays on disk until a later session finds the receipt in the player's save.
    if !claims::begin(host, player, level, pos, path, &grave.token) {
        return Some("Your gear is still in the grave.");
    }
    let result: Result<(), TransactionError<()>> = host.transaction(|host, _| {
        for (slot, item) in gear {
            player
                .set_inventory_slot(host, slot, Some(item))
                .map_err(|_| ())?;
        }
        player.set_persistent_data_key(host, &"PlayerPersisted".into(), Some(&Tag::Compound(persisted))).map_err(|_| ())?;
        clear_marker(host, level, pos)
    });
    if result.is_ok() {
        if let Some(owner) = u128::from_str_radix(&grave.owner, 16).ok().and_then(|uuid| host.player(uuid)) {
            let latest = crate::progression::read(host, owner)
                .and_then(|data| data.grave_waypoint).is_some_and(|waypoint| waypoint.token == grave.token);
            if latest && let (Some(body), Some(effect)) =
                (host.living(owner.entity()), host.effect_key("minecraft:invisibility"))
                && body.effect(host, effect).is_some_and(|instance| instance.amplifier == GRAVE_VEIL)
            {
                let _ = body.remove_effect(host, effect);
            }
            crate::progression::remove_death_trip(host, owner, &grave.token);
        }
        Some("You recovered the gear.")
    } else {
        claims::cancel(path);
        Some("Your gear is still in the grave.")
    }
}

pub fn approach(host: &mut dyn ServerHost) {
    use crate::progression;
    for player in host.players().server_players() {
        let Some(mut data) = progression::read(host, player) else { continue };
        let Some(waypoint) = data.grave_waypoint.as_mut().filter(|p| !p.approached) else { continue };
        let Some(level) = player.level(host).filter(|level| level.dimension_id() == waypoint.at.dimension) else { continue };
        let Some(pos) = player.entity().position(host) else { continue };
        if pos.into_iter().zip(waypoint.at.pos)
            .map(|(a, b)| (a - f64::from(b) - 0.5).powi(2)).sum::<f64>() > 32. * 32.
        {
            continue;
        }
        if !marker(host, level, waypoint.at.pos) {
            continue;
        }
        waypoint.approached = true;
        if !progression::save(host, player, &data) { continue; }
        if let (Some(body), Some(effect)) = (host.living(player.entity()), host.effect_key("minecraft:invisibility"))
            && body.effect(host, effect).is_none()
        {
            body.add_effect(host, &ActiveEffect::new(effect, 600, GRAVE_VEIL, false, false, false));
        }
        player.entity().play_sound(host, "minecraft:entity.happy_ghast.ambient", 0.8, 1.);
        progression::msg(host, player, "Your gravestone is hiding you from monsters.");
    }
}

use crate::dev_compat::{OwnedResourceId as _, OwnedInventory as _};

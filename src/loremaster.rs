//! Server-side Loremaster offers and quest redemption.
mod catalog;
pub mod tracking;

use crate::progression::{self as p, Quest};
use catalog::{Goal, QuestDef, definition};
use mod_api::*;
use std::{
    collections::{BTreeMap, hash_map::RandomState},
    hash::BuildHasher,
    sync::{LazyLock, Mutex, OnceLock},
};

const PROFESSION: &str = "strangely_charming:scrollkeeper";
const PREFIX: &str = "strangely_charming:scroll_";
const TRADE_POOLS: [&str; 5] = ["novice", "apprentice", "journeyman", "expert", "master"];
const COSTS: [u32; 5] = [1, 2, 3, 5, 7];
const RANK_XP: [i32; 5] = [0, 10, 70, 150, 250];
const HERO_MINUTES: [i32; 5] = [5, 6, 7, 8, 10];
const QUEST_XP_LEVELS: [i64; 5] = [5, 10, 15, 20, 30];
const OVERWORLD: &str = "minecraft:overworld";
const ACTIVE_QUEST_ERROR: &str =
    "you must complete or abandon your current quest to start a new one";
const GLYPH_COMPENSATION_XP: u32 = 100;
const REISSUE_SECONDS: u64 = 60;
const SIGNATURE: &str = "sc_issued_quest";
const EXPIRED: &str = "strangely_charming:expired_quest";

#[derive(mod_serde::Serialize, mod_serde::Deserialize)]
#[serde(crate = "mod_serde")]
struct Issued {
    owner: String,
    name: String,
    serial: u64,
    id: String,
}


const TASK_SOUND: &str = "strangely_charming:quest.complete_task";
const COMPLETE_SOUND: &str = "strangely_charming:quest.complete";

#[derive(Clone, Copy, Ord, PartialOrd, Eq, PartialEq)]
enum QuestCue {
    Task,
    Complete,
}

static CUES: Mutex<BTreeMap<u128, QuestCue>> = Mutex::new(BTreeMap::new());

fn queue_cue(player: PlayerRef, cue: QuestCue) {
    CUES.lock().unwrap().entry(player.uuid())
        .and_modify(|queued| *queued = (*queued).max(cue))
        .or_insert(cue);
}

pub fn reset() {
    OFFERS.lock().unwrap().clear();
    CUES.lock().unwrap().clear();
}

fn refuse(h: &mut dyn ServerHost, player: PlayerRef) {
    p::msg(h, player, "You still haven’t completed my quest!");
    player.play_sound(h, "minecraft:entity.villager.no", SoundSource::Neutral, 1., 1.);
}

#[derive(Clone, Debug, PartialEq, mod_serde::Serialize, mod_serde::Deserialize)]
#[serde(crate = "mod_serde")]
pub struct Offer {
    kind: String,
    scroll: Option<String>,
}

static OFFERS: LazyLock<Mutex<BTreeMap<u128, Offer>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));
static VILLAGER_CREDIT: std::sync::OnceLock<AttachmentKey<i32>> = std::sync::OnceLock::new();
fn register_villager_credit(r: &mut dyn Registrar) -> AttachmentKey<i32> {
    r.register_attachment_type(AttachmentDescriptor::new("strangely_charming:loremaster_credit", || 0).serialize(AttachmentCodec {
        encode: |credit| Ok([("turn_ins".into(), Tag::Int(*credit))].into()),
        decode: |tag| {
            Ok(match tag.get(&"turn_ins".into()) {
                Some(Tag::Int(credit)) => (*credit).clamp(0, 1),
                _ => 0,
            })
        },
    })).expect("register strangely_charming:loremaster_credit")
}

const OUTER_POOLS: [&str; 5] = [
    "briar_fields",
    "moonhollow",
    "thunderwaste",
    "blighted_city",
    "roseveil",
];
static OUTER_SCROLLS: OnceLock<[ItemKey; 5]> = OnceLock::new();

pub fn register_attachments(r: &mut dyn Registrar) {
    OUTER_SCROLLS.get_or_init(|| OUTER_POOLS.map(|pool| r.item_key(&sealed_id(pool))));
    VILLAGER_CREDIT.get_or_init(|| register_villager_credit(r));
}

pub fn offered(player: u128) -> Option<String> {
    OFFERS
        .lock()
        .unwrap()
        .get(&player)
        .map(|offer| offer.kind.clone())
}
pub fn offered_nonce(player: u128) -> Option<String> {
    OFFERS.lock().unwrap().get(&player)?.scroll.clone()
}
pub fn viewing_active(player: u128, quest: Option<&Quest>) -> bool {
    OFFERS
        .lock()
        .unwrap()
        .get(&player)
        .zip(quest)
        .is_some_and(|(offer, quest)| offer.kind == quest.kind && offer.scroll == quest.scroll)
}
pub fn reject(player: u128) {
    OFFERS.lock().unwrap().remove(&player);
}
fn id(s: &str) -> Identifier {
    Identifier::parse(s).expect("content identifier")
}
pub fn register(e: &mut RegisterVillagerProfessionsEvent<'_>) {
    let poi = PoiKey(id("strangely_charming:writing_desk"));
    e.professions.register(ProfessionDefinition {
        key: ProfessionKey(id("strangely_charming:scrollkeeper")),
        workstations: vec![ProfessionWorkstation {
            poi: poi.clone(),
            block: id("strangely_charming:writing_desk"),
            properties: vec![],
        }],
        held_poi: vec![poi.clone()],
        acquirable_poi: vec![poi],
        requested_items: vec![],
        secondary_blocks: vec![],
        work_sound: None,
        trades: (1..=5)
            .map(|n| {
                (
                    n,
                    TradeSetKey(id(&format!("strangely_charming:scrollkeeper/level_{n}"))),
                )
            })
            .collect(),
    });
}
pub fn objective(kind: &str) -> &'static str {
    definition(kind).map_or("", |q| q.objective)
}
pub fn title(kind: &str) -> &'static str {
    definition(kind).map_or("", |q| q.name)
}
fn outerlands_bonus(quest: &QuestDef) -> bool {
    matches!(quest.pool, "briar_fields" | "thunderwaste" | "moonhollow" | "blighted_city" | "roseveil")
}

pub fn reward_text(kind: &str) -> String {
    let Some(q) = definition(kind) else {
        return String::new();
    };
    let reward = if research_reward(kind) {
        "One unknown glyph".into()
    } else {
        q.rewards
            .iter()
            .map(|(name, amount)| {
                let label = name
                    .strip_prefix("book/")
                    .map(|book| {
                        let (kind, level) = book.split_once('/').unwrap();
                        format!("{} {} book", kind.replace('_', " "), level)
                    })
                    .or_else(|| {
                        name.strip_prefix("potion/")
                            .map(|potion| format!("{} potion", potion.replace('_', " ")))
                    })
                    .unwrap_or_else(|| name.rsplit(':').next().unwrap_or(name).replace('_', " "));
                format!("{amount} {label}")
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut text = format!("{reward} · {} XP", quest_xp(q));
    if outerlands_bonus(q) {
        text.push_str(" · Minecart loot");
    }
    if let Some((amplifier, minutes)) = quest_hero(q) {
        let rank = ["I", "II", "III", "IV"][amplifier as usize];
        text.push_str(&format!(" · Hero {rank} ({minutes} min)"));
    }
    text
}

fn quest_xp(quest: &QuestDef) -> u32 {
    let level = QUEST_XP_LEVELS[usize::from(quest.rank - 1)];
    crate::totems::xp_base(level) as u32
}

fn quest_hero(quest: &QuestDef) -> Option<(i32, i32)> {
    if TRADE_POOLS[..4].contains(&quest.pool) {
        return None;
    }
    let index = usize::from(quest.rank - 1);
    Some((index.min(3) as i32, HERO_MINUTES[index]))
}
pub fn detail(q: &Quest) -> String {
    let rows = progress_rows(q);
    if rows.len() <= 1 { return String::new(); }
    rows.into_iter().map(|(name, have, total)| format!("{name} {have}/{total}"))
        .collect::<Vec<_>>().join("\n")
}

fn action_label(action: &str) -> String {
    let text = match action {
        "ancient_city_chest" => "Open an Ancient City chest",
        "archive_carving" => "Inscribe a glyph on different materials",
        "archive_record" => "Record an archive site",
        "bed_spawn" => "Set your spawn at a bed",
        "breed_sheep" => "Breed sheep",
        "brush_sherd" => "Brush up a pottery sherd",
        "carve" => "Inscribe a glyph",
        "cluster" => "Harvest amethyst clusters",
        "compass_arrival" => "Reach your compass destination",
        "copy_new_record" => "Make a Location Paper from a fresh entry",
        "craft_bed" => "Craft a bed",
        "different_circle" => "Visit a second rune circle",
        "different_pond" => "Save a spring in the Gazetteer",
        "end_city_chest" => "Open an End City chest",
        "end_city_record" => "Record an End City location",
        "fish" => "Catch fish",
        "glass_pair" => "Smelt glass",
        "iron_furnace" => "Smelt iron ingots",
        "legacy_zombie" => "Defeat zombies",
        "library_chest" => "Open a stronghold library chest",
        "mapped_treasure" => "Open buried treasure",
        "mine_coal" => "Mine coal ore",
        "mineshaft_cart" => "Open a mineshaft chest cart",
        "new_portal_trip" => "Travel through your new rune portal",
        "ominous_trial_key" => "Obtain an Ominous Trial Key",
        "own_diagram_built" => "Build a portal from your diagram",
        "pearl_overworld" => "Travel by Rune Pearl",
        "portal_from_nether" => "Return through a Nether portal",
        "portal_to_nether" => "Enter the Nether by portal",
        "research_or_carve" => "Learn or inscribe a glyph",
        "ring_bell" => "Ring a village bell",
        "shear_color" => "Shear a dyed sheep",
        "sign_book" => "Sign a book",
        "slime" => "Defeat a slime",
        "smoked_honey" => "Collect honey over a campfire",
        "trial_key" => "Obtain a Trial Key",
        "xp_banked" => "Store XP",
        "xp_released" => "Release XP",
        value => {
            if let Some((verb, noun)) = value.split_once(':') {
                let prefix = match verb {
                    "craft" => "Craft",
                    "kill" => "Defeat",
                    "record" => "Record",
                    _ => return value.replace('_', " "),
                };
                let noun = noun.rsplit(':').next().unwrap_or(noun).replace('_', " ");
                return format!("{prefix} {noun}");
            }
            return value.replace('_', " ");
        }
    };
    text.into()
}

pub fn progress_rows(q: &Quest) -> Vec<(String, u32, u32)> {
    let Some(def) = definition(&q.kind) else {
        return Vec::new();
    };
    def.goals
        .iter()
        .map(|goal| {
            let (name, have, total) = match goal {
                Goal::Action(action, amount) => {
                    let label = action_label(action);
                    (label, step(q, action), *amount)
                }
                Goal::Possession(item, amount) => {
                    let label = if *item == "quest:any_bed" { "bed" } else { item.rsplit(':').next().unwrap_or(item) };
                    (format!("Obtain {}", label.replace('_', " ")), step(q, &format!("possess:{item}")), *amount)
                }
                Goal::Delivery(item, amount) => {
                    let name = match *item {
                        "quest:book" => "your signed book",
                        "quest:sherd" => "the matching sherd",
                        _ => item.rsplit(':').next().unwrap_or(item),
                    };
                    (
                        format!("Deliver {}", name.replace('_', " ")),
                        q.steps
                            .get(&format!("delivery:{item}"))
                            .copied()
                            .unwrap_or(0),
                        *amount,
                    )
                }
            };
            let can_override = !matches!(goal, Goal::Delivery(..));
            (name, if q.admin_complete && can_override { total } else { have.min(total) }, total)
        }).collect()
}

pub fn target(kind: &str) -> u32 {
    definition(kind).map_or(0, |q| {
        q.goals
            .iter()
            .map(|g| match g {
                Goal::Action(_, n) | Goal::Delivery(_, n) | Goal::Possession(_, n) => *n,
            })
            .sum()
    })
}

fn sealed_id(pool: &str) -> String {
    format!("{PREFIX}sealed_{pool}")
}

fn random() -> u64 {
    RandomState::new().hash_one(0u8)
}

fn quest_pool(source: &str) -> &str {
    match source {
        "nether" | "end" => "overworld_deep",
        "runic" => "master",
        pool => pool,
    }
}

fn choose(source: &str, known: u32, number: u64) -> Option<&'static QuestDef> {
    if source == "runic" {
        return (known != p::ALL).then(|| definition("rune_research")).flatten();
    }
    let pool = quest_pool(source);
    let options = catalog::QUESTS
        .iter()
        .filter(|q| q.pool == pool && q.id != "rune_research" && catalog::eligible_on_stock(q.id))
        .collect::<Vec<_>>();
    if options.is_empty() {
        return None;
    }
    options
        .get((number % options.len() as u64) as usize)
        .copied()
}

pub fn custom_string(stack: &ItemStack, key: &str) -> Option<String> {
    let Tag::Compound(data) = stack
        .components()?
        .as_nbt()
        .get(&"minecraft:custom_data".into())?
    else {
        return None;
    };
    match data.get(&key.into())? {
        Tag::String(value) => value.to_string().ok(),
        _ => None,
    }
}

fn identify(h: &dyn Host, stack: &ItemStack) -> Option<Offer> {
    let item = stack.item().id(h).owned_id();
    let kind = item.strip_prefix(PREFIX)?;
    if let Some(pool) = kind.strip_prefix("sealed_") {
        let quest = custom_string(stack, "sc_quest")?;
        let scroll = custom_string(stack, "sc_scroll_nonce")?;
        let def = definition(&quest)?;
        (def.pool == quest_pool(pool) && (pool != "runic" || quest == "rune_research")).then_some(Offer {
            kind: quest,
            scroll: Some(scroll),
        })
    } else {
        definition(kind)
            .filter(|q| q.pool.is_empty())
            .map(|_| Offer {
                kind: kind.into(),
                scroll: custom_string(stack, "sc_scroll_nonce"),
            })
    }
}

fn hand_slot(h: &dyn Host, player: PlayerRef, hand: Hand) -> Option<u32> {
    match hand {
        Hand::Off => Some(40),
        Hand::Main => player.selected_slot(h).map(|slot| slot as u32),
    }
}

fn custom_data(stack: &ItemStack) -> Compound {
    match stack.components().and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into())) {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::default(),
    }
}

fn issuance() -> String {
    format!("{:016x}{:016x}", random(), random())
}

fn signed(stack: &ItemStack) -> Option<Issued> {
    mod_json::from_str(&custom_string(stack, SIGNATURE)?).ok()
}

fn sign(
    stack: &mut ItemStack, player: PlayerRef, quest: &Quest,
) -> Option<()> {
    let scroll = quest.scroll.as_ref()?;
    let name = quest.issued_name.as_ref()?;
    let stamp = mod_json::to_string(&Issued {
        owner: format!("{:032x}", player.uuid()),
        name: name.clone(),
        serial: quest.serial,
        id: scroll.clone(),
    }).ok()?;
    let mut custom = custom_data(stack);
    custom.insert(SIGNATURE.into(), Tag::String(stamp.as_str().into()));
    custom.insert("sc_quest".into(), Tag::String(quest.kind.as_str().into()));
    custom.remove(&"sc_scroll_nonce".into());
    custom.remove(&"sc_offer_owner".into());
    let label = format!("{name}’s Quest: {}", title(&quest.kind));
    stack.apply_components(&[
        ("minecraft:custom_data".into(), Tag::Compound(custom)),
        ("minecraft:custom_name".into(), Tag::String(label.as_str().into())),
        ("minecraft:max_stack_size".into(), Tag::Int(1)),
    ].into()).ok()?;
    scroll_appearance(stack, true, quest.ready);
    Some(())
}

fn is_current(state: &p::Research, stamp: &Issued) -> Option<bool> {
    if state.next_serial <= stamp.serial {
        // An unavailable/newer owner save cannot confirm revocation.
        return None;
    }
    Some(state.quest.as_ref().is_some_and(|q| {
        q.serial == stamp.serial && q.issued_name.is_some()
            && q.scroll.as_deref() == Some(&stamp.id)
    }))
}

fn expired(h: &dyn ServerHost, stack: &ItemStack) -> Option<ItemStack> {
    let stamp = signed(stack)?;
    let owner = u128::from_str_radix(&stamp.owner, 16).ok()?;
    (is_current(&p::quest_owner(h, owner)?, &stamp) == Some(false))
        .then(|| self::stack(h, EXPIRED, 1)).flatten()
}

fn live_slot(h: &dyn ServerHost, player: PlayerRef, slot: u32) -> Option<ItemStack> {
    player.inventory_slots(h)?.into_iter().find(|(i, _)| *i == slot).map(|(_, stack)| stack)
}

fn handle_signed(
    h: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: &ItemStack, open: bool,
) -> bool {
    let Some(issued) = signed(stack) else { return false };
    if let Some(dead) = expired(h, stack) {
        if let Some(slot) = hand_slot(h, player, hand).filter(|&i| live_slot(h, player, i).as_ref() == Some(stack)) {
            let _ = player.set_inventory_slot(h, slot, Some(dead));
        }
        p::msg(h, player, "This quest has expired.");
    } else if issued.owner != format!("{:032x}", player.uuid()) {
        if u128::from_str_radix(&issued.owner, 16).ok()
            .and_then(|owner| p::quest_owner(h, owner))
            .and_then(|data| is_current(&data, &issued)) == Some(true)
        {
            p::msg(h, player, &format!("I bet {} wants this back.", issued.name));
        }
    } else if open && p::read(h, player).is_some_and(|d| is_current(&d, &issued) == Some(true)) {
        open_active(h, player);
    }
    true
}

pub fn use_scroll(h: &mut dyn ServerHost, player: PlayerRef, hand: Hand, held: &ItemStack) -> bool {
    if !crate::config::game().loremaster_quests { return false; }
    if handle_signed(h, player, hand, held, true) { return true; }
    let item = held.item().id(h).owned_id();
    if !item.starts_with(PREFIX) { return false; }
    let Some(mut progress) = p::read(h, player) else { return true };
    if progress.quest.is_some() {
        p::msg(h, player, ACTIVE_QUEST_ERROR);
        return true;
    }
    let revealed = identify(h, held);
    let owner = format!("{:032x}", player.uuid());
    if custom_string(held, "sc_offer_owner").is_some_and(|id| id != owner) {
        p::msg(h, player, "This offer was opened by another adventurer.");
        return true;
    }
    if let Some(pending) = progress.pending_offer.as_ref() {
        if revealed.as_ref() == Some(pending) {
            show_offer(h, player, pending.clone());
        } else {
            p::msg(h, player, "Accept or reject your revealed quest before opening another.");
            show_offer(h, player, pending.clone());
        }
        return true;
    }
    let choice = revealed.as_ref().map(|offer| offer.kind.clone()).or_else(|| {
        let pool = item.strip_prefix(&format!("{PREFIX}sealed_"))?;
        choose(pool, progress.known, random()).map(|quest| quest.id.into())
    });
    let Some(kind) = choice else {
        if item == sealed_id("runic") && progress.known == p::ALL {
            p::msg(h, player, "You already know every glyph.");
        }
        return true;
    };
    let Some(slot) = hand_slot(h, player, hand) else { return true };
    let nonce = issuance();
    let offer = Offer { kind, scroll: Some(nonce.clone()) };
    let mut copy = held.clone();
    if copy.set_count(1).is_err() { return true; }
    let mut custom = custom_data(&copy);
    custom.insert("sc_quest".into(), Tag::String(offer.kind.as_str().into()));
    custom.insert("sc_scroll_nonce".into(), Tag::String(nonce.as_str().into()));
    custom.insert("sc_offer_owner".into(), Tag::String(owner.as_str().into()));
    let label = format!("Quest: {}", title(&offer.kind));
    if copy.apply_components(&[
        ("minecraft:custom_data".into(), Tag::Compound(custom)),
        ("minecraft:custom_name".into(), Tag::String(label.as_str().into())),
        ("minecraft:max_stack_size".into(), Tag::Int(1)),
    ].into()).is_err() { return true; }
    scroll_appearance(&mut copy, false, false);
    progress.pending_offer = Some(offer.clone());
    let result: Result<(), TransactionError<()>> = h.transaction(|h, _| {
        if live_slot(h, player, slot).as_ref() != Some(held) { return Err(()); }
        player.set_inventory_slot(h, slot, Some(copy)).map_err(|_| ())?;
        if held.count() > 1 {
            player.give_stack(h, held.clone().shrink(1).ok_or(())?).map_err(|_| ())?
                .is_none().then_some(()).ok_or(())?;
        }
        p::write_player(h, player, &progress).then_some(()).ok_or(())
    });
    if result.is_ok() {
        p::publish(h, player, &progress);
        show_offer(h, player, offer);
    }
    true
}

fn show_offer(h: &mut dyn ServerHost, player: PlayerRef, offer: Offer) {
    crate::inscription::cancel(player.uuid());
    OFFERS.lock().unwrap().insert(player.uuid(), offer);
    p::sync(h, player, true);
}

pub fn matches_quest_scroll(h: &dyn Host, stack: &ItemStack, quest: &Quest) -> bool {
    if let Some(stamp) = signed(stack) {
        return stamp.serial == quest.serial && quest.issued_name.as_deref() == Some(&stamp.name)
            && quest.scroll.as_deref() == Some(&stamp.id);
    }
    // Legacy accepted records can be completed immediately. Incomplete ones get a signed copy.
    quest.issued_name.is_none() && identify(h, stack).is_some_and(|offer| {
        offer.kind == quest.kind && offer.scroll.is_some() && offer.scroll == quest.scroll
    })
}

fn belongs(h: &dyn Host, player: PlayerRef, stack: &ItemStack, quest: &Quest) -> bool {
    signed(stack).is_some_and(|stamp| stamp.owner == format!("{:032x}", player.uuid()))
        && matches_quest_scroll(h, stack, quest)
}

fn claim_scroll(h: &dyn Host, player: PlayerRef, stack: &ItemStack, quest: &Quest) -> bool {
    belongs(h, player, stack, quest) || (quest.issued_name.is_none() && matches_quest_scroll(h, stack, quest))
}

fn carries(h: &dyn ServerHost, player: PlayerRef, quest: &Quest) -> Option<bool> {
    if player.inventory_slots(h)?.iter().any(|(_, stack)| belongs(h, player, stack, quest)) {
        return Some(true);
    }
    let carried = player.container_menu(h)?.carried(h)?;
    Some(carried.as_ref().is_some_and(|stack| belongs(h, player, stack, quest)))
}

pub fn open_active(h: &mut dyn ServerHost, player: PlayerRef) -> bool {
    if !crate::config::game().loremaster_quests { return false; }
    if let Some(mut data) = p::read(h, player) {
        if let Some(quest) = data.quest.as_mut() {
            refresh(h, player, quest);
            let offer = Offer { kind: quest.kind.clone(), scroll: quest.scroll.clone() };
            if p::save(h, player, &data) {
                show_offer(h, player, offer);
                return true;
            }
        } else if let Some(offer) = data.pending_offer {
            show_offer(h, player, offer);
            return true;
        }
    }
    false
}

fn offer_slot(h: &dyn ServerHost, player: PlayerRef, offer: &Offer) -> Option<(u32, ItemStack)> {
    player.inventory_slots(h)?.into_iter().find(|(_, stack)| {
        signed(stack).is_none() && identify(h, stack).as_ref() == Some(offer)
    })
}

pub fn discard_offer(h: &mut dyn ServerHost, player: PlayerRef, nonce: Option<&str>) {
    if let Some(mut data) = p::read(h, player) {
        if let Some(offer) = data.pending_offer.take().filter(|offer| offer.scroll.as_deref() == nonce) {
            let result: Result<(), TransactionError<()>> = h.transaction(|h, _| {
                if let Some((slot, stack)) = offer_slot(h, player, &offer) {
                    player.set_inventory_slot(h, slot, stack.shrink(1)).map_err(|_| ())?;
                }
                p::write_player(h, player, &data).then_some(()).ok_or(())
            });
            if result.is_ok() { p::publish(h, player, &data); }
        }
    }
    reject(player.uuid());
    p::sync(h, player, false);
}

pub fn accept(h: &mut dyn ServerHost, player: PlayerRef, kind: &str, nonce: &str) {
    if !crate::config::game().loremaster_quests { return; }
    let Some(mut data) = p::read(h, player) else { return };
    if data.quest.is_some() {
        p::msg(h, player, ACTIVE_QUEST_ERROR);
        return;
    }
    let Some(offer) = data.pending_offer.take().filter(|offer| {
        offer.kind == kind && offer.scroll.as_deref() == Some(nonce)
    }) else {
        p::msg(h, player, "Open your quest scroll before accepting.");
        return;
    };
    let Some((slot, held)) = offer_slot(h, player, &offer) else {
        p::msg(h, player, "Carry the revealed scroll to accept this quest.");
        p::sync(h, player, true);
        return;
    };
    let Some(name) = player.name(h).map(str::to_owned) else { return };
    let mut quest = Quest {
        serial: data.next_serial,
        kind: kind.into(),
        progress: 0,
        ready: false,
        scroll: Some(issuance()),
        issued_name: Some(name),
        scroll_item: Some(held.item().id(h).owned_id()),
        replace_at: 0,
        previous_scroll: None,
        overflow: None,
        death_returned: None,
        admin_complete: false,
        steps: BTreeMap::new(),
        facts: BTreeMap::new(),
        seen: BTreeMap::new(),
    };
    if kind == "second_line" {
        quest.facts.insert("learning_slots".into(), (26 - data.known.count_ones()).min(2).to_string());
    }
    refresh(h, player, &mut quest);
    let mut copy = held.clone();
    if copy.set_count(1).is_err() || sign(&mut copy, player, &quest).is_none() { return; }
    data.next_serial = data.next_serial.saturating_add(1);
    data.quest = Some(quest);
    let result: Result<(), TransactionError<()>> = h.transaction(|h, _| {
        if live_slot(h, player, slot).as_ref() != Some(&held) { return Err(()); }
        player.set_inventory_slot(h, slot, Some(copy)).map_err(|_| ())?;
        if held.count() > 1 {
            player.give_stack(h, held.shrink(1).ok_or(())?).map_err(|_| ())?
                .is_none().then_some(()).ok_or(())?;
        }
        p::write_player(h, player, &data).then_some(()).ok_or(())
    });
    if result.is_err() {
        p::msg(h, player, "Could not save the quest. Your scroll was kept.");
        return;
    }
    p::publish(h, player, &data);
    reject(player.uuid());
    if let Some(quest) = &data.quest {
        if let Some(cue) = progress_cue(quest, &BTreeMap::new()) { queue_cue(player, cue); }
    }
    p::msg(h, player, "Quest accepted. Keep the scroll handy to see your progress.");
    p::sync(h, player, false);
}

pub fn abandon(h: &mut dyn ServerHost, player: PlayerRef, serial: u64) {
    let Some(mut data) = p::read(h, player) else { return };
    if data.quest.as_ref().is_none_or(|q| q.serial != serial)
        || !viewing_active(player.uuid(), data.quest.as_ref()) { return; }
    if data.quest.take().is_none() || !p::save(h, player, &data) { return; }
    cleanup_carried(h, player);
    tracking::logout(player.uuid());
    reject(player.uuid());
    p::msg(h, player, "Quest abandoned.");
    p::sync(h, player, false);
}

pub fn complete(h: &mut dyn ServerHost, player: PlayerRef) {
    let Some(mut data) = p::read(h, player) else { return };
    let Some(quest) = data.quest.as_mut() else {
        p::msg(h, player, "You have no active quest.");
        return;
    };
    quest.admin_complete = true;
    refresh(h, player, quest);
    if !quest.ready { p::msg(h, player, "Test objectives marked complete. Bring the delivery items to claim."); }
    let cue = quest.ready.then_some(QuestCue::Complete);
    save_progress(h, player, &data, cue);
}

pub fn active(h: &dyn ServerHost, player: PlayerRef, kind: &str) -> Option<Quest> {
    p::read(h, player)?.quest.filter(|quest| !quest.ready && quest.kind == kind)
}

pub fn update(h: &mut dyn ServerHost, player: PlayerRef, apply: impl FnOnce(&dyn ServerHost, &mut Quest) -> bool) {
    if !crate::config::game().loremaster_quests { return; }
    let Some(mut data) = p::read(h, player) else { return };
    let Some(quest) = data.quest.as_mut().filter(|q| !q.ready) else { return };
    let before = quest.steps.clone();
    if apply(h, quest) {
        refresh(h, player, quest);
        let cue = carries(h, player, quest).unwrap_or(false)
            .then(|| progress_cue(quest, &before)).flatten();
        save_progress(h, player, &data, cue);
    }
}

fn cleanup_carried(h: &mut dyn ServerHost, player: PlayerRef) {
    for (slot, old) in player.inventory_slots(h).unwrap_or_default() {
        if let Some(dead) = expired(h, &old) {
            let _ = player.set_inventory_slot(h, slot, Some(dead));
        }
    }
    if let Some(menu) = player.container_menu(h)
        && let Some(Some(old)) = menu.carried(h)
        && let Some(dead) = expired(h, &old)
    {
        replace_cursor(h, menu, &old, dead);
    }
}

pub fn pickup(h: &mut dyn ServerHost, event: &mut ItemPickedUpEvent<'_>) {
    if let Some(old) = event.item.with_stack(h, |stack| stack.project()).flatten()
        && let Some(dead) = expired(h, &old)
    {
        let _ = event.item.set_stack(h, Some(dead));
    }
}

pub fn step(q: &Quest, key: &str) -> u32 {
    q.steps.get(key).copied().unwrap_or_else(|| {
        // A legacy quest saved before the redesign had one numerical step.
        if q.scroll.is_none()
            && q.steps.is_empty()
            && definition(&q.kind)
                .is_some_and(|def| matches!(def.goals, [Goal::Action(action, _)] if *action == key))
        {
            q.progress
        } else {
            0
        }
    })
}

pub fn token(q: &mut Quest, category: &str, value: &str, limit: usize) -> bool {
    let entries = q.seen.entry(category.into()).or_default();
    if entries.len() >= limit || entries.iter().any(|existing| existing == value) {
        return false;
    }
    entries.push(value.into());
    true
}

pub fn increment(q: &mut Quest, action: &str, amount: u32, unique: Option<&str>) -> bool {
    let Some(required) = definition(&q.kind).and_then(|d| {
        d.goals.iter().find_map(|goal| match goal {
            Goal::Action(key, required) if *key == action => Some(*required),
            _ => None,
        })
    }) else {
        return false;
    };
    let old = step(q, action);
    if old >= required
        || amount == 0
        || unique.is_some_and(|key| !token(q, action, key, required as usize))
    {
        return false;
    }
    q.steps
        .insert(action.into(), old.saturating_add(amount).min(required));
    true
}

pub fn event(h: &mut dyn ServerHost, player: PlayerRef, action: &str, amount: u32) {
    let action = match action {
        "coal" => "mine_coal",
        "zombies" => "legacy_zombie",
        "bread" => "craft:minecraft:bread",
        other => other,
    };
    update(h, player, |_, q| increment(q, action, amount, None));
}

fn matching_delivery(h: &dyn Host, q: &Quest, item: &str, stack: &ItemStack) -> bool {
    let actual = stack.item().id(h).owned_id();
    match item {
        "quest:any_bed" => actual.starts_with("minecraft:") && actual.ends_with("_bed"),
        "quest:book" => {
            actual == "minecraft:written_book"
                && q.facts
                    .get("signed_book")
                    .is_some_and(|book| tracking::book_stamp(stack).as_ref() == Some(book))
        }
        "quest:sherd" => q.facts.get("sherd").is_some_and(|sherd| sherd == &actual),
        _ => actual == item,
    }
}

fn delivery_count(h: &dyn Host, player: PlayerRef, q: &Quest, item: &str) -> u32 {
    player
        .inventory_slots(h)
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, stack)| matching_delivery(h, q, item, stack))
        .map(|(_, stack)| stack.count())
        .sum()
}

fn refresh(h: &dyn ServerHost, player: PlayerRef, quest: &mut Quest) {
    let Some(def) = definition(&quest.kind) else {
        quest.ready = false;
        return;
    };
    let mut progress = 0;
    for goal in def.goals {
        progress += match goal {
            Goal::Action(key, n) => if quest.admin_complete { *n } else { step(quest, key).min(*n) },
            Goal::Possession(item, n) => {
                let key = format!("possess:{item}");
                let held = delivery_count(h, player, quest, item).min(*n);
                let completed = if quest.admin_complete { *n } else { step(quest, &key).max(held) };
                quest.steps.insert(key, completed);
                completed
            }
            Goal::Delivery(item, n) => {
                let held = delivery_count(h, player, quest, item).min(*n);
                quest.steps.insert(format!("delivery:{item}"), held);
                held
            }
        };
    }
    quest.progress = progress;
    quest.ready = progress == target(&quest.kind);
}

fn progress_cue(quest: &Quest, before: &BTreeMap<String, u32>) -> Option<QuestCue> {
    if quest.ready {
        return Some(QuestCue::Complete);
    }
    let def = definition(&quest.kind)?;
    let mut unfinished = 0;
    let mut advanced = false;
    for goal in def.goals {
        let (key, target) = match goal {
            Goal::Action(key, target) => (std::borrow::Cow::Borrowed(*key), target),
            Goal::Possession(item, target) => (format!("possess:{item}").into(), target),
            Goal::Delivery(item, target) => (format!("delivery:{item}").into(), target),
        };
        let after = step(quest, &key).min(*target);
        // On a counted single goal, each unit is progress toward that goal.
        // Multi-goal quests keep their quiet final objective.
        unfinished += if def.goals.len() == 1 { *target - after } else { u32::from(after < *target) };
        advanced |= after > before.get(key.as_ref()).copied().unwrap_or(0);
    }
    (unfinished >= 2 && advanced).then_some(QuestCue::Task)
}

fn scroll_appearance(stack: &mut ItemStack, active: bool, ready: bool) {
    let model = if ready {
        "quest_completed"
    } else if active {
        "quest_active"
    } else {
        "quest_unsealed"
    };
    let mut components: Compound = [(
        "minecraft:item_model".into(),
        Tag::String(format!("strangely_charming:{model}").as_str().into()),
    )].into();
    let mut data = custom_data(stack);
    data.remove(&"sc_glint_dye".into());
    data.remove(&"sc_quest_complete".into());
    if ready {
        data.insert("sc_quest_complete".into(), Tag::Byte(1));
    }
    components.insert("minecraft:custom_data".into(), Tag::Compound(data));
    components.insert("minecraft:enchantment_glint_override".into(), Tag::Byte(0));
    let _ = stack.apply_components(&components);
}

fn refresh_scroll(h: &mut dyn ServerHost, player: PlayerRef, quest: &Quest) {
    for (slot, stack) in player.inventory_slots(h).unwrap_or_default() {
        if !matches_quest_scroll(h, &stack, quest) { continue; }
        let mut styled = stack.clone();
        scroll_appearance(&mut styled, true, quest.ready);
        if styled != stack {
            let _ = player.set_inventory_slot(h, slot, Some(styled));
        }
    }
}

fn save_progress(h: &mut dyn ServerHost, player: PlayerRef, data: &p::Research, cue: Option<QuestCue>) {
    if p::save(h, player, data) {
        if let Some(cue) = cue {
            if cue == QuestCue::Complete && let Some(quest) = &data.quest {
                refresh_scroll(h, player, quest);
            }
            queue_cue(player, cue);
        }
        p::sync(h, player, false);
    }
}

pub fn tick(h: &mut dyn ServerHost, tick: u64) {
    if !crate::config::game().loremaster_quests {
        return;
    }
    if tick % 10 == 0 {
        tracking::tick(h, tick);
        for player in h.players().server_players() {
            cleanup_carried(h, player);
            restore_death(h, player);
            let Some(mut data) = p::read(h, player) else { continue };
            let Some(quest) = data.quest.as_mut() else { continue };
            let before = quest.steps.clone();
            let previous_progress = quest.progress;
            let was_ready = quest.ready;
            refresh(h, player, quest);
            refresh_scroll(h, player, quest);
            if was_ready != quest.ready || previous_progress != quest.progress || before != quest.steps {
                let cue = carries(h, player, quest).unwrap_or(false)
                    .then(|| progress_cue(quest, &before)).flatten();
                save_progress(h, player, &data, cue);
            }
        }
    }
    for (uuid, cue) in std::mem::take(&mut *CUES.lock().unwrap()) {
        if let Some(player) = h.player(uuid) {
            player.stop_sound(h, Some(TASK_SOUND), Some(SoundSource::Players));
            let sound = match cue {
                QuestCue::Task => TASK_SOUND,
                QuestCue::Complete => {
                    p::msg(h, player, "Quest complete!");
                    COMPLETE_SOUND
                }
            };
            player.play_sound(h, sound, SoundSource::Players, 0.8, 1.0);
        }
    }
}

fn research_reward(kind: &str) -> bool {
    matches!(kind, "insight_books" | "rune_research")
}

fn consume_delivery(
    h: &mut dyn ServerHost,
    player: PlayerRef,
    q: &Quest,
    item: &str,
    mut needed: u32,
) -> bool {
    for (slot, stack) in player.inventory_slots(h).unwrap_or_default() {
        if !matching_delivery(h, q, item, &stack) {
            continue;
        }
        let take = needed.min(stack.count());
        if player
            .set_inventory_slot(h, slot, stack.shrink(take))
            .is_err()
        {
            return false;
        }
        needed -= take;
        if needed == 0 {
            return true;
        }
    }
    false
}

fn stack(h: &dyn Host, item: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(h.item_key(&Identifier::parse(item).ok()?)?, count)
}

fn give_reward(h: &mut dyn ServerHost, player: PlayerRef, reward: &str, count: u32) -> Option<()> {
    if count == 0 {
        return Some(());
    }
    if let Some(kind) = reward
        .strip_prefix("potion/")
        .or_else(|| reward.strip_prefix("splash/"))
    {
        let item = if reward.starts_with("splash/") {
            "minecraft:splash_potion"
        } else {
            "minecraft:potion"
        };
        let mut potion = stack(h, item, 1)?;
        let contents = [(
            "potion".into(),
            Tag::String(format!("minecraft:{kind}").as_str().into()),
        )]
        .into();
        potion
            .apply_components(
                &[("minecraft:potion_contents".into(), Tag::Compound(contents))].into(),
            )
            .ok()?;
        for _ in 0..count {
            player.give_stack(h, potion.clone()).ok()?.is_none().then_some(())?;
        }
    } else if let Some(book) = reward.strip_prefix("book/") {
        let (enchantment, level) = book.split_once('/')?;
        let mut stack = stack(h, "minecraft:enchanted_book", 1)?;
        let enchantments = [(
            format!("minecraft:{enchantment}").as_str().into(),
            Tag::Int(level.parse().ok()?),
        )]
        .into();
        stack
            .apply_components(
                &[(
                    "minecraft:stored_enchantments".into(),
                    Tag::Compound(enchantments),
                )]
                .into(),
            )
            .ok()?;
        player.give_stack(h, stack).ok()?.is_none().then_some(())?;
    } else {
        let reward = stack(h, reward, count)?;
        player.give_stack(h, reward).ok()?.is_none().then_some(())?;
    }
    Some(())
}

fn trade_rank(item: &str) -> Option<usize> {
    let item = item.strip_prefix(PREFIX)?;
    let old = ["wheat", "bread", "coal", "zombies", "books"];
    if item == "insight_books" {
        return Some(4);
    }
    if let Some(pool) = item.strip_prefix("sealed_") {
        return TRADE_POOLS.iter().position(|p| *p == pool);
    }
    old.iter().position(|p| *p == item)
}

fn new_trade(h: &dyn Host, rank: usize) -> Option<MerchantOffer> {
    Some(MerchantOffer::new(
        ItemCost::new(stack(h, "minecraft:emerald", COSTS[rank])?),
        None,
        stack(h, &sealed_id(TRADE_POOLS[rank]), 1)?,
        12,
        0,
        0.05,
    ))
}

fn ensure_new_rank_offers(h: &mut dyn ServerHost, merchant: MerchantRef, rank: usize) {
    let offers = merchant.offers(h).unwrap_or_default();
    let slots: &[(&str, u32)] = match rank {
        1 => &[

            ("strangely_charming:rune_dust", 2),
        ],
        2 => &[("strangely_charming:return_ruby", 60)],
        _ => &[],
    };
    for &(item, cost) in slots {
        if offers.iter().any(|offer| offer.result.item().id(h).owned_id() == item) {
            continue;
        }
        if let (Some(emeralds), Some(result)) =
            (stack(h, "minecraft:emerald", cost), stack(h, item, 1))
        {
            let _ = merchant.add_offer(
                h,
                MerchantOffer::new(ItemCost::new(emeralds), None, result, 12, 0, 0.05),
            );
        }
    }
}

fn normalize_offers(h: &mut dyn ServerHost, merchant: MerchantRef, overworld: bool, rank: usize) {
    if merchant.offers(h).is_none_or(|offers| offers.is_empty()) && (!overworld || rank == 0) {
        return;
    }
    let mut found = [false; 5];
    let mut runic = None;
    let runic_item = sealed_id("runic");
    let mut remove = Vec::new();
    for (index, mut offer) in merchant
        .offers(h)
        .unwrap_or_default()
        .into_iter()
        .enumerate()
    {
        if offer.result.item().id(h).owned_id() == runic_item {
            if !overworld || rank != 4 {
                remove.push(index as u32);
            } else if let Some((_, kept)) = &mut runic {
                // Preserve a sale even if a save already contains two research offers.
                let kept: &mut MerchantOffer = kept;
                kept.uses = kept.uses.max(offer.uses);
                remove.push(index as u32);
            } else {
                offer.max_uses = 1;
                offer.xp = 0;
                runic = Some((index as u32, offer));
            }
            continue;
        }
        if offer.result.item().id(h).owned_id() == "strangely_charming:enlightenment_emerald" {
            remove.push(index as u32);
            continue;
        }
        if let Some(level) = trade_rank(&offer.result.item().id(h).owned_id()) {
            if !overworld || found[level] || level > rank {
                remove.push(index as u32);
                continue;
            }
            found[level] = true;
            if offer.result.item().id(h).owned_id() != sealed_id(TRADE_POOLS[level]) {
                if let Some(mut replacement) = new_trade(h, level) {
                    replacement.uses = offer.uses;
                    replacement.demand = offer.demand;
                    replacement.special_price_diff = offer.special_price_diff;
                    offer = replacement;
                }
            }
        }
        if offer.xp != 0 || trade_rank(&offer.result.item().id(h).owned_id()).is_some() {
            offer.xp = 0;
            let _ = merchant.set_offer(h, index as u32, offer);
        }
    }
    if let Some((index, offer)) = &runic {
        let _ = merchant.set_offer(h, *index, offer.clone());
    }
    for index in remove.into_iter().rev() {
        let _ = merchant.remove_offer(h, index);
    }
    if overworld {
        for level in 0..=rank {
            let expected = sealed_id(TRADE_POOLS[level]);
            let present = merchant
                .offers(h)
                .unwrap_or_default()
                .iter()
                .any(|offer| offer.result.item().id(h).owned_id() == expected);
            if !present && let Some(offer) = new_trade(h, level) {
                let _ = merchant.add_offer(h, offer);
            }
        }
        if rank == 4 && runic.is_none()
            && let Some(emeralds) = stack(h, "minecraft:emerald", COSTS[4])
            && let Some(result) = stack(h, &runic_item, 1)
        {
            let _ = merchant.add_offer(
                h, MerchantOffer::new(ItemCost::new(emeralds), None, result, 1, 0, 0.05)
            );
        }
        for level in 1..=rank.min(2) {
            ensure_new_rank_offers(h, merchant, level);
        }
    }
}

fn credit(
    h: &mut dyn ServerHost,
    merchant: MerchantRef,
    entity: EntityRef,
    def: &QuestDef,
    overworld: bool,
) {
    let rank = merchant.level(h).unwrap_or(1).clamp(1, 5) as usize - 1;
    if rank >= 4
        || (def.rank as usize <= rank
            && !matches!(
                def.pool,
                "overworld"
                    | "overworld_deep"
                    | "briar_fields"
                    | "moonhollow"
                    | "thunderwaste"
                    | "blighted_city"
                    | "roseveil"
            ))
    {
        return;
    }
    let holder = Holder::Entity(entity.id());
    let count = VILLAGER_CREDIT.get().expect("registered attachment").get(h, holder, |value| *value).unwrap_or(0) + 1;
    if rank == 0 || count >= 2 {
        if merchant.set_level(h, (rank + 2) as i32) {
            let _ = VILLAGER_CREDIT.get().expect("registered attachment").set(h, holder, 0);
            let _ = merchant.set_xp(h, RANK_XP[rank + 1]);
            normalize_offers(h, merchant, overworld, rank + 1);
        }
    } else if VILLAGER_CREDIT.get().expect("registered attachment").set(h, holder, count).is_ok() {
        let progress = (RANK_XP[rank] + RANK_XP[rank + 1]) / 2;
        let _ = merchant.set_xp(h, progress);
    }
}

pub fn interact(
    h: &mut dyn ServerHost,
    player: PlayerRef,
    entity: EntityRef,
    hand: Hand,
    held: Option<&ItemStack>,
) -> bool {
    if !crate::config::game().loremaster_quests {
        return false;
    }
    let Some(merchant) = h
        .merchant(entity)
        .filter(|m| m.profession(h).as_deref() == Some(PROFESSION))
    else {
        return false;
    };
    let overworld = player
        .level(h)
        .is_some_and(|level| level.dimension_id() == OVERWORLD);
    let rank = merchant.level(h).unwrap_or(1).clamp(1, 5) as usize - 1;
    normalize_offers(h, merchant, overworld, rank);
    let credit_count = VILLAGER_CREDIT.get().expect("registered attachment")
        .get(h, Holder::Entity(entity.id()), |value| *value)
        .unwrap_or(0);
    let rank_xp = if credit_count == 1 && rank > 0 && rank < 4 {
        (RANK_XP[rank] + RANK_XP[rank + 1]) / 2
    } else {
        RANK_XP[rank]
    };
    if merchant.xp(h) != Some(rank_xp) {
        let _ = merchant.set_xp(h, rank_xp);
    }
    if player.is_secondary_use_active(h) != Some(true) {
        return !overworld && merchant.offers(h).is_none_or(|offers| offers.is_empty());
    }
    if let Some(held) = held && signed(held).is_some_and(|stamp| stamp.owner != format!("{:032x}", player.uuid())) {
        return handle_signed(h, player, hand, held, false);
    }
    if hand == Hand::Off { return true; }
    let Some(mut data) = p::read(h, player) else { return true };
    let Some(mut quest) = data.quest.take() else {
        if let Some(offer) = data.pending_offer {
            show_offer(h, player, offer);
        } else {
            p::msg(h, player, "Right-click a quest scroll to open an offer.");
        }
        return true;
    };
    refresh(h, player, &mut quest);
    if !quest.ready {
        data.quest = Some(quest.clone());
        if !p::save(h, player, &data) { return true; }
        match carries(h, player, &quest) {
            Some(true) => refuse(h, player),
            Some(false) => replace_missing(h, player, &mut data),
            None => p::msg(h, player, "Close your other inventory to check for the scroll."),
        }
        open_active(h, player);
        return true;
    }
    let Some(def) = definition(&quest.kind) else { return true };
    let glyph = research_reward(&quest.kind).then(|| {
        let choices = (0..26).filter(|&glyph| !p::learned(&data, glyph)).collect::<Vec<_>>();
        (!choices.is_empty()).then(|| choices[random() as usize % choices.len()])
    }).flatten();
    if let Some(glyph) = glyph { p::remember(&mut data, glyph); }
    let compensation = research_reward(&quest.kind) && glyph.is_none();
    let result: Result<(), TransactionError<()>> = h.transaction(|h, tx| {
        let current = p::read(h, player).and_then(|d| d.quest).ok_or(())?;
        if current.serial != quest.serial { return Err(()); }
        refresh(h, player, &mut quest);
        if !quest.ready { return Err(()); }
        for (slot, scroll) in player.inventory_slots(h).ok_or(())? {
            if claim_scroll(h, player, &scroll, &quest) {
                player.set_inventory_slot(h, slot, None).map_err(|_| ())?;
            }
        }
        if let Some(menu) = player.container_menu(h)
            && let Some(Some(scroll)) = menu.carried(h)
            && claim_scroll(h, player, &scroll, &quest)
            && menu.cursor().extract(h, tx, &ItemResource::of(&scroll), scroll.count()) != Ok(scroll.count())
        {
            return Err(());
        }
        for goal in def.goals {
            if let Goal::Delivery(item, amount) = goal
                && !consume_delivery(h, player, &quest, item, *amount)
            {
                return Err(());
            }
        }
        for (item, count) in def.rewards {
            give_reward(h, player, item, *count).ok_or(())?;
        }
        if outerlands_bonus(def) {
            let level = player.level(h).ok_or(())?;
            let origin = player.entity().position(h).ok_or(())?;
            let drops = level.roll_loot(h, crate::treasure::MINESHAFT, origin, None, Some(player.entity()))
                .ok().flatten().ok_or(())?;
            for stack in drops {
                if player.give_stack(h, stack).map_err(|_| ())?.is_some() {
                    return Err(());
                }
            }
        }
        if !p::write_player(h, player, &data) { return Err(()); }
        let points = quest_xp(def) + if compensation { GLYPH_COMPENSATION_XP } else { 0 };
        let command = format!("experience add @s {points} points");
        if !player.entity().run_command(h, &command, PermissionLevel::Gamemasters, true) {
            return Err(());
        }
        Ok(())
    });
    if result.is_err() {
        p::msg(h, player, "Could not complete this reward. Your quest and items were kept.");
        return true;
    }
    p::publish(h, player, &data);
    cleanup_carried(h, player);
    if glyph.is_some() {
        p::msg(h, player, "The Loremaster taught you a new rune!");
    } else if compensation {
        p::msg(h, player, "You already know all the glyphs! You’ve been compensated with extra experience points instead.");
    }

    credit(h, merchant, entity, def, overworld);
    if let Some((amplifier, minutes)) = quest_hero(def)
        && let Some(effect) = h.effect_key("minecraft:hero_of_the_village")
        && let Some(body) = h.living(player.entity())
    {
        body.add_effect(
            h,
            &ActiveEffect::new(
                effect,
                minutes * 1200,
                amplifier,
                false,
                true,
                true,
            ),
        );
    }
    reject(player.uuid());
    p::sync(h, player, false);
    true
}

pub fn extend_loot(e: &mut LootTableLoadEvent<'_>) {
    let id = e.id;
    let pool = match id.strip_prefix("minecraft:chests/") {
        Some("end_city_treasure") => Some(("end", 0.08)),
        Some(path) if path == "nether_bridge" || path.starts_with("bastion_") => {
            Some(("nether", 0.08))
        }
        Some(path)
            if path.starts_with("village/")
                || path == "abandoned_mineshaft"
                || path.starts_with("shipwreck_")
                || matches!(path, "ruined_portal" | "desert_pyramid" | "jungle_temple") =>
        {
            Some(("overworld", 0.08))
        }
        Some(path)
            if path.starts_with("stronghold_")
                || path.starts_with("trial_chambers/")
                || matches!(path, "ancient_city" | "woodland_mansion") =>
        {
            Some(("overworld_deep", 0.08))
        }
        _ => None,
    };
    if let Some((group, chance)) = pool {
        let mut roll = e.table.clone();
        let Some(table) = roll.as_object_mut() else {
            return;
        };
        table.clear();
        let mut item = roll.clone();
        item["type"] = "minecraft:item".into();
        item["name"] = sealed_id(group).into();
        let mut condition = roll.clone();
        condition["type"] = "minecraft:random_chance".into();
        condition["chance"] = chance.into();
        roll["rolls"] = 1.into();
        roll["condition"] = condition;
        roll["entries"] = vec![item].into();
        if let Some(pools) = e.table["pools"].as_array_mut() {
            pools.push(roll);
        }
    }
}

pub fn outerlands_scroll(biome: usize, roll: u64) -> Option<ItemStack> {
    if roll % 100 >= 12 {
        return None;
    }
    OUTER_SCROLLS.get()?.get(biome).copied().map(ItemStack::of)
}

fn replace_cursor(h: &mut dyn ServerHost, menu: MenuRef, old: &ItemStack, new: ItemStack) {
    if menu.carried(h).flatten().as_ref() != Some(old) { return; }
    let place = menu.cursor();
    let _ = h.transaction::<_, ()>(|h, tx| {
        let resource = ItemResource::of(&new);
        if place.exchange(h, tx, &resource, 1) == Ok(1) { Ok(()) } else { Err(()) }
    });
}

fn unix_seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default().as_secs()
}

fn free_main_slot(h: &dyn Host, player: PlayerRef) -> Option<u32> {
    let occupied = player.inventory_slots(h)?;
    (0..36).find(|slot| !occupied.iter().any(|(used, _)| used == slot))
}

fn replace_missing(h: &mut dyn ServerHost, player: PlayerRef, data: &mut p::Research) {
    let Some(quest) = data.quest.as_mut() else { return };
    if quest.overflow.is_some() {
        deliver_replacement(h, player, data);
        return;
    }
    let now = unix_seconds();
    if quest.replace_at > now {
        p::msg(h, player, &format!("A replacement scroll is available in {} seconds.", quest.replace_at - now));
        return;
    }
    let Some(place) = p::place(h, player) else { return };
    let Some(name) = player.name(h).map(str::to_owned) else { return };
    quest.issued_name = Some(name);
    quest.previous_scroll = quest.scroll.replace(issuance());
    quest.overflow = Some(place);
    if p::save(h, player, data) { deliver_replacement(h, player, data); }
}

fn deliver_replacement(h: &mut dyn ServerHost, player: PlayerRef, data: &mut p::Research) {
    let Some(quest) = data.quest.as_ref() else { return };
    let Some(place) = &quest.overflow else { return };
    let Some(level) = h.level(&place.dimension) else { return };
    let [x, y, z] = place.pos;
    if level.chunk_ref(h, [x.div_euclid(16), z.div_euclid(16)]).is_none() { return; }
    let center = [f64::from(x) + 0.5, f64::from(y) + 0.15, f64::from(z) + 0.5];
    let Some(drop_entities) = level.entities_in(h, center.map(|v| v - 2.), center.map(|v| v + 2.)) else { return };
    let drop = drop_entities.into_iter().filter_map(|entity| h.item_entity(entity)).find(|drop| {
        drop.with_stack(h, |stack| stack.project()).flatten().is_some_and(|stack| belongs(h, player, &stack, quest))
    });
    let slot = free_main_slot(h, player);
    let item = quest.scroll_item.clone().unwrap_or_else(|| {
        let pool = definition(&quest.kind).map_or("novice", |def| def.pool);
        sealed_id(if pool.is_empty() { "novice" } else { pool })
    });
    let Some(mut copy) = stack(h, &item, 1).or_else(|| stack(h, &sealed_id("novice"), 1)) else { return };
    if sign(&mut copy, player, quest).is_none() { return; }
    let Some(already_carried) = carries(h, player, quest) else { return };
    if let Some(drop) = drop {
        if drop.target(h) != Some(player.uuid()) && !drop.set_target(h, Some(player.uuid())) {
            return;
        }
    } else if !already_carried && slot.is_none() {
        let Ok(Some(entity)) = level.spawn_item_with_motion(h, center[0], center[1], center[2], copy.clone(), [0.; 3], 0) else { return };
        if !h.item_entity(entity).is_some_and(|drop| drop.set_target(h, Some(player.uuid()))) {
            let _ = entity.remove(h, RemovalReason::Discarded);
            return;
        }
    }
    let saved = data.quest.as_mut().unwrap();
    saved.previous_scroll = None;
    saved.overflow = None;
    saved.replace_at = unix_seconds().saturating_add(REISSUE_SECONDS);
    let result: Result<(), TransactionError<()>> = h.transaction(|h, _| {
        if !already_carried && drop.is_none() && let Some(slot) = slot {
            player.set_inventory_slot(h, slot, Some(copy)).map_err(|_| ())?;
        }
        p::write_player(h, player, data).then_some(()).ok_or(())
    });
    if result.is_ok() {
        p::publish(h, player, data);
        p::msg(h, player, "It looks like you lost your scroll! Here, have another!");
    }
}

#[derive(mod_serde::Serialize, mod_serde::Deserialize)]
#[serde(crate = "mod_serde")]
struct DeathReturn {
    token: String,
    item: Vec<u8>,
}

fn death_file(h: &dyn ServerHost, player: PlayerRef) -> Option<std::path::PathBuf> {
    Some(h.world_dir()?.join("strangely_charming/quest-scroll-return")
        .join(format!("{:032x}.json", player.uuid())))
}

pub fn capture_death(h: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) {
    if event.cancelled { return; }
    let Some(player) = event.player.and_then(|uuid| h.player(uuid)) else { return };
    let Some(quest) = p::read(h, player).and_then(|data| data.quest) else { return };
    let Some(index) = event.drops.iter().position(|drop| belongs(h, player, &drop.stack, &quest)) else { return };
    let Some(encoded) = event.drops[index].stack.to_nbt(h) else { return };
    let Ok(item) = Vec::<u8>::try_from(&Tag::Compound(encoded)) else { return };
    let Some(path) = death_file(h, player) else { return };
    let saved = DeathReturn { token: issuance(), item };
    let store = || -> std::io::Result<()> {
        use std::io::Write;
        std::fs::create_dir_all(path.parent().unwrap())?;
        let temp = path.with_extension("tmp");
        let mut file = std::fs::File::create(&temp)?;
        mod_json::to_writer(&mut file, &saved)?;
        file.flush()?;
        file.sync_all()?;
        std::fs::rename(temp, path)?;
        Ok(())
    };
    // Dead players cannot write persistent data. Escrow the exact stack before other collectors.
    if store().is_ok() { event.drops.remove(index); }
}

pub fn restore_death(h: &mut dyn ServerHost, player: PlayerRef) {
    let Some(path) = death_file(h, player) else { return };
    let Some(saved) = std::fs::read(path).ok().and_then(|bytes| mod_json::from_slice::<DeathReturn>(&bytes).ok()) else { return };
    let Some(mut data) = p::read(h, player) else { return };
    let Some(quest) = data.quest.as_mut() else { return };
    if quest.death_returned.as_ref() == Some(&saved.token) { return; }
    let Ok(tag) = Tag::try_from(saved.item) else { return };
    let Tag::Compound(encoded) = tag else { return };
    let Some(stack) = ItemStack::from_nbt(h, &encoded) else { return };
    if !belongs(h, player, &stack, quest) { return; }
    let Some(carried) = carries(h, player, quest) else { return };
    quest.death_returned = Some(saved.token);
    let result: Result<(), TransactionError<()>> = h.transaction(|h, _| {
        if !carried {
            let slot = free_main_slot(h, player).ok_or(())?;
            player.set_inventory_slot(h, slot, Some(stack)).map_err(|_| ())?;
        }
        p::write_player(h, player, &data).then_some(()).ok_or(())
    });
    if result.is_ok() { p::publish(h, player, &data); }
}

pub fn tracked_quest(h: &dyn ServerHost, player: PlayerRef) -> Option<Quest> {
    p::read(h, player)?.quest
}

use crate::dev_compat::{OwnedResourceId as _, OwnedInventory as _, EntitySnapshot as _};

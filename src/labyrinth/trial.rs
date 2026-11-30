//! Server-owned arrival, fixture initialization and trial rewards.
use super::{
    build::{self, CLEARED, DOOR, ENTRY, EXIT, Fixture, Kind, LADDER, SEAL},
    layout::{self, Basin, FLOORS, GATE_X, LADDER_X, Pos},
};
use crate::{LEVEL, legendary, progression, regions};
use mod_api::*;
use mod_serde::Deserialize;
use std::{
    collections::BTreeMap,
    sync::{Arc, LazyLock, Mutex, OnceLock},
};

const RESIDENT: &str = "sc_misty_labyrinth";
const BOSS: &str = "sc_misty_guardian";
static SUMMONS: std::sync::OnceLock<AttachmentKey<i32>> = std::sync::OnceLock::new();
fn register_summons(r: &mut dyn Registrar) -> AttachmentKey<i32> {
    r.register_attachment_type(AttachmentDescriptor::new("strangely_charming:labyrinth_summons", || 0).serialize(AttachmentCodec {
        encode: |v| Ok([("seen".into(), Tag::Int(*v))].into()),
        decode: |v| {
            Ok(i32::from(matches!(
                v.get(&"seen".into()),
                Some(Tag::Int(1))
            )))
        },
    })).expect("register strangely_charming:labyrinth_summons")
}
static JOURNEY: OnceLock<AttachmentKey<i32>> = OnceLock::new();
fn register_journey(r: &mut dyn Registrar) -> AttachmentKey<i32> {
    r.register_attachment_type(AttachmentDescriptor::new("strangely_charming:labyrinth_journey", || 0)
        .serialize(AttachmentCodec {
            encode: |stage| Ok([("stage".into(), Tag::Int(*stage))].into()),
            decode: |value| Ok(match value.get(&"stage".into()) {
                Some(Tag::Int(n)) => (*n).clamp(0, 5),
                _ => 0,
            }),
        }).copy_on_death()).expect("register labyrinth journey")
}
static TICKET: OnceLock<TicketController> = OnceLock::new();
static PENDING: LazyLock<Mutex<BTreeMap<u128, Arrival>>> = LazyLock::new(Mutex::default);
struct Arrival {
    site: Arc<Basin>,
    started: u64,
}
static CLOCK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn register(r: &mut dyn Registrar) {
    SUMMONS.get_or_init(|| register_summons(r));
    JOURNEY.get_or_init(|| register_journey(r));
    TICKET.get_or_init(|| r.register_ticket_controller("misty_labyrinth", Some(std::sync::Arc::new(crate::dev_compat::clear_travel_tickets))));
}

pub fn reset() {
    PENDING.lock().unwrap().clear();
}
fn ticket(h: &mut dyn ServerHost, owner: u128, pos: Pos, on: bool) {
    let (Some(level), Some(controller)) = (h.level(LEVEL), TICKET.get().copied()) else {
        return;
    };
    // Adjacent chunks include the antechamber floor and the first iron door.
    let cx = pos[0].div_euclid(16);
    let cz = pos[2].div_euclid(16);
    for x in cx - 1..=cx + 1 {
        for z in cz - 1..=cz + 1 {
            if let Some(chunk) = level.chunk_ref(h, [x, z]) {
                chunk.set_mod_forced(h, controller, TicketOwner::Entity(owner), on, false);
            }
        }
    }
}
pub fn disconnected(h: &mut dyn ServerHost, uuid: u128) {
    if let Some(a) = PENDING.lock().unwrap().remove(&uuid) {
        ticket(h, uuid, a.site.arrival(), false);
        let _ = SUMMONS.get().expect("registered attachment").remove(h, Holder::Player(uuid));
    }
}
pub fn enter(h: &mut dyn ServerHost, player: PlayerRef, at_peak: bool) {
    let holder = Holder::Player(player.uuid());
    if !at_peak {
        if SUMMONS.get().expect("registered attachment").get(h, holder, |value| *value) == Ok(1) {
            let _ = SUMMONS.get().expect("registered attachment").remove(h, holder);
        }
        return;
    }
    if SUMMONS.get().expect("registered attachment").get(h, holder, |value| *value) == Ok(1)
        || PENDING.lock().unwrap().contains_key(&player.uuid())
    {
        return;
    }
    let (Some(level), Some([x, y, z])) = (player.level(h), player.entity().block_position(h))
    else {
        return;
    };
    if level.dimension_id() == super::gallery::LEVEL {
        return;
    }
    let Some(seed) = level.seed(h) else { return };
    let here = (level.dimension_id() == LEVEL)
        .then(|| layout::at(seed, x, z))
        .flatten();
    if here.as_ref().is_some_and(|s| y < s.roof) {
        // A long soak in an underground bath cannot restart the quest.
        let _ = SUMMONS.get().expect("registered attachment").set(h, holder, 1);
        return;
    }
    if h.level(LEVEL).is_none() {
        h.commands()
            .run_command(&format!("execute in {LEVEL} run forceload query"));
    }
    let Some(world_seed) = h.level(LEVEL).and_then(|l| l.seed(h)) else {
        return;
    };
    let Some(site) = here.or_else(|| {
        let [x, z] = regions::preview(world_seed, 4, x, z);
        layout::at(world_seed, x, z)
    }) else {
        return;
    };
    let _ = SUMMONS.get().expect("registered attachment").set(h, holder, 1);
    ticket(h, player.uuid(), site.arrival(), true);
    PENDING.lock().unwrap().insert(
        player.uuid(),
        Arrival {
            site,
            started: CLOCK.load(std::sync::atomic::Ordering::Relaxed),
        },
    );
}

fn id(h: &dyn ServerHost, level: LevelRef, pos: Pos) -> Option<String> {
    level.block(h, pos).map(|v| v.id(h).owned_id())
}
fn has(h: &dyn ServerHost, level: LevelRef, pos: Pos, expect: &str) -> bool {
    id(h, level, pos).as_deref() == Some(expect)
}
fn put(h: &mut dyn ServerHost, level: LevelRef, pos: Pos, key: &str) -> bool {
    h.block_state_id(key).is_some_and(|s| {
        level
            .set_block(h, pos, s, BlockUpdateFlags::CLIENTS)
            .is_ok()
    })
}
fn command(h: &mut dyn ServerHost, line: &str) -> bool {
    h.commands()
        .run_command(&format!("execute in {LEVEL} run {line}"))
}
fn arrivals(h: &mut dyn ServerHost, t: u64, level: LevelRef) {
    let mut state = PENDING.lock().unwrap();
    state.retain(|&owner, a| {
        let at = a.site.arrival();
        let finish = |h: &mut dyn ServerHost| {
            ticket(h, owner, at, false);
            false
        };
        let Some(player) = h.player(owner) else {
            return finish(h);
        };
        let exists = id(h, level, [at[0], at[1] - 1, at[2]]);
        if exists.is_none() && t.saturating_sub(a.started) < 1200 {
            return true;
        }
        if exists.as_deref() != Some(ENTRY)
            || !has(h, level, at, "minecraft:air")
            || !has(h, level, [at[0], at[1] + 1, at[2]], "minecraft:air")
        {
            progression::msg(
                h,
                player,
                "The mist cannot find an intact Labyrinth entrance here.",
            );
            return finish(h);
        }
        let target = [at[0] as f64 + 0.5, at[1] as f64, at[2] as f64 + 0.5];
        if player.level(h).is_some_and(|l| l.dimension_id() == LEVEL) {
            if !player.entity().teleport_to(h, target, Some([-90.0, 0.0])) {
                return true;
            }
        } else if !player
            .entity()
            .teleport_to_level(h, LEVEL, target, Some([-90.0, 0.0]))
        {
            return true;
        }
        finish(h)
    });
}

struct Guardian {
    mob: &'static str,
    name: &'static str,
    health: i32,
    scale: f32,
}
const GUARDIANS: [Guardian; FLOORS] = [
    Guardian {
        mob: "skeleton",
        name: "Ivara, the Thorn Archer",
        health: 200,
        scale: 1.25,
    },
    Guardian {
        mob: "drowned",
        name: "Ossa, Keeper of the Drowned Bell",
        health: 200,
        scale: 1.35,
    },
    Guardian {
        mob: "piglin_brute",
        name: "Varka, the Furnace Warden",
        health: 500,
        scale: 1.45,
    },
    Guardian {
        mob: "vindicator",
        name: "Ravel, the Hollow Regent",
        health: 240,
        scale: 1.55,
    },
];
const ARCHERS: [(&str, &str); FLOORS] = [
    ("skeleton", "Thornwatch Archer"),
    ("drowned", "Bellwater Harpooner"),
    ("skeleton", "Cinderbolt Watch"),
    ("stray", "Pale Court Archer"),
];
const PACKS: [[(&str, &str); 3]; FLOORS] = [
    [
        ("zombie", "Cloister Groundskeeper"),
        ("spider", "Treillage Weaver"),
        ("skeleton", "Petalbound Sentry"),
    ],
    [
        ("drowned", "Drowned Bellringer"),
        ("husk", "Siltbound Pilgrim"),
        ("cave_spider", "Ossuary Widow"),
    ],
    [
        ("magma_cube", "Walking Clinker"),
        ("piglin_brute", "Furnace Stoker"),
        ("husk", "Kiln Husk"),
    ],
    [
        ("vindicator", "The Regent's Bailiff"),
        ("wither_skeleton", "Hollow Court Duelist"),
        ("witch", "Widow of the Court"),
    ],
];

#[derive(Deserialize)]
#[serde(crate = "mod_serde")]
struct Relic {
    item: String,
    noun: String,
    enchants: BTreeMap<String, u8>,
    owners: Vec<String>,
    epithets: Vec<String>,
    boss: usize,
}
static RELICS: LazyLock<Vec<Relic>> = LazyLock::new(|| {
    crate::labyrinth_names::JSONL
        .lines()
        .filter(|s| !s.is_empty())
        .map(|s| mod_json::from_str(s).expect("legendaries.jsonl entry"))
        .collect()
});

fn relic(site: &Basin, floor: usize) -> mod_json::Value {
    let relic = RELICS
        .iter()
        .find(|r| r.boss == floor + 1)
        .expect("boss relic");
    let n = regions::hash(
        site.seed ^ (floor as i64 * 0x84b2),
        site.district[0],
        site.district[1],
    );
    let owner = &relic.owners[n as usize % relic.owners.len()];
    let title = &relic.epithets[(n >> 16) as usize % relic.epithets.len()];
    let mut enchants: BTreeMap<_, _> = relic
        .enchants
        .iter()
        .map(|(id, level)| (format!("minecraft:{id}"), i32::from(*level)))
        .collect();
    if relic.item == "bow" {
        for id in crate::enchantments::ELDRITCH {
            enchants.insert(id.to_owned(), 1);
        }
    }
    if let Some((id, level)) = legendary::bonus(&relic.item, n.rotate_left(23)) {
        enchants.insert(id.to_owned(), level);
    }
    mod_json::json!({
        "id": format!("minecraft:{}", relic.item),
        "count": 1,
        "components": {
            "minecraft:custom_name": {"text": format!("{owner}'s {} of {title}", relic.noun), "color": "#f2a9ff", "italic": false},
            "minecraft:rarity": "epic",
            "minecraft:custom_data": {"sc_legendary": true},
            "minecraft:enchantments": enchants,
            "minecraft:damage_resistant": {"types": "#strangely_charming:legendary_item_damage"},
        }
    })
}

fn named(mob: &str, name: &str) -> String {
    format!(
        r#"id:"minecraft:{mob}",CustomName:{{text:{}}},Tags:["{RESIDENT}"]"#,
        mod_json::json!(name)
    )
}
fn fixture(h: &mut dyn ServerHost, level: LevelRef, site: &Basin, floor: usize, f: Fixture) {
    if !has(h, level, f.at, SEAL) {
        return;
    }
    let [x, y, z] = f.at;
    let n = regions::hash(site.seed ^ y as i64, x, z);
    let build = match f.kind {
        Kind::Trial => {
            let boss = &GUARDIANS[floor];
            let name = mod_json::json!(boss.name);
            let hp = boss.health;
            let scale = boss.scale;
            let mob = boss.mob;
            let gear = relic(site, floor);
            let data = format!(
                r##"{{id:"minecraft:{mob}",CustomName:{{text:{name},color:"#f2a9ff"}},CustomNameVisible:1b,Tags:["{RESIDENT}","{BOSS}"],Health:{hp}f,attributes:[{{id:"minecraft:max_health",base:{hp}d}},{{id:"minecraft:scale",base:{scale}d}}],equipment:{{mainhand:{gear}}},drop_chances:{{mainhand:0.0f}},PersistenceRequired:1b,CanPickUpLoot:0b,IsImmuneToZombification:1b}}"##
            );
            let cfg = r#"{spawn_range:4,total_mobs:1.0f,simultaneous_mobs:1.0f,total_mobs_added_per_player:0.0f,simultaneous_mobs_added_per_player:0.0f,ticks_between_spawn:20,loot_tables_to_eject:[{data:"strangely_charming:chests/misty_trial_reward",weight:1}]}"#;
            format!(
                r#"minecraft:trial_spawner{{required_player_range:12,target_cooldown_length:2147483647,normal_config:{cfg},ominous_config:{cfg},spawn_data:{{entity:{data}}}}}"#
            )
        }
        Kind::Rest | Kind::Supplies | Kind::Treasure => {
            let table = match f.kind {
                Kind::Rest | Kind::Supplies => "supplies",
                _ => "treasure",
            };
            let seed = n as i64;
            format!(
                r#"minecraft:chest{{LootTable:"strangely_charming:chests/misty_{table}",LootTableSeed:{seed}L}}"#
            )
        }
        Kind::ReturnSign => {
            let rotation = if Basin::sign(floor) > 0 { 4 } else { 12 };
            let messages = r#"{messages:[{text:"Roseveil"},{text:"Right-click the"},{text:"gold seal"},{text:"to return"}],has_glowing_text:1b}"#;
            format!(
                "minecraft:dark_oak_sign[rotation={rotation}]{{front_text:{messages},back_text:{messages}}}"
            )
        }
        Kind::Nest | Kind::Archer | Kind::Magma => {
            let (mob, name) = match f.kind {
                Kind::Archer => ARCHERS[floor],
                Kind::Magma => PACKS[2][0],
                _ => PACKS[floor][n as usize % 3],
            };
            let mut data = named(mob, name);
            let hand = match (f.kind, mob) {
                (Kind::Archer, "drowned") => Some("trident"),
                (_, "skeleton" | "stray") => Some("bow"),
                (_, "piglin_brute") => Some("golden_axe"),
                (_, "vindicator") => Some("iron_axe"),
                (_, "wither_skeleton") => Some("stone_sword"),
                _ => None,
            };
            if let Some(hand) = hand {
                data.push_str(&format!(r#",equipment:{{mainhand:{{id:"minecraft:{hand}",count:1}}}},drop_chances:{{mainhand:0.0f}}"#));
            }
            if mob == "piglin_brute" {
                data.push_str(",IsImmuneToZombification:1b");
            }
            if mob == "magma_cube" {
                data.push_str(",Size:2");
            }
            let delay = 300 - floor * 40;
            let range = if f.kind == Kind::Archer { 2 } else { 4 };
            let count = if f.kind == Kind::Archer {
                1
            } else {
                2 + floor / 2
            };
            let max = if level.dimension_id() == super::gallery::LEVEL {
                0
            } else {
                4 + floor * 2
            };
            let max_delay = delay + 180;
            format!(
                r#"minecraft:spawner{{Delay:80s,MinSpawnDelay:{delay}s,MaxSpawnDelay:{max_delay}s,SpawnCount:{count}s,MaxNearbyEntities:{max}s,RequiredPlayerRange:15s,SpawnRange:{range}s,SpawnData:{{entity:{{{data}}},custom_spawn_rules:{{block_light_limit:{{min_inclusive:0,max_inclusive:15}},sky_light_limit:{{min_inclusive:0,max_inclusive:15}}}}}}}}"#
            )
        }
    };
    h.commands().run_command(&format!(
        "execute in {} run setblock {x} {y} {z} {build}",
        level.dimension_id()
    ));
}

pub fn gallery_fixture(
    h: &mut dyn ServerHost,
    level: LevelRef,
    seed: i64,
    floor: usize,
    f: Fixture,
) {
    if !has(h, level, f.at, SEAL) {
        return;
    }
    let [x, z] = regions::preview(seed, 4, 0, 0);
    if let Some(site) = layout::at(seed, x, z) {
        fixture(h, level, &site, floor, f);
    }
}

fn floor_at(site: &Basin, y: i32) -> Option<usize> {
    (0..FLOORS).find(|&f| (site.slab(f)..site.ceiling(f) + 1).contains(&y))
}
fn basement(h: &dyn ServerHost, level: LevelRef, [x, y, z]: Pos) -> Option<(Arc<Basin>, usize)> {
    if level.dimension_id() != LEVEL {
        return None;
    }
    let site = layout::at(level.seed(h)?, x, z)?;
    let floor = floor_at(&site, y)?;
    // Only apply legacy protections to masonry already generated in an older save.
    if !has(h, level, [x, site.roof, z], "minecraft:deepslate_bricks")
        && !has(h, level, [x, site.roof, z], "minecraft:bedrock")
    {
        return None;
    }
    Some((site, floor))
}
pub fn contains_ruin(h: &dyn ServerHost, level: LevelRef, at: Pos) -> bool {
    basement(h, level, at).is_some_and(|(site, _)| {
        level.block(h, [at[0], site.roof, at[2]])
            .is_some_and(|block| block.id(h).owned_id() == "minecraft:bedrock")
    })
}

pub fn allowed(h: &dyn ServerHost, entity: EntityRef) -> bool {
    let Some(tags) = entity.tags(h) else {
        return false;
    };
    tags.contains(RESIDENT)
        && entity
            .level(h)
            .zip(entity.block_position(h))
            .is_some_and(|(l, at)| basement(h, l, at).is_some())
}
fn boss_at(h: &dyn ServerHost, e: EntityRef) -> Option<(LevelRef, Arc<Basin>, usize)> {
    if !e.tags(h)?.contains(BOSS) {
        return None;
    }
    let l = e.level(h)?;
    let (site, floor) = basement(h, l, e.block_position(h)?)?;
    let kind = e.kind(h)?.id(h).owned_id();
    if kind != format!("minecraft:{}", GUARDIANS[floor].mob) {
        return None;
    }
    Some((l, site, floor))
}
fn flag(site: &Basin, floor: usize) -> Pos {
    let [x, y, z] = site.boss(floor);
    [x, y - 3, z]
}
pub fn challenge_cleared(h: &mut dyn ServerHost, e: &LivingDeathPostEvent<'_>) {
    if let Some((l, site, floor)) = h.entity(e.entity).and_then(|e| boss_at(h, e)) {
        put(h, l, flag(&site, floor), CLEARED);
    }
}
pub fn drops(h: &mut dyn ServerHost, e: &mut LivingDropsEvent<'_>) {
    if let Some(victim) = h.entity(e.entity) {
        if let Some((l, site, floor)) = boss_at(h, victim) {
            if !has(h, l, flag(&site, floor), CLEARED)
                && !e.drops.iter().any(|d| legendary::marked(&d.stack))
            {
                if let Some((stack, at)) = h
                    .living(victim)
                    .and_then(|l| l.hand_item(h, Hand::Main))
                    .zip(victim.position(h))
                    .filter(|(s, _)| legendary::marked(s))
                {
                    e.drops.push(ItemDrop::new(stack, at, [0., 0.22, 0.], 10));
                }
            }
        }
    }
    for drop in e.drops.iter_mut() {
        if legendary::marked(&drop.stack) {
            let [x, y, z] = drop.position.map(|value| value.floor() as i32);
            legendary::upgrade_bow(h, &mut drop.stack);
            legendary::style_existing(&mut drop.stack, 4, regions::hash(i64::from(y), x, z));
            drop.age = ItemDrop::UNLIMITED_LIFETIME;
        }
    }
}
pub fn expires(h: &dyn ServerHost, e: &mut ItemExpireEvent) {
    if e.item.with_stack(h, |view| view.project().is_some_and(|stack| legendary::marked(&stack))).unwrap_or(false) {
        e.extra_life = 32766;
    }
}
fn is_door(id: &str) -> bool {
    id.starts_with(DOOR)
}
fn protected(h: &dyn ServerHost, l: LevelRef, at: Pos, id: &str) -> bool {
    if is_door(id) || matches!(id, SEAL | CLEARED | ENTRY | EXIT | LADDER) {
        return true;
    }
    if !matches!(id, "minecraft:ladder" | "minecraft:trial_spawner") {
        return false;
    }
    let Some((site, f)) = basement(h, l, at) else {
        return false;
    };
    if id == "minecraft:trial_spawner" {
        return at == site.boss(f);
    }
    let [x, z] = site.local(f, at[0], at[2]);
    x.abs() == LADDER_X && z == 0
}
pub fn can_break(h: &dyn ServerHost, l: LevelRef, at: Pos) -> bool {
    id(h, l, at).is_none_or(|s| !protected(h, l, at, &s))
}
pub fn protect_blast(h: &dyn ServerHost, e: &mut ExplosionDetonateEvent<'_>) {
    if e.dimension == LEVEL {
        if let Some(l) = h.level(LEVEL) {
            e.blocks.retain(|&at| can_break(h, l, at));
        }
    }
}
pub fn use_block(h: &mut dyn ServerHost, p: PlayerRef, level: LevelRef, at: Pos) -> bool {
    let Some(s) = id(h, level, at) else {
        return false;
    };
    if s == EXIT {
        return finish(h, p, level, at);
    }
    if is_door(&s) && level.block_property(h, at, "swing").as_deref() != Some("4") {
        progression::msg(h, p, "The Treasure Door is sealed by the guardian's trial.");
        return true;
    }
    false
}
pub fn travel_allowed(h: &dyn ServerHost, e: EntityRef, to: [f64; 3], random: bool) -> bool {
    let Some((level, from)) = e.level(h).zip(e.block_position(h)) else {
        return true;
    };
    let (a, b) = (
        basement(h, level, from),
        basement(h, level, to.map(|v| v.floor() as i32)),
    );
    if random && a.is_some() {
        // Chorus fruit chooses its actual floor after its teleport hook.
        return false;
    }
    match (a, b) {
        (None, None) => true,
        (Some((a, fa)), Some((b, fb))) if a.district == b.district && fa == fb => {
            let [x, y, z] = to.map(|v| v.floor() as i32);
            b.vault(fb, x, y, z) == a.vault(fa, from[0], from[1], from[2])
        }
        _ => false,
    }
}

#[derive(Default)]
struct GateTraffic {
    approach: bool,
    passage: bool,
    inside: bool,
}

fn swing(h: &mut dyn ServerHost, l: LevelRef, site: &Basin, f: usize, traffic: GateTraffic) {
    let close = traffic.inside && !traffic.passage;
    let open = traffic.approach && !traffic.inside;
    if !close && !open {
        return;
    }
    if !has(h, l, flag(site, f), CLEARED) {
        return;
    }
    let Some(stages) = build::door_cells(site, f)
        .map(|(at, block)| {
            let stage = l.block_property(h, at, "swing")?.parse::<u8>().ok()?;
            Some((at, block, stage))
        })
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    let stage = if open {
        stages.iter().map(|v| v.2).min().unwrap_or(4)
    } else {
        stages.iter().map(|v| v.2).max().unwrap_or(0)
    };
    if (open && stage == 4) || (close && stage == 0) {
        return;
    }
    if open && stage == 0 {
        let boss = site.boss(f);
        let done = l
            .block_property(h, boss, "trial_spawner_state")
            .is_some_and(|v| {
                matches!(
                    v,
                    "waiting_for_reward_ejection" | "ejecting_reward" | "cooldown"
                )
            });
        if !done {
            return;
        }
    }
    if (open && stage == 0) || (close && stage == 4) {
        let [x, y, z] = site.gate(f);
        let sound = if open { "open" } else { "close" };
        command(
            h,
            &format!("playsound minecraft:block.iron_door.{sound} block @a {x} {y} {z} 1 0.65"),
        );
    }
    let next = if open { stage + 1 } else { stage - 1 };
    for (at, block, _) in stages {
        put(
            h,
            l,
            at,
            &format!("{block}[facing={},swing={next}]", build::facing(f)),
        );
    }
}
fn grant(h: &mut dyn ServerHost, player: PlayerRef, index: usize) {
    let holder = Holder::Player(player.uuid());
    let prior = JOURNEY.get().expect("registered attachment").get(h, holder, |value| *value).unwrap_or(0);
    if prior > index as i32 {
        return;
    }
    if let Some(name) = player.name(h).map(str::to_owned) {
        h.commands().run_command(&format!(
            "advancement grant {name} only strangely_charming:misty_labyrinth/{index}"
        ));
    }
    let _ = JOURNEY.get().expect("registered attachment").set(h, holder, (index + 1) as i32);
    if index < FLOORS {
        progression::msg(
            h,
            player,
            &format!("Misty Labyrinth — {}", layout::NAMES[index]),
        );
    } else {
        progression::msg(
            h,
            player,
            "The mist lifts. You have returned from the Hollow Crown.",
        );
    }
}
fn finish(h: &mut dyn ServerHost, p: PlayerRef, l: LevelRef, at: Pos) -> bool {
    let Some((site, f)) = basement(h, l, at) else {
        return false;
    };
    if f != FLOORS - 1 || !has(h, l, flag(&site, f), CLEARED) {
        return true;
    }
    let [x, _, z] = at;
    let ground = crate::world::ground(site.seed, x, z);
    for y in (ground - 2..ground + 22).rev() {
        if has(h, l, [x, y, z], "minecraft:air") || has(h, l, [x, y - 1, z], "minecraft:air") {
            continue;
        }
        let y = y + 1;
        if has(h, l, [x, y, z], "minecraft:air")
            && has(h, l, [x, y + 1, z], "minecraft:air")
            && p.entity()
                .teleport_to(h, [x as f64 + 0.5, y as f64, z as f64 + 0.5], None)
        {
            let _ = SUMMONS.get().expect("registered attachment").set(h, Holder::Player(p.uuid()), 1);
            grant(h, p, FLOORS);
            crate::loremaster::tracking::labyrinth_return(h, p);
            return true;
        }
    }
    progression::msg(
        h,
        p,
        "The mist is searching for a clear place to return you.",
    );
    true
}

pub fn tick(h: &mut dyn ServerHost, t: u64) {
    CLOCK.store(t, std::sync::atomic::Ordering::Relaxed);
    if t % 4 != 0 {
        return;
    }
    let Some(l) = h.level(LEVEL) else { return };
    arrivals(h, t, l);
    let mut gates: BTreeMap<_, (Arc<Basin>, GateTraffic)> = BTreeMap::new();
    for p in h.players().server_players() {
        if !p.level(h).is_some_and(|l| l.dimension_id() == LEVEL)
            || p.game_mode(h) == Some(GameMode::Spectator)
        {
            continue;
        }
        let Some(at) = p.entity().block_position(h) else {
            continue;
        };
        let Some((site, floor)) = basement(h, l, at) else {
            continue;
        };
        let [x, z] = site.local(floor, at[0], at[2]);
        if x >= 68 && z.abs() <= 36 {
            let (_, flow) = gates
                .entry((site.district, floor))
                .or_insert_with(|| (site.clone(), GateTraffic::default()));
            flow.approach |= x <= GATE_X;
            flow.passage |= (GATE_X - 1..=GATE_X + 2).contains(&x) && (0..=1).contains(&z);
            flow.inside |= x >= GATE_X + 3 && site.vault(floor, at[0], at[1], at[2]);
        }
        if t % 20 != 0 {
            continue;
        }
        for f in build::fixtures(&site, floor) {
            if (at[0] - f.at[0]).abs().max((at[2] - f.at[2]).abs()) <= 33 {
                fixture(h, l, &site, floor, f);
            }
        }
        if (x + LADDER_X).abs() <= 9 && z.abs() <= 10 && at[1] < site.walk(floor) + 5 {
            grant(h, p, floor);
        }
        if t % 40 == 0 {
            let ante = [x + LADDER_X, z];
            let rooms = &site.plans[floor].rooms;
            let mut baths = Vec::new();
            if ante[0].abs() < 20 && ante[1].abs() < 15 {
                baths.push([-LADDER_X, -5]);
            }
            for (i, r) in rooms.iter().enumerate() {
                let [a, b] = layout::node(i);
                if *r == layout::Room::Refuge && (x - a).abs() < 24 && (z - b).abs() < 24 {
                    baths.push([a, b - 5]);
                }
            }
            for [x, z] in baths {
                let [x, y, z] = site.at(floor, x, site.walk(floor), z);
                command(
                    h,
                    &format!(
                        "particle minecraft:campfire_cosy_smoke {} {y} {} 1.5 0.06 0.6 0.007 4",
                        x as f64 + 0.5,
                        z as f64 + 0.5
                    ),
                );
            }
        }
    }
    for ((_, floor), (site, flow)) in gates {
        swing(h, l, &site, floor, flow);
    }
}

use crate::dev_compat::{OwnedResourceId as _, OwnedEquipment as _};

//! Ritual animation displays and combat trials in the Mob Gallery.
use mod_api::*;
use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
const GALLERY: &str = "strangely_charming:ritual_showcase";
const WORKSHOP_OFFSET: [i32; 3] = [0, -17, -160];
static WORKSHOP: AtomicBool = AtomicBool::new(false);

pub fn configure(h: &dyn ServerHost) {
    WORKSHOP.store(
        h.world_dir()
            .is_some_and(|world| world.join("strangely_charming/testing_workshop").is_file()),
        Ordering::Relaxed,
    );
    *PENDING.lock().unwrap() = None;
    *BOUT.lock().unwrap() = None;
}

pub fn in_workshop() -> bool {
    WORKSHOP.load(Ordering::Relaxed)
}

fn dimension() -> &'static str {
    if in_workshop() {
        "minecraft:overworld"
    } else {
        GALLERY
    }
}

fn offset() -> [i32; 3] {
    if in_workshop() {
        WORKSHOP_OFFSET
    } else {
        [0; 3]
    }
}

fn block(pos: [i32; 3]) -> [i32; 3] {
    let offset = offset();
    std::array::from_fn(|i| pos[i] + offset[i])
}

fn position(pos: [f64; 3]) -> [f64; 3] {
    let offset = offset();
    std::array::from_fn(|i| pos[i] + f64::from(offset[i]))
}
// The Creative Workshop data pack uses these exact fenced-in preview positions.
const LOOT_TABLES: [(&str, usize); 19] = [
    ("overgrown_vault", 0),
    ("castle_treasure", 1),
    ("mine_cache", 2),
    ("sewer_cache", 3),
    ("misty_treasure_1", 4),
    ("buried_chambers", 0),
    ("castle_cache", 1),
    ("kobold_den", 2),
    ("misty_rest_1", 4),
    ("misty_rest_2", 4),
    ("misty_rest_3", 4),
    ("misty_rest_4", 4),
    ("misty_supplies_1", 4),
    ("misty_supplies_2", 4),
    ("misty_supplies_3", 4),
    ("misty_supplies_4", 4),
    ("misty_treasure_2", 4),
    ("misty_treasure_3", 4),
    ("misty_treasure_4", 4),
];
pub fn loot_biome(dimension: &str, pos: [i32; 3], table: &str) -> Option<usize> {
    if !in_workshop() || dimension != "minecraft:overworld" || pos[1] != 48 || pos[2] != 44 {
        return None;
    }
    let index = pos[0].checked_add(130)?;
    let index = usize::try_from(index).ok()?;
    if index % 4 != 0 {
        return None;
    }
    let name = table.strip_prefix("strangely_charming:chests/")?;
    LOOT_TABLES
        .get(index / 4)
        .filter(|(expected, _)| name == *expected)
        .map(|(_, biome)| *biome)
}

pub const NAMES: [&str; 10] = [
    "blood_archivist",
    "bone_caller",
    "ember_acolyte",
    "ritual_guard",
    "ritual_priest",
    "acolyte",
    "blood_shaman",
    "bone_harvester",
    "crawler",
    "cyclops",
];
pub const BOUTS: [&str; 8] = [
    "acolyte",
    "blood_shaman",
    "bone_harvester",
    "cyclops",
    "ritual_guard",
    "ritual_priest",
    "bone_caller",
    "blood_archivist",
];
const BOUT_LIST: &str = "1 Acolyte · 2 Blood Shaman · 3 Bone Harvester · 4 Cyclops · 5 Ritual Guard · 6 Ritual Priest · 7 Bone Caller · 8 Blood Archivist";

#[derive(Clone, Copy)]
enum Destination {
    Gallery,
    Combat(&'static str, Lineup),
}

static PENDING: Mutex<Option<(PlayerRef, u32, Destination)>> = Mutex::new(None);
#[derive(Clone, Copy)]
enum Lineup {
    Sword,
    Bow,
    Both,
}

impl Lineup {
    fn weapons(self) -> &'static [Weapon] {
        match self {
            Self::Sword => &[Weapon::Sword],
            Self::Bow => &[Weapon::Bow],
            Self::Both => &[Weapon::Sword, Weapon::Bow],
        }
    }
}

#[derive(Clone, Copy)]
enum Weapon {
    Sword,
    Bow,
}

impl Weapon {
    fn info(self) -> (&'static str, &'static str, &'static str, f64) {
        match self {
            Self::Sword => ("sword", "Sword", "iron_sword", 22.5),
            Self::Bow => ("bow", "Bow", "bow", 26.5),
        }
    }

    fn tag(self) -> String {
        format!("sc_ritual_challenger_{}", self.info().0)
    }
}

static BOUT: Mutex<Option<(PlayerRef, &'static str, Lineup)>> = Mutex::new(None);
const FIGHTER_TAG: &str = "sc_ritual_fighter";
const ARENA_MIN: [f64; 3] = [8., 64., 56.];
const ARENA_MAX: [f64; 3] = [43., 108., 111.];
const ARMOR: &str = concat!(
    r#"head:{id:"minecraft:iron_helmet",count:1},"#,
    r#"chest:{id:"minecraft:iron_chestplate",count:1},"#,
    r#"legs:{id:"minecraft:iron_leggings",count:1},"#,
    r#"feet:{id:"minecraft:iron_boots",count:1}"#,
);

pub fn register(r: &mut dyn Registrar) {
    r.register_dimension(
        "ritual_showcase",
        DimensionSettings {
            min_y: 0,
            height: 256,
            logical_height: 256,
            generator: "strangely_charming:canvas".into(),
            biome: "minecraft:plains".into(),
            has_fixed_time: true,
            day_cycle: "none".into(),
            ambient_light: 0.8,
            ..Default::default()
        },
    );
}
pub fn arena_command(
    h: &mut dyn ServerHost,
    p: PlayerRef,
    setting: Option<&str>,
    weapon: Option<&str>,
) {
    if setting == Some("stop") {
        stop(h);
        crate::progression::msg(h, p, "Arena stopped.");
        return;
    }
    let creature = setting
        .and_then(|word| word.parse::<usize>().ok())
        .and_then(|number| number.checked_sub(1))
        .and_then(|index| BOUTS.get(index).copied());
    let Some(creature) = creature else {
        crate::tell(h, BOUT_LIST);
        crate::tell(h, "Use /arena <number> sword, bow, or both.");
        return;
    };
    let lineup = match weapon {
        Some("bow") => Lineup::Bow,
        Some("both") => Lineup::Both,
        _ => Lineup::Sword,
    };
    if p.dimension(h).is_none_or(|d| d.to_string() != dimension()) {
        crate::progression::msg(h, p, "Use /scouterlands ritual to open the gallery first.");
        return;
    }
    let Some(level) = h.level(dimension()) else {
        return;
    };
    if !level.is_loaded(h, block([10, 65, 62])) || !level.is_loaded(h, block([38, 65, 103])) {
        let [x, _, z] = block([24, 65, 82]);
        crate::progression::msg(
            h,
            p,
            &format!("Go to the arena at X {x}, Z {z} and run the command again."),
        );
        return;
    }
    *BOUT.lock().unwrap() = None;
    *PENDING.lock().unwrap() = Some((p, 0, Destination::Combat(creature, lineup)));
}

pub fn command(h: &mut dyn ServerHost, p: PlayerRef, mode: &str) -> bool {
    let Some(name) = p.name(h).map(str::to_owned) else { return false };
    if mode == "ritual" {
        stop(h);
        run(h, &format!("tp {name} ~24.5 ~65 ~-10.5 0 0"));
        *PENDING.lock().unwrap() = Some((p, 0, Destination::Gallery));
        return true;
    }
    let Some(action) = mode.strip_prefix("ritual_") else {
        return false;
    };
    if action == "reset" {
        stop(h);
    } else if ["idle", "walk", "attack1", "attack2", "hit", "death"].contains(&action) {
        if p.dimension(h).is_none_or(|d| d.to_string() != dimension()) {
            crate::progression::msg(h, p, "Use /scouterlands ritual to open the gallery first.");
        } else {
            run(
                h,
                &format!(
                    "execute as @e[tag=sc_ritual_display] run data merge entity @s {{CustomName:'Preview: {action}',CustomNameVisible:0b}}"
                ),
            );
        }
    }
    true
}
fn stop(h: &mut dyn ServerHost) {
    *PENDING.lock().unwrap() = None;
    *BOUT.lock().unwrap() = None;
    clear_arena(h);
}

fn clear_arena(h: &mut dyn ServerHost) {
    let Some(level) = h.level(dimension()) else {
        return;
    };
    for entity in level
        .entities_in(h, position(ARENA_MIN), position(ARENA_MAX))
        .unwrap_or_default()
    {
        if entity.kind(h).is_some_and(|kind| {
            let id = kind.id(h).owned_id();
            id.starts_with("strangely_charming:ritual_test_")
                || matches!(
                    id.as_str(),
                    "minecraft:mannequin"
                        | "minecraft:skeleton"
                        | "minecraft:wither_skeleton"
                        | "minecraft:arrow"
                )
        }) {
            entity.discard(h);
        }
    }
}

fn reset_actor(h: &mut dyn ServerHost, actor: EntityRef, x: f64, z: f64, yaw: f32) {
    actor.set_velocity(h, [0.; 3]);
    actor.teleport_to(h, position([x, 65., z]), Some([yaw, 0.]));
    if let Some(mob) = h.mob(actor) {
        mob.stop(h);
        mob.set_target(h, None);
    }
}

fn run(h: &mut dyn ServerHost, command: &str) {
    let dimension = dimension();
    let [x, y, z] = offset();
    h.commands().run_command(&format!(
        "execute in {dimension} positioned {x} {y} {z} run {command}"
    ));
}

fn build_arena(h: &mut dyn ServerHost, p: PlayerRef, creature: &'static str, lineup: Lineup) {
    clear_arena(h);
    for command in [
        "fill ~10 ~64 ~62 ~38 ~64 ~103 minecraft:polished_deepslate",
        "fill ~10 ~65 ~62 ~38 ~69 ~103 minecraft:glass outline",
        "fill ~11 ~69 ~63 ~37 ~69 ~102 minecraft:air",
        "fill ~11 ~65 ~63 ~37 ~68 ~102 minecraft:air",
        "fill ~7 ~69 ~76 ~10 ~69 ~88 minecraft:stone_bricks",
        "fill ~10 ~70 ~76 ~10 ~70 ~88 minecraft:glass_pane",
        "fill ~16 ~65 ~75 ~17 ~68 ~76 minecraft:polished_deepslate",
        "fill ~31 ~65 ~75 ~32 ~68 ~76 minecraft:polished_deepslate",
        "fill ~18 ~65 ~85 ~19 ~68 ~86 minecraft:polished_deepslate",
        "fill ~29 ~65 ~85 ~30 ~68 ~86 minecraft:polished_deepslate",
        "fill ~20 ~65 ~67 ~28 ~65 ~67 minecraft:cyan_carpet",
        "fill ~20 ~65 ~93 ~28 ~65 ~93 minecraft:orange_carpet",
    ] {
        run(h, command);
    }
    for &weapon in lineup.weapons() {
        spawn_challenger(h, weapon);
    }
    for (mob, x, tag) in fighters(creature) {
        spawn_creature(h, mob, x, tag);
    }
    *BOUT.lock().unwrap() = Some((p, creature, lineup));
    let weapons: Vec<_> = lineup.weapons().iter().map(|w| w.info().1).collect();
    crate::progression::msg(
        h,
        p,
        &format!(
            "{} vs. {}. Use /arena stop to end the bout.",
            creature.replace('_', " "),
            weapons.join(" + ")
        ),
    );
}

fn spawn_challenger(h: &mut dyn ServerHost, weapon: Weapon) {
    let (_, label, item, x) = weapon.info();
    let tag = weapon.tag();
    run(
        h,
        &format!(
            r#"summon minecraft:mannequin ~{x} ~65 ~92.5 {{Tags:["sc_ritual_challenger","{tag}"],CustomName:'Ritual Challenger ({label})',hide_description:1b,Rotation:[180f,0f],immovable:0b,PersistenceRequired:1b,Health:20f,attributes:[{{id:"minecraft:max_health",base:20d}},{{id:"minecraft:movement_speed",base:0.24d}}],equipment:{{mainhand:{{id:"minecraft:{item}",count:1}},offhand:{{id:"minecraft:cooked_beef",count:3}},{ARMOR}}},drop_chances:{{mainhand:0f,offhand:0f,head:0f,chest:0f,legs:0f,feet:0f}}}}"#
        ),
    );
}

fn fighters(creature: &str) -> Vec<(&str, f64, &str)> {
    let mut team = vec![(creature, 24.5, FIGHTER_TAG)];
    if creature == "blood_shaman" {
        team.extend([
            ("ritual_guard", 20.5, "sc_ritual_escort_guard"),
            ("cyclops", 28.5, "sc_ritual_escort_cyclops"),
        ]);
    }
    team
}

fn spawn_creature(h: &mut dyn ServerHost, creature: &str, x: f64, tag: &str) {
    run(
        h,
        &format!(
            "summon strangely_charming:ritual_test_{creature} ~{x} ~65 ~68.5 {{Tags:[\"{tag}\"],PersistenceRequired:1b,CanPickUpLoot:0b}}"
        ),
    );
}

fn maintain_bout(h: &mut dyn ServerHost) {
    let Some((owner, creature, lineup)) = *BOUT.lock().unwrap() else {
        return;
    };
    if h.player(owner.uuid()) != Some(owner)
        || owner
            .dimension(h)
            .is_none_or(|d| d.to_string() != dimension())
    {
        return;
    }
    let Some(level) = h.level(dimension()) else {
        return;
    };
    if level.game_time(h).is_none_or(|tick| tick % 5 != 0)
        || !level.is_loaded(h, block([24, 65, 68]))
        || !level.is_loaded(h, block([24, 65, 92]))
    {
        return;
    }
    let Some(actors) = level.entities_in(h, position(ARENA_MIN), position(ARENA_MAX)) else {
        return;
    };
    // Corpses still count until their death animation finishes.
    let tags: HashMap<_, _> = actors
        .iter()
        .flat_map(|&actor| {
            actor
                .tags(h)
                .into_iter()
                .flat_map(|tags| tags.iter_utf16().map(String::from_utf16_lossy))
                .map(move |tag| (tag, actor))
        })
        .collect();
    let weapons = lineup.weapons();
    let enemies = fighters(creature);
    let challenger_lost = weapons.iter().any(|w| !tags.contains_key(&w.tag()));
    let fighter_lost = !tags.contains_key(FIGHTER_TAG);
    if !challenger_lost && !fighter_lost {
        return;
    }
    for &weapon in weapons {
        if let Some(&actor) = tags.get(&weapon.tag()) {
            if h.living(actor)
                .is_some_and(|living| living.alive(h) == Some(true))
            {
                reset_actor(h, actor, weapon.info().3, 92.5, 180.);
            }
        } else {
            spawn_challenger(h, weapon);
        }
    }
    for actor in actors {
        if actor.kind(h).is_some_and(|kind| {
            matches!(
                kind.id(h).owned_id().as_str(),
                "strangely_charming:ritual_test_crawler"
                    | "strangely_charming:ritual_test_ember_acolyte"
                    | "minecraft:skeleton"
                    | "minecraft:wither_skeleton"
                    | "minecraft:arrow"
            )
        }) {
            actor.discard(h);
        }
    }
    for (mob, x, tag) in enemies {
        if let Some(&actor) = tags.get(tag) {
            if h.living(actor)
                .is_some_and(|living| living.alive(h) == Some(true))
            {
                reset_actor(h, actor, x, 68.5, 0.);
            }
        } else {
            spawn_creature(h, mob, x, tag);
        }
    }
}

pub fn tick(h: &mut dyn ServerHost) {
    let pending = *PENDING.lock().unwrap();
    let Some((owner, t, destination)) = pending else {
        maintain_bout(h);
        return;
    };
    let Some(p) = h.player(owner.uuid()).filter(|p| *p == owner) else {
        *PENDING.lock().unwrap() = None;
        return;
    };
    let Some(l) = h.level(dimension()) else {
        return;
    };
    let loaded = match destination {
        Destination::Gallery => l.is_loaded(h, block([48, 65, 36])),
        Destination::Combat(..) => {
            l.is_loaded(h, block([10, 65, 62])) && l.is_loaded(h, block([38, 65, 103]))
        }
    };
    if t < 20 || !loaded {
        *PENDING.lock().unwrap() = Some((p, t + 1, destination));
        return;
    }
    *PENDING.lock().unwrap() = None;
    if let Destination::Combat(creature, lineup) = destination {
        build_arena(h, p, creature, lineup);
        return;
    }
    run(h, "kill @e[tag=sc_ritual_display]");
    run(h, "kill @e[tag=sc_ritual_label]");
    for (i, n) in NAMES.iter().enumerate() {
        let x = (i % 5) as i32 * 12;
        let z = if i < 5 { 0 } else { 24 };
        run(
            h,
            &format!(
                "fill ~{} ~64 ~{} ~{} ~64 ~{} minecraft:quartz_bricks",
                x - 3,
                z - 3,
                x + 3,
                z + 3
            ),
        );
        run(
            h,
            &format!(
                "summon strangely_charming:ritual_test_{n} ~{} ~65 ~{} {{Tags:[\"sc_ritual_display\"],PersistenceRequired:1b,Silent:1b,Rotation:[180f,0f],NoAI:1b,Invulnerable:1b,CustomName:'Preview: idle'}}",
                x as f64 + 0.5,
                z as f64 + 0.5
            ),
        );
        run(
            h,
            &format!(
                "summon minecraft:text_display ~{x} ~68 ~{z} {{Tags:[\"sc_ritual_label\"],text:'{}',billboard:\"center\",background:1073741824}}",
                n.replace('_', " ")
            ),
        );
    }
    crate::progression::msg(
        h,
        p,
        "Ritual showcase ready. Use /scouterlands ritual_walk to preview movement, or /arena 1 for combat.",
    );
    *PENDING.lock().unwrap() = None;
}

use crate::dev_compat::{OwnedResourceId as _, EntitySnapshot as _};

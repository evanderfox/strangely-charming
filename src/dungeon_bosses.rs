//! Outerlands bosses use vanilla TrialSpawner tracking.
use crate::{LEVEL, charmonium_music::DISCS, dev_compat::{EntitySnapshot as _, OwnedResourceId as _}, legendary};
use mod_api::*;

type Pos = [i32; 3];
const PREFIX: &str = "sc_dungeon_boss/";
const COOLDOWN: i64 = 72_000;
const SCALE: f64 = 1.5;
const EMPTY_REWARD: &str = "strangely_charming:chests/dungeon_boss_empty";
const SPAWNER: &str = "minecraft:trial_spawner";
pub const LOCKED: &str = "You cannot escape while the boss lives!";

#[derive(Clone, Copy)]
pub enum Boss {
    Castellan,
    Underwarden,
    Tempest,
    BriarPrior,
    StormSentinel,
    DrownedForeman,
}

impl Boss {
    fn properties(self) -> (&'static str, &'static str, usize) {
        match self {
            Self::Castellan => ("illusioner", "Moonhollow Castellan", 1),
            Self::Underwarden => ("illusioner", "The Pale Underwarden", 1),
            Self::Tempest => ("breeze", "The Roseveil Tempest", 4),
            Self::BriarPrior => ("evoker", "The Briar Prior", 0),
            Self::StormSentinel => ("wither_skeleton", "Thunderwaste Sentinel", 2),
            Self::DrownedForeman => ("drowned", "The Drowned Foreman", 3),
        }
    }

    fn tag(self, [x, y, z]: Pos) -> String {
        let (mob, _, biome) = self.properties();
        let kind = match self {
            Self::Castellan => "tower",
            Self::Underwarden => mob,
            Self::Tempest => "breeze",
            Self::BriarPrior | Self::StormSentinel | Self::DrownedForeman => mob,
        };
        format!("{PREFIX}{kind}/{biome}/{x}/{y}/{z}")
    }
}

pub fn init(host: &mut dyn ServerHost, level: LevelRef, at: Pos, boss: Boss) -> bool {
    if trial(host, level, at) {
        return true;
    }
    let [x, y, z] = at;
    let (mob, name, _) = boss.properties();
    let tag = boss.tag(at);
    // Ominous is set from the start to rule out a second fight on the normal
    // cooldown. Both configs use the same mob and have no ominous projectiles.
    let gear = match mob {
        "illusioner" => r#",equipment:{mainhand:{id:"minecraft:bow",count:1}},drop_chances:{mainhand:0.0f}"#,
        "wither_skeleton" => r#",equipment:{mainhand:{id:"minecraft:iron_sword",count:1}},drop_chances:{mainhand:0.0f}"#,
        "drowned" => r#",equipment:{mainhand:{id:"minecraft:trident",count:1}},drop_chances:{mainhand:0.0f}"#,
        _ => "",
    };
    let entity = format!(
        r#"{{id:"minecraft:{mob}",CustomName:{{text:"{name}",color:"light_purple"}},CustomNameVisible:1b,Tags:["{tag}","sc_expedition_resident"],Health:96.0f,attributes:[{{id:"minecraft:max_health",base:96.0d}},{{id:"minecraft:scale",base:{SCALE}d}}],PersistenceRequired:1b,CanPickUpLoot:0b{gear}}}"#
    );
    let rules = "custom_spawn_rules:{block_light_limit:{min_inclusive:0,max_inclusive:15},sky_light_limit:{min_inclusive:0,max_inclusive:15}}";
    let spawn = format!("{{entity:{entity},{rules}}}");
    let config = format!(
        r#"{{spawn_range:2,total_mobs:1.0f,simultaneous_mobs:1.0f,total_mobs_added_per_player:0.0f,simultaneous_mobs_added_per_player:0.0f,ticks_between_spawn:20,spawn_potentials:[{{data:{spawn},weight:1}}],loot_tables_to_eject:[],items_to_drop_when_ominous:"{EMPTY_REWARD}"}}"#
    );
    let _ = host.commands().run_command(&format!(
        "execute in {LEVEL} run setblock {x} {y} {z} {SPAWNER}[ominous=true,trial_spawner_state=waiting_for_players]{{required_player_range:9,target_cooldown_length:{COOLDOWN},normal_config:{config},ominous_config:{config},spawn_data:{spawn}}}"
    ));
    trial(host, level, at)
}

pub fn open_marker(host: &mut dyn ServerHost, level: LevelRef, at: Pos, boss: Boss) {
    if level.block(host, at).is_some_and(|block|
        block.id(host).owned_id() == "strangely_charming:castle_boss")
    {
        init(host, level, at, boss);
    } else if protection(host, level, at) {
        refresh(host, level, at, None);
    }
}

pub fn trial(host: &dyn Host, level: LevelRef, at: Pos) -> bool {
    level.block(host, at).is_some_and(|b| b.id(host).owned_id() == SPAWNER)
}

pub fn protection(host: &dyn Host, level: LevelRef, at: Pos) -> bool {
    if level.dimension_id() != LEVEL || !trial(host, level, at) {
        return false;
    }
    host.block_entity(level, at)
        .and_then(|entity| entity.data(host))
        .is_some_and(|data| matches!(data.get(&"target_cooldown_length".into()),
            Some(Tag::Int(value)) if i64::from(*value) == COOLDOWN))
}

pub fn scale_existing(host: &mut dyn ServerHost, entity: EntityRef) {
    let Some(body) = host.living(entity) else { return };
    if body.attribute_base(host, "minecraft:scale") != Some(SCALE)
        && entity.tags(host).is_some_and(|tags| {
            tags.iter_utf16().any(|tag| String::from_utf16_lossy(tag).starts_with(PREFIX))
        })
    {
        let _ = body.set_attribute_base(host, "minecraft:scale", SCALE);
    }
}

pub fn cleared(host: &dyn Host, level: LevelRef, at: Pos) -> bool {
    matches!(
        level.block_property(host, at, "trial_spawner_state").as_deref(),
        Some("waiting_for_reward_ejection" | "ejecting_reward" | "cooldown")
    )
}

pub fn active(host: &dyn Host, level: LevelRef, at: Pos) -> bool {
    level.block_property(host, at, "trial_spawner_state").as_deref() == Some("active")
}

pub fn refresh(host: &mut dyn ServerHost, level: LevelRef, at: Pos, lamp: Option<Pos>) {
    let state = level.block_property(host, at, "trial_spawner_state").owned_id();
    if state == "waiting_for_players"
        && level.block_property(host, at, "ominous").as_deref() == Some("false")
        && let Some(block) = host.block_state_id(
            "minecraft:trial_spawner[ominous=true,trial_spawner_state=waiting_for_players]"
        )
    {
        // Updating a property of the same block retains its saved block entity.
        let _ = level.set_block(host, at, block, BlockUpdateFlags::CLIENTS);
    }
    if let Some(pos) = lamp {
        let lit = if state == "active" { "true" } else { "false" };
        if level.block(host, pos).is_some_and(|b| b.id(host).owned_id() == "minecraft:redstone_lamp")
            && level.block_property(host, pos, "lit").as_deref() != Some(lit)
            && let Some(block) = host.block_state_id(&format!("minecraft:redstone_lamp[lit={lit}]"))
        {
            let _ = level.set_block(host, pos, block, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE);
        }
    }
}

pub fn tempest_guards(host: &mut dyn ServerHost, level: LevelRef, at: Pos, offsets: &[Pos]) {
    if !active(host, level, at) {
        return;
    }
    let tag = Boss::Tempest.tag(at);
    let lo = at.map(|n| f64::from(n) - 12.);
    let hi = at.map(|n| f64::from(n) + 13.);
    let Some(boss) = level.entities_in(host, lo, hi).unwrap_or_default().into_iter().find(|entity| {
        entity.is_alive(host) == Some(true)
            && entity.tags(host).is_some_and(|tags| tags.contains(&tag))
    }) else {
        return;
    };
    for (i, delta) in offsets.iter().enumerate() {
        let spawned = format!("sc_tempest_guard_{i}_spawned");
        if boss.tags(host).is_some_and(|tags| tags.contains(&spawned)) {
            continue;
        }
        let position = std::array::from_fn(|axis| f64::from(at[axis] + delta[axis])
            + if axis == 1 { 0. } else { 0.5 });
        if let Some(guard) = level.spawn_mob(host, "minecraft:skeleton", position, SpawnReason::Structure) {
            guard.add_tag(host, "sc_roseveil_tempest_guard");
            if let Some(body) = host.living(guard)
                && let Ok(bow) = Identifier::parse("minecraft:bow")
                && let Some(bow) = host.item_key(&bow)
            {
                let _ = body.set_equipment(host, EquipmentSlot::MainHand, Some(ItemStack::of(bow)));
            }
            boss.add_tag(host, &spawned);
        }
    }
}

fn spawned_by(host: &dyn ServerHost, entity: EntityRef) -> Option<(Boss, LevelRef, Pos)> {
    let level = entity.level(host)?;
    if level.dimension_id() != LEVEL {
        return None;
    }
    let tags = entity.tags(host)?;
    let tag = tags.iter_utf16().map(String::from_utf16_lossy)
        .find(|tag| tag.starts_with(PREFIX))?;
    let tag = tag.strip_prefix(PREFIX)?;
    let mut parts = tag.split('/');
    let boss = match parts.next()? {
        "tower" => Boss::Castellan,
        "illusioner" => Boss::Underwarden,
        "breeze" => Boss::Tempest,
        "evoker" => Boss::BriarPrior,
        "wither_skeleton" => Boss::StormSentinel,
        "drowned" => Boss::DrownedForeman,
        _ => return None,
    };
    let _ = parts.next()?;
    let at = [parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?];
    if !protection(host, level, at) || !active(host, level, at) {
        return None;
    }
    Some((boss, level, at))
}

pub fn drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> bool {
    let Some(entity) = host.entity(event.entity) else { return false };
    let Some((boss, level, at)) = spawned_by(host, entity) else { return false };
    let (_, _, biome) = boss.properties();
    let random = crate::regions::hash(level.game_time(host).unwrap_or(0) ^ i64::from(entity.id()), at[0], at[2]);
    event.drops.clear();
    let position = [f64::from(at[0]) + 0.5, f64::from(at[1]) + 1.15, f64::from(at[2]) + 0.5];
    if let Some(stack) = legendary::roll(biome, random) {
        let mut drop = ItemDrop::new(stack, position, [0., 0.25, 0.], 10);
        drop.age = ItemDrop::UNLIMITED_LIFETIME;
        event.drops.push(drop);
    }
    let mut loot = level.roll_loot(host, &crate::treasure::boss_table(biome), position, None, None)
        .ok().flatten().unwrap_or_default();
    loot.extend(crate::treasure::premium(biome, random, true));
    for stack in loot {
        event.drops.push(ItemDrop::new(stack, position, [0., 0.22, 0.], 10));
    }
    if random & 1 == 0 {
        let index = (random.rotate_left(31) % DISCS.len() as u64) as usize;
        if let Ok(id) = Identifier::parse(DISCS[index])
            && let Some(key) = host.item_key(&id)
        {
            event.drops.push(ItemDrop::new(ItemStack::of(key), position, [0.10, 0.24, 0.], 10));
        }
    }
    true
}

pub fn defeated(host: &mut dyn ServerHost, event: &LivingDeathPostEvent<'_>) -> bool {
    let Some(entity) = host.entity(event.entity) else { return false };
    let Some((boss, level, at)) = spawned_by(host, entity) else { return false };
    let milestone = match boss {
        Boss::Castellan => {
            crate::dungeons::unlock_tower(host, level, at);
            None
        }
        Boss::Underwarden => Some("moonhollow_boss"),
        Boss::Tempest => Some("roseveil_boss"),
        Boss::BriarPrior | Boss::StormSentinel | Boss::DrownedForeman => None,
    };
    if let Some(name) = milestone
        && let Some(player) = host.players().server_players().into_iter()
            .find(|player| player.entity().id() == event.attacker)
    {
        crate::onboarding::milestone(host, player, name);
    }
    true
}

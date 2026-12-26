//! Strange's treasure enchantments. Only Outerlands chest and gear rolls grant them.
use mod_api::*;
use std::{
    collections::HashMap,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

pub const GROWTH: &str = "strangely_charming:growth";
pub const ICE_ASPECT: &str = "strangely_charming:ice_aspect";
pub const REPEL: &str = "strangely_charming:repel";
pub const SHULKING: &str = "strangely_charming:shulking";
pub const TREASURE: [(&str, i32); 4] = [(GROWTH, 1), (ICE_ASPECT, 2), (REPEL, 3), (SHULKING, 5)];
pub const ELDRITCH: [&str; 2] = ["minecraft:mending", "minecraft:infinity"];

const COOLDOWN: u64 = 30;
const FULL_FREEZE: i32 = 140;
static LEVITATION: std::sync::OnceLock<EffectKey> = std::sync::OnceLock::new();
static BOOK: std::sync::OnceLock<ItemKey> = std::sync::OnceLock::new();
static GROWTH_SOUND: AtomicUsize = AtomicUsize::new(0);
static SHOOTERS: std::sync::OnceLock<[ItemKey; 2]> = std::sync::OnceLock::new();
static IMPACT: std::sync::OnceLock<ParticleKey> = std::sync::OnceLock::new();
static SHULKING_SOUND: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum Cooldown {
    Growth,
}

#[derive(Clone, Copy)]
struct Weapon {
    item: ItemKey,
    ice: i32,
    shulking: i32,
}

#[derive(Default)]
struct State {
    tick: u64,
    cooldowns: HashMap<(u32, Cooldown), u64>,
    incoming: HashMap<(i32, i32), Weapon>,
    hits: Vec<(u32, u32, Weapon)>,
    frost_sounds: Vec<(u64, String, [f64; 3])>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));

const ICE_SNOW: &str = "strangely_charming:ice_aspect_snow";
static ICE_SNOW_KEY: std::sync::OnceLock<BlockKey> = std::sync::OnceLock::new();

pub fn ice_aspect_snow_key() -> Option<BlockKey> {
    ICE_SNOW_KEY.get().copied()
}

struct TemporarySnow;
#[mod_api::sunrise_part]
impl BlockPart for TemporarySnow {
    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) {
        if event.state.block() != event.old_state.block() {
            level.schedule_block_tick([event.pos.x, event.pos.y, event.pos.z], event.state.block(), 160);
        }
    }

    /// Snow from 1.0.6 was saved without a scheduled tick, so it needs this to start melting.
    fn random_tick(&self, level: &mut dyn LevelWriteHost, e: &mut RandomTickEvent) -> Flow {
        level.schedule_block_tick([e.pos.x, e.pos.y, e.pos.z], e.state.block(), 160);
        Flow::Cancel
    }

    fn tick_block(&self, level: &mut dyn LevelWriteHost, e: &mut TickBlockEvent) -> Flow {
        let pos = [e.pos.x, e.pos.y, e.pos.z];
        if level.block_state(pos).is_some_and(|state| state.block() == e.state.block())
            && let Some(air) = level.block_state_id("minecraft:air")
        {
            level.set_block(pos, air,
                BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS);
        }
        Flow::Cancel
    }
}

pub fn register(r: &mut dyn Registrar) {
    let snow = *ICE_SNOW_KEY.get_or_init(|| r.block_key(ICE_SNOW));
    r.block_part(snow, TemporarySnow);
    SHOOTERS.get_or_init(|| {
        [
            r.item_key("minecraft:bow"),
            r.item_key("minecraft:crossbow"),
        ]
    });
    IMPACT.get_or_init(|| r.particle_key("minecraft:explosion"));
    LEVITATION.get_or_init(|| r.effect_key("minecraft:levitation"));
    BOOK.get_or_init(|| r.item_key("minecraft:enchanted_book"));
}

pub fn reset() {
    *STATE.lock().unwrap() = State::default();
    GROWTH_SOUND.store(0, Ordering::Relaxed);
    SHULKING_SOUND.store(0, Ordering::Relaxed);
}

pub fn regional_enchantment(biome: usize) -> Option<(&'static str, i32)> {
    match biome {
        0 => Some(TREASURE[0]),
        1 => Some(TREASURE[1]),
        2 => Some(TREASURE[2]),
        4 => Some(TREASURE[3]),
        _ => None,
    }
}

pub fn book(biome: usize, random: u64) -> Option<ItemStack> {
    let (name, max) = regional_enchantment(biome)?;
    let level = 1 + ((random >> 16) % max as u64) as i32;
    let mut book = ItemStack::of(*BOOK.get()?);
    let stored = [(name.into(), Tag::Int(level))].into();
    book.apply_components(
        &[("minecraft:stored_enchantments".into(), Tag::Compound(stored))].into(),
    ).ok()?;
    Some(book)
}

pub fn levels(stack: &ItemStack) -> Option<&Compound> {
    match stack
        .components()?
        .as_nbt()
        .get(&"minecraft:enchantments".into())?
    {
        Tag::Compound(levels) => Some(levels),
        _ => None,
    }
}

fn rank(stack: &ItemStack, id: &str, max: i32) -> i32 {
    match levels(stack).and_then(|levels| levels.get(&id.into())) {
        Some(Tag::Int(rank)) => (*rank).clamp(0, max),
        _ => 0,
    }
}

fn ready(entity: u32, ability: Cooldown) -> bool {
    let state = STATE.lock().unwrap();
    state
        .cooldowns
        .get(&(entity, ability))
        .is_none_or(|until| *until <= state.tick)
}

fn cool(entity: u32, ability: Cooldown) {
    let mut state = STATE.lock().unwrap();
    let until = state.tick + COOLDOWN;
    state.cooldowns.insert((entity, ability), until);
}

fn cycle(counter: &AtomicUsize, samples: usize, effect: &str) -> String {
    let next = counter.fetch_add(1, Ordering::Relaxed) % samples + 1;
    format!("strangely_charming:enchantment.{effect}.{next}")
}

fn air(h: &dyn Host, level: LevelRef, at: [i32; 3]) -> bool {
    level.block(h, at).is_some_and(|block| {
        matches!(
            block.id(h).owned_id().as_str(),
            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
        )
    })
}

fn grow(h: &mut dyn ServerHost, level: LevelRef, at: [i32; 3]) -> bool {
    let [cx, cy, cz] = at;
    let updates = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS;
    let mut grew = false;
    for z in cz - 5..=cz + 5 {
        for y in cy - 3..=cy + 3 {
            for x in cx - 5..=cx + 5 {
                let pos = [x, y, z];
                let Some(block) = level.block(h, pos).map(|block| block.id(h).owned_id()) else {
                    continue;
                };
                match block.as_str() {
                    "minecraft:nether_wart" | "strangely_charming:red_briar" => {
                        if let Some(age) = level
                            .block_property(h, pos, "age")
                            .and_then(|age| age.parse::<u8>().ok())
                            .filter(|age| *age < 3)
                        {
                            let state = h.block_state_id(&format!("{block}[age={}]", age + 1));
                            if state.is_some_and(|state| {
                                level.set_block(h, pos, state, updates) == Ok(true)
                            }) {
                                level.level_event(h, 1505, pos, 15);
                                grew = true;
                            }
                        }
                    }
                    "minecraft:sugar_cane" => {
                        let top = [x, y + 1, z];
                        if !air(h, level, top)
                            || (1..=2).all(|n| {
                                level
                                    .block(h, [x, y - n, z])
                                    .is_some_and(|b| b.id(h).owned_id() == block)
                            })
                        {
                            continue;
                        }
                        let old = level.block_state(h, pos);
                        if let Some(ripe) = h.block_state_id("minecraft:sugar_cane[age=15]") {
                            let _ = level.set_block(h, pos, ripe, BlockUpdateFlags::CLIENTS);
                            level.block_random_tick(h, pos);
                            if air(h, level, top) {
                                if let Some(old) = old {
                                    let _ = level.set_block(h, pos, old, BlockUpdateFlags::CLIENTS);
                                }
                            } else {
                                level.level_event(h, 1505, pos, 15);
                                grew = true;
                            }
                        }
                    }
                    "strangely_charming:redbark_sapling" => {
                        level.block_random_tick(h, pos);
                        if level.block(h, pos).is_some_and(|b| b.id(h).owned_id() != block) {
                            level.level_event(h, 1505, pos, 15);
                            grew = true;
                        }
                    }
                    "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                    | "minecraft:water" => {}
                    _ => {
                        grew |= level.bone_meal(h, pos);
                    }
                }
            }
        }
    }
    grew
}

fn repel(h: &mut dyn ServerHost, level: LevelRef, wielder: EntityRef, rank: i32) {
    let (Some([min, max]), Some([yaw, _])) = (wielder.bounding_box(h), wielder.rotation(h)) else {
        return;
    };
    let [x, y, z] = min;
    let [a, b, c] = max;
    let yaw = f64::from(yaw).to_radians();
    for entity in level
        .entities_in(h, [x - 5., y - 3., z - 5.], [a + 5., b + 3., c + 5.])
        .unwrap_or_default()
    {
        if entity.id() == wielder.id() {
            continue;
        }
        let Some(living) = h
            .living(entity)
            .filter(|living| living.alive(h) == Some(true))
        else {
            continue;
        };
        let strength = [0.5, 1.0, 2.0][(rank - 1) as usize]
            * (1.
                - living
                    .attribute_value(h, "minecraft:knockback_resistance")
                    .unwrap_or(0.)
                    .clamp(0., 1.));
        if strength == 0. {
            continue;
        }
        let [vx, vy, vz] = entity.velocity(h).unwrap_or([0.; 3]);
        let lift = if entity.on_ground(h) == Some(true) {
            (vy / 2. + strength).min(0.4) - vy
        } else {
            0.
        };
        let delta = [
            -vx / 2. - yaw.sin() * strength,
            lift,
            -vz / 2. + yaw.cos() * strength,
        ];
        if !entity.push(h, delta) {
            entity.set_velocity(h, [vx + delta[0], vy + delta[1], vz + delta[2]]);
        }
    }
}

pub fn use_item(h: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: &ItemStack) -> bool {
    let force = rank(stack, REPEL, 3);
    let entity = player.entity();
    if force == 0 || player.game_mode(h) == Some(GameMode::Spectator) {
        return false;
    }
    let (Some(level), Some(at), Some(living)) =
        (player.level(h), entity.position(h), h.living(entity))
    else {
        return false;
    };
    if player.has_item_cooldown(h, REPEL) == Some(true) {
        return true;
    }
    player.set_item_cooldown(h, REPEL, COOLDOWN as i32);
    repel(h, level, entity, force);
    level.play_sound(
        h,
        "minecraft:item.trident.return",
        at,
        SoundSource::Players,
        1.,
        1.,
        None,
    );
    living.hurt_and_break(h, equipment_slot(hand), 15);
    true
}

fn equipment_slot(hand: Hand) -> EquipmentSlot {
    if hand == Hand::Main {
        EquipmentSlot::MainHand
    } else {
        EquipmentSlot::OffHand
    }
}

pub fn use_block(h: &mut dyn ServerHost, player: PlayerRef, click: &BlockClick<'_>) -> bool {
    let Some(stack) = click.stack else {
        return false;
    };
    let entity = player.entity();
    let grew = if rank(stack, GROWTH, 1) > 0
        && player.game_mode(h) != Some(GameMode::Spectator)
        && ready(entity.id(), Cooldown::Growth)
        && let Some(level) = player.level(h)
        && grow(h, level, click.pos)
    {
        true
    } else {
        false
    };
    if grew {
        cool(entity.id(), Cooldown::Growth);
        let sound = cycle(&GROWTH_SOUND, 5, "growth");
        if let Some(level) = player.level(h) {
            level.play_sound(
                h,
                &sound,
                click.pos.map(|p| f64::from(p) + 0.5),
                SoundSource::Blocks,
                1.,
                1.,
                None,
            );
        }
        if let Some(living) = h.living(entity) {
            living.hurt_and_break(h, equipment_slot(click.hand), 5);
        }
    }
    use_item(h, player, click.hand, stack) || grew
}

struct IceAspect;

impl EnchantmentEntityEffectCodec for IceAspect {
    fn decode(&self, fields: &mod_api::serde_json::Value)
        -> Result<std::sync::Arc<dyn EnchantmentEntityEffect>, String>
    {
        if !fields.as_object().is_some_and(|fields| fields.is_empty()) {
            return Err("Ice Aspect takes no additional fields".into());
        }
        Ok(std::sync::Arc::new(IceAspect))
    }
}

impl EnchantmentEntityEffect for IceAspect {
    fn apply(&self, _: &mut dyn ServerHost, effect: &EnchantmentEntityEffectContext<'_>) {
        let (Some(causing), Some(direct)) = (effect.causing, effect.direct) else { return; };
        if causing != direct || effect.victim != Some(effect.affected) || effect.level == 0 {
            return;
        }
        let weapon = Weapon { item: effect.item.item(), ice: effect.level.min(2) as i32, shulking: 0 };
        STATE.lock().unwrap().hits.push((effect.affected.id(), causing.id(), weapon));
    }
}

pub fn register_effects(effects: &mut dyn EnchantmentEffects) {
    effects.register_entity(
        Identifier::parse(ICE_ASPECT).expect("valid Ice Aspect identifier"),
        std::sync::Arc::new(IceAspect),
    ).expect("register Ice Aspect effect");
}

pub fn incoming(e: &LivingIncomingDamageEvent<'_>) {
    if e.source.damage_type != "minecraft:arrow" || e.source.direct == 0
        || e.source.direct == e.source.causing
    {
        return;
    }
    let Some(stack) = e.weapon.filter(|stack| {
        SHOOTERS.get().is_some_and(|bows| bows.contains(&stack.item()))
    }) else { return; };
    let shulking = stack.project().map_or(0, |stack| rank(&stack, SHULKING, 5));
    let pair = (e.entity, e.source.direct);
    let mut state = STATE.lock().unwrap();
    if shulking > 0 {
        state.incoming.insert(pair, Weapon { item: stack.item(), ice: 0, shulking });
    } else {
        state.incoming.remove(&pair);
    }
}

pub fn hit(e: &LivingDamagePostEvent<'_>) {
    let mut state = STATE.lock().unwrap();
    if let Some(weapon) = state.incoming.remove(&(e.entity, e.source.direct))
        && e.container.health_damage() > 0.
    {
        state
            .hits
            .push((e.entity as u32, e.source.causing as u32, weapon));
    }
}

fn frost(h: &mut dyn ServerHost, level: LevelRef, target: EntityRef, rank: i32, tick: u64) {
    let Some([x, y, z]) = target.block_position(h) else {
        return;
    };
    let (Some(ice), Some(snow)) = (
        h.block_state_id("minecraft:frosted_ice"),
        h.block_state_id(ICE_SNOW),
    ) else {
        return;
    };
    let updates = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS;
    for pz in z - 3..=z + 3 {
        for py in (y - 2..=y + 2).rev() {
            for px in x - 3..=x + 3 {
                let roll = crate::regions::hash(
                    tick as i64 ^ i64::from(py) ^ i64::from(target.id()),
                    px,
                    pz,
                );
                if roll % 5 >= rank as u64 {
                    continue;
                }
                let pos = [px, py, pz];
                let above = [px, py + 1, pz];
                let Some(block) = level.block(h, pos) else {
                    continue;
                };
                if block.id(h).owned_id() == "minecraft:water" {
                    // Melting ice becomes a source, so flowing water must stay as it is.
                    if level.block_property(h, pos, "level").as_deref() == Some("0")
                        && level.set_block(h, pos, ice, updates) == Ok(true) {
                        // Start vanilla's ageing and melting schedule.
                        level.block_tick(h, pos);
                    }
                } else if air(h, level, above)
                    && level.block_face_sturdy(h, pos, BlockFace::Up, SupportType::Full)
                        == Some(true)
                {
                    let _ = level.set_block(h, above, snow, updates);
                }
            }
        }
    }
}

fn apply_hit(h: &mut dyn ServerHost, victim: u32, source: u32, weapon: Weapon, tick: u64) {
    let Some(target) = h.entity(victim) else {
        return;
    };
    let (Some(body), Some(level), Some(at)) =
        (h.living(target), target.level(h), target.position(h))
    else {
        return;
    };
    if weapon.shulking > 0 && body.alive(h) == Some(true) {
        if let Some(&key) = LEVITATION.get() {
            let duration = [15, 30, 60, 100, 200][(weapon.shulking - 1) as usize];
            let effect = ActiveEffect::new(key, duration, 1, false, true, true);
            body.add_effect(h, &effect);
            if let Some(&impact) = IMPACT.get() {
                level.send_particles(
                    h,
                    &ParticleOptions::simple(impact),
                    None,
                    at,
                    [0.2; 3],
                    0.,
                    2,
                );
            }
            let sound = cycle(&SHULKING_SOUND, 4, "shulking");
            level.play_sound(h, &sound, at, SoundSource::Players, 1., 1., None);
        }
        return;
    }
    if weapon.ice == 0 {
        return;
    }
    frost(h, level, target, weapon.ice, tick);
    if body.alive(h) == Some(true) && body.can_freeze(h) == Some(true) {
        let previous = target.ticks_frozen(h).unwrap_or(0);
        // The freeze counter above the full-freeze threshold thaws two ticks per tick.
        let duration = FULL_FREEZE + weapon.ice * 200;
        if previous < duration && target.set_ticks_frozen(h, duration) && previous < FULL_FREEZE {
            STATE
                .lock()
                .unwrap()
                .frost_sounds
                .push((tick + 9, level.dimension_id().into(), at));
        }
    }
    if let Some(attacker) = h.entity(source).and_then(|entity| h.living(entity))
        && attacker.hand_item(h, Hand::Main).is_some_and(|stack| {
            stack.item() == weapon.item && rank(&stack, ICE_ASPECT, 2) == weapon.ice
        })
    {
        attacker.hurt_and_break(h, EquipmentSlot::MainHand, 5);
    }
}

pub fn tick(h: &mut dyn ServerHost, tick: u64) {
    let (hits, sounds) = {
        let mut state = STATE.lock().unwrap();
        state.tick = tick;
        state.cooldowns.retain(|_, until| *until > tick);
        state.incoming.clear();
        let mut sounds = Vec::new();
        state.frost_sounds.retain(|(due, dimension, at)| {
            if *due > tick {
                return true;
            }
            sounds.push((dimension.clone(), *at));
            false
        });
        (std::mem::take(&mut state.hits), sounds)
    };
    for (dimension, at) in sounds {
        if let Some(level) = h.level(&dimension) {
            level.play_sound(
                h,
                "strangely_charming:enchantment.ice_aspect",
                at,
                SoundSource::Blocks,
                1.,
                1.,
                None,
            );
        }
    }
    for (victim, attacker, weapon) in hits {
        apply_hit(h, victim, attacker, weapon, tick);
    }
}

use crate::dev_compat::{OwnedResourceId as _, OwnedEquipment as _, EntitySnapshot as _};

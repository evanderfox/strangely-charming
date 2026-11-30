use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

const MOD: &str = "strangely_charming";
const EMPTY_BUCKET: &str = "minecraft:bucket";
const BAT_BUCKET: &str = "strangely_charming:bat_bucket";
const BAT: &str = "minecraft:bat";
const RELEASED_BAT: &str = "sc_bucket_released_bat";
const RADIUS: f64 = 32.0;
const IMMEDIATE_RADIUS: f64 = 1.0;
const TRAVEL_TICKS: u64 = 100;
const GLOW_TICKS: i32 = 30;
const PULSES: usize = 3;

static EMPTY_ITEM: OnceLock<ItemKey> = OnceLock::new();
static BAT_ITEM: OnceLock<ItemKey> = OnceLock::new();
static GLOWING: OnceLock<EffectKey> = OnceLock::new();
static DUST: OnceLock<ParticleKey> = OnceLock::new();

#[derive(Clone, Default)]
struct EchoColor {
    rgb: u32,
    expires: i64,
}

static ECHO_COLOR: std::sync::OnceLock<AttachmentKey<EchoColor>> = std::sync::OnceLock::new();
fn register_echo_color(r: &mut dyn Registrar) -> AttachmentKey<EchoColor> {
    r.register_attachment_type(AttachmentDescriptor::new("strangely_charming:bat_echo_color", EchoColor::default).serialize(AttachmentCodec {
        encode: |color| {
            Ok([
                ("rgb".into(), Tag::Int(color.rgb as i32)),
                ("expires".into(), Tag::Long(color.expires)),
            ]
            .into())
        },
        decode: |data| match (data.get(&"rgb".into()), data.get(&"expires".into())) {
            (Some(Tag::Int(rgb)), Some(Tag::Long(expires))) if (0..=0xFFFFFF).contains(rgb) => {
                Ok(EchoColor {
                    rgb: *rgb as u32,
                    expires: *expires,
                })
            }
            _ => Err(AttachmentError::Decode),
        },
    }).sync(AttachmentCodec {
        encode: |color| {
            Ok([
                ("rgb".into(), Tag::Int(color.rgb as i32)),
                ("expires".into(), Tag::Long(color.expires)),
            ]
            .into())
        },
        decode: |data| match (data.get(&"rgb".into()), data.get(&"expires".into())) {
            (Some(Tag::Int(rgb)), Some(Tag::Long(expires))) if (0..=0xFFFFFF).contains(rgb) => {
                Ok(EchoColor {
                    rgb: *rgb as u32,
                    expires: *expires,
                })
            }
            _ => Err(AttachmentError::Decode),
        },
    })).expect("register strangely_charming:bat_echo_color")
}

struct Sponge;

#[mod_api::sunrise_part]
impl BlockPart for Sponge {
    fn fall_on(&self, _: &mut dyn LevelRandomHost, event: &mut FallOnEvent<'_>) {
        event.damage_multiplier *= 0.25;
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    for name in ["minecraft:sponge", "minecraft:wet_sponge"] {
        let key = registrar.block_key(name);
        registrar.block_part(key, Sponge);
    }
    EMPTY_ITEM.get_or_init(|| registrar.item_key(EMPTY_BUCKET));
    BAT_ITEM.get_or_init(|| registrar.item_key(BAT_BUCKET));
    GLOWING.get_or_init(|| registrar.effect_key("minecraft:glowing"));
    DUST.get_or_init(|| registrar.particle_key("minecraft:dust"));
    ECHO_COLOR.get_or_init(|| register_echo_color(registrar));
}

fn slot(host: &dyn Host, player: PlayerRef, hand: Hand) -> Option<u32> {
    if hand == Hand::Off {
        Some(40)
    } else {
        player.selected_slot(host).map(|slot| slot as u32)
    }
}

fn store_bat(mut nbt: Compound) -> Option<ItemStack> {
    for key in [
        "Pos",
        "Motion",
        "Passengers",
        "Leash",
        "leash",
        "FallDistance",
    ] {
        nbt.remove(&key.into());
    }
    let mut stack = ItemStack::of(*BAT_ITEM.get()?);
    let data = [("StoredBat".into(), Tag::Compound(nbt))].into();
    stack
        .apply_components(&[("minecraft:custom_data".into(), Tag::Compound(data))].into())
        .ok()?;
    Some(stack)
}

fn released_bat_data(stack: &ItemStack) -> Compound {
    let mut nbt = match stack
        .components()
        .and_then(|components| components.as_nbt().get(&"minecraft:custom_data".into()))
    {
        Some(Tag::Compound(data)) => match data.get(&"StoredBat".into()) {
            Some(Tag::Compound(bat)) => bat.clone(),
            _ => Compound::new(),
        },
        _ => Compound::new(),
    };
    let tags = "Tags".into();
    let mut values = match nbt.remove(&tags) {
        Some(Tag::List(values)) => values.iter().cloned().collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    let released = Tag::String(RELEASED_BAT.into());
    if !values.contains(&released) {
        values.push(released);
    }
    nbt.insert(tags, Tag::List(values.into()));
    nbt
}

pub fn can_join_outerlands(host: &dyn Host, entity: EntityRef, kind: &str) -> bool {
    kind == BAT
        && entity
            .tags(host)
            .is_some_and(|tags| tags.contains(RELEASED_BAT))
}

pub fn capture(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    stack: &ItemStack,
    entity: EntityRef,
) -> bool {
    if stack.item().id(host).owned_id() != EMPTY_BUCKET
        || player.game_mode(host) == Some(GameMode::Spectator)
        || entity.kind(host).is_none_or(|kind| kind.id(host).owned_id() != BAT)
        || host.living(entity).and_then(|bat| bat.alive(host)) != Some(true)
    {
        return false;
    }
    let (Some(slot), Some(level), Some(at), Some(nbt)) = (
        slot(host, player, hand),
        entity.level(host),
        entity.position(host),
        entity.nbt(host),
    ) else {
        return false;
    };
    let Some(bucket) = store_bat(nbt) else {
        return false;
    };
    let result: Result<(), TransactionError<()>> = host.transaction(|host, _| {
        if let Some(remaining) = stack.clone().shrink(1) {
            player
                .set_inventory_slot(host, slot, Some(remaining))
                .map_err(|_| ())?;
            player.give_stack(host, bucket).map_err(|_| ())?;
        } else {
            player
                .set_inventory_slot(host, slot, Some(bucket))
                .map_err(|_| ())?;
        }
        entity.discard(host).then_some(()).ok_or(())
    });
    if result.is_err() {
        return false;
    }
    level.play_sound(
        host,
        "strangely_charming:bat_bucket_grab",
        at,
        SoundSource::Players,
        0.65,
        1.,
        None,
    );
    true
}

struct Pulse {
    dimension: String,
    origin: [f64; 3],
    starts: i64,
    hits: [HashSet<u32>; PULSES],
}

#[derive(Default)]
pub struct Echoes {
    active: Mutex<Vec<Pulse>>,
    outline_colors: Mutex<HashMap<u32, u32>>,
}

impl Echoes {
    pub fn reset(&self) {
        self.active.lock().unwrap().clear();
        self.outline_colors.lock().unwrap().clear();
    }

    pub fn release(
        &self,
        host: &mut dyn ServerHost,
        player: PlayerRef,
        hand: Hand,
        stack: &ItemStack,
    ) -> bool {
        if stack.item().id(host).owned_id() != BAT_BUCKET
            || player.game_mode(host) == Some(GameMode::Spectator)
        {
            return false;
        }
        let entity = player.entity();
        let (Some(level), Some(origin), Some(dimension), Some(slot), Some(&bucket)) = (
            player.level(host),
            entity.position(host),
            player.dimension(host),
            slot(host, player, hand),
            EMPTY_ITEM.get(),
        ) else {
            return false;
        };
        let Some(starts) = level.game_time(host) else {
            return false;
        };
        let yaw = f64::from(entity.rotation(host).unwrap_or([0.; 2])[0]).to_radians();
        let [x, y, z] = origin;
        let mut birth = [x - yaw.sin() * 0.8, y + 0.9, z + yaw.cos() * 0.8];
        if level
            .block(host, birth.map(|coord| coord.floor() as i32))
            .is_none_or(|key| key.id(host).owned_id() != "minecraft:air")
        {
            birth = [x, y + 0.9, z];
        }
        // Outside an inventory transaction, summon reports a rejected join
        // immediately, so a cancelled spawn leaves the filled bucket in hand.
        let Some(released) = level.summon(host, BAT, birth, released_bat_data(stack)).ok().flatten()
        else {
            return false;
        };
        if player
            .set_inventory_slot(host, slot, Some(ItemStack::of(bucket)))
            .is_err()
        {
            released.discard(host);
            return false;
        }
        if let Some(bat) = host.living(released)
            && let Some(health) = bat.health(host)
        {
            bat.set_health(host, (health - 1.).max(0.));
        }
        level.play_sound(
            host,
            "strangely_charming:bat_bucket_release",
            origin,
            SoundSource::Players,
            0.75,
            1.,
            None,
        );
        let mut pulse = Pulse {
            dimension: dimension.to_string(),
            origin,
            starts,
            hits: std::array::from_fn(|_| HashSet::new()),
        };
        pulse.advance(host, level, 0);
        self.active.lock().unwrap().push(pulse);
        true
    }

    pub fn tick(&self, host: &mut dyn ServerHost) {
        self.active.lock().unwrap().retain_mut(|pulse| {
            let Some(level) = host.level(&pulse.dimension) else {
                return false;
            };
            let Some(now) = level.game_time(host) else {
                return false;
            };
            let Ok(elapsed) = u64::try_from(now - pulse.starts) else {
                return false;
            };
            if elapsed != 0 {
                pulse.advance(host, level, elapsed);
            }
            elapsed < PULSES as u64 * TRAVEL_TICKS
        });

        // Existing outlines should get their team color back when the echo ends.
        if let Ok(colors) = host.query(ECHO_COLOR.get().expect("registered echo attachment"))
        {
            let Ok(scope) = host.attachment_read_scope() else { return };
            let mut iter = colors.iter();
            let mut expired = Vec::new();
            while let Ok(Some(row)) = iter.try_next() {
                let AttachmentHolder::Entity(entity) = row.holder else {
                    continue;
                };
                if entity
                    .level(host)
                    .and_then(|level| level.game_time(host))
                    .is_some_and(|now| row.with_value(scope, |color| now >= color.expires).unwrap_or(false))
                {
                    expired.push(entity.id());
                }
            }
            for entity in expired {
                let _ = ECHO_COLOR.get().expect("registered attachment").remove(host, Holder::Entity(entity));
            }
        }
    }

    pub fn remember_client_colors(&self, host: &dyn ClientHost) {
        let mut values = self.outline_colors.lock().unwrap();
        values.clear();
        if let Ok(colors) = host.query(ECHO_COLOR.get().expect("registered echo attachment"))
        {
            let Ok(scope) = host.attachment_read_scope() else { return };
            let mut iter = colors.iter();
            while let Ok(Some(row)) = iter.try_next() {
                if let AttachmentHolder::Entity(entity) = row.holder
                    && let Ok(rgb) = row.with_value(scope, |color| color.rgb)
                {
                    values.insert(entity.id(), rgb);
                }
            }
        }
    }

    pub fn outline(&self, event: &mut EntityOutlineEvent<'_>) {
        if event.outline.is_some()
            && let Some(&color) = self.outline_colors.lock().unwrap().get(&event.entity_id)
        {
            *event.outline = Some(color);
        }
    }
}

impl Pulse {
    fn advance(&mut self, host: &mut dyn ServerHost, level: LevelRef, elapsed: u64) {
        let Some(&glowing) = GLOWING.get() else {
            return;
        };
        for (index, hits) in self.hits.iter_mut().enumerate() {
            let offset = index as u64 * TRAVEL_TICKS;
            if !(offset..=offset + TRAVEL_TICKS).contains(&elapsed) {
                continue;
            }
            let tick = elapsed - offset;
            let step = RADIUS / TRAVEL_TICKS as f64;
            let front = (tick as f64 * step).max(IMMEDIATE_RADIUS);
            let back = if tick == 0 {
                0.
            } else {
                ((tick - 1) as f64 * step).max(IMMEDIATE_RADIUS)
            };
            if tick % 4 == 0 {
                show_front(host, level, self.origin, front, tick);
            }
            if front == back {
                continue;
            }
            let min = self.origin.map(|coord| coord - front);
            let max = self.origin.map(|coord| coord + front);
            for entity in level.entities_in(host, min, max).unwrap_or_default() {
                if hits.contains(&entity.id())
                    || entity
                        .kind(host)
                        .is_none_or(|kind| kind.id(host).owned_id() == "minecraft:player")
                {
                    continue;
                }
                let (Some(position), Some(body)) = (entity.position(host), host.living(entity))
                else {
                    continue;
                };
                let distance = position
                    .iter()
                    .zip(self.origin)
                    .map(|(coord, origin)| (coord - origin).powi(2))
                    .sum::<f64>()
                    .sqrt();
                if !(back..=front).contains(&distance) || body.alive(host) != Some(true) {
                    continue;
                }
                body.add_effect(
                    host,
                    &ActiveEffect::new(glowing, GLOW_TICKS, 0, false, false, false),
                );
                hits.insert(entity.id());
                let _ = ECHO_COLOR.get().expect("registered echo attachment").set(
                    host,
                    Holder::Entity(entity.id()),
                    EchoColor {
                        rgb: echo_color(distance),
                        expires: self.starts + elapsed as i64 + i64::from(GLOW_TICKS),
                    },
                );
            }
        }
    }
}

fn show_front(
    host: &mut dyn ServerHost,
    level: LevelRef,
    origin: [f64; 3],
    radius: f64,
    tick: u64,
) {
    let Some(&dust) = DUST.get() else {
        return;
    };
    let rgb = echo_color(radius);
    let color = [16, 8, 0].map(|shift| ((rgb >> shift) & 255) as f32 / 255.);
    let particle = ParticleOptions::dust(dust, color, 0.8);
    let count = 8 + (radius / 4.) as usize;
    for index in 0..count {
        let angle =
            std::f64::consts::TAU * (index as f64 + (tick as f64 / 8.).fract()) / count as f64;
        let at = [
            origin[0] + radius * angle.cos(),
            origin[1] + 0.8,
            origin[2] + radius * angle.sin(),
        ];
        level.send_particles(host, &particle, None, at, [0.; 3], 0., 1);
    }
}

fn echo_color(distance: f64) -> u32 {
    let band = (distance / RADIUS * 2.).clamp(0., 2.);
    let (near, far, t) = if band < 1. {
        ([79., 255., 177.], [84., 185., 255.], band)
    } else {
        ([84., 185., 255.], [240., 112., 255.], band - 1.)
    };
    (0..3).fold(0, |rgb, index| {
        rgb << 8 | (near[index] + (far[index] - near[index]) * t).round() as u32
    })
}

use crate::dev_compat::{OwnedResourceId as _, EntitySnapshot as _};

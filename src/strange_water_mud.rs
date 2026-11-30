//! React to new contacts and line the generated island stream corridors.
use mod_api::*;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::{Arc, Mutex, OnceLock},
};

const WATER: &str = "strangely_charming:strange_water";
const MUD: &str = "strangely_charming:red_mud";
const DRIP: &str = "strangely_charming:strange_water_drip";
const SOIL: [&str; 2] = ["minecraft:dirt", "minecraft:grass_block"];
const FACES: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];
static FLUIDS: OnceLock<[FluidKey; 2]> = OnceLock::new();
type Contacts = BTreeMap<String, BTreeSet<[i32; 3]>>;

#[derive(Default)]
pub struct WetSoil {
    contacts: Mutex<Contacts>,
    streams: Mutex<VecDeque<Vec<[i32; 3]>>>,
}

fn neighbors([x, y, z]: [i32; 3]) -> impl Iterator<Item = [i32; 3]> {
    FACES
        .into_iter()
        .map(move |[dx, dy, dz]| [x + dx, y + dy, z + dz])
}

impl WetSoil {
    pub fn clear(&self) {
        self.contacts.lock().unwrap().clear();
        self.streams.lock().unwrap().clear();
    }

    pub fn changed(&self, level: &dyn LevelHost, event: &BlockChangedEvent) {
        let Some(block) = level.state_block(event.new) else {
            return;
        };
        let at = [event.pos.x, event.pos.y, event.pos.z];
        if SOIL.contains(&block) {
            // Check just these six faces now and validate the final contact at the next tick.
            if neighbors(at).any(|p| level.fluid_state(p).is_some_and(is_strange)) {
                self.contacts
                    .lock()
                    .unwrap()
                    .entry(event.dimension.key().id().to_string())
                    .or_default()
                    .insert(at);
            }
        } else if block == WATER {
            let mut contacts = neighbors(at)
                .filter(|&p| {
                    level
                        .block_state(p)
                        .and_then(|s| level.state_block(s))
                        .is_some_and(|name| SOIL.contains(&name))
                })
                .peekable();
            if contacts.peek().is_some() {
                self.contacts
                    .lock()
                    .unwrap()
                    .entry(event.dimension.key().id().to_string())
                    .or_default()
                    .extend(contacts);
            }
        }
    }

    pub fn loaded(&self, h: &dyn ServerHost, event: &ChunkLoadEvent<'_>) {
        if event.dimension != crate::LEVEL {
            return;
        }
        let Some(seed) = h.level(crate::LEVEL).and_then(|level| level.seed(h)) else {
            return;
        };
        let columns = crate::terrain::spring_columns(seed, event.chunk);
        if !columns.is_empty() {
            self.streams.lock().unwrap().push_back(columns);
        }
    }

    fn line_streams(&self, h: &mut dyn ServerHost) {
        let (Some(level), Some(mud)) = (h.level(crate::LEVEL), h.block_state_id(MUD)) else {
            return;
        };
        for _ in 0..2 {
            let Some(columns) = self.streams.lock().unwrap().pop_front() else {
                break;
            };
            let mut lining = BTreeSet::new();
            for [x, surface, z] in columns {
                if !level.is_loaded(h, [x, surface, z]) {
                    continue;
                }
                for y in surface - 8..=surface + 5 {
                    if !level.fluid_state(h, [x, y, z]).is_some_and(is_strange) {
                        continue;
                    }
                    lining.extend(neighbors([x, y, z]).filter(|p| p[1] <= y));
                }
            }
            for pos in lining {
                if level.block(h, pos).is_some_and(|b| {
                    matches!(
                        b.id(h).owned_id().as_str(),
                        "minecraft:dirt"
                            | "minecraft:grass_block"
                            | "minecraft:coarse_dirt"
                            | "minecraft:podzol"
                            | "minecraft:stone"
                    )
                }) {
                    let _ = level.set_block(h, pos, mud, BlockUpdateFlags::CLIENTS);
                }
            }
        }
    }

    pub fn tick(&self, h: &mut dyn ServerHost) {
        self.line_streams(h);
        let queued = std::mem::take(&mut *self.contacts.lock().unwrap());
        if queued.is_empty() {
            return;
        }
        let Some(mud) = h.block_state_id(MUD) else {
            return;
        };
        for (dimension, positions) in queued {
            let Some(level) = h.level(&dimension) else {
                continue;
            };
            for at in positions {
                if level
                    .block(h, at)
                    .is_some_and(|b| SOIL.contains(&b.id(h).owned_id().as_str()))
                    && neighbors(at).any(|p| level.fluid_state(h, p).is_some_and(is_strange))
                {
                    let _ = level.set_block(
                        h,
                        at,
                        mud,
                        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                    );
                }
            }
        }
    }
}

fn is_strange(fluid: FluidState) -> bool {
    FLUIDS.get().is_some_and(|keys| keys.contains(&fluid.fluid))
}

struct Soak;
#[mod_api::sunrise_part]
impl ItemPart for Soak {
    fn on_entity_item_update(
        &self,
        e: &mut OnEntityItemUpdateEvent<'_>,
    ) -> Flow {
        let Some((entity, Some(stack))) = e.subject.with_view(|view| (
            view.handle().entity(), view.with_stack(|stack| stack.project()).flatten()
        )) else { return Flow::Continue };
        let h = e.subject.host();
        let Some(item) = h.item_entity(entity) else { return Flow::Continue };
        let touches_water = (|| {
            let level = entity.level(h)?;
            let [min, max] = entity.bounding_box(h)?;
            for x in min[0].floor() as i32..=(max[0] - 0.001).floor() as i32 {
                for y in min[1].floor() as i32..=(max[1] - 0.001).floor() as i32 {
                    for z in min[2].floor() as i32..=(max[2] - 0.001).floor() as i32 {
                        let at = [x, y, z];
                        if level.fluid_state(h, at).is_some_and(is_strange)
                            && level.fluid_shape(h, at).is_some_and(|boxes| {
                                boxes.iter().any(|shape| f64::from(y) + shape[4] > min[1])
                            })
                        {
                            return Some(());
                        }
                    }
                }
            }
            None
        })()
        .is_some();
        if touches_water && let Some(key) = h.item_key(&Identifier::parse(MUD).unwrap()) {
            let mut mud = ItemStack::of(key);
            if mud.set_count(stack.count()).is_ok() {
                let _ = item.set_stack(h, Some(mud));
            }
        }
        Flow::Continue
    }
}

pub fn register(r: &mut dyn Registrar) {
    DRIP_TYPE.get_or_init(|| r.register_particle_type(DRIP, false, ParticleMapCodec::unit(), ParticleStreamCodec::wire()));
    FLUIDS.get_or_init(|| {
        [
            r.fluid_key(WATER),
            r.fluid_key("strangely_charming:flowing_strange_water"),
        ]
    });
    for id in SOIL {
        let key = r.item_key(id);
        r.item_part(key, Soak);
    }
}

struct RisingDrip;
struct RisingDripParticle;
impl ParticleProvider for RisingDrip {
    fn create_particle(&self, _: &mut ParticleSpawn<'_, ()>, _: &mut dyn ParticleTickView) -> Option<Box<dyn CustomParticle>> {
        Some(Box::new(RisingDripParticle))
    }
}
impl CustomParticle for RisingDripParticle {
    fn tick(&mut self, p: &mut dyn ParticleTickView, _: &dyn ParticleLevelView) {
        if !p.advance_age() { return; }
        let mut position = p.position();
        let mut velocity = p.velocity();
        const HANG_TICKS: i32 = 5;
        p.set_sprite_index(usize::try_from(u32::from(p.age() > HANG_TICKS)).unwrap_or(0));
        if p.age() > HANG_TICKS {
            velocity[1] = (velocity[1] + 0.006).min(0.048);
        }
        position[1] += velocity[1];
        let remaining = (p.lifetime() - p.age()) as f32;
        p.set_rgba([0.57, 0.22, 0.29, 0.70 * (remaining / 8.).clamp(0., 1.)]);
        p.set_position(position);
        p.set_velocity(velocity);
    }
}

pub fn particles(e: &mut RegisterParticleProvidersEvent<'_>) {
    if let Some(ty) = DRIP_TYPE.get() { e.providers.register_sprite_set(*ty, |_| RisingDrip); }
}

use crate::dev_compat::{OwnedResourceId as _};

static DRIP_TYPE: OnceLock<ParticleType<()>> = OnceLock::new();

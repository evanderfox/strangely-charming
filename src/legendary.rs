//! One legendary roll per loot-table chest, with the discovery biome saved on the item.
use crate::{LEVEL, config, enchantments, regions};
use mod_api::*;
use std::sync::{
    OnceLock, RwLock,
    atomic::{AtomicU64, Ordering},
};

const NS: &str = "strangely_charming";
const DATA: &str = "minecraft:custom_data";
const BIOME: &str = "sc_legendary_biome";
const DYE: &str = "sc_glint_dye";
const COLORS: [&str; 5] = ["#ee776f", "#bbe0ff", "#f2d37b", "#a0d7b2", "#f5a7cc"];
struct Gear {
    base: &'static str,
    weight: u64,
    noun: &'static str,
    slot: Option<&'static str>,
    enchants: &'static [(&'static str, i32)],
}
const SWORD: &[(&str, i32)] = &[
    ("sharpness", 5),
    ("smite", 5),
    ("looting", 3),
    ("fire_aspect", 2),
    ("sweeping_edge", 3),
];
const AXE: &[(&str, i32)] = &[
    ("sharpness", 5),
    ("smite", 5),
    ("efficiency", 5),
    ("unbreaking", 3),
];
const DIGGING: &[(&str, i32)] = &[("efficiency", 5), ("fortune", 3), ("unbreaking", 3)];
const ARMOR: &[(&str, i32)] = &[
    ("protection", 4),
    ("fire_protection", 4),
    ("blast_protection", 4),
    ("projectile_protection", 4),
    ("thorns", 3),
    ("unbreaking", 3),
];
const HELMET: &[(&str, i32)] = &[
    ("protection", 4),
    ("projectile_protection", 4),
    ("respiration", 3),
    ("thorns", 3),
    ("unbreaking", 3),
];
const BOOTS: &[(&str, i32)] = &[
    ("protection", 4),
    ("fire_protection", 4),
    ("feather_falling", 4),
    ("depth_strider", 3),
    ("unbreaking", 3),
];

const GEAR: &[Gear] = &[
    Gear {
        base: "netherite_sword",
        weight: 4,
        noun: "Sword",
        slot: None,
        enchants: SWORD,
    },
    Gear {
        base: "netherite_axe",
        weight: 4,
        noun: "Axe",
        slot: None,
        enchants: AXE,
    },
    Gear {
        base: "shield",
        weight: 2,
        noun: "Shield",
        slot: None,
        enchants: &[("unbreaking", 3)],
    },
    Gear {
        base: "netherite_pickaxe",
        weight: 4,
        noun: "Pickaxe",
        slot: None,
        enchants: DIGGING,
    },
    Gear {
        base: "netherite_shovel",
        weight: 2,
        noun: "Shovel",
        slot: None,
        enchants: DIGGING,
    },
    Gear {
        base: "netherite_hoe",
        weight: 1,
        noun: "Hoe",
        slot: None,
        enchants: DIGGING,
    },
    Gear {
        base: "runebreaker",
        weight: 1,
        noun: "Runebreaker",
        slot: None,
        enchants: AXE,
    },
    Gear {
        base: "netherite_helmet",
        weight: 4,
        noun: "Helm",
        slot: Some("head"),
        enchants: HELMET,
    },
    Gear {
        base: "netherite_chestplate",
        weight: 4,
        noun: "Cuirass",
        slot: Some("chest"),
        enchants: ARMOR,
    },
    Gear {
        base: "netherite_leggings",
        weight: 4,
        noun: "Greaves",
        slot: Some("legs"),
        enchants: ARMOR,
    },
    Gear {
        base: "netherite_boots",
        weight: 4,
        noun: "Sabatons",
        slot: Some("feet"),
        enchants: BOOTS,
    },
];
const STYLES: [&str; 3] = ["light", "medium", "heavy"];

static KEYS: OnceLock<Vec<[ItemKey; 3]>> = OnceLock::new();
// Sampling the native loot service keeps vanilla eligibility, enchantability,
// incompatible pairs and weighting. Independent sequences leave stock chest draws alone.
static BASELINES: RwLock<Vec<Vec<Compound>>> = RwLock::new(Vec::new());
static SEED: RwLock<Option<i64>> = RwLock::new(None);
static TEST_ROLL: AtomicU64 = AtomicU64::new(0);
static WORKSHOP_ROLL: AtomicU64 = AtomicU64::new(0);

pub fn register(r: &mut dyn Registrar) {
    let keys = GEAR
        .iter()
        .map(|gear| {
            if gear.slot.is_some() && crate::legendary_resources::VARIETY {
                let piece = gear.base.trim_start_matches("netherite_");
                STYLES.map(|style| r.item_key(&format!("{NS}:legendary_{style}_{piece}")))
            } else {
                let id = match gear.base {
                    "netherite_sword" => if crate::legendary_resources::ITEM_MODELS.is_empty() {
                        "minecraft:netherite_sword".to_owned()
                    } else { format!("{NS}:legendary_netherite_sword") },
                    "runebreaker" => format!("{NS}:runebreaker"),
                    other => format!("minecraft:{other}"),
                };
                [r.item_key(&id); 3]
            }
        })
        .collect();
    let _ = KEYS.set(keys);
}

pub fn reset() {
    *SEED.write().unwrap() = None;
    BASELINES.write().unwrap().clear();
}

pub fn prepare(h: &mut dyn ServerHost) {
    let Some(level) = h.level(h.dimension()) else {
        return;
    };
    // Outerlands may still be unopened on a fresh server.
    *SEED.write().unwrap() = h.level(LEVEL).and_then(|outerlands| outerlands.seed(h))
        .or_else(|| level.seed(h));
    let mut curses = vec!["minecraft:binding_curse".to_owned(), "minecraft:vanishing_curse".to_owned()];
    curses.extend(h.enchantments().into_iter().filter(|info| info.curse).map(|info| info.id));
    let baseline = GEAR
        .iter()
        .map(|gear| {
            let mut rolls = Vec::with_capacity(64);
            let table = format!("{NS}:legendary_baseline/{}", gear.base);
            for _ in 0..64 {
                let Some(stack) = level
                    .roll_loot(h, &table, [0.; 3], None, None)
                    .ok()
                    .flatten()
                    .and_then(|mut stacks| stacks.pop())
                else {
                    break;
                };
                let mut base = match stack
                    .components()
                    .and_then(|c| c.as_nbt().get(&"minecraft:enchantments".into()))
                {
                    Some(Tag::Compound(enchants)) => enchants.clone(),
                    _ => Compound::default(),
                };
                for curse in &curses {
                    base.remove(&curse.as_str().into());
                }
                rolls.push(base);
            }
            rolls
        })
        .collect();
    *BASELINES.write().unwrap() = baseline;
}

pub fn bonus(base: &str, random: u64) -> Option<(&'static str, i32)> {
    use enchantments::{GROWTH, ICE_ASPECT, REPEL, SHULKING, TREASURE};
    let candidates: &[&str] = match base {
        "netherite_sword" | "netherite_axe" | "runebreaker" => &[ICE_ASPECT, REPEL],
        "netherite_shovel" | "netherite_hoe" => &[GROWTH, REPEL],
        "netherite_pickaxe" => &[REPEL],
        "bow" | "crossbow" => &[SHULKING],
        _ => return None,
    };
    if random % 10 != 0 {
        return None;
    }
    let name = candidates[((random >> 12) % candidates.len() as u64) as usize];
    let (_, max) = TREASURE.into_iter().find(|&(id, _)| id == name)?;
    Some((name, 1 + ((random >> 24) % max as u64) as i32))
}

fn enchantments(gear_id: usize, random: u64) -> Compound {
    let baseline = BASELINES.read().unwrap();
    let mut enchants = baseline
        .get(gear_id)
        .filter(|rolls| !rolls.is_empty())
        .map(|rolls| rolls[(random as usize) % rolls.len()].clone())
        .unwrap_or_default();
    let tiered: Vec<_> = crate::legendary_resources::TIERED_ENCHANTMENTS
        .iter()
        .copied()
        .filter(|(name, _)| enchants.contains_key(&(*name).into()))
        .collect();
    let choose = (random >> 28) as usize;
    let (name, max) = if tiered.is_empty() {
        let fallback = if enchants.contains_key(&"minecraft:silk_touch".into()) {
            &[("efficiency", 5), ("unbreaking", 3)]
        } else {
            GEAR[gear_id].enchants
        };
        let (id, max) = fallback[choose % fallback.len()];
        (format!("minecraft:{id}"), max)
    } else {
        let (id, max) = tiered[choose % tiered.len()];
        (id.to_owned(), max)
    };
    let level = (max + 1 + ((random >> 44) % 3) as i32).min(10);
    enchants.insert(name.as_str().into(), Tag::Int(level));
    let base = GEAR[gear_id].base;
    if let Some((id, level)) = bonus(base, random.rotate_left(23)) {
        enchants.insert(id.into(), Tag::Int(level));
    }
    if base == "bow" {
        for id in enchantments::ELDRITCH {
            enchants.insert(id.into(), Tag::Int(1));
        }
    }
    enchants
}

pub fn level_load(h: &dyn ServerHost, dimension: &str) {
    if dimension == LEVEL
        && let Some(seed) = h.level(LEVEL).and_then(|level| level.seed(h))
    {
        *SEED.write().unwrap() = Some(seed);
    }
}

fn data(stack: &ItemStack) -> Option<Compound> {
    match stack.components()?.as_nbt().get(&DATA.into())? {
        Tag::Compound(data) => Some(data.clone()),
        _ => None,
    }
}

pub fn marked(stack: &ItemStack) -> bool {
    matches!(
        stack.components().and_then(|c| c.as_nbt().get(&DATA.into())),
        Some(Tag::Compound(data)) if data.contains_key(&"sc_legendary".into())
    )
}

pub fn upgrade_bow(h: &dyn Host, stack: &mut ItemStack) -> bool {
    if stack.item().id(h).owned_id() != "minecraft:bow" || !marked(stack) {
        return false;
    }
    let mut levels = enchantments::levels(stack).cloned().unwrap_or_default();
    if enchantments::ELDRITCH.iter().all(|&id| levels.contains_key(&id.into())) {
        return false;
    }
    for id in enchantments::ELDRITCH {
        levels.entry(id.into()).or_insert(Tag::Int(1));
    }
    stack.apply_components(&[("minecraft:enchantments".into(), Tag::Compound(levels))].into()).is_ok()
}

pub fn upgrade_carried_bows(h: &mut dyn ServerHost) {
    for player in h.players().server_players() {
        for (slot, mut stack) in player.inventory_slots(h).unwrap_or_default() {
            if upgrade_bow(h, &mut stack) {
                let _ = player.set_inventory_slot(h, slot, Some(stack));
            }
        }
    }
}

pub fn style_existing(stack: &mut ItemStack, biome: usize, random: u64) {
    let mut data = data(stack).unwrap_or_default();
    if data.contains_key(&BIOME.into()) {
        return;
    }
    data.insert(BIOME.into(), Tag::String(regions::NAMES[biome].into()));
    data.insert(DYE.into(), Tag::Byte((random % 16) as i8));
    let _ = stack.apply_components(&[(DATA.into(), Tag::Compound(data))].into());
}

fn text(value: &str, color: &str, italic: bool) -> Tag {
    Tag::Compound(
        [
            ("text".into(), Tag::String(value.into())),
            ("color".into(), Tag::String(color.into())),
            ("italic".into(), Tag::Byte(i8::from(italic))),
        ]
        .into(),
    )
}

pub(crate) fn roll(biome: usize, random: u64) -> Option<ItemStack> {
    let total_weight: u64 = GEAR.iter().map(|gear| gear.weight).sum();
    let mut choice = random % total_weight;
    let gear_id = GEAR.iter().position(|gear| {
        if choice < gear.weight {
            return true;
        }
        choice -= gear.weight;
        false
    })?;
    let gear = &GEAR[gear_id];
    let equip = (random >> 20) as usize % STYLES.len();
    let enchantments = enchantments(gear_id, random.rotate_right(17));
    let name = crate::legendary_names::roll(biome, gear.noun, random);
    let mut stack = ItemStack::of(KEYS.get()?.get(gear_id)?[equip]);
    let mut components: Compound = [
        (
            DATA.into(),
            Tag::Compound(
                [
                    ("sc_legendary".into(), Tag::Byte(1)),
                    (BIOME.into(), Tag::String(regions::NAMES[biome].into())),
                    (DYE.into(), Tag::Byte((random >> 52 & 15) as i8)),
                ]
                .into(),
            ),
        ),
        (
            "minecraft:custom_name".into(),
            text(&name, COLORS[biome], false),
        ),
        ("minecraft:rarity".into(), Tag::String("epic".into())),
        ("minecraft:enchantments".into(), Tag::Compound(enchantments)),
        (
            "minecraft:damage_resistant".into(),
            Tag::Compound(
                [(
                    "types".into(),
                    Tag::String("#strangely_charming:legendary_item_damage".into()),
                )]
                .into(),
            ),
        ),
    ]
    .into();
    // The armor item supplies its own matching inventory and equipped art.
    if let Some((_, models)) = crate::legendary_resources::ITEM_MODELS
        .iter()
        .find(|(base, _)| *base == gear.base)
    {
        let model = models[((random >> 32) as usize) % models.len()];
        components.insert("minecraft:item_model".into(), Tag::String(model.into()));
    }
    if gear.base == "shield" {
        components.insert("minecraft:max_damage".into(), Tag::Int(2031));
    }
    match stack.apply_components(&components) {
        Ok(()) => Some(stack),
        Err(error) => {
            eprintln!("SC: could not create legendary {}: {error:?}", gear.base);
            None
        }
    }
}

pub fn fill(h: &dyn LevelHost, e: &mut ContainerLootFilledEvent<'_, '_>) {
    let preview = e.context.block.and_then(|pos|
        crate::showcase::loot_biome(e.context.dimension, pos, e.context.table));
    if e.context.dimension != LEVEL && preview.is_none() {
        return;
    }
    if let Some(at) = e.context.block {
        let block = h.block_state(at).and_then(|state| h.state_block(state));
        if !block
            .is_some_and(|block| matches!(block, "minecraft:chest" | "minecraft:trapped_chest"))
        {
            return;
        }
    } else if e.context.entity.is_none() {
        return;
    }
    let seed = if preview.is_some() {
        // Real rooms key this chance to their location. Replacing a preview chest
        // simulates opening a fresh site, including its independent book roll.
        let counter = WORKSHOP_ROLL.fetch_add(1, Ordering::Relaxed);
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos() as u64);
        (time ^ counter.rotate_left(17)) as i64
    } else {
        let Some(seed) = *SEED.read().unwrap() else { return };
        seed
    };
    let [x, y, z] = e.context.origin.map(|value| value.floor() as i32);
    let table = e.context.table;
    let chance = if table == "strangely_charming:chests/overgrown_vault" {
        4
    } else if table.starts_with("strangely_charming:chests/misty_treasure") {
        2
    } else {
        1
    };
    let random = regions::hash(
        seed ^ i64::from(y).wrapping_mul(0x329bf17) ^ 0x4b485079,
        x,
        z,
    );
    // One independent 2% book roll, without replacing the chest's native pools.
    let book_random = regions::hash(seed ^ i64::from(y).wrapping_mul(0x329bf17) ^ 0x5343424f, x, z);
    if book_random % 100 < 2 {
        if let Some(book) = enchantments::book(regions::hash(book_random as i64, z, x)) {
            e.drops.insert(0, book);
        }
    }
    let biome = if let Some(biome) = preview {
        biome
    } else if table.starts_with("strangely_charming:chests/misty_") {
        4
    } else {
        regions::at(seed, x.div_euclid(4) * 4, z.div_euclid(4) * 4)
    };
    if random % 100 < chance
        && let Some(item) = roll(biome, regions::hash(random as i64, z, x))
    {
        e.drops.insert(0, item);
    }
    if e.context.dimension == LEVEL && e.context.block.is_some()
        && let Some(scroll) = crate::loremaster::outerlands_scroll(
            biome, regions::hash(random as i64 ^ 0x53435155, x, z),
        )
    {
        e.drops.insert(0, scroll);
    }
    let mut regional = Vec::new();
    crate::treasure::regional(biome, regions::hash(random as i64, x, z), &mut regional);
    for stack in regional { let _ = e.drops.push(stack); }
}

pub fn tooltip_lines(event: &mut ItemTooltipEvent<'_>) {
    let Some(stack) = event.stack.project() else { return };
    if !marked(&stack) {
        return;
    }
    // Old legendary stacks can retain the original rolled lore on disk.
    use mod_api::text::TextContent;
    let lore = stack.components().and_then(|patch| {
        let Tag::List(lines) = patch.as_nbt().get(&"minecraft:lore".into())? else { return None };
        let Tag::Compound(line) = lines.last()? else { return None };
        let Tag::String(value) = line.get(&"text".into())? else { return None };
        Some(value.to_string_lossy())
    });
    if let Some(lore) = lore {
        event.lines.retain(|line| {
            let Ok((line, _)) = line else { return true };
            !matches!(&line.content, TextContent::Literal(value) if value == &lore)
        });
    }
}

pub fn position_tooltip(h: &dyn ClientHost, e: &mut RenderTooltipPreEvent<'_>) {
    let Some(stack) = e.stack else { return };
    if crate::writing_desk::frame(stack).is_none()
        && (!config::visual().legendary_tooltip_frames
            || !(marked(stack) || crate::totems::tooltip_id(h, stack).is_some()))
    {
        return;
    }
    // Frame sprites extend 12 GUI pixels past the content on all sides.
    let mut size = [0, 0];
    e.draw.with_tooltip_font(e.font, |font| {
        for component in e.components {
            size[0] = size[0].max(component.width(font).unwrap_or(0));
            size[1] += component.height(font).unwrap_or(0);
        }
    });
    e.place.x = e.place.x.clamp(0, (e.screen[0] as i32 - size[0] - 24).max(0));
    e.place.y = e.place.y.clamp(24, (e.screen[1] as i32 - size[1] - 2).max(24));
}

pub fn tooltip(h: &dyn ClientHost, e: &mut RenderTooltipTextureEvent<'_>) {
    if !config::visual().legendary_tooltip_frames {
        return;
    }
    if let Some(stack) = e.stack {
        let id = stack.item().id(h).owned_id();
        let biome = id.strip_prefix("strangely_charming:").and_then(|name| {
            if matches!(name, "scroll_sealed_master" | "scroll_sealed_overworld" | "scroll_sealed_overworld_deep"
                | "scroll_sealed_briar_fields" | "scroll_sealed_moonhollow" | "scroll_sealed_thunderwaste"
                | "scroll_sealed_blighted_city" | "scroll_sealed_roseveil")
            {
                Some("briar_fields")
            } else if name.ends_with("greater_invisibility") {
                Some("moonhollow")
            } else if name.starts_with("auto_") || name.starts_with("waterproof_") {
                Some("blighted_city")
            } else {
                None
            }
        });
        if let Some(biome) = biome {
            *e.texture = Identifier::parse(&format!("{NS}:legendary_{biome}")).ok();
            return;
        }
    }
    if let Some(id) = e.stack.and_then(|stack| crate::totems::tooltip_id(h, stack)) {
        *e.texture = Some(id);
        return;
    }
    let Some(data) = e.stack.and_then(data) else {
        return;
    };
    if !data.contains_key(&"sc_legendary".into()) {
        return;
    }
    let biome = match data.get(&BIOME.into()) {
        Some(Tag::String(name)) => regions::NAMES
            .iter()
            .copied()
            .find(|id| *id == name.to_string_lossy()),
        _ => Some("roseveil"),
    };
    if let Some(biome) = biome {
        *e.texture = Identifier::parse(&format!("{NS}:legendary_{biome}")).ok();
    }
}

pub fn command(h: &mut dyn ServerHost, player: PlayerRef, biome: Option<&str>) {
    let biome = biome
        .and_then(|name| regions::NAMES.iter().position(|n| *n == name))
        .or_else(|| {
            let level = player.level(h)?;
            let [x, _, z] = player.entity().position(h)?;
            (level.dimension_id() == LEVEL).then(|| {
                regions::at(
                    level.seed(h).unwrap_or(0),
                    x.floor() as i32,
                    z.floor() as i32,
                )
            })
        })
        .unwrap_or(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos() as i64);
    let sequence = TEST_ROLL.fetch_add(1, Ordering::Relaxed);
    let random = regions::hash(now, sequence as i32, biome as i32);
    if BASELINES.read().unwrap().is_empty() { prepare(h); }
    let result = roll(biome, random).is_some_and(|stack| {
        player.give_stack(h, stack).is_ok_and(|remainder| remainder.is_none())
    });
    crate::progression::msg(
        h,
        player,
        if result {
            "Legendary treasure rolled."
        } else {
            "Could not give legendary treasure."
        },
    );
}

use crate::dev_compat::{OwnedResourceId as _, OwnedInventory as _};

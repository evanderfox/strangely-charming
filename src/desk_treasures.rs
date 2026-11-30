use mod_api::*;

pub const GLINT: &str = "minecraft:enchantment_glint_override";
const THEME: &str = "sc_desk_glint_theme";
const ORIGINAL_GLINT: &str = "sc_desk_original_glint";

include!("desk_palettes.rs");

#[derive(Clone, Copy)]
pub enum Theme {
    GenderFluid,
    GayAgenda,
}

impl Theme {
    pub fn from_item(id: &str) -> Option<Self> {
        Self::from_key(id.strip_prefix("strangely_charming:")?)
    }

    fn from_key(key: &str) -> Option<Self> {
        match key {
            "gender_fluid" => Some(Self::GenderFluid),
            "gay_agenda" => Some(Self::GayAgenda),
            _ => None,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::GenderFluid => "gender_fluid",
            Self::GayAgenda => "gay_agenda",
        }
    }

    pub fn stored(data: &Compound) -> Option<Self> {
        let Tag::String(key) = data.get(&THEME.into())? else { return None };
        Self::from_key(&key.to_string_lossy())
    }

    pub fn store(self, stack: &ItemStack, data: &mut Compound) {
        if Self::stored(data).is_none() {
            let original = match stack.components().map(|p| p.as_nbt()) {
                Some(patch) if patch.contains_key(&"!minecraft:enchantment_glint_override".into()) => 2,
                Some(patch) => match patch.get(&GLINT.into()) {
                    Some(Tag::Byte(n)) => i8::from(*n != 0),
                    _ => -1,
                },
                None => -1,
            };
            data.insert(ORIGINAL_GLINT.into(), Tag::Byte(original));
        }
        data.insert(THEME.into(), Tag::String(self.key().into()));
    }

    pub fn title(self, name: &str) -> Tag {
        let colors = match self {
            Self::GenderFluid => GENDER_FLUID,
            Self::GayAgenda => GAY_AGENDA,
        };
        let length = name.chars().count().saturating_sub(1).max(1);
        let parts = name.chars().enumerate().map(|(index, glyph)| {
            let at = index as f32 * (colors.len() - 1) as f32 / length as f32;
            let lower = at.floor() as usize;
            let channels: [u8; 3] = std::array::from_fn(|channel| {
                let from = f32::from(colors[lower][channel]);
                let to = f32::from(colors[(lower + 1).min(colors.len() - 1)][channel]);
                (from * (1.0 - at.fract()) + to * at.fract()).round() as u8
            });
            let [r, g, b] = channels;
            let color = format!("#{r:02x}{g:02x}{b:02x}");
            super::writing_desk::literal_title(&glyph.to_string(), Some(&color))
        }).collect();
        Tag::Compound([
            ("text".into(), Tag::String("".into())),
            ("extra".into(), Tag::List(parts)),
        ].into())
    }
}

pub fn restore_glint(stack: &mut ItemStack, pristine: &ItemStack, data: &mut Compound) -> Option<()> {
    data.remove(&THEME.into());
    match data.remove(&ORIGINAL_GLINT.into()) {
        Some(Tag::Byte(n @ (0 | 1))) => {
            stack.apply_components(&[(GLINT.into(), Tag::Byte(n))].into()).ok()?;
        }
        Some(Tag::Byte(2)) => {
            stack.apply_components(&[("!minecraft:enchantment_glint_override".into(), Tag::Compound(Compound::new()))].into()).ok()?;
        }
        _ => stack.copy_component_from(pristine, GLINT),
    }
    Some(())
}

pub fn loot(event: &mut LootTableLoadEvent<'_>) {
    let (key, chance) = match event.id {
        "minecraft:chests/pillager_outpost" => ("gender_fluid", 0.33),
        "minecraft:chests/igloo_chest" => ("gay_agenda", 0.50),
        _ => return,
    };
    let mut pool = event.table.clone();
    let Some(fields) = pool.as_object_mut() else { return };
    fields.clear();
    let mut entry = pool.clone();
    entry["type"] = "minecraft:item".into();
    entry["name"] = format!("strangely_charming:{key}").into();
    let mut condition = pool.clone();
    condition["type"] = "minecraft:random_chance".into();
    condition["chance"] = chance.into();
    pool["rolls"] = 1.into();
    pool["condition"] = condition;
    pool["entries"] = vec![entry].into();
    if let Some(pools) = event.table["pools"].as_array_mut() {
        pools.push(pool);
    }
}

pub fn tooltip(host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) -> bool {
    if Theme::from_item(&event.stack.item().id(host).owned_id()).is_none() {
        return false;
    }
    let _ = event.lines.push(Text::literal("You could probably use this at a writing desk."), 0xffaaaaaa);
    true
}

use crate::dev_compat::{OwnedResourceId as _};

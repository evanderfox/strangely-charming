use mod_api::*;
use std::cell::RefCell;
use std::sync::OnceLock;

include!("kiln_book_data.rs");

const ID: &str = "strangely_charming:kiln";
const RECIPE_TYPE: &str = "strangely_charming:kiln_smelting";
static BOOK_KEY: OnceLock<RecipeBookTypeKey> = OnceLock::new();

const HEAT: &str = "sc_heat";
const DURATION: &str = "sc_fuel_duration";
const PROGRESS: &str = "sc_progress";
const RECIPE: &str = "sc_recipe";

thread_local! {
    static LIGHT: RefCell<Vec<([i32; 3], bool)>> = const { RefCell::new(Vec::new()) };
}

pub fn sync_light(host: &mut dyn ServerHost, level: LevelRef) {
    for (pos, lit) in LIGHT.with_borrow_mut(std::mem::take) {
        let Some(state) = level.block_state(host, pos) else {
            continue;
        };
        if state.block().id(host).owned_id() != ID {
            continue;
        }
        if let Ok(next) = state.with(
            &host.block_states(),
            "lit",
            if lit { "true" } else { "false" },
        ) {
            if next != state {
                let _ = level.set_block(host, pos, next, BlockUpdateFlags::CLIENTS);
            }
        }
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    let block = registrar.block_key(ID);
    let entity = registrar.block_entity_type("kiln").blocks(&[ID]).build();
    let mut container = ModContainer::default();
    container.slots = 3;
    // Down extracts the result, up supplies material, sides supply fuel.
    container.faces = [vec![2], vec![0], vec![1], vec![1], vec![1], vec![1]];
    container.inputs = vec![0, 1];
    container.outputs = vec![2];
    container.menu = Some(ID.to_owned());
    registrar.block_container(&block, container);
    registrar
        .block_entity_part(&entity, Kiln)
        .expect("register kiln");
    registrar.menu_part(ID, Kiln);
    registrar.register_recipe_type(RECIPE_TYPE);
    registrar.register_raw_recipe_serializer(RECIPE_TYPE, RECIPE_TYPE);
    let book = registrar.recipe_book_type(ID).expect("register kiln recipe book");
    registrar.menu_recipe_book(ID, &book, RECIPE_TYPE,
        RecipeBookLayout::Furnace { input: 0, fuel: 1, result: 2 })
        .expect("bind kiln recipe book");
    let _ = BOOK_KEY.set(book.clone());
    registrar.register_menu_screen(ID, std::sync::Arc::new(move |_: &dyn ClientHost, _: MenuScreenOpen<'_>| {
        let mut layout = super::workstation_ui::screen(&[[56., 17.], [56., 53.], [116., 35.]], 166.);
        layout.own_background = true;
        layout.recipe_book = Some(book.clone());
        layout.recipe_book_toggle = Some(RecipeBookToggle { x: 20., y: 34., from: ToggleOrigin::Menu });
        Some(MenuScreen::new(layout).with_draw(draw_workstation))
    })).expect("register kiln station screen");


}

pub fn categories(event: &mut RecipeBookCategoriesEvent<'_>) {
    let Some(book) = BOOK_KEY.get().cloned() else { return };
    let displays = BOOK.iter().map(|&(id, input, output, duration)| RecipeBookDisplayEntry {
        recipe: id.into(),
        displays: vec![RecipeBookDisplay::Furnace {
            ingredient: RecipeSlotDisplay::Item(input.into()),
            fuel: RecipeSlotDisplay::AnyFuel,
            result: RecipeSlotDisplay::Item(output.into()),
            station: RecipeSlotDisplay::Item(ID.into()),
            duration,
            experience: 0.,
        }],
        placement: Some(PlacementInfo {
            cells: vec![Some(Ingredient::of(vec![input.into()]))],
            shape: None,
        }),
    }).collect();
    event.categories.push(RecipeBookCategory {
        id: "strangely_charming:kiln_firing".into(),
        recipe_type: RECIPE_TYPE.into(),
        icon: ID.into(),
        secondary_icon: None,
        target_menu: ID.into(),
        book,
        search_group: "strangely_charming:kiln_search".into(),
        displays,
    });
}

pub fn opened(host: &mut dyn ServerHost, event: &PlayerContainerOpenEvent<'_>) {
    if event.menu_type == ID {
        if let Some(player) = host.player(event.player) {
            let ids: Vec<_> = BOOK.iter().map(|row| row.0).collect();
            let _ = player.award_recipes(host, &ids);
        }
    }
}

struct Kiln;

#[mod_api::sunrise_part]
impl BlockPart for Kiln {}

fn special(id: &str) -> Option<&'static str> {
    Some(match id {
        "minecraft:mud" => "minecraft:clay",
        "minecraft:chorus_fruit" => "minecraft:purple_dye",
        "minecraft:charcoal" => "minecraft:black_dye",
        "strangely_charming:redbark_log"
        | "strangely_charming:redbark_wood"
        | "strangely_charming:stripped_redbark_log"
        | "strangely_charming:stripped_redbark_wood" => "minecraft:charcoal",
        _ => return None,
    })
}

fn material(id: &str) -> bool {
    if id == "strangely_charming:temple_ashlar_bricks"
        || id == "strangely_charming:ancient_stone_column"
        || id == "strangely_charming:cracked_ancient_stone_column"
    {
        return true;
    }
    let Some(id) = id.strip_prefix("minecraft:") else {
        return false;
    };
    matches!(
        id,
        "clay_ball"
            | "clay"
            | "sand"
            | "red_sand"
            | "cobblestone"
            | "stone"
            | "sandstone"
            | "red_sandstone"
            | "quartz_block"
            | "stone_bricks"
            | "netherrack"
            | "nether_bricks"
            | "deepslate_bricks"
            | "deepslate_tiles"
            | "polished_blackstone_bricks"
            | "wet_sponge"
            | "resin_clump"
            | "cactus"
            | "terracotta"
    ) || id.ends_with("_terracotta")
        || id.ends_with("_log")
        || id.ends_with("_wood")
}

fn recipe(h: &dyn Host, item: &ItemStack) -> Option<(ItemStack, i32)> {
    let id = item.item().id(h).owned_id();
    if let Some(output) = special(&id) {
        return Some((
            ItemStack::new(h.item_key(&Identifier::parse(output).ok()?)?, 1)?,
            100,
        ));
    }
    if !material(&id) {
        return None;
    }
    h.recipes_of_type("minecraft:smelting")
        .iter()
        .find_map(|recipe| {
            let output = recipe.results.first()?;
            let ingredient = recipe.ingredients.first()?;
            ingredient.test(h, item).then(|| {
                (
                    output.clone(),
                    (recipe.cooking_time.unwrap_or(200) / 2).max(1) as i32,
                )
            })
        })
}

fn number(tag: &Compound, key: &str) -> i32 {
    match tag.get(&key.into()) {
        Some(Tag::Int(value)) => *value,
        _ => 0,
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Kiln {
    fn menu_quick_move(&self, event: &mut MenuQuickMoveEvent<'_>) -> Flow {
        if event.slot < event.container_slots { return Flow::Continue; }
        let host = event.subject.host();
        let Some(stack) = event.stack.as_ref().filter(|s| s.item().id(host).owned_id() == "minecraft:charcoal") else {
            return Flow::Continue;
        };
        let limit = host.max_stack_size(stack.item()).unwrap_or(64);
        let Some(fuel) = event.subject.with_view(|view| view.item_slot(1).and_then(|item| item.to_owned()))
            else { return Flow::Continue };
        if fuel.as_ref().is_some_and(|other| !other.is_stackable_with(stack)) { return Flow::Cancel; }
        let current = fuel.as_ref().map_or(0, ItemStack::count);
        let transferred = stack.count().min(limit.saturating_sub(current));
        if transferred == 0 { return Flow::Cancel; }
        let mut merged = stack.clone();
        if merged.set_count(current + transferred).is_err() { return Flow::Continue; }
        if !event.subject.with_view(|mut view| view.set_item_slot(1, Some(merged)).ok() == Some(true)).unwrap_or(false) {
            return Flow::Continue;
        }
        *event.stack = stack.clone().shrink(transferred);
        Flow::Cancel
    }


    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, handle, old_heat, mut duration, old_progress, previous, original)) =
            event.subject.with_view(|view| (
                view.position(), view.handle(), number(view.nbt(), HEAT), number(view.nbt(), DURATION),
                number(view.nbt(), PROGRESS), view.nbt().get(&RECIPE.into()).cloned(),
                [0, 1, 2].map(|slot| view.item_slot(slot).and_then(|item| item.to_owned())),
            ))
        else { return };
        let mut items = original.clone();
        if old_heat == 0 && old_progress == 0 && (items[0].is_none() || items[1].is_none()) {
            return;
        }
        let host = event.subject.host();
        let mut input_id = None;
        let mut heat = old_heat.saturating_sub(1).max(0);
        let found = items[0].as_ref().and_then(|item| recipe(host, item));
        let mut total = 0;
        let mut progress = 0;
        if let (Some(input), Some((result, ticks))) = (&items[0], found) {
            total = ticks;
            let id = input.item().id(host).owned_id();
            let same = matches!(previous.as_ref(), Some(Tag::String(previous))
                if previous.to_string_lossy() == id);
            input_id = Some(Tag::String(id.as_str().into()));
            if same {
                progress = old_progress;
            }
            let fits = items[2].as_ref().is_none_or(|output| {
                output.item() == result.item()
                    && output.components() == result.components()
                    && output.count() + result.count()
                        <= host.max_stack_size(result.item()).unwrap_or(64)
            });
            if heat == 0
                && fits
                && let Some(fuel) = items[1].as_ref()
                && let Some(burn) = host.item_burn_time(fuel.item()).filter(|burn| *burn > 0)
            {
                // Half the cook time and a quarter of the fuel burn time give twice the fuel cost per item.
                let fuel_id = fuel.item().id(host).owned_id();
                if fuel_id != "minecraft:lava_bucket" || fuel.count() == 1 {
                    duration = (burn / 4).max(1);
                    heat = duration;
                    items[1] = if fuel_id == "minecraft:lava_bucket" {
                        Identifier::parse("minecraft:bucket")
                            .ok()
                            .and_then(|id| host.item_key(&id))
                            .and_then(|key| ItemStack::new(key, 1))
                    } else {
                        items[1].take().and_then(|fuel| fuel.shrink(1))
                    };
                }
            }
            if fits && heat > 0 {
                progress += 1;
                if progress >= total {
                    items[0] = items[0].take().and_then(|input| input.shrink(1));
                    if let Some(output) = items[2].as_mut() {
                        let _ = output.grow(result.count());
                    } else {
                        items[2] = Some(result);
                    }
                    progress = 0;
                }
            } else {
                progress = progress.saturating_sub(2).max(0);
            }
        }
        let changed = event.subject.with_view(|mut view| {
            let mut dirty = false;
            for (index, (before, after)) in original.into_iter().zip(items).enumerate() {
                if before != after {
                    dirty |= view.set_item_slot(index as u32, after).unwrap_or(false);
                }
            }
            if let Some(input_id) = input_id {
                dirty |= view.set_nbt(RECIPE.into(), Some(input_id));
            }
            for (key, val) in [(HEAT, heat), (DURATION, duration), (PROGRESS, progress)] {
                dirty |= view.set_nbt(key.into(), Some(Tag::Int(val)));
            }
            view.set_data_slots(&[heat, duration, progress, total]);
            dirty
        });
        if changed == Some(true) {
            let _ = handle.set_changed(event.subject.host());
        }
        if (old_heat > 0) != (heat > 0) {
            LIGHT.with_borrow_mut(|changes| changes.push((pos, heat > 0)));
        }
    }
}

fn draw_workstation(_: &dyn ClientHost, e: MenuScreenFrame<'_>, draw: &mut dyn DrawContext) {
        let [x, y] = e.origin;
        let data = |index| e.data.get(index).copied().unwrap_or(0);
        draw.sprite("gui/container/furnace", [0., 0., 176., 166.], [x, y, 176., 166.], None);
        if data(0) > 0 {
            let height = (13. * data(0) as f32 / data(1).max(1) as f32).ceil().min(13.) + 1.;
            let top = 14. - height;
            draw.sprite("container/furnace/lit_progress", [0., top, 14., height],
                [x + 56., y + 36. + top, 14., height], None);
        }
        if data(2) > 0 && data(3) > 0 {
            let width = (24. * data(2) as f32 / data(3) as f32).ceil().min(24.);
            draw.sprite("container/furnace/burn_progress", [0., 0., width, 16.],
                [x + 79., y + 34., width, 16.], None);
        }
    }

#[mod_api::sunrise_part]
impl MenuPart for Kiln {
    fn menu_slot_rules(&self, host: &dyn Host, e: &mut MenuSlotRulesEvent<'_>) {
        if e.container == MenuContainer::Main {
            e.may_place &= match e.slot {
                0 => {
                    special(&e.stack.item().id(host).owned_id()).is_some()
                        || material(&e.stack.item().id(host).owned_id())
                }
                1 => host
                    .item_burn_time(e.stack.item())
                    .is_some_and(|time| time > 0),
                _ => false,
            };
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _};

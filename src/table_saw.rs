use mod_api::*;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

include!("table_saw_recipes.rs");

const ID: &str = "strangely_charming:woodcutter";
const GRID: [f32; 2] = [52., 14.];
const CELL: [f32; 2] = [16., 18.];
const COLUMNS: usize = 4;
const BUTTONS: usize = 12;
const TAKE: i32 = 1000;
const TAKE_BATCH: i32 = TAKE + 1;
thread_local! {
    static SCROLL: Cell<(f32, bool)> = const { Cell::new((0., false)) };
}
const INPUT_ID: &str = "sc_saw_input";
const SAW_SOUND_LENGTH: Duration = Duration::from_millis(1340);
static LAST_SOUND: Mutex<BTreeMap<u128, Instant>> = Mutex::new(BTreeMap::new());

pub fn logout(player: u128) {
    LAST_SOUND.lock().unwrap().remove(&player);
}

pub fn reset() {
    LAST_SOUND.lock().unwrap().clear();
}

fn play_cut_sound(host: &mut dyn ServerHost, player: PlayerRef) {
    let now = Instant::now();
    {
        let mut sounds = LAST_SOUND.lock().unwrap();
        if sounds.get(&player.uuid()).is_some_and(|last| now.duration_since(*last) < SAW_SOUND_LENGTH) {
            return;
        }
        sounds.insert(player.uuid(), now);
    }
    player.play_sound(host, "strangely_charming:table_saw", SoundSource::Blocks, 0.8, 1.);
}

pub fn take_button(batch: bool) -> i32 {
    if batch { TAKE_BATCH } else { TAKE }
}

pub fn register(registrar: &mut dyn Registrar) {
    registrar.register_menu_screen(ID, std::sync::Arc::new(move |_: &dyn ClientHost, _: MenuScreenOpen<'_>| {
        SCROLL.set((0., false));
        let mut layout = super::workstation_ui::screen(&[[20., 33.], OUTPUT], 166.);
        layout.title_label = Some([8., 5.]);
        layout.own_background = true;
        Some(MenuScreen::new(layout).with_draw(draw_workstation).with_click(click_workstation).with_tooltip(tooltip_workstation))
    })).expect("register table saw screen");
    let block = registrar.block_key(ID);
    let entity = registrar
        .block_entity_type("table_saw")
        .blocks(&[ID])
        .build();
    let mut container = ModContainer::default();
    container.slots = 2;
    container.inputs = vec![0];
    container.outputs = vec![1];
    container.menu = Some(ID.into());
    registrar.block_container(&block, container);
    registrar
        .block_entity_part(&entity, Saw)
        .expect("register table saw");
    registrar.menu_part(ID, Saw);
}

struct Saw;

#[mod_api::sunrise_part]
impl BlockPart for Saw {}

struct Cut {
    cost: u32,
    output: ItemStack,
}

fn cuts(host: &dyn Host, input: &ItemStack) -> Vec<Cut> {
    let id = input.item().id(host).owned_id();
    let Some((namespace, path)) = id.split_once(':') else { return Vec::new() };
    let unstripped = path.strip_prefix("stripped_").unwrap_or(path);
    let mut recipes = Vec::new();
    let mut add = |output: &str, amount, cost| {
        if output != id && let Some(output) = super::workstation_ui::item(host, output, amount) {
            recipes.push(Cut { cost, output });
        }
    };

    let (wood, unit) = if id == "minecraft:stick" {
        (Some("oak"), 1)
    } else if let Some(wood) = path.strip_suffix("_planks") {
        (Some(wood), 2)
    } else if matches!(path, "bamboo_block" | "stripped_bamboo_block") && namespace == "minecraft" {
        add("minecraft:bamboo_planks", 2, 1);
        if path == "bamboo_block" { add("minecraft:stripped_bamboo_block", 1, 1); }
        (Some("bamboo"), 4)
    } else {
        let Some((wood, kind)) = unstripped.rsplit_once('_') else { return Vec::new() };
        let planks = format!("{namespace}:{wood}_planks");
        if !matches!(kind, "log" | "wood" | "stem" | "hyphae")
            || super::workstation_ui::item(host, &planks, 1).is_none()
        {
            return Vec::new();
        }
        add(&planks, 4, 1);
        if path == unstripped {
            add(&format!("{namespace}:stripped_{path}"), 1, 1);
        }
        if matches!(kind, "log" | "stem") {
            let bark = if kind == "log" { "wood" } else { "hyphae" };
            let stripped = if path == unstripped { "" } else { "stripped_" };
            add(&format!("{namespace}:{stripped}{wood}_{bark}"), 1, 1);
        }
        (Some(wood), 8)
    };
    for &(family, item, price, per) in WOOD_RECIPES {
        if family.is_empty() || Some(family) == wood {
            let unit_price = unit * per;
            let cost = (price / unit_price).max(1);
            let count = (unit_price / price).max(1);
            add(item, count, cost);
        }
    }
    recipes
}

pub fn reject_if_busy(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3]) -> bool {
    super::workstation_ui::reject_if_busy(host, player, pos, ID, "Someone is using this Table Saw.")
}

pub fn close(host: &mut dyn ServerHost, event: &PlayerContainerCloseEvent<'_>) {
    if event.menu_type != ID { return; }
    super::workstation_ui::refund(host, event, &[0, 1]);
    let (Some(level), Some(pos)) = (event.player.level(host), event.pos) else { return };
    if let Some(entity) = host.block_entity(level, pos) {
        let _ = entity.set_data_slots(host, vec![0, 0]);
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Saw {}

#[mod_api::sunrise_part]
impl MenuPart for Saw {
    fn menu_button_valid(&self, _: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if (0..=TAKE_BATCH).contains(&event.id) { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, e: &mut MenuButtonEvent<'_>) {
        let Some((Some(input), output_exists, chosen, selected_input)) = e.subject.with_view(|view| (
            view.item_slot(0).and_then(|stack| stack.to_owned()),
            view.item_slot(1).is_some(),
            view.data_slots().first().copied().unwrap_or(0),
            view.nbt().get(&INPUT_ID.into()).cloned(),
        )) else { return };
        let host = e.subject.host();
        let input_id = input.item().id(host).owned_id();
        let choices = cuts(host, &input);
        if (0..TAKE).contains(&e.context.id) {
            let index = e.context.id as usize;
            if choices.get(index).is_some_and(|cut| input.count() >= cut.cost) {
                e.subject.with_view(|mut view| {
                    view.set_data_slots(&[index as i32 + 1, 0]);
                    view.set_nbt(INPUT_ID.into(), Some(Tag::String(input_id.as_str().into())));
                });
            }
            return;
        }
        if output_exists {
            return;
        }
        let same_input = matches!(selected_input.as_ref(), Some(Tag::String(id))
            if id.to_string_lossy() == input_id);
        if !same_input { return; }
        let index = chosen - 1;
        let Some(cut) = usize::try_from(index).ok().and_then(|i| choices.into_iter().nth(i)) else { return };
        let Some(player) = host.player(e.context.player) else { return };
        let output_limit = host.max_stack_size(cut.output.item()).unwrap_or(64);
        let mut carried_output = None;
        let result: Result<(), TransactionError<()>> = e.subject.transaction(|subject, _| {
        let host = subject.host();
        let crafts = match e.context.id {
            TAKE => {
                if input.count() < cut.cost
                    || e.carried.as_ref().is_some_and(|held| {
                        !held.is_stackable_with(&cut.output) || held.count() + cut.output.count() > output_limit
                    })
                {
                    return Err(());
                }
                let mut result = cut.output.clone();
                if let Some(held) = e.carried.as_ref() {
                    if result.grow(held.count()).is_err() { return Err(()); }
                }
                carried_output = Some(result);
                1
            }
            TAKE_BATCH => {
                let Some(slots) = player.inventory_slots(host) else { return Err(()) };
                let capacity = (0..36).map(|slot| {
                    match slots.iter().find(|(at, _)| *at == slot).map(|(_, item)| item) {
                        None => output_limit,
                        Some(item) if item.is_stackable_with(&cut.output) => output_limit.saturating_sub(item.count()),
                        _ => 0,
                    }
                }).sum::<u32>();
                let crafts = (input.count() / cut.cost).min(capacity / cut.output.count());
                if crafts == 0 { return Err(()); }
                    let mut amount = crafts * cut.output.count();
                    while amount > 0 {
                        let batch = amount.min(output_limit);
                        let Some(stack) = ItemStack::new(cut.output.item(), batch) else { return Err(()) };
                        if player.give_stack(host, stack).map_err(|_| ())?.is_some() { return Err(()); }
                        amount -= batch;
                    }
                crafts
            }
            _ => return Err(()),
        };
        subject.with_view(|mut view| view.set_item_slot(0, input.shrink(crafts * cut.cost)))
            .ok_or(())?.map_err(|_| ())?.then_some(()).ok_or(())
        });
        if result.is_ok() {
            if carried_output.is_some() { *e.carried = carried_output; }
            play_cut_sound(e.subject.host(), player);
        }
    }
    fn menu_slot_rules(&self, host: &dyn Host, e: &mut MenuSlotRulesEvent<'_>) {
        if e.container == MenuContainer::Main {
            e.may_place &= e.slot == 0 && !cuts(host, e.stack).is_empty();
        }
    }
}

fn input(host: &dyn ClientHost) -> Option<ItemStack> {
    host.local_player()?.container_menu(host)?.slot(host, 0)?
}

fn max_row(total: usize) -> usize {
    total.div_ceil(COLUMNS).saturating_sub(BUTTONS / COLUMNS)
}

fn position(total: usize) -> f32 {
    SCROLL.get().0.clamp(0., max_row(total) as f32)
}

fn offset(total: usize) -> usize {
    position(total).round() as usize * COLUMNS
}

fn track([x, y]: [f32; 2]) -> bool {
    (119. ..131.).contains(&x) && (14. ..68.).contains(&y)
}

fn drag_track(y: f32, total: usize) {
    let row = ((y - 21.5) / 39.).clamp(0., 1.) * max_row(total) as f32;
    SCROLL.set((row, true));
}

pub fn drag(host: &dyn ClientHost, event: &ScreenMouseDraggedPreEvent<'_>) -> Flow {
    if event.screen.menu != Some(ID) || !SCROLL.get().1 { return Flow::Continue; }
    let Some(input) = input(host) else { return Flow::Continue; };
    drag_track(event.screen.mouse[1] - event.screen.rect[1], cuts(host, &input).len());
    Flow::Cancel
}

pub fn scroll(host: &dyn ClientHost, event: &ScreenMouseScrolledPreEvent<'_>) -> Flow {
    if event.screen.menu != Some(ID) { return Flow::Continue; }
    let Some(input) = input(host) else { return Flow::Continue; };
    let total = cuts(host, &input).len();
    let max = max_row(total);
    if max == 0 { return Flow::Continue; }
    SCROLL.set(((position(total) - event.scroll[1] as f32).clamp(0., max as f32), false));
    Flow::Cancel
}

pub fn release(event: &ScreenMouseButtonReleasedPreEvent<'_>) {
    if event.screen.menu == Some(ID) {
        SCROLL.set((SCROLL.get().0, false));
    }
}

fn cell([x, y]: [f32; 2]) -> Option<usize> {
    let column = ((x - GRID[0]) / CELL[0]).floor() as usize;
    let row = ((y - GRID[1]) / CELL[1]).floor() as usize;
    (x >= GRID[0] && y >= GRID[1] && column < COLUMNS && row < 3).then_some(row * COLUMNS + column)
}

const OUTPUT: [f32; 2] = [143., 33.];

fn at_output([x, y]: [f32; 2]) -> bool {
    (OUTPUT[0]..OUTPUT[0] + 16.).contains(&x) && (OUTPUT[1]..OUTPUT[1] + 16.).contains(&y)
}

fn draw_workstation(host: &dyn ClientHost, e: MenuScreenFrame<'_>, draw: &mut dyn DrawContext) {
        let [x, y] = e.origin;
        draw.sprite("gui/container/stonecutter", [0., 0., 176., 166.], [x, y, 176., 166.], None);
        let chosen = usize::try_from(e.data.first().copied().unwrap_or(0) - 1).ok();
        let pointer = [e.pointer[0] as f32 - x, e.pointer[1] as f32 - y];
        let menu = host.local_player().and_then(|player| player.container_menu(host));
        let input = menu.and_then(|menu| menu.slot(host, 0)).flatten();
        let legacy_output = menu.and_then(|menu| menu.slot(host, 1)).flatten().is_some();
        let Some(input) = input else { SCROLL.set((0., false)); return };
        let choices = cuts(host, &input);
        let offset = offset(choices.len());
        let max = max_row(choices.len());
        if max > 0 {
            draw.sprite("container/stonecutter/scroller", [0., 0., 12., 15.],
                [x + 119., y + 14. + position(choices.len()) * 39. / max as f32, 12., 15.], None);
        }
        if !legacy_output && let Some(cut) = chosen.and_then(|index| choices.get(index))
            && input.count() >= cut.cost
        {
            super::workstation_ui::draw_stack(draw, &cut.output, x + OUTPUT[0], y + OUTPUT[1]);
        }
        for (index, cut) in choices.into_iter().skip(offset).take(BUTTONS).enumerate() {
            let px = x + GRID[0] + (index % COLUMNS) as f32 * CELL[0];
            let py = y + GRID[1] + (index / COLUMNS) as f32 * CELL[1];
            let affordable = input.count() >= cut.cost;
            let sprite = if affordable && chosen == Some(index + offset) {
                "container/stonecutter/recipe_selected"
            } else if affordable && cell(pointer) == Some(index) {
                "container/stonecutter/recipe_highlighted"
            } else {
                "container/stonecutter/recipe"
            };
            draw.sprite(sprite, [0., 0., 16., 18.], [px, py, 16., 18.], None);
            super::workstation_ui::draw_stack(draw, &cut.output, px, py + 2.);
            if !affordable { draw.fill([px, py, 16., 18.], 0x88808080); }
        }
    }

    fn click_workstation(host: &dyn ClientHost, e: MenuScreenFrame<'_>, right: bool) -> Option<i32> {
        if right { return None; }
        let input = input(host)?;
        let choices = cuts(host, &input);
        if track(e.at) {
            if max_row(choices.len()) != 0 { drag_track(e.at[1], choices.len()); }
            return None;
        }
        let index = cell(e.at)? + offset(choices.len());
        choices.get(index)
            .is_some_and(|cut| input.count() >= cut.cost).then_some(index as i32)
    }

    fn tooltip_workstation(host: &dyn ClientHost, e: MenuScreenFrame<'_>, _: Option<u32>, lines: &mut Vec<(Text, u32)>) {
        let Some(input) = input(host) else { return };
        let choices = cuts(host, &input);
        let index = if at_output(e.at) {
            usize::try_from(e.data.first().copied().unwrap_or(0) - 1).ok()
        } else {
            cell(e.at).map(|index| index + offset(choices.len()))
        };
        let Some(cut) = index.and_then(|index| choices.get(index)) else {
            return;
        };
        if let Ok(name) = host.hover_name(&cut.output) {
            lines.push((name, 0xffffffff));
        }
        if input.count() < cut.cost {
            lines.push((Text::literal("Not enough wood to make this."), 0xffff5555));
        } else {
            let id = input.item().id(host).owned_id();
            let (singular, plural) = if id == "minecraft:stick" {
                ("stick", "sticks")
            } else if id.ends_with("_planks") {
                ("plank", "planks")
            } else {
                ("log", "logs")
            };
            let unit = if cut.cost == 1 { singular } else { plural };
            lines.push((Text::literal(format!("Consumes {} {unit}", cut.cost)), 0xffaaaaaa));
        }
    }

use crate::dev_compat::{OwnedResourceId as _, OwnedInventory as _};

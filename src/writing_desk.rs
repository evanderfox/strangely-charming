use mod_api::client::widgets::{EditKey, TextEdit};
use mod_api::*;
use crate::desk_treasures::{self, Theme};
use mod_serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::time::Instant;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}};

const ID: &str = "strangely_charming:writing_desk";
const TAKE: i32 = 1;
const TAKE_BATCH: i32 = 2;
const NAME_UNITS: usize = 50;
const LORE_UNITS: usize = 180;
const NAME: &str = "minecraft:custom_name";
const LORE: &str = "minecraft:lore";
const STYLE: &str = "minecraft:tooltip_style";
const DATA: &str = "minecraft:custom_data";
const FRAME: &str = "sc_desk_frame";
const DYE: &str = "sc_desk_glint_dye";
const LEGACY_DYE: &str = "sc_glint_dye";
const DEFAULT_NAME: &str = "sc_desk_dyed_default_name";
// Transparent in vanilla. The GUI renderer uses this marker for a white outline.
pub const BLACK_INK_OUTLINE: i32 = 0x00534300;
const FRAMES: [(&str, &str); 7] = [
    ("diamond_block", "diamond"),
    ("emerald_block", "emerald"),
    ("gold_block", "gold"),
    ("wither_skeleton_skull", "wither_skull"),
    ("redstone_block", "redstone"),
    ("amethyst_cluster", "amethyst"),
    ("amethyst_block", "amethyst"),
];

#[derive(Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
struct Draft {
    nonce: u64,
    input: String,
    count: u32,
    modifier: Option<String>,
    name: Option<String>,
    lore: Option<String>,
}

struct Desk;

#[mod_api::sunrise_part]
impl BlockPart for Desk {}

struct PreparedDraft {
    window: i32,
    original: ItemStack,
    edit: Draft,
}

static DRAFTS: Mutex<BTreeMap<u128, PreparedDraft>> = Mutex::new(BTreeMap::new());

pub fn logout(player: u128) { DRAFTS.lock().unwrap().remove(&player); }
pub fn reset() { DRAFTS.lock().unwrap().clear(); }

fn channel() -> PayloadId {
    PayloadId("strangely_charming:writing_desk".into())
}

pub fn register(r: &mut dyn Registrar) {
    r.register_menu_screen(ID, std::sync::Arc::new(move |_: &dyn ClientHost, _: MenuScreenOpen<'_>| {
        EDITOR.with_borrow_mut(|edit| *edit = Editor::default());
        let mut layout = super::workstation_ui::screen(&[[22., 29.], [134., 29.], [72., 29.]], 222.);
        layout.own_background = true;
        Some(MenuScreen::new(layout).with_draw(draw_workstation).with_tooltip(tooltip_workstation))
    })).expect("register writing desk screen");
    let block = r.block_key(ID);
    let entity = r.block_entity_type("writing_desk").blocks(&[ID]).build();
    let mut container = ModContainer::default();
    container.slots = 3;
    container.inputs = vec![0, 2];
    container.outputs = vec![1];
    container.menu = Some(ID.into());
    r.block_container(&block, container);
    r.block_entity_part(&entity, Desk)
        .expect("register writing desk");
    r.menu_part(ID, Desk);
    r.payload_handlers()
        .registrar("1")
        .play_bidirectional(channel(), Arc::new(Receiver), Some(Arc::new(Ready)));
}

pub fn reject_if_busy(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3]) -> bool {
    super::workstation_ui::reject_if_busy(host, player, pos, ID, "Someone is using this Writing Desk.")
}

pub fn close(host: &mut dyn ServerHost, event: &PlayerContainerCloseEvent<'_>) {
    if event.menu_type == ID {
        logout(event.player.uuid());
        super::workstation_ui::refund(host, event, &[0, 1, 2]);
    }
}

pub fn is_frame(path: &str) -> bool {
    FRAMES.iter().any(|(_, name)| *name == path)
}

enum Modifier {
    Dye(&'static str, i8),
    Frame(&'static str),
    Theme(Theme),
    Rinse,
}

fn modifier(id: &str) -> Option<Modifier> {
    if let Some(theme) = Theme::from_item(id) {
        return Some(Modifier::Theme(theme));
    }
    let path = id.strip_prefix("minecraft:")?;
    if path == "water_bucket" {
        return Some(Modifier::Rinse);
    }
    if let Some((_, name)) = FRAMES.iter().find(|(item, _)| *item == path) {
        return Some(Modifier::Frame(name));
    }
    let dye_name = path.strip_suffix("_dye")?;
    let (dye, (_, color)) = DYES.iter().enumerate().find(|(_, (name, _))| *name == dye_name)?;
    Some(Modifier::Dye(color, dye as i8))
}

const DYES: [(&str, &str); 16] = [
    ("white", "#f9fffe"),
    ("orange", "#f9801d"),
    ("magenta", "#c74ebd"),
    ("light_blue", "#3ab3da"),
    ("yellow", "#fed83d"),
    ("lime", "#80c71f"),
    ("pink", "#f38baa"),
    ("gray", "#474f52"),
    ("light_gray", "#9d9d97"),
    ("cyan", "#169c9c"),
    ("purple", "#8932b8"),
    ("blue", "#3c44aa"),
    ("brown", "#835432"),
    ("green", "#5e7c16"),
    ("red", "#b02e26"),
    ("black", "#000000"),
];

pub fn frame(stack: &ItemStack) -> Option<Identifier> {
    let components = stack.components()?.as_nbt();
    if let Some(Tag::Compound(data)) = components.get(&DATA.into())
        && let Some(Tag::String(frame)) = data.get(&FRAME.into())
        && is_frame(&frame.to_string_lossy())
    {
        return Identifier::parse(&format!("strangely_charming:{}", frame.to_string_lossy())).ok();
    }
    let Tag::String(style) = components.get(&STYLE.into())? else { return None };
    let style = style.to_string_lossy();
    let name = style.strip_prefix("strangely_charming:")?;
    is_frame(name).then(|| Identifier::parse(&style).ok()).flatten()
}

pub fn tooltip(e: &mut RenderTooltipTextureEvent<'_>) {
    if let Some(style) = e.stack.and_then(frame) {
        *e.texture = Some(style);
    }
}

struct Receiver;
impl IPayloadHandler for Receiver {
    fn handle(
        &self,
        bytes: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if bytes.0.len() > 65_536 {
            return Ok(());
        }
        let (Ok(player), Ok(draft)) = (context.player(), mod_json::from_slice::<Draft>(&bytes.0))
        else {
            return Ok(());
        };
        let Ok(host) = context.server_host() else {
            return Ok(());
        };
        let Some(menu) = player.container_menu(host) else {
            return Ok(());
        };
        if menu.kind(host).flatten().as_deref() == Some(ID)
            && let Some(window) = menu.container_id(host)
            && let Some(Some(original)) = menu.slot(host, 0)
            && original.item().id(host).owned_id() == draft.input && original.count() == draft.count
        {
            let nonce = draft.nonce;
            DRAFTS.lock().unwrap().insert(player.uuid(), PreparedDraft { window, original, edit: draft });
            let _ = player.send_payload(host, &channel(), PayloadBytes(nonce.to_le_bytes().to_vec()));
        }
        Ok(())
    }
}

struct Ready;
impl IPayloadHandler for Ready {
    fn handle(&self, bytes: PayloadBytes, _: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(bytes) = <[u8; 8]>::try_from(bytes.0.as_slice()) else { return Ok(()) };
        let nonce = u64::from_le_bytes(bytes);
        EDITOR.with_borrow_mut(|edit| {
            if edit.waiting.is_some_and(|(sent, _)| sent == nonce) {
                edit.ready = edit.waiting.take().map(|(_, batch)| batch);
            }
        });
        Ok(())
    }
}

fn plain(tag: &Tag) -> Option<String> {
    match tag {
        Tag::String(text) => Some(text.to_string_lossy()),
        Tag::Compound(value) => value.get(&"text".into()).and_then(plain),
        _ => None,
    }
}

fn name(host: &dyn Host, stack: &ItemStack) -> String {
    let hover = host
        .hover_name(stack)
        .map(|label| host.text_string(&label));
    hover.unwrap_or_else(|_| stack.item().id(host).owned_id())
}

fn lore(stack: &ItemStack) -> String {
    let Some(Tag::List(lines)) = stack
        .components()
        .and_then(|patch| patch.as_nbt().get(&LORE.into()))
    else {
        return String::new();
    };
    lines
        .iter()
        .filter_map(plain)
        .collect::<Vec<_>>()
        .join("\n")
}

fn valid_text(value: &str, limit: usize, multiline: bool) -> bool {
    value.encode_utf16().count() <= limit
        && !value
            .chars()
            .any(|c| c == '§' || c.is_control() && !(multiline && c == '\n'))
}

fn custom_data(stack: &ItemStack) -> Compound {
    match stack.components().and_then(|patch| patch.as_nbt().get(&DATA.into())) {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::new(),
    }
}

fn component(stack: &ItemStack, id: &str) -> Option<Tag> {
    stack.components()?.as_nbt().get(&id.into()).cloned()
}

fn store_data(stack: &mut ItemStack, original: &ItemStack, data: Compound) -> Option<()> {
    if data.is_empty() {
        stack.copy_component_from(original, DATA);
    } else {
        stack.apply_components(&[(DATA.into(), Tag::Compound(data))].into()).ok()?;
    }
    Some(())
}

fn legacy_desk_dye(stack: &ItemStack, data: &Compound) -> bool {
    let Some(Tag::Byte(dye)) = data.get(&LEGACY_DYE.into()) else { return false };
    let Some(Tag::Compound(title)) = component(stack, NAME) else { return false };
    let Some(Tag::String(color)) = title.get(&"color".into()) else { return false };
    DYES.get(*dye as usize).is_some_and(|(_, expected)| *expected == color.to_string_lossy())
}

pub(crate) fn literal_title(text: &str, color: Option<&str>) -> Tag {
    let mut title: Compound = [("text".into(), Tag::String(text.into()))].into();
    if let Some(color) = color {
        title.insert("color".into(), Tag::String(color.into()));
    }
    Tag::Compound(title)
}

fn clear_theme(stack: &mut ItemStack, host: &dyn Host) -> Option<()> {
    let mut data = custom_data(stack);
    if Theme::stored(&data).is_none() {
        return Some(());
    }
    let pristine = ItemStack::new(stack.item(), 1)?;
    let wording = name(host, stack);
    desk_treasures::restore_glint(stack, &pristine, &mut data)?;
    if data.remove(&DEFAULT_NAME.into()).is_some() {
        stack.copy_component_from(&pristine, NAME);
    } else {
        stack.apply_components(&[(NAME.into(), literal_title(&wording, None))].into()).ok()?;
    }
    store_data(stack, &pristine, data)
}

fn rinse(stack: &mut ItemStack, host: &dyn Host) -> Option<()> {
    let original = ItemStack::new(stack.item(), 1)?;
    let mut data = custom_data(stack);
    let legacy = legacy_desk_dye(stack, &data);
    let generated_name = data.remove(&DEFAULT_NAME.into()).is_some();
    let dyed = data.remove(&DYE.into()).is_some() || legacy;
    if legacy {
        data.remove(&LEGACY_DYE.into());
    }
    if dyed && let Some(Tag::Compound(mut title)) = component(stack, NAME) {
        stack.copy_component_from(&original, NAME);
        let legacy_default = legacy
            && title.get(&"text".into()).and_then(plain).is_some_and(|saved| saved == name(host, stack));
        if !generated_name && !legacy_default {
            title.remove(&"color".into());
            title.remove(&"shadow_color".into());
            stack.apply_components(&[(NAME.into(), Tag::Compound(title))].into()).ok()?;
        }
    }
    if data.remove(&FRAME.into()).is_some() || frame(stack).is_some() {
        stack.copy_component_from(&original, STYLE);
    }
    store_data(stack, &original, data)
}

fn decorate(
    mut stack: ItemStack,
    draft: &Draft,
    decoration: Option<Modifier>,
    host: &dyn Host,
) -> Option<ItemStack> {
    if matches!(decoration, Some(Modifier::Rinse)) {
        let before = stack.clone();
        clear_theme(&mut stack, host)?;
        rinse(&mut stack, host)?;
        if stack == before { return None; }
    }
    if !matches!(decoration, Some(Modifier::Theme(_)))
        && (matches!(decoration, Some(Modifier::Dye(..))) || draft.name.as_deref() == Some(""))
    {
        clear_theme(&mut stack, host)?;
    }
    let mut patch = Compound::new();
    let dye = match decoration {
        Some(Modifier::Dye(color, dye)) => Some((color, dye)),
        _ => None,
    };
    let mut data = custom_data(&stack);
    let theme = match decoration {
        Some(Modifier::Theme(theme)) => Some(theme),
        _ if draft.name.is_some() => Theme::stored(&data),
        _ => None,
    };
    if let Some(theme) = theme {
        let generated_name = match draft.name.as_deref() {
            Some("") => true,
            Some(_) => false,
            None => component(&stack, NAME).is_none() || data.contains_key(&DEFAULT_NAME.into()),
        };
        if generated_name {
            data.insert(DEFAULT_NAME.into(), Tag::Byte(1));
        } else {
            data.remove(&DEFAULT_NAME.into());
        }
        let wording = match draft.name.as_deref() {
            Some("") => {
                let mut base = stack.clone();
                base.copy_component_from(&ItemStack::new(stack.item(), 1)?, NAME);
                name(host, &base)
            }
            Some(edited) => edited.to_owned(),
            None => name(host, &stack),
        };
        if legacy_desk_dye(&stack, &data) {
            data.remove(&LEGACY_DYE.into());
        }
        data.remove(&DYE.into());
        theme.store(&stack, &mut data);
        patch.insert(DATA.into(), Tag::Compound(data));
        patch.insert(NAME.into(), theme.title(&wording));
        patch.insert(desk_treasures::GLINT.into(), Tag::Byte(1));
    } else if let Some((color, tint)) = dye {
        let existing = stack
            .components()
            .and_then(|p| p.as_nbt().get(&NAME.into()));
        let mut title = match (draft.name.as_deref(), existing) {
            (None, Some(Tag::Compound(title))) => title.clone(),
            (edited, _) => {
                let edited = edited
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| name(host, &stack));
                [("text".into(), Tag::String(edited.as_str().into()))].into()
            }
        };
        title.insert("color".into(), Tag::String(color.into()));
        title.remove(&"shadow_color".into());
        if color == "#000000" {
            title.insert("shadow_color".into(), Tag::Int(BLACK_INK_OUTLINE));
        }
        patch.insert(NAME.into(), Tag::Compound(title));
        let mut data = custom_data(&stack);
        if legacy_desk_dye(&stack, &data) {
            data.remove(&LEGACY_DYE.into());
        }
        match draft.name.as_deref() {
            None if existing.is_none() => { data.insert(DEFAULT_NAME.into(), Tag::Byte(1)); }
            Some("") => { data.insert(DEFAULT_NAME.into(), Tag::Byte(1)); }
            Some(_) => { data.remove(&DEFAULT_NAME.into()); }
            None => {}
        }
        data.insert(DYE.into(), Tag::Byte(tint));
        patch.insert(DATA.into(), Tag::Compound(data));
    } else if let Some(edited) = &draft.name {
        let mut data = custom_data(&stack);
        let mut data_changed = data.remove(&DEFAULT_NAME.into()).is_some();
        if edited.is_empty() {
            data_changed |= data.remove(&DYE.into()).is_some();
            if legacy_desk_dye(&stack, &data) {
                data_changed |= data.remove(&LEGACY_DYE.into()).is_some();
            }
        }
        if data_changed {
            patch.insert(DATA.into(), Tag::Compound(data));
        }
        if edited.is_empty() {
            patch.insert(
                "!minecraft:custom_name".into(),
                Tag::Compound(Compound::new()),
            );
        } else {
            let existing = stack
                .components()
                .and_then(|p| p.as_nbt().get(&NAME.into()));
            let mut title = match existing {
                Some(Tag::Compound(title)) if title.contains_key(&"text".into()) => title.clone(),
                _ => Compound::new(),
            };
            title.insert("text".into(), Tag::String(edited.as_str().into()));
            patch.insert(NAME.into(), Tag::Compound(title));
        }
    }
    if let Some(edited) = &draft.lore {
        let lines = if edited.is_empty() {
            Vec::new()
        } else {
            edited
                .split('\n')
                .map(|line| Tag::String(line.into()))
                .collect()
        };
        patch.insert(LORE.into(), Tag::List(lines));
    }
    if let Some(Modifier::Frame(frame)) = decoration {
        // Custom data accompanies the stack on the client and in shared tooltips.
        let mut data = match patch.remove(&DATA.into()) {
            Some(Tag::Compound(data)) => data,
            _ => custom_data(&stack),
        };
        data.insert(FRAME.into(), Tag::String(frame.into()));
        patch.insert(DATA.into(), Tag::Compound(data));
        patch.insert(
            STYLE.into(),
            Tag::String(format!("strangely_charming:{frame}").as_str().into()),
        );
    }
    stack.apply_components(&patch).ok()?;
    Some(stack)
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Desk {}

#[mod_api::sunrise_part]
impl MenuPart for Desk {
    fn menu_button_valid(&self, _: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if matches!(event.id, TAKE | TAKE_BATCH) { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let Some([Some(input), None, material]) = event.subject.with_view(|view| {
            [0, 1, 2].map(|index| view.item_slot(index).and_then(|stack| stack.to_owned()))
        }) else { return };
        let host = event.subject.host();
        let batch = match event.context.id {
            TAKE => false,
            TAKE_BATCH => true,
            _ => return,
        };
        let Some(player) = host.player(event.context.player) else { return };
        let Some(PreparedDraft { window, original, edit: draft }) = DRAFTS.lock().unwrap().remove(&player.uuid()) else { return };
        if player.container_menu(host).and_then(|menu| menu.container_id(host)) != Some(window)
            || draft.name.as_deref().is_some_and(|value| !valid_text(value, NAME_UNITS, false))
            || draft.lore.as_deref().is_some_and(|value| !valid_text(value, LORE_UNITS, true))
            || player.text_filtering(host) == Some(true) && (draft.name.is_some() || draft.lore.is_some())
        {
            return;
        }
        if input != original { return; }
        let modifier_id = material.as_ref().map(|item| item.item().id(host).owned_id());
        if modifier_id != draft.modifier { return; }

        let decoration = modifier_id.as_deref().and_then(modifier);
        if modifier_id.is_some() && decoration.is_none() { return; }
        let spent = if decoration.is_some() { 1 } else { input.count() };
        let mut base = input.clone();
        if base.set_count(spent).is_err() { return; }
        let Some(mut output) = decorate(base.clone(), &draft, decoration, host) else { return };
        if output == base && draft.modifier.is_none() { return; }
        let remainder = if modifier_id.as_deref() == Some("minecraft:water_bucket") {
            if material.as_ref().is_none_or(|bucket| bucket.count() != 1) { return; }
            let Some(bucket) = super::workstation_ui::item(host, "minecraft:bucket", 1) else { return };
            Some(bucket)
        } else {
            material.as_ref().and_then(|item| item.clone().shrink(1))
        };

        if !batch && let Some(held) = event.carried.as_ref() {
            let max = host.max_stack_size(output.item()).unwrap_or(64);
            if !output.is_stackable_with(held) || output.count() + held.count() > max
                || output.grow(held.count()).is_err()
            {
                return;
            }
        }
        let result: Result<(), TransactionError<()>> = event.subject.transaction(|subject, _| {
            if batch && player.give_stack(subject.host(), output.clone()).map_err(|_| ())?.is_some() {
                return Err(());
            }
            subject.with_view(|mut view| {
                view.set_item_slot(0, input.shrink(spent)).map_err(|_| ())?;
                if modifier_id.is_some() {
                    view.set_item_slot(2, remainder).map_err(|_| ())?;
                }
                Ok(())
            }).ok_or(())?
        });
        if result.is_ok() {
            if !batch { *event.carried = Some(output); }
            player.play_sound(event.subject.host(), "strangely_charming:writing_desk_pickup", SoundSource::Blocks, 1.0, 1.0);
        }
    }
    fn menu_slot_rules(&self, host: &dyn Host, e: &mut MenuSlotRulesEvent<'_>) {
        if e.container == MenuContainer::Main && e.slot == 2 {
            e.may_place &= modifier(&e.stack.item().id(host).owned_id()).is_some();
        }
    }
}

struct Editor {
    item: Option<ItemStack>,
    fields: [TextEdit; 2],
    original: [String; 2],
    shown: [(usize, Vec<f32>); 2],
    blink: Instant,
    hold: bool,
    last_click: Option<(usize, Instant)>,
    result: Option<ItemStack>,
    focus: Option<usize>,
    pending: Option<bool>,
    waiting: Option<(u64, bool)>,
    ready: Option<bool>,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            item: None,
            fields: [TextEdit::new(NAME_UNITS), TextEdit::new(LORE_UNITS)],
            original: [String::new(), String::new()],
            shown: Default::default(),
            blink: Instant::now(),
            hold: false,
            last_click: None,
            result: None,
            focus: None,
            pending: None,
            waiting: None,
            ready: None,
        }
    }
}

thread_local! {
    static EDITOR: RefCell<Editor> = RefCell::new(Editor::default());
}

fn slot(host: &dyn ClientHost, index: usize) -> Option<ItemStack> {
    host.local_player()?
        .container_menu(host)?
        .slot(host, index)?
}

fn update(host: &dyn ClientHost, edit: &mut Editor) {
    let input = slot(host, 0);
    if input != edit.item {
        let initial = input
            .as_ref()
            .map(|item| [name(host, item), lore(item)])
            .unwrap_or_default();
        for (index, (field, value)) in edit.fields.iter_mut().zip(&initial).enumerate() {
            field.set_value(&value.replace('\n', " "));
            edit.original[index].clone_from(&field.value);
        }
        edit.item = input;
        edit.focus = edit.item.as_ref().map(|_| 0);
        edit.blink = Instant::now();
    }
}

fn draft(host: &dyn ClientHost, edit: &Editor) -> Option<Draft> {
    let input = edit.item.as_ref()?;
    Some(Draft {
        nonce: 0,
        input: input.item().id(host).owned_id(),
        count: input.count(),
        modifier: slot(host, 2).map(|item| item.item().id(host).owned_id()),
        name: (edit.original[0] != edit.fields[0].value).then(|| edit.fields[0].value.clone()),
        lore: (edit.original[1] != edit.fields[1].value).then(|| edit.fields[1].value.clone()),
    })
}

fn preview(host: &dyn ClientHost, edit: &Editor) -> Option<ItemStack> {
    let draft = draft(host, edit)?;
    let decoration = draft.modifier.as_deref().and_then(modifier);
    if draft.modifier.is_some() && decoration.is_none() { return None; }
    let mut input = edit.item.clone()?;
    if decoration.is_some() { input.set_count(1).ok()?; }
    let result = decorate(input.clone(), &draft, decoration, host)?;
    (result != input || draft.modifier.is_some()).then_some(result)
}

pub fn request_take(batch: bool) {
    EDITOR.with_borrow_mut(|edit| {
        if edit.waiting.is_none() && edit.ready.is_none() { edit.pending = Some(batch); }
    });
}

pub fn client_tick(host: &mut dyn ClientHost) {
    let ready = EDITOR.with_borrow_mut(|edit| edit.ready.take());
    if let Some(batch) = ready
        && let Some(menu) = host.local_player().and_then(|player| player.container_menu(host))
    {
        let _ = menu.click_button(host, if batch { TAKE_BATCH } else { TAKE });
    }
    let pending = EDITOR.with_borrow_mut(|edit| {
        let batch = edit.pending.take()?;
        update(host, edit);
        preview(host, edit)?;
        let mut draft = draft(host, edit)?;
        static NEXT: AtomicU64 = AtomicU64::new(1);
        draft.nonce = NEXT.fetch_add(1, Ordering::Relaxed);
        Some((batch, draft))
    });
    if let Some((batch, draft)) = pending
        && let Ok(bytes) = mod_json::to_vec(&draft)
        && host.send_payload_to_server(&channel(), PayloadBytes(bytes)).is_ok()
    {
        // The custom payload publishes after its transaction. Wait for its acknowledgement
        // before sending the ordinary menu action that synchronizes result and cursor slots.
        EDITOR.with_borrow_mut(|edit| edit.waiting = Some((draft.nonce, batch)));
    }
}

pub fn character(e: &ScreenCharTypedPreEvent<'_>) -> Flow {
    if e.screen.menu != Some(ID) {
        return Flow::Continue;
    }
    EDITOR.with_borrow_mut(|editor| {
        let Some(index) = editor.focus else {
            return Flow::Continue;
        };
        if e.c != '§' {
            editor.fields[index].insert_text(e.c.encode_utf8(&mut [0; 4]));
            editor.blink = Instant::now();
        }
        Flow::Cancel
    })
}

pub fn key(host: &dyn ClientHost, e: &ScreenKeyPressedPreEvent<'_>) -> Flow {
    if e.screen.menu != Some(ID) {
        return Flow::Continue;
    }
    EDITOR.with_borrow_mut(|editor| {
        let Some(index) = editor.focus else {
            return Flow::Continue;
        };
        let ctrl = e.modifiers & (if cfg!(target_os = "macos") { 8 } else { 2 }) != 0;
        let shift = e.modifiers & 1 != 0;
        let key = match e.key.strip_prefix("key.keyboard.").unwrap_or(e.key) {
            "backspace" => EditKey::Backspace,
            "delete" => EditKey::Delete,
            "left" => EditKey::Left,
            "right" => EditKey::Right,
            "home" => EditKey::Home,
            "end" => EditKey::End,
            "a" if ctrl => EditKey::SelectAll,
            "tab" => {
                editor.focus = Some(1 - index);
                editor.blink = Instant::now();
                return Flow::Cancel;
            }
            "c" | "x" if ctrl => {
                let field = &mut editor.fields[index];
                host.set_clipboard_text(&field.selected_text());
                if e.key.ends_with('x') { field.insert_text(""); }
                editor.blink = Instant::now();
                return Flow::Cancel;
            }
            "v" if ctrl => {
                if let Some(text) = host.clipboard_text() { editor.fields[index].insert_text(&text); }
                editor.blink = Instant::now();
                return Flow::Cancel;
            }
            "escape" => return Flow::Continue,
            _ => return Flow::Cancel,
        };
        editor.fields[index].key(key, ctrl, shift);
        editor.blink = Instant::now();
        Flow::Cancel
    })
}

fn draw_panel(draw: &mut dyn DrawContext, x: f32, y: f32) {
    const PANEL: &str = "gui/container/stonecutter";
    draw.fill([x + 4., y + 4., 168., 132.], 0xffc6c6c6);
    // Keep the original bevel and corner pixels at their native size.
    for (source, target) in [
        ([0., 0., 176., 4.], [x, y, 176., 4.]),
        ([0., 75., 4., 1.], [x, y + 4., 4., 132.]),
        ([172., 75., 4., 1.], [x + 172., y + 4., 4., 132.]),
        ([0., 80., 176., 86.], [x, y + 136., 176., 86.]),
    ] {
        draw.sprite(PANEL, source, target, None);
    }
    for slot_x in [22., 72., 134.] {
        draw.sprite(PANEL, [19., 32., 18., 18.], [x + slot_x - 1., y + 28., 18., 18.], None);
    }
    draw.sprite("gui/container/anvil", [102., 47., 23., 17.], [x + 102., y + 29., 23., 17.], None);
}

fn draw_workstation(host: &dyn ClientHost, e: MenuScreenFrame<'_>, draw: &mut dyn DrawContext) {
        let [x, y] = e.origin;
        draw_panel(draw, x, y);
        for (left, label) in [(14., "Input"), (61., "Modifier"), (123., "Result")] {
            draw.text(label, [x + left, y + 16.], 0xff40382f, false);
        }
        EDITOR.with_borrow_mut(|edit| {
            update(host, edit);
            edit.result = if slot(host, 1).is_none() { preview(host, edit) } else { None };
            if let Some(stack) = &edit.result {
                super::workstation_ui::draw_stack(draw, stack, x + 134., y + 29.);
            }
            for (index, (label, icon)) in [
                ("Rename", "minecraft:name_tag"), ("Lore", "minecraft:writable_book"),
            ].into_iter().enumerate() {
                let top = y + FIELD_TOP[index];
                draw.text(label, [x + 42., top - 11.], 0xff40382f, false);
                if let Some(item) = super::workstation_ui::item(host, icon, 1) {
                    draw.item_stack(&item, [x + 22., top], 16.);
                }
                let sprite = if edit.item.is_some() {
                    "container/anvil/text_field"
                } else {
                    "container/anvil/text_field_disabled"
                };
                draw.sprite(sprite, [0., 0., 110., 16.], [x + 42., top, 110., 16.], None);
            }
        });
    }

    fn tooltip_workstation(_: &dyn ClientHost, _: MenuScreenFrame<'_>, slot: Option<u32>, lines: &mut Vec<(Text, u32)>) {
        if slot == Some(2) {
            lines.push((Text::literal("Dye, frame material, or Water Bucket to rinse"), 0xffaaaaaa));
        }
    }


pub const FIELD_TOP: [f32; 2] = [62., 99.];

pub fn fields() -> ([TextEdit; 2], Option<usize>, bool, bool, [usize; 2]) {
    EDITOR.with_borrow(|edit| (
        edit.fields.clone(),
        edit.focus,
        edit.item.is_some(),
        (edit.blink.elapsed().as_millis() / 300) % 2 == 0,
        [edit.shown[0].0, edit.shown[1].0],
    ))
}

pub fn remember_edges(index: usize, first: usize, edges: Vec<f32>) {
    EDITOR.with_borrow_mut(|edit| edit.shown[index] = (first, edges));
}

pub fn drawn_preview() -> Option<ItemStack> {
    EDITOR.with_borrow(|edit| edit.result.clone())
}

pub fn opened(host: &mut dyn ServerHost, event: &PlayerContainerOpenEvent<'_>) {
    if event.menu_type == ID && let Some(player) = host.player(event.player) {
        player.play_sound(host, "minecraft:entity.villager.work_librarian", SoundSource::Blocks, 1., 1.);
    }
}

fn cursor_at(edit: &Editor, index: usize, x: f32) -> Option<usize> {
    let (first, edges) = &edit.shown[index];
    edges.iter().enumerate().min_by(|(_, a), (_, b)| {
        (*a - x).abs().total_cmp(&(*b - x).abs())
    }).map(|(offset, _)| first + offset)
}

pub fn press(host: &dyn ClientHost, event: &ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    if event.screen.menu != Some(ID) || event.button != 0 { return Flow::Continue; }
    let [x, y] = [event.screen.mouse[0] - event.screen.rect[0],
                  event.screen.mouse[1] - event.screen.rect[1]];
    EDITOR.with_borrow_mut(|edit| {
        update(host, edit);
        let index = FIELD_TOP.iter().position(|top| {
            edit.item.is_some() && (42. ..152.).contains(&x) && (*top..*top + 16.).contains(&y)
        });
        if index.is_none() && (y < 29. || y >= 45.) {
            edit.focus = None;
        }
        let Some(index) = index else { return Flow::Continue; };
        let now = Instant::now();
        let double = edit.last_click.is_some_and(|(last, at)| last == index && at.elapsed().as_millis() < 250);
        if let Some(cursor) = cursor_at(edit, index, x) {
            let field = &mut edit.fields[index];
            if double {
                let (start, end) = field.word_at(cursor);
                field.set_cursor(start, false);
                field.set_cursor(end, true);
            } else {
                field.set_cursor(cursor, event.modifiers & 1 != 0);
            }
        }
        edit.focus = Some(index);
        edit.hold = true;
        edit.last_click = Some((index, now));
        edit.blink = now;
        Flow::Cancel
    })
}

pub fn drag(event: &ScreenMouseDraggedPreEvent<'_>) -> Flow {
    if event.screen.menu != Some(ID) || event.button != 0 { return Flow::Continue; }
    EDITOR.with_borrow_mut(|edit| {
        if !edit.hold { return Flow::Continue; }
        if let Some(index) = edit.focus
            && let Some(cursor) = cursor_at(edit, index, event.screen.mouse[0] - event.screen.rect[0])
        {
            edit.fields[index].set_cursor(cursor, true);
            edit.blink = Instant::now();
        }
        Flow::Cancel
    })
}

pub fn release(event: &ScreenMouseButtonReleasedPreEvent<'_>) {
    if event.screen.menu == Some(ID) && event.button == 0 {
        EDITOR.with_borrow_mut(|edit| edit.hold = false);
    }
}

use crate::dev_compat::{OwnedResourceId as _};

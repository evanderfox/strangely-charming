//! Server-owned capstone captions and the vanilla controls used to edit them.
use crate::{
    destinations,
    progression::{self, Request},
};
use mod_api::{
    client::widgets::{Button, TextField},
    *,
};
use std::sync::Mutex;

const SCREEN: &str = "strangely_charming_capstone";
const MAX_LENGTH: usize = 60;

#[derive(Clone, mod_serde::Serialize, mod_serde::Deserialize)]
#[serde(crate = "mod_serde")]
pub struct Caption {
    pub dimension: String,
    pub pos: [i32; 3],
    pub glyph: u8,
    pub text: String,
}

pub fn clicked(h: &mut dyn ServerHost, player: PlayerRef, click: &BlockClick<'_>) -> bool {
    if click.hand != Hand::Main || player.entity().is_shift_key_down(h) != Some(true) {
        return false;
    }
    let Some((level, glyph)) = crate::rune_hud::known_cap(h, player, click.pos) else {
        return false;
    };
    let dimension = level.dimension_id();
    let text = destinations::label(h, dimension, click.pos, glyph).unwrap_or_default();
    progression::feedback(
        h,
        player,
        mod_json::json!({"edit_capstone": Caption {
            dimension: dimension.into(), pos: click.pos, glyph, text,
        }}),
    )
}

pub fn save(h: &mut dyn ServerHost, player: PlayerRef, mut caption: Caption) {
    let Some((level, glyph)) = crate::rune_hud::known_cap(h, player, caption.pos) else {
        return;
    };
    if caption.glyph != glyph || caption.dimension != level.dimension_id() {
        return;
    }
    caption.text = caption.text.trim().to_owned();
    if caption.text.encode_utf16().count() > MAX_LENGTH
        || caption.text.chars().any(|c| c.is_control() || c == '§')
    {
        progression::msg(h, player, "Choose a shorter, plain-text destination name.");
        return;
    }
    if !destinations::set_label(h, &caption.dimension, caption.pos, glyph, &caption.text) {
        progression::msg(
            h,
            player,
            "Could not save this capstone's destination name.",
        );
        return;
    }
    for listener in h.players().server_players() {
        progression::feedback(h, listener, mod_json::json!({"capstone_caption": caption}));
    }
}

struct Editor {
    caption: Caption,
    open: bool,
}
static EDITOR: Mutex<Option<Editor>> = Mutex::new(None);

pub fn receive(caption: Caption) {
    *EDITOR.lock().unwrap() = Some(Editor {
        caption,
        open: true,
    });
}

pub fn tick(h: &mut dyn ClientHost) {
    let mut state = EDITOR.lock().unwrap();
    if h.clock().is_none() {
        *state = None;
        return;
    }
    if let Some(editor) = state.as_mut()
        && std::mem::take(&mut editor.open)
    {
        drop(state);
        if !h.mod_screen_open(SCREEN) {
            *EDITOR.lock().unwrap() = None;
        }
    } else if h.mod_screen() != Some(SCREEN) {
        *state = None;
    }
}

fn submit(h: &mut dyn ClientHost) {
    let Some(editor) = EDITOR.lock().unwrap().take() else {
        return;
    };
    progression::request(
        h,
        Request::LabelCapstone {
            caption: editor.caption,
        },
    );
    h.mod_screen_close(SCREEN);
}

fn layout(rect: [f32; 4]) -> [f32; 3] {
    let width = (rect[2] - 20.).min(210.);
    [(rect[2] - width) / 2., rect[3] / 2. - 32., width]
}

pub fn mount(screen: &ScreenView<'_>, widgets: &mut dyn mod_api::client::widgets::ScreenWidgets) {
    if screen.mod_screen != Some(SCREEN) {
        return;
    }
    let Some(text) = EDITOR
        .lock()
        .unwrap()
        .as_ref()
        .map(|editor| editor.caption.text.clone())
    else {
        return;
    };
    let [x, y, width] = layout(screen.rect);
    let field = widgets.add_text_field(
        TextField::new([x, y + 16., width, 20.], MAX_LENGTH)
            .value(text)
            .hint(Text::literal("Use the rune's direction"))
            .on_change(|text, _| {
                if let Some(editor) = EDITOR.lock().unwrap().as_mut() {
                    editor.caption.text = text.to_owned();
                }
            })
            .on_submit(|_, host| submit(host)),
    );
    widgets.set_initial_focus(field);
    let half = (width - 6.) / 2.;
    widgets.add_button(Button::new(
        [x, y + 44., half, 20.],
        Text::translate("gui.done", vec![]),
        |_, host| submit(host),
    ));
    widgets.add_button(Button::new(
        [x + half + 6., y + 44., half, 20.],
        Text::translate("gui.cancel", vec![]),
        |_, host| host.mod_screen_close(SCREEN),
    ));
}

pub fn draw(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    if host.mod_screen() == Some(SCREEN) {
        let [x, y, _] = layout(event.screen.rect);
        event.draw.text("Sends you to…", [x, y], 0xffffffff, true);
    }
}

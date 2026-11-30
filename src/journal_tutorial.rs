use super::{Action, Canvas, Control, INK, Ui, inside};
use mod_api::{Text, TextAlign, text::TextStyle};
use std::time::Instant;

const CANCEL_TIP: &str = "Press Esc to cancel the tutorial.";
const DARK_RGB: u32 = 0x00110d18;
const BOOKMARKS: [[f32; 4]; 4] = [
    [276., 30., 25., 15.],
    [277.5, 62., 25., 15.],
    [279., 94., 25., 15.],
    [280.5, 126., 25., 15.],
];

#[derive(Clone, Copy)]
enum Focus {
    None,
    Bookmark(usize),
    GrandPortal,
    BriarFields,
}

struct Scene(Focus, &'static str);

const SCENES: [Scene; 10] = [
    Scene(
        Focus::None,
        "Strangely Charming is a mod that offers a unique exploration, navigation, and fast travel system you earn through researching runes you find in the world.",
    ),
    Scene(
        Focus::Bookmark(0),
        "A *gazetteer* is a list of important locations. Use this tab to save the location you're standing at.",
    ),
    Scene(
        Focus::Bookmark(0),
        "Once you've saved a location, you can get an arrow to guide you back there, and eventually build a portal to it!",
    ),
    Scene(
        Focus::Bookmark(1),
        "This is the *vade mecum*. It will provide more specific information on the various new things you may find. If you possess this journal in your inventory, you can open right to the article for an item by holding {} over its tooltip.",
    ),
    Scene(
        Focus::Bookmark(2),
        "When you travel by rune or die, an entry appears in the teleport log. This can help you avoid getting lost, or find out where a portal or rune sent you.",
    ),
    Scene(
        Focus::Bookmark(3),
        "When you use Ender Pearls or Rune Pearls on rune circle caps, you could permanently learn how that rune works. After that, a Rune Pearl will always send you to its destination.",
    ),
    Scene(
        Focus::Bookmark(3),
        "There are 26 runes to learn. A smaller portal uses a frame of 12 blocks. Build it as shown in the gazetteer and use the journal to inscribe each block. Then light it like a Nether portal.",
    ),
    Scene(
        Focus::Bookmark(3),
        "But runes have an even greater power. If you learn all of them, you can build a **grand portal** to take you to a strange and charming world.",
    ),
    Scene(
        Focus::GrandPortal,
        "You will need four different kinds of Moonstone from the End and 26 carvable stones. The journal will help you build the grand portal, but you must inscribe the runes.",
    ),
    Scene(
        Focus::BriarFields,
        "Be sure to bring an Elytra, as you'll find the ground to be a little prickly. The most interesting things to find are in the sky. Good luck!",
    ),
];

#[derive(Clone, Copy)]
pub(super) struct Tour {
    pub(super) step: usize,
    pub(super) confirm: bool,
    advanced: bool,
    started: Instant,
}

impl Tour {
    pub(super) fn new() -> Self {
        Self {
            step: 0,
            confirm: false,
            advanced: false,
            started: Instant::now(),
        }
    }

    pub(super) fn go_to(&mut self, step: usize) -> Option<usize> {
        self.step = step.min(SCENES.len() - 1);
        self.advanced |= self.step > 0;
        self.confirm = false;
        match SCENES[self.step].0 {
            Focus::Bookmark(tab) => Some(tab),
            Focus::GrandPortal | Focus::BriarFields => Some(3),
            Focus::None => None,
        }
    }

    pub(super) fn escape(&mut self) -> bool {
        if self.confirm || !self.advanced {
            return true;
        }
        self.confirm = true;
        false
    }
}

pub(super) fn bookmark_rect(index: usize) -> [f32; 4] {
    BOOKMARKS[index]
}

pub(super) fn launch_button(c: &mut Canvas, u: &mut Ui) {
    let rect = [20., 151., 39., 13.5];
    image_button(
        c, u, rect, ("journal_tutorial_button_gray", "journal_tutorial_button"), Action::TourStart,
    );
    if inside(c.mouse, rect) {
        u.hover = Some("Play Tutorial".into());
    }
}

fn text(c: &mut Canvas, body: &str, rect: [f32; 4]) {
    let key = if cfg!(target_os = "macos") {
        "left Cmd"
    } else {
        "left Ctrl"
    };
    let body = body.replace("{}", key);
    let mut component = Text::literal("");
    if let Some(start) = body.find('*') {
        let marker = if body[start..].starts_with("**") {
            "**"
        } else {
            "*"
        };
        let value = &body[start + marker.len()..];
        if let Some((middle, tail)) = value.split_once(marker) {
            let mut emphasis = TextStyle::default();
            if marker == "**" {
                emphasis.bold = Some(true);
            } else {
                emphasis.italic = Some(true);
            }
            component = component
                .append(Text::literal(&body[..start]))
                .append(Text::literal(middle).with_style(emphasis))
                .append(Text::literal(tail));
        }
    } else {
        component = Text::literal(body);
    }

    let scale = 0.83;
    let line_height = 10. * scale;
    let mut lines = Vec::new();
    let _ = c.host.visit_text_lines(
        &component,
        mod_api::TextLayoutSpec::new(rect[2], TextAlign::Centre, scale),
        &mut |line| lines.push((line.text.clone(), line.at[0])),
    );
    let top = rect[1] + (rect[3] - lines.len() as f32 * line_height) / 2.;
    for (row, (line, x)) in lines.into_iter().enumerate() {
        c.draw_text(
            line,
            rect[0] + x,
            top + row as f32 * line_height,
            INK,
            scale,
            false,
        );
    }
}

fn backdrop(c: &mut Canvas, alpha: u32, spot: Option<[f32; 3]>) {
    let [w, h] = c.d.size();
    let color = (alpha << 24) | DARK_RGB;
    let Some([x, y, radius]) = spot else {
        c.d.fill([0., 0., w, h], color);
        return;
    };
    let [l, t, diameter, _] = c.rect([x - radius, y - radius, radius * 2., radius * 2.]);
    let (r, b) = (l + diameter, t + diameter);
    for rect in [
        [0., 0., w, t],
        [0., b, w, h - b],
        [0., t, l, diameter],
        [r, t, w - r, diameter],
    ] {
        if rect[2] > 0. && rect[3] > 0. {
            c.d.fill(rect, color);
        }
    }
    let _ = c.d.sprite(
        "strangely_charming:gui/journal/tutorial_spotlight",
        [0., 0., 128., 128.],
        [l, t, diameter, diameter],
        Some((alpha << 24) | 0x00ffffff),
    );
}

pub(super) fn grand_portal(c: &mut Canvas, x: f32, y: f32, tile: f32) {
    for (row, cells) in crate::grand_frame::SHAPE.iter().enumerate() {
        for (col, cell) in cells.iter().enumerate() {
            let color = match cell {
                b'#' => 0xff665445,
                b'M' => 0xffd6a440,
                b'P' => 0xff9a54bb,
                _ => continue,
            };
            c.fill(
                [
                    x + col as f32 * tile,
                    y + row as f32 * tile,
                    tile - 1.,
                    tile - 1.,
                ],
                color,
            );
        }
    }
}

fn briar_fields(c: &mut Canvas, time: f32) {
    const STRIPS: usize = 32;
    let height = 84.;
    let strip = height / STRIPS as f32;
    for row in 0..STRIPS {
        let y = row as f32;
        let wave = (time * 2.3 + y * 0.28).sin() * 2.2;
        let _ = c.d.sprite(
            "strangely_charming:gui/journal/tutorial_briar_fields",
            [0., y * 8., 256., 8.],
            c.rect([111. + wave, 6. + y * strip, height, strip + 0.15]),
            None,
        );
    }
}

fn image_button(c: &mut Canvas, u: &mut Ui, rect: [f32; 4], (idle, hover): (&str, &str), action: Action) {
    c.image(if inside(c.mouse, rect) { hover } else { idle }, rect);
    u.controls.push(Control {
        r: rect,
        action,
        enabled: true,
    });
}

pub(super) fn draw(c: &mut Canvas, u: &mut Ui, tour: Tour) {
    u.controls.clear();
    u.hover = None;
    u.requirement = None;
    let [w, h] = c.d.size();
    let bottom = (h - c.y) / c.s;
    let left = -c.x / c.s;
    let width = w / c.s;
    let elapsed = tour.started.elapsed().as_secs_f32();
    let alpha = (192. * (elapsed / 0.32).clamp(0., 1.)) as u32;
    let Scene(focus, body) = &SCENES[tour.step];
    let spot = match *focus {
        Focus::Bookmark(i) => {
            let [x, y, w, h] = bookmark_rect(i);
            Some([x + w / 2., y + h / 2., 28.])
        }
        Focus::GrandPortal => {
            grand_portal(c, 112., 15., 9.);
            Some([152., 46., 63.])
        }
        _ => None,
    };
    backdrop(c, alpha, if tour.confirm { None } else { spot });

    if tour.confirm {
        c.image("quest_accept_scroll", [64., 47., 178., 106.]);
        c.center("Cancel tutorial?", 64., 78., 178., INK, 1.03);
        image_button(
            c, u, [95., 105., 50., 16.],
            ("journal_yes_button_gray", "journal_yes_button"), Action::TourFinish,
        );
        image_button(
            c, u, [160., 105., 50., 16.],
            ("journal_no_button_gray", "journal_no_button"), Action::TourContinue,
        );
    } else {
        if matches!(focus, Focus::BriarFields) {
            briar_fields(c, elapsed);
        }
        let scroll_y = if matches!(focus, Focus::GrandPortal | Focus::BriarFields) {
            85.
        } else {
            49.
        };
        c.image("quest_accept_scroll", [39., scroll_y, 228., 88.]);
        text(c, body, [65., scroll_y + 17., 176., 57.]);

        let arrow_y = bottom - 35.;
        if tour.step > 0 {
            image_button(
                c, u, [94., arrow_y, 45., 16.],
                ("journal_back_arrow_gray", "journal_back_arrow"), Action::TourStep(tour.step - 1),
            );
        }
        if tour.step + 1 == SCENES.len() {
            image_button(
                c, u, [166., arrow_y, 72., 16.],
                ("journal_finish_tutorial_button_gray", "journal_finish_tutorial_button"),
                Action::TourComplete,
            );
        } else {
            image_button(
                c, u, [166., arrow_y, 45., 16.],
                ("journal_next_arrow_gray", "journal_next_arrow"), Action::TourStep(tour.step + 1),
            );
        }
        c.center(
            &format!("{} / {}", tour.step + 1, SCENES.len()),
            140.,
            arrow_y + 4.,
            26.,
            0xffc9bbc6,
            0.72,
        );
    }
    c.center(CANCEL_TIP, left, bottom - 16., width, 0xffd0c4ce, 0.82);
}

//! Pre-Outerlands book geometry and controls, using the native GUI and negotiated data.
use crate::journal_guide;
use crate::progression::{self as p, Place, Request, Research, Snapshot};
use mod_api::client::hud_layout::PoseOp;
use mod_api::*;
use mod_api::text::{TextClick, TextContent, TextStyle};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;
fn blink() -> bool {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_millis() / 500 % 2 == 0
}
const KNOWN_RUNE_ROWS: usize = 6;
#[path = "journal_tutorial.rs"]
mod tutorial;
const INK: u32 = 0xff624532;
const LIGHT: u32 = 0xffa98764;
const COLORS: [u32; 8] = [
    0xff624532, 0xffb13e42, 0xff3c6f40, 0xff416b91, 0xff995c92, 0xffb78d39, 0xffe0c996, 0xff3c3b40,
];
#[derive(Clone, Copy)]
enum Action {
    Tab(usize),
    TourStart,
    TourStep(usize),
    TourFinish,
    TourComplete,
    TourContinue,
    Entry(usize),
    Feature(usize),
    GuideLink(usize),
    Record,
    Rename,
    Delete,
    ConfirmDelete,
    Back,
    GuideList,
    Search,
    Clear,
    Save,
    Cancel,
    Ink,
    Navigate,
    NavigateTrip(usize, bool),
    Copy(&'static str),
    Build,
    BuildGrand,
    Diagram,
    Rune(u8),
    Inscribe(u8),
    Scroll(i32),
    ScrollTrack(usize),
    Quest(bool),
    ConfirmAbandon(bool),
    AbandonQuest,
    Restore(bool),
    CreativeTeleport(usize),
}
#[derive(Clone)]
struct Control {
    r: [f32; 4],
    action: Action,
    enabled: bool,
}
#[derive(Clone)]
enum Edit {
    Rune(u8),
    Record,
    Rename(usize),
    Delete(usize),
    Import,
}
#[derive(Clone, Copy)]
struct ScrollDrag {
    track: [f32; 4],
    max: usize,
    grab: f32,
}

#[derive(Default)]
struct Ui {
    data: Research,
    here: Option<Place>,
    open: bool,
    tour: Option<tutorial::Tour>,
    restoring: bool,
    inscribing: Option<u8>,
    chisel_equipped: bool,
    offered: Option<String>,
    offer_nonce: Option<String>,
    offered_active: bool,
    confirming_abandon: bool,
    accepting_quest: bool,
    tab: usize,
    selected: Option<usize>,
    scroll: usize,
    drag: Option<ScrollDrag>,
    guide_scroll: usize,
    body_scroll: usize,
    body_max: usize,
    edit: Option<Edit>,
    input: String,
    search: String,
    searching: bool,
    journal_visible: bool,
    color: usize,
    controls: Vec<Control>,
    pending: Vec<Request>,
    resume: bool,
    cursor: usize,
    select_all: bool,
    sound: bool,
    hover: Option<String>,
    requirement: Option<(String, bool)>,
    hold: Option<(String, Instant, Instant)>,
    description_jump: bool,
    error: Option<(String, Instant)>,
}
static UI: LazyLock<Mutex<Ui>> = LazyLock::new(|| Mutex::new(Ui::default()));
pub fn research() -> Research {
    UI.lock().unwrap().data.clone()
}
pub fn cancel_inscription() -> bool {
    let mut state = UI.lock().unwrap();
    if state.inscribing.take().is_none() {
        return false;
    }
    state.chisel_equipped = false;
    state.pending.push(Request::CancelInscribe);
    true
}

pub fn cancel_frame_preview() -> bool {
    crate::frame_builder::cancel_preview()
}

pub fn open_research() {
    let mut ui = UI.lock().unwrap();
    ui.tab = 3;
    ui.selected = None;
    ui.scroll = 0;
    ui.open = true;
}

pub fn close_for_frame() {
    let mut ui = UI.lock().unwrap();
    ui.open = false;
    ui.pending.push(Request::Close);
}

pub fn inscribing() -> Option<u8> {
    UI.lock().unwrap().inscribing
}
pub fn rune_name(g: u8) -> String {
    UI.lock()
        .unwrap()
        .data
        .names
        .get(g as usize)
        .cloned()
        .unwrap_or_else(|| "???".into())
}
pub fn recipes_known() -> bool {
    UI.lock().unwrap().data.recipes
}
pub fn ui_sound() -> bool {
    std::mem::take(&mut UI.lock().unwrap().sound)
}
pub fn receive(v: Snapshot) {
    let mut u = UI.lock().unwrap();
    crate::navigation::sync_grave(v.data.grave_waypoint.as_ref());
    u.data = v.data;
    u.here = v.here;
    u.open |= v.open;
    if v.journal_tour {
        start_tour(&mut u);
    }
    u.restoring = v.restoring;
    if u.inscribing != v.inscribing {
        u.chisel_equipped = false;
    }
    u.inscribing = v.inscribing;
    if u.offered != v.offered || u.offered_active != v.offered_active {
        u.confirming_abandon = false;
        u.body_scroll = 0;
        u.body_max = 0;
    }
    if u.accepting_quest {
        u.accepting_quest = false;
        if v.offered.is_none() && u.data.quest.is_some() {
            u.pending.push(Request::Close);
        }
    }
    u.offered = v.offered;
    u.offer_nonce = v.offer_nonce;
    u.offered_active = v.offered_active;
}
pub fn draw_notice(h: &dyn ClientHost, e: &mut ScreenRenderPostEvent<'_>) {
    if !is_ours(h) || h.mod_screen() == Some(TUTORIAL_SCREEN) { return; }
    crate::status_text::notice(e.draw, 6.);
}
const JOURNAL_SCREEN: &str = "strangely_charming";
const QUEST_SCREEN: &str = "strangely_charming_quest";
const TUTORIAL_SCREEN: &str = "strangely_charming_tutorial";

fn is_ours(h: &dyn ClientHost) -> bool {
    matches!(h.mod_screen(), Some(JOURNAL_SCREEN | QUEST_SCREEN | TUTORIAL_SCREEN))
}
fn close_ours(h: &mut dyn ClientHost) {
    for screen in [JOURNAL_SCREEN, QUEST_SCREEN, TUTORIAL_SCREEN] {
        if h.mod_screen() == Some(screen) {
            h.mod_screen_close(screen);
            break;
        }
    }
}

fn near(a: &Place, b: &Place) -> bool {
    a.dimension == b.dimension
        && (0..3)
            .map(|i| (a.pos[i] - b.pos[i]) as f64)
            .map(|v| v * v)
            .sum::<f64>()
            <= 400.
}
pub fn tick(h: &mut dyn ClientHost) {
    let mut u = UI.lock().unwrap();
    if h.clock().is_none() {
        *u = Ui::default();
        crate::status_text::clear();
        crate::navigation::reset();
        return;
    }
    if std::mem::take(&mut u.description_jump) {
        drop(u);
        h.close_screen();
        u = UI.lock().unwrap();
        u.open = true;
    }
    let screen = if u.offered.is_some() {
        QUEST_SCREEN
    } else if u.tour.is_some() && !u.restoring {
        TUTORIAL_SCREEN
    } else {
        JOURNAL_SCREEN
    };
    let switching_tutorial = matches!(
        (h.mod_screen(), screen),
        (Some(JOURNAL_SCREEN), TUTORIAL_SCREEN)
            | (Some(TUTORIAL_SCREEN), JOURNAL_SCREEN | QUEST_SCREEN)
    );
    if switching_tutorial || u.open && h.mod_screen().is_none() {
        u.open = !h.mod_screen_open(screen);
        if !u.open && screen != QUEST_SCREEN {
            h.play_local_sound(&SoundPlay::ui("strangely_charming:item.journal_page"), 0);
        }
    }
    if u.inscribing.is_some() {
        close_ours(h);
        if let Some(player) = h.local_player() {
            if crate::inscription::holding_chisel(h, player) {
                u.chisel_equipped = true;
            } else if u.chisel_equipped {
                u.inscribing = None;
                u.chisel_equipped = false;
                u.pending.push(Request::CancelInscribe);
            }
        }
    }
    let visible = matches!(h.mod_screen(), Some(JOURNAL_SCREEN | TUTORIAL_SCREEN));
    if u.journal_visible && !visible {
        u.search.clear();
        u.searching = false;
        u.guide_scroll = 0;
    }
    u.journal_visible = visible;
    let mut pending = std::mem::take(&mut u.pending);
    if switching_tutorial {
        // Deliver completion on the first normal tick after the paused screen closes.
        pending.retain(|request| {
            if matches!(request, Request::CompleteJournalTutorial) {
                u.pending.push(Request::CompleteJournalTutorial);
                false
            } else {
                true
            }
        });
    }
    if pending.iter().any(|r| {
        matches!(
            r,
            Request::Close | Request::Restore { .. }
                | Request::Accept { .. } | Request::AbandonQuest { .. } | Request::CancelNavigation
                | Request::Reject { .. }
                | Request::Build { .. }
        )
    }) {
        close_ours(h);
        u.open = false;
    }
    drop(u);
    for r in pending {
        p::request(h, r);
    }
}
struct Canvas<'a> {
    d: &'a mut dyn DrawContext,
    host: &'a dyn ClientHost,
    x: f32,
    y: f32,
    s: f32,
    mouse: [f32; 2],
}
fn transform(size: [f32; 2], journal: bool) -> (f32, f32, f32) {
    let s = if journal {
        // Use the book and its bookmark tabs as one composition. Fit its height
        // as well on wide or short windows so every control stays on-screen.
        (size[0] * 0.80 / 306.).min(size[1] * 0.92 / 200.).max(0.01)
    } else {
        ((size[0] - 4.) / 306.).min((size[1] - 4.) / 200.).clamp(0.1, 1.)
    };
    ((size[0] - 306. * s) / 2., (size[1] - 200. * s) / 2., s)
}
impl<'a> Canvas<'a> {
    fn new(host: &'a dyn ClientHost, d: &'a mut dyn DrawContext, mouse: [f32; 2], journal: bool) -> Self {
        let (x, y, s) = transform(d.size(), journal);
        Self {
            d,
            host,
            x,
            y,
            s,
            mouse: [(mouse[0] - x) / s, (mouse[1] - y) / s],
        }
    }
    fn rect(&self, r: [f32; 4]) -> [f32; 4] {
        [
            self.x + r[0] * self.s,
            self.y + r[1] * self.s,
            r[2] * self.s,
            r[3] * self.s,
        ]
    }
    fn fill(&mut self, r: [f32; 4], color: u32) {
        let r = self.rect(r);
        self.d.fill(r, color);
    }
    fn image(&mut self, name: &str, r: [f32; 4]) {
        if let Some((_, size)) = crate::journal_sprites::IMAGES
            .iter()
            .find(|(n, _)| *n == name)
        {
            let dst = self.rect(r);
            self.d.sprite(
                &format!("strangely_charming:gui/journal/{name}"),
                [0., 0., size[0], size[1]],
                dst,
                None,
            );
        }
    }
    fn rune(&mut self, glyph: u8, [x, y, width, height]: [f32; 4]) {
        let text = crate::journal_feedback::glyph_text(&[glyph]);
        let scale = height / 10.;
        let line = self.host.text_width(&text) as f32 * scale;
        self.draw_text(text, x + (width - line) / 2., y + scale, INK, scale, false);
    }
    fn text(&mut self, s: &str, x: f32, y: f32, color: u32, scale: f32, shadow: bool) {
        self.draw_text(Text::literal(s), x, y, color, scale, shadow);
    }
    fn draw_text(&mut self, text: Text, x: f32, y: f32, color: u32, scale: f32, shadow: bool) {
        let pos = [self.x + x * self.s, self.y + y * self.s];
        let scale = self.s * scale;
        let _ = self.d.draw_gui(&mut |canvas| canvas.scope(
            &[PoseOp::Translate(pos[0], pos[1]), PoseOp::Scale(scale, scale)],
            None, &mut |canvas| canvas.text(&text, [0., 0.], color, shadow),
        ));
    }
    fn center(&mut self, s: &str, x: f32, y: f32, w: f32, color: u32, scale: f32) {
        let tw = self.d.text_width(s) * scale;
        self.text(s, x + (w - tw) / 2., y, color, scale, false);
    }
    fn wrap(&mut self, text: &str, r: [f32; 4], scale: f32, off: usize, color: u32) -> usize {
        self.wrap_aligned(text, r, scale, off, color, TextAlign::Left)
    }
    fn wrap_aligned(&mut self, s: &str, r: [f32; 4], scale: f32, offset: usize, color: u32, align: TextAlign) -> usize {
        let mut lines = Vec::new();
        let _ = self.host.visit_text_lines(&Text::literal(s), TextLayoutSpec::new(r[2], align, scale),
            &mut |line| lines.push((line.text.clone(), line.at[0])));
        let rows = (r[3] / (9. * scale)).floor() as usize;
        for (j, line) in lines.iter().skip(offset).take(rows).enumerate() {
            let x = r[0] + line.1;
            let y = r[1] + j as f32 * 9. * scale;
            self.draw_text(line.0.clone(), x, y, color, scale, false);
        }
        lines.len().saturating_sub(rows)
    }
    fn article(&mut self, u: &mut Ui, text: &Text, r: [f32; 4]) -> usize {
        let scale = 0.7;
        let mut lines = Vec::new();
        let _ = self.host.visit_text_lines(text, TextLayoutSpec::new(r[2], TextAlign::Left, scale),
            &mut |line| lines.push((line.text.clone(), line.at[0])));
        let rows = (r[3] / (9. * scale)).floor() as usize;
        let max = lines.len().saturating_sub(rows);
        for (j, line) in lines.into_iter().skip(u.body_scroll.min(max)).take(rows).enumerate() {
            let mut x = r[0] + line.1;
            let y = r[1] + j as f32 * 9. * scale;
            self.guide_hits(u, &line.0, &mut x, y, scale);
            self.draw_text(line.0, r[0] + line.1, y, INK, scale, false);
        }
        max
    }
    fn guide_hits(&mut self, u: &mut Ui, text: &Text, x: &mut f32, y: f32, scale: f32) {
        // Sunrise wraps the styled component before this pass, so every
        // visible piece of a wrapped link gets its own click target.
        if let TextContent::Literal(label) = &text.content {
            let width = self.d.text_width(label) * scale;
            if let Some(TextClick::ChangePage(target)) = text.style.click.as_ref() {
                let target = (*target - 1) as usize;
                let r = [*x, y, width, 9. * scale];
                u.controls.push(Control { r, action: Action::GuideLink(target), enabled: true });
                if inside(self.mouse, r) {
                    u.hover = Some(format!("Read {}", journal_guide::page(target).title));
                }
            }
            *x += width;
        }
        for child in &text.children {
            self.guide_hits(u, child, x, y, scale);
        }
    }
    fn item(&mut self, h: &dyn ClientHost, id: &str, r: [f32; 3]) {
        if let Some(k) = Identifier::parse(id).ok().and_then(|i| h.item_key(&i)) {
            self.d.item_stack(
                &ItemStack::of(k),
                [self.x + r[0] * self.s, self.y + r[1] * self.s],
                r[2] * self.s,
            );
        } else {
            let name=format!("guide_{}",id.split(':').next_back().unwrap_or(id));
            if crate::journal_sprites::IMAGES.iter().any(|(n,_)|*n==name){self.image(&name,[r[0],r[1],r[2],r[2]]);}else{self.image("journal_bullet_arrow",[r[0],r[1],r[2],r[2]]);}
        }
    }
    fn tip(&mut self, s: &str, requirement: Option<&(String, bool)>) {
        let mut lines = vec![Text::literal(s)];
        if let Some((text, available)) = requirement {
            let mut style = TextStyle::default();
            style.color = Some(if *available { "#9df28c" } else { "#ff5555" }.into());
            lines.push(Text::literal(text).with_style(style));
        }
        let _ = self.d.gui_tooltip(
            &lines,
            [
                self.x + self.mouse[0] * self.s + 8.,
                self.y + self.mouse[1] * self.s + 10.,
            ],
        );
    }
}
fn inside(p: [f32; 2], r: [f32; 4]) -> bool {
    p[0] >= r[0] && p[1] >= r[1] && p[0] < r[0] + r[2] && p[1] < r[1] + r[3]
}
fn button(
    c: &mut Canvas,
    u: &mut Ui,
    r: [f32; 4],
    art: &str,
    title: &str,
    a: Action,
    enabled: bool,
) {
    let hover = inside(c.mouse, r);
    let variant = if art.starts_with("journal_") {
        format!("{art}_gray")
    } else {
        format!("{art}_hover")
    };
    let has_variant = crate::journal_sprites::IMAGES.iter().any(|(name, _)| *name == variant);
    let use_variant = if art.starts_with("journal_") {
        !hover || !enabled
    } else {
        hover && enabled
    };
    let name = if has_variant && use_variant { variant.as_str() } else { art };
    if art.is_empty() {
        c.fill(
            r,
            if hover && enabled {
                0x448b6040
            } else {
                0x22624532
            },
        );
        if !matches!(&a, Action::Copy("minecraft:map")) {
            c.center(title, r[0], r[1] + (r[3] - 8.) / 2., r[2], INK, 0.85);
        }
    } else {
        c.image(name, r);
    }
    if !enabled {
        c.fill(r, 0x88e7d6b7);
    }
    if hover {
        u.hover = Some(title.into());
        u.requirement = match &a {
            Action::Copy("minecraft:compass") => Some(("one compass", enabled)),
            Action::Copy("minecraft:paper") => Some(("one sheet of paper", enabled)),
            Action::Copy("minecraft:map") => Some(("one empty map", enabled)),
            Action::Build => Some(("12 amethyst blocks", enabled)),
            Action::Diagram => Some(("one sheet of paper and one Rune Dust", enabled)),
            _ => None,
        }.map(|(item, available)| (format!("{} {item}", if available { "Will consume" } else { "Requires" }), available));
    }
    u.controls.push(Control {
        r,
        action: a,
        enabled,
    });
}
fn hr(c: &mut Canvas, x: f32, y: f32) {
    c.image("doc_hr", [x, y, 114., 3.]);
}
fn short(c: &Canvas, s: &str, w: f32) -> String {
    let mut t = s.to_string();
    if c.d.text_width(&t) <= w {
        return t;
    }
    while !t.is_empty() && c.d.text_width(&(t.clone() + "…")) > w {
        t.pop();
    }
    t + "…"
}
fn count(h: &dyn ClientHost, id: &str) -> u32 {
    let Some(p) = h.local_player() else { return 0 };
    let main: u32 = p
        .inventory_slots(h)
        .unwrap_or_default()
        .iter()
        .filter(|(_, s)| s.item().id(h).owned_id() == id)
        .map(|(_, s)| s.count())
        .sum();
    let off = h
        .living(p.entity())
        .and_then(|l| l.equipment(h, EquipmentSlot::OffHand))
        .filter(|s| s.item().id(h).owned_id() == id)
        .map_or(0, |s| s.count());
    main + off
}
fn guide(u: &Ui, h: &dyn ClientHost) -> Vec<usize> {
    let q = u.search.trim().to_lowercase();
    let mut aliases = std::collections::BTreeSet::new();
    if !q.is_empty() {
        for &(id, title, index) in journal_guide::LINKS {
            if title.to_lowercase().contains(&q) || id.contains(&q) {
                aliases.insert(index);
            }
        }
    }
    let mut pages = journal_guide::visible(h);
    pages.retain(|&index| {
        let page = journal_guide::page(index);
        q.is_empty() || aliases.contains(&index) || page.title.to_lowercase().contains(&q)
            || page.body.to_lowercase().contains(&q)
    });
    pages.sort_by_key(|&index| journal_guide::page(index).title.to_lowercase());
    pages
}
fn page(c: &mut Canvas, u: &mut Ui, left: bool, enabled: bool) {
    let x = if left { 16. } else { 257. };
    let r = [x, 169., 13.2, 14.4];
    let hot = enabled && inside(c.mouse, r);
    let art = match (left, hot) {
        (true, false) => "journal_page_back_arrow_gray",
        (true, true) => "journal_page_back_arrow",
        (false, false) => "journal_page_next_arrow_gray",
        (false, true) => "journal_page_next_arrow",
    };
    c.image(art, r);
    u.controls.push(Control {
        r,
        action: Action::Scroll(if left { -1 } else { 1 }),
        enabled,
    });
}
fn address(c: &mut Canvas, u: &mut Ui, h: &dyn ClientHost, at: &Place) {
    c.image("rune_frame", [161., 43., 102., 86.]);
    if let Some(a) = crate::gateway::encode(&at.dimension, at.pos[0], at.pos[2]) {
        let ring = [
            (1, 4),
            (2, 4),
            (3, 4),
            (4, 3),
            (4, 2),
            (4, 1),
            (3, 0),
            (2, 0),
            (1, 0),
            (0, 1),
            (0, 2),
            (0, 3),
        ];
        for (i, (x, y)) in ring.into_iter().enumerate() {
            let r = [173. + x as f32 * 16.2, 50.5 + y as f32 * 16., 12., 12.];
            if p::learned(&u.data, a[i]) {
                c.rune(a[i], r);
            } else {
                c.center("?", r[0], r[1] + 2., 12., LIGHT, 1.);
            }
        }
        let known = a.iter().all(|g| p::learned(&u.data, *g));
        let amethyst = count(h, "minecraft:amethyst_block") >= 12;
        button(
            c,
            u,
            [190., 76., 44., 10.67],
            "journal_build_portal_button",
            "Build a portal frame",
            Action::Build,
            known && amethyst,
        );
        if !known && inside(c.mouse, [190., 76., 44., 10.67]) {
            u.requirement = Some(("Learn every glyph in this address first".into(), false));
        }
        let paper = count(h, "minecraft:paper") > 0 && count(h, "strangely_charming:rune_dust") > 0;
        button(
            c,
            u,
            [203., 92., 18., 15.],
            "feather",
            "Make portal diagram",
            Action::Diagram,
            known && paper,
        );
        if !known && inside(c.mouse, [203., 92., 18., 15.]) {
            u.requirement = Some(("Learn every glyph in this address first".into(), false));
        }
    }
}
fn start_tour(u: &mut Ui) {
    u.tour = Some(tutorial::Tour::new());
    u.tab = 0;
    u.selected = None;
    u.edit = None;
    u.scroll = 0;
    u.drag = None;
    u.searching = false;
}

fn finish_tour(u: &mut Ui) {
    u.tour = None;
    u.tab = 0;
    u.selected = None;
    u.scroll = 0;
    if !u.data.journal_tour_seen {
        u.data.journal_tour_seen = true;
        u.pending.push(Request::FinishJournalTour);
    }
}

pub fn draw(h: &dyn ClientHost, e: &mut ScreenRenderPostEvent<'_>) {
    if !is_ours(h) {
        return;
    }
    let mut u = UI.lock().unwrap();
    u.controls.clear();
    u.hover = None;
    u.requirement = None;
    if u.offered.is_some() {
        let _ = h.apply_screen_blur();
    }
    let mut c = Canvas::new(h, e.draw, e.screen.mouse, h.mod_screen() != Some(QUEST_SCREEN));
    if u.offered.is_none() {

    c.image("journal_new_2", [0., 0., 290., 200.]);
    for (i, (color, item, title)) in [
        ("red", "minecraft:filled_map", "Gazetteer"),
        ("blue", "minecraft:book", "Vade Mecum"),
        ("cyan", "strangely_charming:rune_pearl", "Teleport Log"),
        ("green", "strangely_charming:rune_dust", "Runic Research"),
    ]
    .into_iter()
    .enumerate()
    {
        // Step across the page stack by three source pixels per bookmark.
        let [x, y, width, height] = tutorial::bookmark_rect(i);
        let art = format!("{color}_tab{}", if u.tab == i { "_selected" } else { "" });
        button(
            &mut c,
            &mut u,
            [x, y, width, height],
            &art,
            title,
            Action::Tab(i),
            true,
        );
        c.item(h, item, [x + (width - 12.) / 2., y + (height - 12.) / 2., 12.]);
    }
    }
    if let Some(offer) = u.offered.clone() {
        const QUEST_NOTE: u32 = 0xffc584ee;
        if u.confirming_abandon {
            c.image("quest_accept_scroll", [36., 27., 218., 129.]);
            c.wrap("Abandoning a quest will forfeit all progress and remove the scroll. Continue?",
                   [73., 65., 144., 51.], 1., 0, INK);
            button(&mut c, &mut u, [83., 113., 50., 16.], "journal_yes_button", "Yes", Action::ConfirmAbandon(true), true);
            button(&mut c, &mut u, [157., 113., 50., 16.], "journal_no_button", "No", Action::ConfirmAbandon(false), true);
            return;
        }
        c.image("quest_accept_scroll", [36., 9., 218., 129.]);
        c.image("quest_salutation", [82., 30., 126., 29.9]);
        let off = u.body_scroll;
        let mut objective = crate::loremaster::objective(&offer).to_string();
        if let Some(q) = u.data.quest.as_ref().filter(|_| u.offered_active) {
            let detail = crate::loremaster::detail(q);
            if !detail.is_empty() {
                objective.push_str("\n\n");
                objective.push_str(&detail);
            }
        }
        let max = c.wrap(
            &objective,
            [78., 63., 134., 36.],
            1.,
            off,
            INK,
        );
        u.body_max = max;
        if max > 0 {
            scrollbar(&mut c, &mut u, [217., 63., 6., 36.], max);
        }
        let reward = format!("Reward: {}", crate::loremaster::reward_text(&offer));
        c.wrap_aligned(&reward, [60., 106., 170., 20.], 0.68, 0, INK, TextAlign::Centre);
        if let Some(q) = u.data.quest.as_ref().filter(|_| u.offered_active) {
            let (status, color, instruction) = if q.ready {
                ("Quest complete!".into(), QUEST_NOTE, "Sneak-right-click any Loremaster to claim your reward.")
            } else {
                (
                    format!("Progress: {}/{}", q.progress, crate::loremaster::target(&q.kind)),
                    QUEST_NOTE,
                    "Keep the scroll in your hotbar to see each objective.",
                )
            };
            c.center(&status, 36., 142., 218., color, 0.82);
            c.center(instruction, 36., 154., 218., QUEST_NOTE, 0.7);
            if q.ready {
                c.image("quest_complete_stamp", [126., 73., 85., 50.5]);
            }
            button(
                &mut c,
                &mut u,
                [120., 169.5, 50., 16.],
                "journal_close_button",
                "Close",
                Action::Quest(false),
                true,
            );
            c.center("Abandon Quest", 85., 190., 120., 0xffcebda6, 0.68);
            u.controls.push(Control {
                r: [103., 188., 84., 12.],
                action: Action::AbandonQuest,
                enabled: true,
            });
        } else {
            let can_accept = u.data.quest.is_none();
            button(
                &mut c,
                &mut u,
                [69.5, 170.5, 50., 16.],
                "journal_accept_button",
                if can_accept { "Accept" } else { "You already have an active quest" },
                Action::Quest(true),
                can_accept,
            );
            button(
                &mut c,
                &mut u,
                [170.5, 170.5, 50., 16.],
                "journal_reject_button",
                "Reject",
                Action::Quest(false),
                true,
            );
        }
    } else if u.restoring {
        c.fill([65., 35., 160., 113.], 0xff624532);
        c.fill([67., 37., 156., 109.], 0xfff2e4ca);
        c.wrap(
            "This will void blocks inside the circle. Continue?",
            [76., 54., 137., 44.],
            1.,
            0,
            INK,
        );
        button(
            &mut c,
            &mut u,
            [76., 120., 64., 15.],
            "",
            "Yes",
            Action::Restore(true),
            true,
        );
        button(
            &mut c,
            &mut u,
            [149., 120., 64., 15.],
            "",
            "No",
            Action::Restore(false),
            true,
        );
    } else {
        match u.tab {
            0 => {
                if let Some(i) = u.selected.filter(|i| *i < u.data.locations.len()) {
                    let at = u.data.locations[i].clone();
                    entry(&mut c, &mut u, h, &at, true);
                } else {
                    tutorial::launch_button(&mut c, &mut u);
                    c.wrap("Use the feather to record this location. Recorded locations can be navigated to, shared with others, and will enable you to construct portals to them once you have enough runic knowledge.",[20.,42.,112.,74.],0.88,0,INK);
                    let room = u.data.locations.len() < 30;
                    button(
                        &mut c,
                        &mut u,
                        [62., 116., 20., 20.],
                        "feather_new_location",
                        "Record this Location",
                        Action::Record,
                        room,
                    );
                    c.image("gazetteer_title", [155., 16., 114., 20.3]);

                    if u.data.locations.is_empty(){c.wrap("Your recorded locations will appear here.",[155.,42.,112.,40.],1.,0,INK);}
                    let start = u.scroll.min(u.data.locations.len().saturating_sub(10));
                    for i in start..(start + 10).min(u.data.locations.len()) {
                        let y = 42. + (i - start) as f32 * 12.;
                        c.image("journal_bullet_reticle", [157., y + 2., 8., 8.]);
                        let at = u.data.locations[i].clone();
                        let title = short(&c, &at.name, 96.);
                        let rgb = at.color & 0x00ffffff;
                        let shadow = rgb >= 0xf0f0f0 || (rgb >> 16) >= 210 && ((rgb >> 8) & 255) >= 155 && (rgb & 255) <= 135;
                        c.text(&title, 167., y + 2., at.color | 0xff000000, 1., shadow);
                        u.controls.push(Control {
                            r: [155., y, 112., 12.],
                            action: Action::Entry(i),
                            enabled: true,
                        });
                    }
                    let max = u.data.locations.len().saturating_sub(10);
                    if max > 0 {
                        scrollbar(&mut c, &mut u, [268., 42., 6., 119.], max);
                    }
                }
            }
            1 => {
                let all = guide(&u, h);
                if let Some(i) = u.selected.filter(|i| all.contains(i)) {
                    let available = journal_guide::visible(h);
                    u.body_max = 0;
                    let position = all.iter().position(|v| *v == i).unwrap_or(0);
                    let start = position / 2 * 2;
                    for (j, &n) in all.iter().skip(start).take(2).enumerate() {
                        let x = if j == 0 { 18. } else { 155. };
                        let p = journal_guide::page(n);
                        let icon_top = if c.d.text_width(p.title) > 114. {
                            c.wrap_aligned(p.title, [x, 18., 114., 22.], 0.9, 0, INK, TextAlign::Centre);
                            43.
                        } else {
                            c.center(p.title, x, 20., 114., INK, 1.);
                            34.
                        };
                        let top = if let Some(id) = p.illustration() {
                            c.item(h, id, [x + 48., icon_top, 18.]);
                            icon_top + 22.
                        } else {
                            icon_top + 4.
                        };
                        let sturdy = p.title == "Sturdy Redstone";
                        let bottom = if sturdy { 145. } else { 161. };
                        let max = c.article(
                            &mut u, &p.formatted(&available), [x + 1., top, 112., bottom - top],
                        );
                        u.body_max = u.body_max.max(max);
                        if sturdy {
                            for (i, id) in [
                                "strangely_charming:waterproof_repeater",
                                "strangely_charming:waterproof_comparator",
                                "strangely_charming:waterproof_stone_button",
                                "strangely_charming:waterproof_lever",
                                "strangely_charming:rune_torch",
                                "strangely_charming:rune_dust",
                            ].iter().enumerate() {
                                c.item(h, id, [x + 9. + i as f32 * 16., 148., 13.]);
                            }
                        }
                        if p.title == "Gazetteer" {
                            button(
                                &mut c,
                                &mut u,
                                [x + 30., 158., 54., 12.],
                                "",
                                "Open Gazetteer",
                                Action::Tab(0),
                                true,
                            );
                        }
                    }
                    let r = [185., 169., 54., 12.];
                    button(&mut c, &mut u, r, "journal_back_to_list_button", "Back to list", Action::GuideList, true);
                    let max = u.body_max;
                    if max > 0 {
                        scrollbar(&mut c, &mut u, [270., 56., 5., 98.], max);
                    }
                    page(&mut c, &mut u, true, start > 0);
                    page(&mut c, &mut u, false, start + 2 < all.len());
                } else {
                    c.image("vademecum_title", [18., 16., 114., 20.]);

                    c.fill([155., 20., 97., 14.], 0x22624532);
                    c.image("mglass", [156., 22., 10., 10.]);
                    let search = if u.search.is_empty() {
                        "Search..."
                    } else {
                        &u.search
                    };
                    let title = short(&c, search, 80.);
                    c.text(&title, 169., 23., LIGHT, 1., false);
                    if u.searching && blink() {
                        c.text(
                            "|",
                            169. + c.d.text_width(&title).min(77.),
                            23.,
                            INK,
                            1.,
                            false,
                        );
                    }
                    u.controls.push(Control {
                        r: [155., 20., 97., 14.],
                        action: Action::Search,
                        enabled: true,
                    });
                    button(
                        &mut c,
                        &mut u,
                        [253., 20., 14., 14.],
                        "",
                        "×",
                        Action::Clear,
                        true,
                    );
                    let start = u.guide_scroll * 18;
                    for (j, &n) in all.iter().skip(start).take(18).enumerate() {
                        let x = if j % 2 == 0 { 18. } else { 155. };
                        let y = 42. + (j / 2) as f32 * 12.;
                        let p = journal_guide::page(n);
                        if let Some(id) = p.illustration() {
                            c.item(h, id, [x + 2., y + 2., 8.]);
                        } else {
                            c.image("journal_bullet_arrow", [x + 3., y + 2., 6., 8.]);
                        }
                        let title = short(&c, p.title, 99.);
                        c.text(&title, x + 13., y + 2., INK, 1., false);
                        u.controls.push(Control {
                            r: [x, y, 112., 12.],
                            action: Action::Feature(n),
                            enabled: true,
                        });
                    }
                    let prev = u.guide_scroll > 0;
                    let next = start + 18 < all.len();
                    page(&mut c, &mut u, true, prev);
                    page(&mut c, &mut u, false, next);
                }
            }
            2 => {
                c.image("teleport_log_header", [18., 15., 112., 19.]);
                if u.data.trips.is_empty() {
                    c.wrap("When you travel by rune, this log records where you started and where you arrived.",
                        [18., 44., 113., 71.], 0.88, 0, INK);
                } else {
                    c.image("origin_header", [50., 36., 48., 14.]);
                    c.image("destination_header", [183., 36., 57., 14.]);
                }
                for (i, t) in u.data.trips.clone().iter().enumerate() {
                    let y = 56. + i as f32 * 23.;
                    if t.time != 0 {
                        let stamp = crate::graves::utc_stamp(t.time);
                        if let Some((_, time)) = stamp.split_once(" · ") {
                            c.center(time.trim_end_matches(" UTC"), 130., y + 10., 24., LIGHT, 0.6);
                        }
                    }
                    for (x, at, destination) in [(18., &t.from, false), (155., &t.to, true)] {
                        if at.is_unknown() {
                            c.text("???", x + 12., y, INK, 0.8, false);
                            hr(&mut c, x, y + 20.);
                            continue;
                        }
                        c.text(friendly(&at.dimension), x + 12., y, INK, 0.8, false);
                        c.text(&format!("X {} · Z {}", at.pos[0], at.pos[2]),
                            x + 12., y + 9., INK, 0.75, false);
                        hr(&mut c, x, y + 20.);
                        if destination && let Some(message) = at.rune_arrival.and_then(|kind| kind.caption(&at.dimension)) {
                            let [mx, my] = c.mouse;
                            if (x..x + 90.).contains(&mx) && (y..y + 20.).contains(&my) {
                                u.hover = Some(message.to_owned());
                            }
                        }
                        button(&mut c, &mut u, [x + 94., y, 18., 15.], "point_there",
                            if destination { "Point me to the destination" } else { "Point me to the origin" },
                            Action::NavigateTrip(i, destination), true);
                    }
                    if t.death.is_some() {
                        c.item(h, "minecraft:skeleton_skull", [18., y + 1., 11.]);
                    } else if let Some(g) = t.glyph {
                        c.rune(g, [18., y + 2., 10., 10.]);
                    } else {
                        c.text("?", 20., y + 3., INK, 1., false);
                    }
                }
            }
            _ => {
                c.image("runic_research_header", [18., 18., 112., 15.3]);

                c.center(
                    &format!("{}/26 learned", u.data.known.count_ones()),
                    155.,
                    21.,
                    114.,
                    INK,
                    0.9,
                );
                let known: Vec<_> = (0..26).filter(|g| p::learned(&u.data, *g)).collect();
                if known.is_empty() {
                    c.wrap("Combine Rune Dust with an Ender Pearl to make a Rune Pearl. Throw it at a Runic Capstone to travel and try to learn its glyph. Ender Pearls can work, but mishaps are more likely. A trip is one-way, so record where you started.",
                        [19., 43., 111., 115.], 0.88, 0, INK);
                }
                let max = known.len().saturating_sub(KNOWN_RUNE_ROWS);
                let start = u.scroll.min(max);
                for (j, &g) in known.iter().skip(start).take(KNOWN_RUNE_ROWS).enumerate() {
                    let x = 18.;
                    let y = 42. + j as f32 * 21.;
                    if (start + j) % 2 == 1 {
                        c.fill([x, y - 1., 112., 19.], 0x1f9b6538);
                    }
                    c.rune(g, [x, y, 16., 16.]);
                    let name = short(&c, &u.data.names[g as usize], 58.);
                    c.text(&name, x + 19., y + 4., INK, 0.9, false);
                    button(
                        &mut c,
                        &mut u,
                        [x + 79., y, 16., 16.],
                        "journal_rename_button",
                        "Rename",
                        Action::Rune(g),
                        true,
                    );
                    button(
                        &mut c,
                        &mut u,
                        [x + 98., y, 16., 16.],
                        "journal_chisel_button",
                        "Inscribe",
                        Action::Inscribe(g),
                        true,
                    );
                }
                if max > 0 {
                    scrollbar(&mut c, &mut u, [133., 50., 9., 104.], max);
                    research_arrow(&mut c, &mut u, 41., -1);
                    research_arrow(&mut c, &mut u, 154., 1);
                }
                for g in 0..26u8 {
                    let index = usize::from(g);
                    let x = 159. + (index % 5) as f32 * 21.;
                    let y = 38. + (index / 5) as f32 * 14.;
                    if p::learned(&u.data, g) {
                        let cell = [x + 1., y, 13., 13.];
                        c.rune(g, cell);
                        if inside(c.mouse, cell) {
                            let name = Text::literal(&u.data.names[index]);
                            let date = u.data.learned_at.get(&g).map_or_else(
                                || "Discovery date unavailable".to_string(),
                                |&time| format!("Learned on {}", crate::graves::short_date(time)),
                            );
                            let mut gray = TextStyle::default();
                            gray.color = Some("#aaaaaa".into());
                            let _ = c.d.gui_tooltip(&[name, Text::literal(date).with_style(gray)],
                                [c.x + c.mouse[0] * c.s + 8., c.y + c.mouse[1] * c.s + 10.]);
                        }
                    } else {
                        c.center("?", x, y + 2., 16., INK, 0.95);
                    }
                }
                if known.len() < 26 {
                    c.wrap("To open the Grand Gate, learn all 26 glyphs and find four different colors of Moonstone in the outer End.",
                        [157., 126., 113., 39.], 0.78, 0, INK);
                }
                if known.len() == 26 {
                    c.fill([154., 35., 117., 129.], 0xfff2e4ca);
                    c.wrap(
                        "Gather 26 carvable stones and four different Moonstones. Carve all 26 glyphs on the same side. Ignite a rune face or the inside edge with flint and steel.",
                        [157., 37., 109., 65.], 0.76, 0, INK,
                    );
                    tutorial::grand_portal(&mut c, 190., 98., 5.);
                    c.center("Bring an Elytra!", 155., 135., 112., INK, 0.87);
                    button(&mut c, &mut u, [158.5, 145., 105., 16.], "journal_build_grand_portal_button", "Place Outerlands frame", Action::BuildGrand, true);
                }

            }
        }
        if let Some(edit) = u.edit.clone() {
            c.fill([65., 35., 160., 113.], 0xff624532);
            c.fill([67., 37., 156., 109.], 0xfff2e4ca);
            let title = match edit {
                Edit::Rune(_) => "Name this glyph",
                Edit::Record => "Record this location",
                Edit::Rename(_) => "Edit location",
                Edit::Delete(_) => "Delete this location?",
                Edit::Import => "Add to your journal?",
            };
            c.center(title, 76., 46., 137., INK, 0.9);
            if !matches!(edit, Edit::Delete(_) | Edit::Import) {
                c.fill([76., 62., 137., 16.], 0xffe5d3b0);
                let s = short(&c, &u.input, 128.);
                c.text(&s, 79., 66., INK, 1., false);
                if blink() {
                    c.text(
                        "|",
                        79. + c
                            .d
                            .text_width(&u.input[..u.cursor.min(u.input.len())])
                            .min(128.),
                        66.,
                        INK,
                        1.,
                        false,
                    );
                }
                if !matches!(edit, Edit::Rune(_)) {
                    let ink = u.color;
                    button(
                        &mut c,
                        &mut u,
                        [76., 87., 137., 16.],
                        "",
                        "Change ink",
                        Action::Ink,
                        true,
                    );
                    c.fill([82., 90., 10., 10.], COLORS[ink]);
                }
            }
            let a = if matches!(edit, Edit::Delete(_)) {
                Action::ConfirmDelete
            } else {
                Action::Save
            };
            button(
                &mut c,
                &mut u,
                [76., 120., 64., 15.],
                "",
                if matches!(edit, Edit::Delete(_) | Edit::Import) {
                    "Yes"
                } else {
                    "Save"
                },
                a,
                true,
            );
            button(
                &mut c,
                &mut u,
                [149., 120., 64., 15.],
                "",
                "Cancel",
                Action::Cancel,
                true,
            );
        }
    }
    if let Some(tour) = u.tour.filter(|_| h.mod_screen() == Some(TUTORIAL_SCREEN)
        && u.offered.is_none() && !u.restoring)
    {
        tutorial::draw(&mut c, &mut u, tour);
    } else if let Some(t) = u.hover.clone() {
        c.tip(&t, u.requirement.as_ref());
    }
}
fn entry(c: &mut Canvas, u: &mut Ui, h: &dyn ClientHost, at: &Place, saved: bool) {
    c.image("polaroid", [21., 25., 106., 104.]);
    let photo = c.rect([26., 30., 96., 74.]);
    if !crate::journal_photo::draw(c.d, &at.id, photo) {
        c.center("No photograph", 26., 62., 96., LIGHT, 0.8);
    }
    c.image("paperclip", [99., 21., 9., 21.]);
    let name = short(c, &at.name, 96.);
    c.center(&name, 26., 107., 96., at.color | 0xff000000, 0.75);
    c.center(
        &format!("{}, {}, {}", at.pos[0], at.pos[1], at.pos[2]),
        26.,
        117.,
        96.,
        INK,
        0.65,
    );
    let title = short(c, &at.name, 114.);
    c.center(&title, 155., 20., 114., at.color | 0xff000000, 1.);
    c.center(friendly(&at.dimension), 155., 31., 114., INK, 0.78);
    hr(c, 155., 39.);
    address(c, u, h, at);
    if saved {
        button(
            c,
            u,
            [83., 132., 19., 19.],
            "journal_pointing_finger_button",
            "Point me there",
            Action::Navigate,
            true,
        );
        if h.local_player().and_then(|player| player.game_mode(h)) == Some(GameMode::Creative)
            && let Some(index) = u.selected
        {
            c.center("Teleport here", 28., 155., 100., INK, 0.83);
            u.controls.push(Control { r: [28., 153., 100., 13.],
                action: Action::CreativeTeleport(index), enabled: true });
        }
        for (x, art, medium, tip) in [
            (176., "journal_compass_button", "minecraft:compass", "Find location"),
            (202., "journal_scroll_button", "minecraft:paper", "Copy to paper"),
            (228., "journal_map_button", "minecraft:map", "Copy to map"),
            (254., "returning_totem", crate::totems::RETURNING, "Teleport with Totem of Returning"),
        ] {
            let has = count(h, medium) > 0
                || (medium == crate::totems::RETURNING && count(h, crate::totems::RETURNING_WORN) > 0);
            if medium == crate::totems::RETURNING && !has { continue; }

            button(
                c,
                u,
                [x + 1., 131., 20., 20.],
                art,
                tip,
                Action::Copy(medium),
                has,
            );
        }
        button(
            c,
            u,
            [157.5, 151., 38., 16.],
            "journal_edit_button",
            "Edit",
            Action::Rename,
            true,
        );
        button(
            c,
            u,
            [202.5, 151., 16., 16.],
            "journal_trash_button",
            "Delete",
            Action::Delete,
            true,
        );
    }
    button(
        c,
        u,
        [228.5, 151., 38., 16.],
        "journal_back_button",
        "Back",
        Action::Back,
        true,
    );
}
fn body_scroll_active(ui: &Ui) -> bool {
    ui.offered.is_some() || (ui.tab == 1 && ui.selected.is_some())
}

fn thumb_height(track_height: f32, max: usize) -> f32 {
    (track_height * 10. / (10. + max as f32)).max(8.)
}

fn scrollbar(c: &mut Canvas, u: &mut Ui, r: [f32; 4], max: usize) {
    c.fill(r, 0xffab885b);
    c.fill([r[0] + 1., r[1] + 1., r[2] - 2., r[3] - 2.], 0xffc9a777);
    let off = if body_scroll_active(u) { u.body_scroll } else { u.scroll };
    let thumb = thumb_height(r[3], max);
    let top = r[1] + (r[3] - thumb) * off.min(max) as f32 / max as f32;
    c.fill([r[0], top, r[2], thumb], 0xff7f5d3b);
    c.fill([r[0]+1., top+1., r[2]-2., thumb-2.], 0xffe7c894);
    c.fill([r[0]+1., top+1., r[2]-2., 1.], 0xfff3dbab);
    u.controls.push(Control { r, action: Action::ScrollTrack(max), enabled: true });
}

fn research_arrow(c: &mut Canvas, u: &mut Ui, y: f32, direction: i32) {
    let r = [133., y, 9., 9.];
    c.fill(r, if inside(c.mouse, r) { 0xffe7c894 } else { 0xffc9a777 });
    for row in 0..3 {
        let dy = if direction < 0 { row } else { 2 - row };
        c.fill([137. - row as f32, y + 3. + dy as f32, 1. + 2. * row as f32, 1.], INK);
    }
    u.controls.push(Control { r, action: Action::Scroll(direction), enabled: true });
}

fn drag_to(u: &mut Ui, mouse_y: f32) {
    let Some(drag) = u.drag else { return };
    let travel = drag.track[3] - thumb_height(drag.track[3], drag.max);
    let fraction = ((mouse_y - drag.track[1] - drag.grab) / travel).clamp(0., 1.);
    let value = (fraction * drag.max as f32).round() as usize;
    if body_scroll_active(u) {
        u.body_scroll = value;
    } else {
        u.scroll = value;
    }
}
fn save_edit(u: &mut Ui) {
    let Some(edit) = u.edit.take() else { return };
    let name = u.input.trim().to_string();
    match edit {
        Edit::Rune(glyph) => {
            if !name.is_empty() {
                u.pending.push(Request::Rename { glyph, name });
            }
        }
        Edit::Record => {
            if !name.is_empty() {
                u.pending.push(Request::Record {
                    name,
                    color: Some(COLORS[u.color]),
                    photograph: crate::journal_photo::request(),
                });
            }
        }
        Edit::Rename(index) => {
            if !name.is_empty() {
                u.pending.push(Request::EditPlace {
                    index,
                    name,
                    color: COLORS[u.color],
                });
            }
        }
        Edit::Import => u.pending.push(Request::Import),
        Edit::Delete(_) => {}
    }
}
fn action(u: &mut Ui, a: Action, h: &dyn ClientHost) {
    u.sound = true;
    let editing = matches!(
        a,
        Action::Record | Action::Rename | Action::Rune(_) | Action::Search
    );
    if !matches!(a, Action::Scroll(_) | Action::ScrollTrack(_)) {
        u.drag = None;
    }
    match a {
        Action::Tab(n) => {
            u.sound = false;
            if u.tab != n {
                h.play_local_sound(&SoundPlay::ui("strangely_charming:item.journal_page"), 0);
            }
            u.tab = n;
            u.selected = None;

            u.scroll = 0;
            u.guide_scroll = 0;
            u.searching = false;
            u.edit = None;
        }
        Action::TourStart => {
            start_tour(u);
            u.controls.clear();
        }
        Action::TourStep(step) => {
            if let Some(tab) = u.tour.as_mut().and_then(|tour| tour.go_to(step)) {
                u.tab = tab;
                u.selected = None;
                u.scroll = 0;
            }
            u.controls.clear();
        }
        Action::TourFinish | Action::TourComplete => {
            if matches!(a, Action::TourComplete) {
                u.pending.push(Request::CompleteJournalTutorial);
            }
            finish_tour(u);
            u.controls.clear();
        }
        Action::TourContinue => {
            if let Some(tour) = u.tour.as_mut() {
                tour.confirm = false;
            }
            u.controls.clear();
        }
        Action::Entry(i) => {
            u.selected = Some(i);
        }
        Action::Feature(i) => {
            u.selected = Some(i);
            u.body_scroll = 0;
            u.searching = false;
        }
        Action::GuideLink(target) => {
            u.search.clear();
            u.searching = false;
            u.selected = Some(target);
            u.body_scroll = 0;
        }
        Action::Record => {
            u.edit = Some(Edit::Record);
            u.input.clear();
        }
        Action::Rename => {
            if let Some(i) = u.selected {
                u.input = u.data.locations[i].name.clone();
                u.color = COLORS
                    .iter()
                    .position(|v| *v == u.data.locations[i].color)
                    .unwrap_or(0);
                u.edit = Some(Edit::Rename(i));
            }
        }
        Action::Delete => {
            if let Some(i) = u.selected {
                u.edit = Some(Edit::Delete(i));
            }
        }
        Action::ConfirmDelete => {
            if let Some(Edit::Delete(index)) = u.edit.take() {
                u.pending.push(Request::Delete { index });
                u.selected = None;
            }
        }
        Action::Back | Action::GuideList => {
            u.selected = None;
            u.body_scroll = 0;
            if matches!(a, Action::GuideList) {
                u.search.clear();
                u.searching = false;
                u.guide_scroll = 0;
            }
        }
        Action::Search => u.searching = true,
        Action::Clear => {
            u.search.clear();
            u.guide_scroll = 0;
        }
        Action::Save => save_edit(u),
        Action::Cancel => u.edit = None,
        Action::Ink => u.color = (u.color + 1) % COLORS.len(),
        Action::Rune(g) => {
            u.input = u.data.names[g as usize].clone();
            u.edit = Some(Edit::Rune(g));
        }
        Action::Inscribe(glyph) => {
            u.pending.push(Request::Inscribe { glyph });
        }
        Action::Navigate => {
            if let Some(i) = u.selected {
                crate::navigation::start(u.data.locations[i].clone());
                u.pending.push(Request::Navigate { index: i });
                u.open = false;
                u.pending.push(Request::Close);
            }
        }
        Action::NavigateTrip(index, destination) => {
            if let Some(trip) = u.data.trips.get(index) {
                let mut at = if destination { trip.to.clone() } else { trip.from.clone() };
                if at.is_unknown() { return; }
                if at.name.is_empty() {
                    at.name = match (trip.death.is_some(), destination, trip.glyph, at.rune_arrival) {
                        (true, false, _, _) => "gravestone",
                        (true, true, _, _) => "respawn point",
                        (false, true, _, Some(kind)) => kind.label(),
                        (false, true, Some(_), _) => "rune destination",
                        (false, false, Some(_), _) => "rune circle",
                        _ => "portal",
                    }.to_owned();
                }
                crate::navigation::start(at);
                u.pending.push(Request::CancelNavigation);
                u.pending.push(Request::Close);
                u.open = false;
            }
        }
        Action::Copy(medium) => {
            if let Some(index) = u.selected {
                u.pending.push(Request::Copy {
                    index,
                    medium: medium.into(),
                });
            }
        }
        Action::Build | Action::Diagram => {
            let at = u.selected.and_then(|i| u.data.locations.get(i).cloned());
            if let Some(at) = at {
                u.pending.push(if matches!(a, Action::Build) {
                    Request::Build { at }
                } else {
                    Request::Diagram { at }
                });
            }
        }
        Action::BuildGrand => u.pending.push(Request::BuildGrand),
        Action::ScrollTrack(_) => {},
        Action::Scroll(delta) => {
            let forward = delta > 0;
            if u.offered.is_some() {
                u.body_scroll = if forward {
                    u.body_scroll + 1
                } else {
                    u.body_scroll.saturating_sub(1)
                };
            } else if u.tab == 1 {
                if let Some(i) = u.selected {
                    let all = guide(u, h);
                    let n = all.iter().position(|v| *v == i).unwrap_or(0) / 2 * 2;
                    let next = if forward { n + 2 } else { n.saturating_sub(2) };
                    if let Some(&i) = all.get(next) {
                        u.selected = Some(i);
                        u.body_scroll = 0;
                    }
                } else {
                    u.guide_scroll = if forward {
                        u.guide_scroll + 1
                    } else {
                        u.guide_scroll.saturating_sub(1)
                    };
                    u.guide_scroll = u.guide_scroll.min(guide(u, h).len().saturating_sub(1) / 18);
                }
            } else {
                u.scroll = if forward {
                    u.scroll + 1
                } else {
                    u.scroll.saturating_sub(1)
                };
                let max = match u.tab {
                    0 => u.data.locations.len().saturating_sub(10),
                    2 => u.data.trips.len().saturating_sub(1) / 12,
                    _ => (u.data.known.count_ones() as usize).saturating_sub(KNOWN_RUNE_ROWS),
                };
                u.scroll = u.scroll.min(max);
            }
        }
        Action::AbandonQuest => u.confirming_abandon = true,
        Action::ConfirmAbandon(yes) => {
            u.confirming_abandon = false;
            if yes && let Some(quest) = &u.data.quest {
                u.pending.push(Request::AbandonQuest { serial: quest.serial });
            }
        }
        Action::Quest(yes) => {
            if yes {
                if let Some((kind, nonce)) = u.offered.clone().zip(u.offer_nonce.clone())
                    .filter(|_| !u.accepting_quest)
                {
                    u.accepting_quest = true;
                    u.pending.push(Request::Accept { kind, nonce });
                }
            } else if u.offered_active {
                u.pending.push(Request::Close);
            } else {
                u.pending.push(Request::Reject { nonce: u.offer_nonce.clone() });
            }
        }
        Action::Restore(yes) => {
            u.restoring = false;
            u.pending.push(Request::Restore { yes });
        }
        Action::CreativeTeleport(index) => {
            u.pending.push(Request::CreativeTeleport { index });
            u.open = false;
            u.pending.push(Request::Close);
        }
    }
    if editing {
        u.cursor = if u.searching {
            u.search.len()
        } else {
            u.input.len()
        };
        u.select_all = false;
    }
}
pub fn click(h: &dyn ClientHost, e: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    if !is_ours(h) || e.button != 0 {
        return Flow::Continue;
    }
    let mut u = UI.lock().unwrap();
    let (x, y, s) = transform([e.screen.rect[2], e.screen.rect[3]], h.mod_screen() != Some(QUEST_SCREEN));
    let at = [(e.screen.mouse[0] - x) / s, (e.screen.mouse[1] - y) / s];
    // A modal owns all input; underlying page controls remain visually visible only.
    let control = u
        .controls
        .iter()
        .rev()
        .find(|c| c.enabled && inside(at, c.r))
        .cloned();
    if let Some(c) = control {
        if u.edit.is_some()
            && !matches!(
                c.action,
                Action::Save | Action::Cancel | Action::Ink | Action::ConfirmDelete
            )
        {
            return Flow::Cancel;
        }
        if let Action::ScrollTrack(max) = c.action {
            let off = if body_scroll_active(&u) { u.body_scroll } else { u.scroll };
            let thumb = thumb_height(c.r[3], max);
            let top = c.r[1] + (c.r[3] - thumb) * off.min(max) as f32 / max as f32;
            let relative = at[1] - top;
            let grab = if (0. ..=thumb).contains(&relative) { relative } else { thumb / 2. };
            u.drag = Some(ScrollDrag { track: c.r, max, grab });
            drag_to(&mut u, at[1]);
            return Flow::Cancel;
        }
        action(&mut u, c.action, h);
    }
    Flow::Cancel
}
pub fn drag(h: &dyn ClientHost, e: &ScreenMouseDraggedPreEvent<'_>) -> Flow {
    if !is_ours(h) || e.button != 0 { return Flow::Continue; }
    let mut ui = UI.lock().unwrap();
    if ui.drag.is_none() { return Flow::Continue; }
    let (_, y, scale) = transform([e.screen.rect[2], e.screen.rect[3]], h.mod_screen() != Some(QUEST_SCREEN));
    drag_to(&mut ui, (e.screen.mouse[1] - y) / scale);
    Flow::Cancel
}

pub fn release(e: &ScreenMouseButtonReleasedPreEvent<'_>) {
    if e.button == 0 {
        UI.lock().unwrap().drag = None;
    }
}

pub fn wheel(h: &dyn ClientHost, e: &ScreenMouseScrolledPreEvent<'_>) -> Flow {
    if !is_ours(h) {
        return Flow::Continue;
    }
    let mut u = UI.lock().unwrap();
    if h.mod_screen() == Some(TUTORIAL_SCREEN) || e.scroll[1] == 0. {
        return Flow::Cancel;
    }
    u.drag = None;
    if (u.offered.is_some() && !u.confirming_abandon
        || u.edit.is_none() && u.tab == 1 && u.selected.is_some()) && u.body_max > 0 {
        u.body_scroll=if e.scroll[1]<0.{(u.body_scroll+1).min(u.body_max)}else{u.body_scroll.saturating_sub(1)};
    } else if u.edit.is_none() && u.offered.is_none() {
        action(
            &mut u,
            Action::Scroll(if e.scroll[1] < 0. { 1 } else { -1 }),
            h,
        );
    }
    Flow::Cancel
}
fn prev(s: &str, i: usize) -> usize {
    s[..i.min(s.len())]
        .char_indices()
        .last()
        .map_or(0, |(i, _)| i)
}
fn next(s: &str, i: usize) -> usize {
    s[i.min(s.len())..]
        .chars()
        .next()
        .map_or(s.len(), |c| i + c.len_utf8())
}
pub fn character(h: &dyn ClientHost, e: &ScreenCharTypedPreEvent<'_>) -> Flow {
    if !is_ours(h) {
        return Flow::Continue;
    }
    let mut u = UI.lock().unwrap();
    if !e.c.is_control() && (u.searching || u.edit.is_some()) {
        let search = u.searching && u.edit.is_none();
        let mut text = if search {
            u.search.clone()
        } else {
            u.input.clone()
        };
        let limit = if search {
            64
        } else if matches!(u.edit, Some(Edit::Rune(_))) {
            32
        } else {
            48
        };
        if u.select_all {
            text.clear();
            u.cursor = 0;
            u.select_all = false;
        }
        if text.chars().count() < limit {
            let i = u.cursor.min(text.len());
            text.insert(i, e.c);
            u.cursor = i + e.c.len_utf8();
        }
        if search {
            u.search = text;
            u.guide_scroll = 0;
        } else {
            u.input = text;
        }
    }
    Flow::Cancel
}
pub fn key(h: &dyn ClientHost, e: &ScreenKeyPressedPreEvent<'_>) -> Flow {
    if !is_ours(h) {
        return Flow::Continue;
    }
    let mut u = UI.lock().unwrap();
    let key = e.key;
    if h.mod_screen() == Some(TUTORIAL_SCREEN) {
        if key == "key.keyboard.escape" && !e.repeat {
            if u.tour.as_mut().is_some_and(tutorial::Tour::escape) {
                finish_tour(&mut u);
            }
            u.controls.clear();
        }
        return Flow::Cancel;
    }
    if key == "key.keyboard.escape" && u.confirming_abandon {
        u.confirming_abandon = false;
        return Flow::Cancel;
    }
    if u.edit.is_some() || u.searching {
        if key == "key.keyboard.escape" {
            u.edit = None;
            u.searching = false;
            return Flow::Cancel;
        }
        if key == "key.keyboard.enter" {
            if u.edit.is_some() {
                save_edit(&mut u);
            } else {
                u.searching = false;
            }
            return Flow::Cancel;
        }
        let search = u.searching && u.edit.is_none();
        let mut s = if search {
            u.search.clone()
        } else {
            u.input.clone()
        };
        u.cursor = u.cursor.min(s.len());
        match key {
            "key.keyboard.a" if e.modifiers & 2 != 0 => {
                u.select_all = true;
            }
            "key.keyboard.left" => {
                u.cursor = prev(&s, u.cursor);
                u.select_all = false;
            }
            "key.keyboard.right" => {
                u.cursor = next(&s, u.cursor);
                u.select_all = false;
            }
            "key.keyboard.home" => {
                u.cursor = 0;
                u.select_all = false;
            }
            "key.keyboard.end" => {
                u.cursor = s.len();
                u.select_all = false;
            }
            "key.keyboard.backspace" | "key.keyboard.delete" => {
                if u.select_all {
                    s.clear();
                    u.cursor = 0;
                    u.select_all = false;
                } else if key == "key.keyboard.backspace" && u.cursor > 0 {
                    let i = prev(&s, u.cursor);
                    s.replace_range(i..u.cursor, "");
                    u.cursor = i;
                } else if key == "key.keyboard.delete" && u.cursor < s.len() {
                    let i = next(&s, u.cursor);
                    s.replace_range(u.cursor..i, "");
                }
            }
            _ => {}
        }
        if search {
            u.search = s;
            u.guide_scroll = 0;
        } else {
            u.input = s;
        }
        return Flow::Cancel;
    }
    if key == "key.keyboard.escape" {
        if u.restoring {
            u.pending.push(Request::Restore { yes: false });
            u.restoring = false;
        }
        if u.offered.is_some() {
            u.pending.push(Request::Close);
        }
        u.open = false;
    }
    Flow::Continue
}
pub fn hud(h: &dyn ClientHost, e: &mut RenderGuiPostEvent<'_>) {
    let u = UI.lock().unwrap();
    let d = &mut *e.draw;
    let [w, hh] = d.size();
    if h.hud_mode() == HudMode::AllVisible && h.mod_screen().is_none() {
        if let Some(at) = h
            .local_player()
            .and_then(|p| h.living(p.entity()))
            .and_then(|l| l.equipment(h, EquipmentSlot::MainHand))
            .filter(|s| s.item().id(h).owned_id() == "strangely_charming:location_paper")
            .and_then(|s| crate::journal_store::location(&s))
        {
            let mut c = Canvas {
                d: &mut *d,
                host: h,
                x: (w - 106.) / 2.,
                y: hh - 120.,
                s: 1.,
                mouse: [-1.; 2],
            };
            c.image("polaroid", [0., 0., 106., 104.]);
            let photo = c.rect([5., 5., 96., 74.]);
            crate::journal_photo::draw(c.d, &at.id, photo);
            c.center(
                &short(&c, &at.name, 96.),
                5.,
                82.,
                96.,
                at.color | 0xff000000,
                0.75,
            );
            c.center(
                &format!("{}, {}, {}", at.pos[0], at.pos[1], at.pos[2]),
                5.,
                92.,
                96.,
                INK,
                0.7,
            );
        }
    }
    if let Some((msg, t)) = &u.error {
        if t.elapsed().as_secs_f32() < 4. {
            crate::status_text::centered(d, msg, hh * 0.7, 1., 1.);
        }
    }
}
pub fn friendly(s: &str) -> &str {
    match s {
        "minecraft:overworld" => "Overworld",
        "minecraft:the_nether" => "Nether",
        "minecraft:the_end" => "The End",
        crate::LEVEL => "Outerlands",
        _ => s,
    }
}
pub fn tooltip(h: &dyn ClientHost, e: &mut ItemTooltipEvent<'_>) {
    let id = e.stack.item().id(h).owned_id();
    let mut u = UI.lock().unwrap();
    if h.local_player().is_some()
        && u.data.quest.as_ref().is_some_and(|q| q.ready && e.stack.project().is_some_and(|stack| crate::loremaster::matches_quest_scroll(h, &stack, q)))
    {
        let _ = e.lines.push(Text::literal("Quest complete! Sneak-right-click any Loremaster to claim it."), 0xff80da79);
    }
    // Generated capstones use the registered enchanting-font name on every surface.
    if !(id.starts_with("strangely_charming:runic_capstone_")
        || id.starts_with("strangely_charming:runestone_stone_"))
        && let Some(glyph) = p::glyph(&id).filter(|&glyph| p::learned(&u.data, glyph))
        && let Some(color) = e.lines.color(0)
    {
        let label = if id.contains("amethyst") { "Runic Amethyst" } else { "Inscribed Rune" };
        let _ = e.lines.set(0, Text::literal(format!("{label} ({})", u.data.names[usize::from(glyph)])), color);
    }
    if id == "strangely_charming:strangely_charming_journal" {
        u.hold = None;
        return;
    }
    let has_journal = count(h, "strangely_charming:strangely_charming_journal") > 0;
    if id == "strangely_charming:rune_dust" && !has_journal {
        u.hold = None;
        let _ = e.lines.push(Text::literal("Craft a Strangely Charming Journal."), LIGHT);
        let _ = e.lines.push(Text::literal("Book and Quill + Compass"), LIGHT);
        return;
    }
    if let Some(i) = crate::journal_guide::page_for(&id) {
        if !has_journal {
            u.hold = None;
            if id.starts_with("strangely_charming:") {
                let _ = e.lines.push(Text::literal(
                    "Craft a strangely charming journal to learn more about this.",
                ), LIGHT);
            }
            return;
        }
        let key = if cfg!(target_os = "macos") { "left.win" } else { "left.control" };
        let label = if cfg!(target_os = "macos") { "L-Cmd" } else { "L-Ctrl" };
        let _ = e.lines.push(Text::literal(format!("Hold {label} for Description")), LIGHT);
        let held = h.is_key_down(&format!("key.keyboard.{key}"));
        if held {
            let now = Instant::now();
            if u.hold.as_ref().is_none_or(|(held_id, _, last)| {
                held_id != &id || now.duration_since(*last).as_millis() > 250
            }) {
                u.hold = Some((id, now, now));
            }
            let (_, start, last) = u.hold.as_mut().unwrap();
            *last = now;
            let progress = (now.duration_since(*start).as_millis() / 75).min(6) as usize;
            let bar = format!("[{}{}]", "=".repeat(progress), "-".repeat(6 - progress));
            let _ = e.lines.push(Text::literal(bar), LIGHT);
            if progress == 6 {
                u.tab = 1;
                u.selected = Some(i);
                u.body_scroll = 0;
                u.search.clear();
                u.searching = false;
                u.edit = None;
                u.description_jump = true;
            }
        } else {
            u.hold = None;
        }
    } else {
        u.hold = None;
    }

}
pub fn overlay(h: &dyn ClientHost, e: &mut SubmitCustomGeometryEvent<'_>) {
    crate::journal_inscription::overlay(h, e);
}
pub fn import_prompt() {
    let mut u = UI.lock().unwrap();
    u.edit = Some(Edit::Import);
    u.open = true;
}
pub fn queue(r: Request) {
    UI.lock().unwrap().pending.push(r);
}

pub fn resume_world(){UI.lock().unwrap().resume=true;}
pub fn take_resume()->bool{std::mem::take(&mut UI.lock().unwrap().resume)}

pub fn cancel_world_action() -> bool {
    crate::frame_builder::cancel_preview() || crate::navigation::cancel()
}

pub fn quest_hud(h: &dyn ClientHost, e: &mut RenderGuiPostEvent<'_>) {
    if h.hud_mode() != HudMode::AllVisible || !h.playing() { return; }
    let Some(player) = h.local_player() else { return };
    let ui = UI.lock().unwrap();
    let Some(quest) = ui.data.quest.as_ref() else { return };
    if !player.inventory_slots(h).is_some_and(|slots| {
        slots.iter().any(|(slot, stack)| *slot < 9
            && crate::loremaster::matches_quest_scroll(h, stack, quest))
    }) { return; }
    let rows = crate::loremaster::progress_rows(quest);
    let [width, height] = e.draw.size();
    let mut y = (height - 35. - rows.len() as f32 * 10.) as i32;
    for (name, have, needed) in rows {
        let line = format!("{name} {have}/{needed}");
        let x = (width - 8. - e.draw.text_width(&line)).max(8.) as i32;
        let color = if have == needed { 0xffa2dd8e } else { 0xfff0dde9 };
        e.draw.text(&line, [x as f32, y as f32], color, true);
        y += 10;
    }
}

pub fn wrap_tooltip(h: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
    if !event.stack.item().id(h).owned_id().starts_with("strangely_charming:") { return; }
    let mut wrapped = Vec::with_capacity(event.lines.len());
    if event.lines.iter().any(|line| line.is_err()) { return }
    for (line, color) in event.lines.iter().flatten() {
        let TextContent::Literal(value) = &line.content else {
            wrapped.push((line, color));
            continue;
        };
        if !line.children.is_empty() || value.chars().count() <= 18 {
            wrapped.push((line, color));
            continue;
        }
        for paragraph in value.split('\n') {
            let words = paragraph.split_whitespace();
            let mut row = String::new();
            for word in words {
                if !row.is_empty() && (row.chars().count() >= 15
                    || row.chars().count() + word.chars().count() + 1 > 18)
                {
                    let mut part = line.clone();
                    part.content = TextContent::Literal(std::mem::take(&mut row));
                    wrapped.push((part, color));
                }
                if !row.is_empty() { row.push(' '); }
                row.push_str(word);
            }
            let mut part = line.clone();
            part.content = TextContent::Literal(row);
            wrapped.push((part, color));
        }
    }
    event.lines.clear();
    for (text, color) in wrapped { let _ = event.lines.push(text, color); }
}

use crate::dev_compat::{OwnedResourceId as _, OwnedInventory as _, OwnedEquipment as _};

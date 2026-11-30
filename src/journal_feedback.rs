use mod_api::{client::hud_layout::PoseOp, text::TextStyle};

use mod_api::*;

use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Feedback {
    runes: VecDeque<Vec<u8>>,
    started: Option<Instant>,
    arrival: Option<(String, Instant)>,
}

static FEEDBACK: Mutex<Feedback> = Mutex::new(Feedback {
    runes: VecDeque::new(),
    started: None,
    arrival: None,
});

pub fn learned(glyphs: Vec<u8>) {
    if (1..=2).contains(&glyphs.len()) && glyphs.iter().all(|&rune| rune < 26) {
        FEEDBACK.lock().unwrap().runes.push_back(glyphs);
    }
}

pub fn arrived(message: String) {
    FEEDBACK.lock().unwrap().arrival = Some((message, Instant::now()));
}

pub fn reset() {
    *FEEDBACK.lock().unwrap() = Feedback::default();
}

pub fn glyph_text(glyphs: &[u8]) -> Text {
    let line = glyphs
        .iter()
        .filter(|&&glyph| glyph < 26)
        .map(|&glyph| char::from(b'A' + glyph).to_string())
        .collect::<Vec<_>>()
        .join("  ");
    let mut style = TextStyle::default();
    style.font = Some("minecraft:alt".into());
    Text::literal(line).with_style(style)
}

pub fn glyphs(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    glyphs: &[u8],
    x: f32,
    y: f32,
    size: f32,
    opacity: f32,
) {
    let alpha = ((opacity * 255.).round() as u32) << 24;
    if alpha == 0 {
        return;
    }
    let text = glyph_text(glyphs);
    let scale = size / 10.;
    let x = x - host.text_width(&text) as f32 * scale * 0.5;
    let _ = draw.draw_gui(&mut |canvas| {
        canvas.scope(
            &[PoseOp::Translate(x, y), PoseOp::Scale(scale, scale)],
            None,
            &mut |canvas| canvas.text(&text, [0., 0.], alpha | 0xf3d7ff, true),
        )
    });
}

pub fn tick(host: &mut dyn ClientHost) {
    if host.clock().is_none() {
        reset();
        return;
    }
    if !host.playing() {
        return;
    }
    let mut state = FEEDBACK.lock().unwrap();
    if state
        .started
        .is_some_and(|when| when.elapsed() >= Duration::from_millis(2430))
    {
        state.runes.pop_front();
        state.started = None;
    }
    if state.started.is_none() && !state.runes.is_empty() {
        state.started = Some(Instant::now());
        let sound = SoundPlay::ui("strangely_charming:quest.complete").with_volume(0.65);
        let _ = host.play_local_sound(&sound, 0);
    }
}

pub fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    if host.hud_mode() != HudMode::AllVisible || !host.playing() || host.mod_screen().is_some() {
        return;
    }
    let state = FEEDBACK.lock().unwrap();
    let [width, height] = draw.size();
    if let (Some(runes), Some(when)) = (state.runes.front(), state.started) {
        let opacity = ((2.43 - when.elapsed().as_secs_f32()) / 0.43).clamp(0., 1.);
        let y = height * 0.40;
        let size = (height * 0.22).clamp(31., 66.);
        crate::status_text::centered(draw, "You Learned", y - 23., 2.65, opacity);
        glyphs(host, draw, runes, width / 2., y, size, opacity);
    }
    if let Some((message, when)) = &state.arrival {
        let opacity = ((5.45 - when.elapsed().as_secs_f32()) / 0.45).clamp(0., 1.);
        crate::status_text::centered(draw, message, height * 0.76 - 14., 1., opacity);
    }
}

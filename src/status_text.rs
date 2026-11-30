//! Shared style and lifetime for Strangely Charming's HUD notices.
use mod_api::*;
use std::{sync::Mutex, time::Instant};

static NOTICE: Mutex<Option<(String, Instant)>> = Mutex::new(None);

pub fn receive(message: String) {
    *NOTICE.lock().unwrap() = Some((message, Instant::now()));
}

pub fn clear() {
    *NOTICE.lock().unwrap() = None;
}

pub fn notice(draw: &mut dyn DrawContext, y: f32) {
    let notice = NOTICE.lock().unwrap();
    if let Some((text, at)) = notice.as_ref() {
        let opacity = ((4. - at.elapsed().as_secs_f32()) * 2.).clamp(0., 1.);
        let y = if text == crate::experimentation::NEED_BREAKER { 12. } else { y };
        centered(draw, text, y, 1., opacity);
    }
}

pub fn centered(draw: &mut dyn DrawContext, text: &str, y: f32, scale: f32, opacity: f32) {
    centered_with_color(draw, text, y, scale, opacity, None);
}

pub fn centered_with_color(
    draw: &mut dyn DrawContext, text: &str, y: f32, scale: f32, opacity: f32, inlay: Option<u32>,
) {
    let alpha = ((opacity * 255.).round() as u32) << 24;
    let width = draw.text_width(text);
    if width <= 0. || alpha == 0 {
        return;
    }
    let viewport = draw.size()[0];
    let scale = scale.min((viewport - 8.).max(1.) / width);
    let x = ((viewport - width * scale) / 2.).floor() / scale;
    let y = y / scale;
    draw.text_scaled(text, [(x.round() + 1.) * scale, (y.round() + 1.) * scale],
        scale, alpha | 0x26232b, false);
    let mut position = x;
    let gradient = |t: f32| {
        let channel = |first: f32, last: f32| (first + (last - first) * t).round() as u32;
        if let Some(rgb) = inlay {
            let blend = |shift: u32| {
                let base = ((rgb >> shift) & 255) as f32;
                channel(base + (255. - base) * 0.4, base * 0.78) << shift
            };
            return blend(16) | blend(8) | blend(0);
        }
        (channel(250., 159.) << 16) | (channel(91., 76.) << 8) | channel(222., 221.)
    };
    let mut utf8 = [0; 4];
    for glyph in text.chars() {
        let glyph = glyph.encode_utf8(&mut utf8);
        let advance = draw.text_width(glyph);
        let offset = ((position - x + advance * 0.5) / width).clamp(0., 1.);
        draw.text_scaled(glyph, [position.round() * scale, y.round() * scale],
            scale, alpha | gradient(offset), false);
        position += advance;
    }
}

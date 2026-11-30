//! Looking up a rune or any interior portal cell shares bounded destination records.
use crate::progression::{self as p, Place};
use mod_api::*;
use mod_serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{LazyLock, Mutex},
    time::Instant,
};
#[derive(Clone, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub struct Hint {
    pub cells: Vec<[i32; 3]>,
    pub dimension: String,
    pub glyph: Option<u8>,
    pub known: bool,
    #[serde(default)]
    pub natural_inlay: bool,
    #[serde(default)]
    pub projected: bool,
    pub title: String,
    pub biome: String,
    pub to: Option<Place>,
    #[serde(default)]
    pub grave_created: Option<u64>,
    #[serde(default)]
    pub caption: String,
}
#[derive(Default)]
struct View {
    capstone_attempted: bool,
    cache: BTreeMap<(String, [i32; 3]), Hint>,
    active: Option<Hint>,
    last: Option<Instant>,
    fade: Option<Instant>,
    requested: Option<(String, [i32; 3])>,
    repeat_after: Option<Instant>,
}
static VIEW: LazyLock<Mutex<View>> = LazyLock::new(|| Mutex::new(View::default()));
pub fn sync_attempt(capstone_attempted: bool) {
    VIEW.lock().unwrap().capstone_attempted = capstone_attempted;
}
pub fn invalidate() {
    let mut v = VIEW.lock().unwrap();
    v.cache.clear();
    v.requested = None;
}
pub fn receive(hint: Hint) {
    let mut v = VIEW.lock().unwrap();
    if v.cache.len() > 1024 {
        v.cache.clear();
    }
    for &pos in &hint.cells {
        v.cache.insert((hint.dimension.clone(), pos), hint.clone());
    }
    v.active = Some(hint);
    v.last = Some(Instant::now());
    v.fade = Some(Instant::now());
}
pub fn update_caption(caption: crate::capstone_label::Caption) {
    let mut v = VIEW.lock().unwrap();
    let key = (caption.dimension, caption.pos);
    if let Some(hint) = v.cache.get_mut(&key)
        && hint.glyph == Some(caption.glyph)
    {
        hint.caption = caption.text.clone();
    }
    if let Some(hint) = v.active.as_mut()
        && hint.dimension == key.0 && hint.cells.contains(&key.1) && hint.glyph == Some(caption.glyph)
    {
        hint.caption = caption.text;
    }
}

fn reachable(h: &dyn ServerHost, player: PlayerRef, at: [i32; 3]) -> bool {
    player.entity().position(h).is_some_and(|here| {
        (here[0] - at[0] as f64).powi(2)
            + (here[1] + 1.62 - at[1] as f64).powi(2)
            + (here[2] - at[2] as f64).powi(2)
            <= 36.
    })
}

pub fn known_cap(h: &dyn ServerHost, player: PlayerRef, at: [i32; 3]) -> Option<(LevelRef, u8)> {
    if !reachable(h, player, at) || player.game_mode(h) == Some(GameMode::Spectator) {
        return None;
    }
    let level = player.level(h)?;
    let glyph = crate::experimentation::circle_glyph(&level.block(h, at)?.id(h).owned_id())?;
    p::learned(&p::read(h, player)?, glyph).then_some((level, glyph))
}

pub fn inspect(h: &dyn ServerHost, p: PlayerRef, at: [i32; 3]) -> Option<Hint> {
    let l = p.level(h)?;
    if !reachable(h, p, at) {
        return None;
    }
    let id = l.block(h, at)?.id(h).owned_id();
    if crate::graves::MODELS.contains(&id.as_str()) {
        let (name, created) = crate::graves::details(h, l, at)?;
        return Some(Hint {
            cells: vec![at], dimension: l.dimension_id().into(), glyph: None,
            known: true, natural_inlay: false, projected: false, title: format!("{name}'s grave"),
            biome: crate::graves::utc_stamp(created), to: None, grave_created: Some(created),
            caption: String::new(),
        });
    }
    let data = p::read(h, p)?;
    let (glyph, known, title, cells, to, projected) = if let Some(g) = p::glyph(&id) {
        let known = p::learned(&data, g);
        let (to, projected) = if known && crate::experimentation::circle_glyph(&id).is_some() {
            if let Some(bound) = crate::destinations::existing(h, l.dimension_id(), at, g) {
                (Some(bound), false)
            } else {
                let to = crate::experimentation::preview(h, p, at, g);
                let approximate = to.as_ref().is_some_and(|place| place.name.is_empty());
                (to, approximate)
            }
        } else {
            (None, false)
        };
        (Some(g), known, String::new(), vec![at], to, projected)
    } else if id == "strangely_charming:runic_gateway" {
        let (cells, target, known, grand) = crate::gateway::view(h, p, at)?;
        let title = if grand {
            "Portal to the Outerlands"
        } else if known {
            "Runic gateway"
        } else {
            "???"
        };
        (None, known, title.into(), cells, (known && !grand).then_some(target), false)
    } else {
        return None;
    };
    let biome = to
        .as_ref()
        .and_then(|to| {
            if to.dimension == crate::LEVEL {
                let seed = h.level(crate::LEVEL)?.seed(h)?;
                Some(
                    crate::regions::LABELS[crate::regions::at(seed, to.pos[0], to.pos[2]) as usize]
                        .into(),
                )
            } else {
                h.level(&to.dimension)?
                    .biome_at(h, [to.pos[0], 64, to.pos[2]])
                    .map(|id| {
                        id.split(':')
                            .last()
                            .unwrap_or("")
                            .split('_')
                            .map(|s| {
                                let mut c = s.chars();
                                match c.next() {
                                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                                    None => String::new(),
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
            }
        })
        .unwrap_or_default();
    let caption = crate::experimentation::circle_glyph(&id)
        .and_then(|g| crate::destinations::label(h, l.dimension_id(), at, g)).unwrap_or_default();
    Some(Hint {
        caption,
        cells,
        dimension: l.dimension_id().into(),
        glyph,
        known,
        natural_inlay: crate::experimentation::circle_glyph(&id).is_some(),
        projected,
        title,
        biome,
        to,
        grave_created: None,
    })
}
pub fn tick(h: &mut dyn ClientHost) {
    let mut v = VIEW.lock().unwrap();
    if h.clock().is_none() {
        *v = View::default();
        return;
    }
    let target = crate::portal_visuals::aim(h).or_else(|| {
        h.crosshair_target().and_then(|t| {
            if let CrosshairTarget::Block { pos, .. } = t {
                Some([pos.x, pos.y, pos.z])
            } else {
                None
            }
        })
    });
    let Some(at) = target.filter(|&at| {
        h.level(h.dimension())
            .and_then(|l| l.block(h, at))
            .is_some_and(|b| {
                let id = b.id(h).owned_id();
                p::glyph(&id).is_some() || id == "strangely_charming:runic_gateway"
                    || crate::graves::MODELS.contains(&id.as_str())
            })
    }) else {
        v.requested = None;
        return;
    };
    let key = (h.dimension().to_string(), at);
    if let Some(g) = h
        .level(h.dimension())
        .and_then(|l| l.block(h, at))
        .and_then(|b| p::glyph(&b.id(h).owned_id()))
    {
        if v.cache.get(&key).is_some_and(|hint| hint.glyph != Some(g)) {
            v.cache.remove(&key);
            v.requested = None;
        }
    }
    let grave = h.level(h.dimension()).is_some_and(|l| l.block(h, at).is_some_and(|b| crate::graves::MODELS.contains(&b.id(h).owned_id().as_str())));
    if v.cache.get(&key).is_some_and(|hint| grave != hint.grave_created.is_some()) {
        v.cache.remove(&key);
        v.requested = None;
    }
    if v.cache.get(&key).is_some_and(|hint| hint.projected)
        && v.repeat_after.is_none_or(|time| time.elapsed().as_secs() >= 3)
    {
        v.requested = None;
        v.repeat_after = Some(Instant::now());
    }
    if let Some(hint) = v.cache.get(&key).cloned() {
        let same = v.active.as_ref().is_some_and(|a| a.cells == hint.cells);
        v.active = Some(hint);
        v.last = Some(Instant::now());
        if !same {
            v.fade = Some(Instant::now());
        }
        if !v.active.as_ref().is_some_and(|hint| hint.projected) || v.requested.is_some() {
            return;
        }
    }
    if v.requested.as_ref() != Some(&key) {
        v.requested = Some(key);
        drop(v);
        p::request(h, p::Request::Inspect { pos: at });
    }
}
pub fn draw(h: &dyn ClientHost, e: &mut RenderGuiPostEvent<'_>) {
    if h.hud_mode() != HudMode::AllVisible || !h.playing() {
        return;
    }
    let v = VIEW.lock().unwrap();
    let (Some(hint), Some(last), Some(fade)) = (&v.active, v.last, v.fade) else {
        return;
    };
    let fadeout = (1. - (last.elapsed().as_secs_f32() - 0.08) / 0.4).clamp(0., 1.);
    let fadein = (fade.elapsed().as_secs_f32() / 0.2).clamp(0., 1.);
    let a = (fadeout * fadein * 255.) as u32;
    if a == 0 {
        return;
    }
    let title = if let Some(g) = hint.glyph {
        if hint.known {
            crate::journal::rune_name(g)
        } else {
            "???".into()
        }
    } else {
        hint.title.clone()
    };
    let y = e.draw.size()[1] * 0.64;
    let opacity = a as f32 / 255.;
    let draw = &mut *e.draw;
    // Matches the generated inlays on natural rune caps.
    const INLAYS: [u32; 26] = [
        0xed5a5a, 0x5a85ed, 0xb0ed5a, 0xed5adb, 0x5aedd5, 0xedaa5a, 0x7f5aed,
        0x60ed5a, 0xed5a8b, 0x5ab6ed, 0xe1ed5a, 0xce5aed, 0x5aeda3, 0xed795a,
        0x5a67ed, 0x92ed5a, 0xed5abc, 0x5ae7ed, 0xedc85a, 0x9d5aed, 0x5aed72,
        0xed5a6d, 0x5a98ed, 0xc3ed5a, 0xed5aed, 0x5aedc2,
    ];
    let inlay = hint.glyph.filter(|_| hint.known && hint.natural_inlay).and_then(|g| INLAYS.get(g as usize)).copied();
    let draw_line = |draw: &mut dyn DrawContext, line: &str, y, scale| {
        crate::status_text::centered_with_color(draw, line, y, scale, opacity, inlay);
    };
    if let Some((rune, to)) = hint.glyph.zip(hint.to.as_ref()).filter(|_| hint.known && hint.natural_inlay) {
        let [width, height] = draw.size();
        let y = (height - 99.).max(height * 0.52);
        crate::journal_feedback::glyphs(h, draw, &[rune], width * 0.5, y, 20., opacity);
        draw_line(draw, &title.to_uppercase(), y + 21., 1.1);
        if !hint.caption.is_empty() {
            let suffix = if hint.caption.ends_with(['.', '!', '?']) { "" } else { "." };
            draw_line(draw, &format!("Sends you to {}{suffix}", hint.caption), y + 34., 1.);
        } else if let Some(pos) = h.local_player().and_then(|p| p.entity().position(h)) {
            let dx = f64::from(to.pos[0]) + 0.5 - pos[0];
            let dz = f64::from(to.pos[2]) + 0.5 - pos[2];
            let far = if dx.hypot(dz) > 1000. { "far " } else { "" };
            let direction = crate::rune_routes::direction(dx, dz);
            let line = if far.is_empty() { format!("Sends you to the {direction}.") }
                       else { format!("Sends you far {direction}.") };
            draw_line(draw, &line, y + 34., 1.);
        }
        let around = if hint.projected { "around " } else { "" };
        draw_line(draw, &format!("Destination: {around}X {} · Z {}", to.pos[0], to.pos[2]), y + 47., 1.);
        return;
    }
    draw_line(draw, &title, y, 1.15);
    if !hint.known && hint.natural_inlay && !v.capstone_attempted && crate::config::pearl_research_enabled() {
        draw_line(draw, "I wonder what would happen if I threw an ender pearl at it", y + 17., 0.9);
    }
    if hint.known {
        draw_line(draw, &hint.biome, y + 17., 1.);
        if let Some(created) = hint.grave_created {
            let left = crate::graves::protection(created);
            let line = if left == 0 {
                "Open to anyone".into()
            } else {
                format!("Protected for {:02}:{:02}:{:02}", left / 3600, left / 60 % 60, left % 60)
            };
            draw_line(draw, &line, y + 29., 1.);
        }
        if let Some(to) = &hint.to {
            let coords = format!("X {} · Z {}", to.pos[0], to.pos[2]);
            draw_line(draw, &coords, y + 29., 1.);
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _};

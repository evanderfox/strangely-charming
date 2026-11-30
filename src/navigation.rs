use crate::progression::{GraveWaypoint, Place, Request};
use mod_api::*;
use std::sync::Mutex;

enum Target {
    Journal(Place),
    Grave(GraveWaypoint),
}

#[derive(Default)]
struct Navigation {
    active: Option<Target>,
    pending_grave: Option<GraveWaypoint>,
    latest_grave: Option<String>,
}

static NAVIGATION: Mutex<Navigation> = Mutex::new(Navigation {
    active: None,
    pending_grave: None,
    latest_grave: None,
});

pub fn start(at: Place) {
    NAVIGATION.lock().unwrap().active = Some(Target::Journal(at));
}

pub fn sync_grave(grave: Option<&GraveWaypoint>) {
    let mut state = NAVIGATION.lock().unwrap();
    let token = grave.map(|grave| grave.token.as_str());
    if state.latest_grave.as_deref() == token {
        return;
    }
    state.latest_grave = token.map(str::to_owned);
    state.pending_grave = grave.cloned();
    if matches!(state.active, Some(Target::Grave(_))) {
        state.active = None;
    }
}

pub fn reset() {
    *NAVIGATION.lock().unwrap() = Navigation::default();
}

pub fn cancel() -> bool {
    let active = NAVIGATION.lock().unwrap().active.take().is_some();
    if active {
        crate::journal::queue(Request::CancelNavigation);
    }
    active
}

fn place(target: &Target) -> &Place {
    match target {
        Target::Journal(at) => at,
        Target::Grave(grave) => &grave.at,
    }
}

fn offset(host: &dyn ClientHost, at: &Place) -> Option<[f64; 3]> {
    if host.dimension() != at.dimension {
        return None;
    }
    let pos = host.local_player()?.entity().position(host)?;
    Some([
        f64::from(at.pos[0]) + 0.5 - pos[0],
        f64::from(at.pos[1]) - pos[1],
        f64::from(at.pos[2]) + 0.5 - pos[2],
    ])
}

pub fn tick(host: &mut dyn ClientHost) {
    if !host.playing() || host.mod_screen().is_some() {
        return;
    }
    let arrived = {
        let mut state = NAVIGATION.lock().unwrap();
        if state.pending_grave.as_ref().is_some_and(|grave| offset(host, &grave.at).is_some()) {
            state.active = state.pending_grave.take().map(Target::Grave);
        }
        state.active.as_ref()
            .and_then(|target| offset(host, place(target)))
            .is_some_and(|[dx, dy, dz]| dx.hypot(dz) < 1. && dy.abs() <= 1.25)
    };
    if arrived && cancel() {
        let _ = host.play_local_sound(&SoundPlay::ui("strangely_charming:quest.complete_task"), 0);
    }
}

fn heading_color(error: f32) -> u32 {
    let red = ((error / 45.).clamp(0., 1.) * 255.).round() as u32;
    let green = (((90. - error) / 45.).clamp(0., 1.) * 255.).round() as u32;
    0xff000000 | red << 16 | green << 8
}

fn vertical_hint(horizontal: f64, dy: f64) -> Option<&'static str> {
    (horizontal <= 8. && dy.abs() > 5.).then_some(if dy > 0. { "above you" } else { "below you" })
}

pub fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    if host.hud_mode() != HudMode::AllVisible || !host.playing() || host.mod_screen().is_some() {
        return;
    }
    let state = NAVIGATION.lock().unwrap();
    let Some(target) = &state.active else { return };
    let at = place(target);
    let title = if matches!(target, Target::Grave(_)) {
        "gravestone"
    } else if at.name.is_empty() {
        "saved location"
    } else {
        &at.name
    };
    let mut color = 0xffe5ba62;
    let mut direction = None;
    let label = if host.dimension() == at.dimension {
        if let (Some([dx, dy, dz]), Some(camera)) = (offset(host, at), host.camera()) {
            let horizontal = dx.hypot(dz);
            let angle = if horizontal < 0.5 {
                if dy >= 0. { 0. } else { 180. }
            } else {
                ((-dx).atan2(dz).to_degrees() as f32 - camera.yaw + 180.).rem_euclid(360.) - 180.
            };
            color = heading_color(if horizontal < 0.5 { 0. } else { angle.abs() });
            direction = Some((angle.to_radians(), horizontal.hypot(dy).round() as u32,
                vertical_hint(horizontal, dy)));
        }
        format!("Navigating to {title}")
    } else {
        format!(
            "Navigating to {title} ({})",
            crate::journal::friendly(&at.dimension)
        )
    };
    let center = draw.size()[0] / 2.;
    let width = draw.text_width(&label);
    let scale = (2. * (center - 4.) / width.max(1.)).clamp(0.1, 1.);
    draw.text_scaled(
        &label,
        [center - width * scale / 2., 19.],
        scale,
        color,
        true,
    );
    if let Some((angle, distance, vertical)) = direction {
        let label = format!("{distance}");
        let x = center - draw.text_width(&label) * 0.5 - 3.;
        let (sin, cos) = angle.sin_cos();
        let shape = |x, y| {
            [[0., -7.], [-4., 4.], [0., 2.], [4., 4.]]
                .map(|[a, b]| [x + a * cos - b * sin, y + a * sin + b * cos])
        };
        draw.quad(shape(x + 1., 39.), 0xff26232b);
        draw.quad(shape(x, 38.), color);
        draw.text(&label, [x + 9., 34.], color, true);
        if let Some(hint) = vertical {
            draw.text(hint, [x - 10. - draw.text_width(hint), 34.], color, true);
        }
    }
    let cancel = "Press Esc to cancel";
    draw.text(
        cancel,
        [center - draw.text_width(cancel) / 2., 50.],
        0xffe4d5e7,
        true,
    );
}

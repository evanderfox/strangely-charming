//! The local sound inspector reads the mixer's resolved sample paths.
use mod_api::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(false);
static TRACKS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn update(mut tracks: Vec<String>) {
    tracks.sort_unstable();
    tracks.dedup();
    *TRACKS.lock().unwrap() = tracks;
}

fn channel() -> PayloadId {
    PayloadId("strangely_charming:ambient_sound_hud".into())
}

pub fn register(r: &mut dyn Registrar) {
    r.payload_handlers().registrar("1").optional()
        .play_to_client(channel(), Some(std::sync::Arc::new(Toggle)));
}

pub fn toggle(h: &mut dyn ServerHost, player: PlayerRef) {
    let _ = player.send_payload(h, &channel(), PayloadBytes(Vec::new()));
}

struct Toggle;
impl IPayloadHandler for Toggle {
    fn handle(
        &self, bytes: PayloadBytes, context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if bytes.0.is_empty() && context.client_host().is_ok() {
            ENABLED.fetch_xor(true, Ordering::Relaxed);
            TRACKS.lock().unwrap().clear();
        }
        Ok(())
    }
}

pub fn draw(h: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
    if !enabled() || h.clock().is_none() {
        return;
    }
    let b = &mut *event.draw;
    let tracks = TRACKS.lock().unwrap();
    b.text("Ambient audio", [6., 6.], 0xffffdf85, true);
    if tracks.is_empty() {
        b.text("No ambient tracks playing", [6., 18.], 0xffe2e2e2, true);
    } else {
        for (index, path) in tracks.iter().enumerate().take(12) {
            b.text(path, [6., 18. + index as f32 * 10.], 0xfff4f4f4, true);
        }
    }
}

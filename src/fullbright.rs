use mod_api::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const MOD_ID: &str = "strangely_charming";
static DOWN: AtomicBool = AtomicBool::new(false);
static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn register(r: &mut dyn Registrar) {
    r.register_key_mapping(KeyRegistration::new("fullbright", "key.keyboard.g")
        .label("key.strangely_charming.fullbright"));
}

pub fn tick(h: &dyn ClientHost) {
    let down = h.playing() && h.mod_key_mapping(MOD_ID, "fullbright").and_then(|key| key.is_down(h)).unwrap_or(false);
    if down && !DOWN.swap(down, Relaxed) {
        ENABLED.fetch_xor(true, Relaxed);
    } else if !down {
        DOWN.store(false, Relaxed);
    }
}

pub fn enabled() -> bool {
    ENABLED.load(Relaxed)
}

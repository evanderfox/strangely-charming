//! Suppress only the short recipe-unlock burst caused by using our emerald.
use mod_api::*;
use std::sync::atomic::{AtomicU64, Ordering};
static UNTIL: AtomicU64 = AtomicU64::new(0);
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |v| v.as_millis() as u64)
}
pub fn arm() {
    UNTIL.store(now() + 3000, Ordering::Relaxed);
}
pub fn toast(e: &ToastAddEvent<'_>) -> Flow {
    if e.kind == ToastKind::Recipe && now() < UNTIL.load(Ordering::Relaxed) {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

//! Typed chunk attachments retain the identifiers and payloads used by RC27.
use mod_api::*;
use std::sync::OnceLock;

#[derive(Clone, Default)]
pub struct Removed {
    pub tick: i64,
    pub entries: Compound,
}

pub static PLACED: OnceLock<AttachmentKey<Compound>> = OnceLock::new();
pub static RECENT: OnceLock<AttachmentKey<Removed>> = OnceLock::new();

pub fn register(registry: &mut dyn Registrar) {
    PLACED.get_or_init(|| registry.register_attachment_type(
        AttachmentDescriptor::new("strangely_charming:placed_block_cosmetics", Compound::new)
            .serialize(AttachmentCodec {
                encode: |value| Ok(value.clone()),
                decode: |tag| Ok(tag.clone()),
            }),
    ).expect("register placed Writing Desk cosmetics"));
    RECENT.get_or_init(|| registry.register_attachment_type(
        AttachmentDescriptor::new("strangely_charming:removed_block_cosmetics", Removed::default),
    ).expect("register removed Writing Desk cosmetics"));
}

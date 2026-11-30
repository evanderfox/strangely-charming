fn remember_rendering_tnt(key: u64) -> u64 {
    strangely_charming::mechanics::mark_tnt_render_id(key as u32);
    key
}

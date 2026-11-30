mod build;
pub(crate) mod gallery;
mod layout;
mod trial;

pub(crate) use trial::{
    allowed, can_break, challenge_cleared, contains_ruin, disconnected, drops, enter, expires, protect_blast,
    register, reset, tick, travel_allowed, use_block,
};

pub(crate) fn fog(h: &dyn mod_api::ClientHost, e: &mut mod_api::RenderFogEvent<'_>) -> bool {
    use mod_api::client::fog::FogType;
    if h.dimension() != crate::LEVEL || e.fog_type != FogType::Atmospheric {
        return false;
    }
    let [x, y, z] = e.camera.map(|n| n.floor() as i32);
    if !(0..92).contains(&y) {
        return false;
    }
    let Some(level) = h.level(crate::LEVEL) else {
        return false;
    };
    if level.client_biome(h, [x, y, z]).as_deref() != Some("strangely_charming:roseveil") {
        return false;
    }
    let Some(bedrock) = h.block_state_id("minecraft:bedrock").map(|s| s.block()) else {
        return false;
    };
    // The survey always rounds the roof down to a multiple of four. The
    // ceiling exists above all occupied chambers, including the shaft cells.
    let Some(roof) = (12..24)
        .rev()
        .map(|n| n * 4)
        .find(|&deck| deck > y && level.block(h, [x, deck, z]) == Some(bedrock))
    else {
        return false;
    };
    let floor = (3 - y / (roof / 4)).clamp(0, 3) as usize;
    let (color, start, end) = [
        ([0.44, 0.33, 0.41], 18., 72.),
        ([0.21, 0.33, 0.33], 12., 52.),
        ([0.31, 0.22, 0.19], 14., 62.),
        ([0.23, 0.20, 0.34], 10., 48.),
    ][floor];
    e.fog.color[..3].copy_from_slice(&color);
    e.fog.environmental_start = start;
    e.fog.environmental_end = end;
    e.fog.render_distance_start = e.fog.render_distance_start.min(end);
    e.fog.render_distance_end = e.fog.render_distance_end.min(end);
    true
}

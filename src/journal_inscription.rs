use mod_api::*;
pub fn overlay(h: &dyn ClientHost, e: &mut SubmitCustomGeometryEvent<'_>) {
    if crate::journal::inscribing().is_none() {
        return;
    }
    let Some(CrosshairTarget::Block { pos, state, hit }) = h.crosshair_target() else {
        return;
    };
    let pos = [pos.x, pos.y, pos.z];
    let valid = hit.face[1] == 0 && h.level(h.dimension())
        .is_some_and(|level| crate::inscription::material(h, level, pos, state).is_some());
    let color = if valid { 0xc040ef69 } else { 0xc0f04444 };
    let mut corners = [[0.; 3]; 4];
    let normal = hit.face.iter().position(|a| *a != 0).unwrap_or(1);
    let axes: Vec<_> = (0..3).filter(|a| *a != normal).collect();
    for (i, (a, b)) in [(0.04, 0.04), (0.96, 0.04), (0.96, 0.96), (0.04, 0.96)]
        .iter()
        .enumerate()
    {
        corners[i] = pos.map(|v| v as f64);
        corners[i][normal] += if hit.face[normal] > 0 { 1.003 } else { -0.003 };
        corners[i][axes[0]] += a;
        corners[i][axes[1]] += b;
    }
    let lines: Vec<_> = (0..4)
        .map(|i| {
            WorldLine::new(
                corners[i],
                corners[(i + 1) % 4],
                color,
                2.,
                WorldDepth::Tested,
            )
        })
        .collect();
    let _ = e.draw.lines(&lines);
}

fn fixed_tooltip_frame(
    game: &Game<'_>,
    batch: &mut HudBatch,
    stack: Option<&ItemStack>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> core::ops::ControlFlow<()> {
    use core::ops::ControlFlow::{Break, Continue};

    let (mut style, mut background, mut top, mut bottom) =
        (None, 0xf0100010, 0x505000ff, 0x5028007f);
    game.native_render_tooltip_texture(stack, &mut style, &mut background, &mut top, &mut bottom);
    use strangely_charming::workstation_ui::{TOOLTIP_CORNER, has_fixed_tooltip, tooltip_margin};
    let Some(style) = style.filter(has_fixed_tooltip) else {
        return Continue(());
    };
    let sprites = sunrise_client::ui::tooltip_style_sprites(style.namespace(), style.path());
    let atlas = &game.gui.atlas;
    let [Some(background), Some(frame)] = sprites.each_ref().map(|name| atlas.gui_rect(name)) else {
        return Continue(());
    };

    let margin = tooltip_margin(batch.scale);
    let left = x - margin;
    let right = x + w + margin;
    let top = y - margin;
    let bottom = y + h + margin;
    let columns = [left, left + TOOLTIP_CORNER, right - TOOLTIP_CORNER, right];
    let rows = [top, top + TOOLTIP_CORNER, bottom - TOOLTIP_CORNER, bottom];

    for &sprite in [background, frame] {
        let edge = 12.0 / 128.0;
        let u = [0.0, edge, 1.0 - edge, 1.0].map(|v| sprite.u0 + (sprite.u1 - sprite.u0) * v);
        let v = [0.0, edge, 1.0 - edge, 1.0].map(|v| sprite.v0 + (sprite.v1 - sprite.v0) * v);
        for row in 0..3 {
            for col in 0..3 {
                let uv = sunrise_client::hud::Rect {
                    u0: u[col], v0: v[row], u1: u[col + 1], v1: v[row + 1],
                    ..sprite
                };
                batch.rect_uv(columns[col], rows[row],
                    columns[col + 1] - columns[col], rows[row + 1] - rows[row],
                    uv, u32::MAX);
            }
        }
    }
    Break(())
}

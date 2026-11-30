fn outline_black_name(
    batch: &mut HudBatch,
    atlas: &sunrise_client::hud::HudAtlas,
    text: &sunrise_client::text::Text,
    position: [f32; 2],
    color: u32,
    shadow: bool,
    font: &str,
    draw: impl FnOnce(&mut HudBatch, &sunrise_client::hud::HudAtlas,
        &sunrise_client::text::Text, [f32; 2], u32, bool, &str) -> f32,
) -> f32 {
    use sunrise_client::text::Text;
    let marker = strangely_charming::writing_desk::BLACK_INK_OUTLINE as u32;
    let [mut cursor, y] = position;
    for span in &text.spans {
        let part = Text::from_spans(vec![span.clone()]);
        if span.style.color == Some(0)
            && (span.style.shadow_color == Some(marker)
                || span.style.shadow_color == Some(u32::MAX))
        {
            let mut white = span.clone();
            white.style.color = Some(0x00ffffff);
            white.style.shadow_color = Some(0);
            let outline = Text::from_spans(vec![white]);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if dx != 0 || dy != 0 {
                        batch.text_styled_with_font(atlas, &outline, [cursor + dx as f32, y + dy as f32], color, false, font);
                    }
                }
            }
        }
        cursor += atlas.font.width_text(&part);
    }
    draw(batch, atlas, text, position, color, shadow, font)
}

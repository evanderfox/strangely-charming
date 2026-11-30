fn hook(game: &Game<'_>, batch: &mut HudBatch, ox: f32, oy: f32, rendered: bool) -> bool {
    if game.native_screen_menu() != Some("strangely_charming:writing_desk") {
        return rendered;
    }
    let (fields, focus, editable, blink, _) = strangely_charming::writing_desk::fields();
    for (index, field) in fields.into_iter().enumerate() {
        let top = strangely_charming::writing_desk::FIELD_TOP[index];
        let mut widget = sunrise_client::ui::EditBox::new(ox + 45., oy + top + 4., 103., 12.);
        widget.edit = field;
        widget.editable = editable;
        widget.bordered = false;
        widget.focused = focus == Some(index);
        widget.text_color = u32::MAX;
        widget.text_color_uneditable = u32::MAX;
        widget.invert_highlighted_text_color = false;
        let now = std::time::Instant::now();
        if !blink {
            widget.reset_blink_at(now - std::time::Duration::from_millis(320));
        } else {
            widget.reset_blink_at(now);
        }
        let atlas = &game.gui.atlas;
        widget.draw_at(batch, atlas, None, now);
        let (first, _) = widget.view_state(atlas);
        let rest: String = widget.edit.value.chars().skip(first).collect();
        let shown = atlas.font.fit(&rest, widget.inner_width());
        let text_x = widget.text_x() - ox;
        let mut prefix = String::new();
        let mut edges = vec![text_x];
        for ch in rest.chars().take(shown) {
            prefix.push(ch);
            edges.push(text_x + atlas.font.width_text(&sunrise_client::text::Text::literal(prefix.as_str())));
        }
        strangely_charming::writing_desk::remember_edges(index, first, edges);
    }
    rendered
}

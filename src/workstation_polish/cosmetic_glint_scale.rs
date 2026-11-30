fn cosmetic_glint_scale(
    game: &Game<'_>,
    batch: &mut HudBatch,
    stack: &ItemStack,
    x: f32,
    y: f32,
) -> std::ops::ControlFlow<()> {
    use std::ops::ControlFlow::{Break, Continue};

    if !game.has_foil(stack)
        || (!matches!(stack.item.as_ref(), "strangely_charming:gender_fluid" | "strangely_charming:gay_agenda")
            && stack.data().and_then(|data| data.other("minecraft:custom_data")).is_none())
    {
        return Continue(());
    }
    let renderer = &game.pack.item_renderer;
    let Some(cit) = renderer.cit.as_ref() else { return Continue(()); };
    let owner = game.player_owner(Some(stack));
    let state = game.resolve_item(stack, DisplayContext::Gui, Some(&owner), 0);
    let Some(glint) = state.cit_glint.as_ref() else { return Continue(()); };
    let millis = game.glint_frame.millis as f32;
    let mut translations = [None; 256];
    for layer in &glint.layers {
        let rule = &cit.rules.rules[layer.rule];
        let is_mod_foil = matches!(
            rule.texture.as_deref().and_then(|texture| texture.strip_prefix(
                "assets/strangely_charming/optifine/cit/strangely_charming/",
            )),
            Some("foil.png" | "gender_fluid_foil.png" | "gay_agenda_foil.png"),
        );
        if is_mod_foil && let Some(slot) = cit.glint_textures.slot_of[layer.rule] {
            translations[slot as usize] = Some(sunrise_client::hud::cit_glint::layer_uv(
                [0.0; 2], millis, rule.glint.speed, rule.glint.rotation, 8.0,
            ));
        }
    }
    if translations.iter().all(Option::is_none) {
        return Continue(());
    }
    let first = batch.vertices.len();
    item_render::gui::draw(
        &state, renderer, &game.gui.atlas.sprites, &game.item_host(), batch, x, y,
        game.glint_frame.millis, game.glint_frame.speed, game.glint_frame.alpha,
    );
    for (range, blend) in batch.blends.iter().rev().take_while(|(range, _)| range.end as usize > first) {
        if !matches!(blend, sunrise_client::hud::Blend::CitGlint(_)) {
            continue;
        }
        for vertex in &mut batch.vertices[(range.start as usize).max(first)..range.end as usize] {
            if let Some(shift) = translations[(vertex.color & 0xff) as usize] {
                for (uv, shift) in vertex.glint_uv.iter_mut().zip(shift) {
                    *uv = (*uv - shift) * (1.15 / 8.0) + shift;
                }
            }
        }
    }
    Break(())
}

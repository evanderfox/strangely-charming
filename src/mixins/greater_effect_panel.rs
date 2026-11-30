fn hook(
    game: &Game<'_>, batch: &mut HudBatch, origin: (f32, f32), image_width: i32,
) -> std::ops::ControlFlow<Option<Vec<(Text, u32)>>> {
    let greater = |effect: &EffectInstance| effect.id == "invisibility"
        && effect.amplifier == strangely_charming::mechanics::GREATER_AMPLIFIER;
    if !game.potions.effects.list.iter().any(greater) {
        return std::ops::ControlFlow::Continue(());
    }
    let space = Game::effects_space(batch, [origin.0, origin.1], image_width as f32);
    let layout = game.built_container(batch).map_or_else(
        || inventory_effects::EffectsLayout::vanilla(space.available()),
        |layout| layout.effects_layout,
    );
    let mut panels = game.effect_panels(&space, &layout);
    for panel in &mut panels {
        if greater(panel.effect) {
            panel.name = "Greater Invisibility".into();
            panel.icon.id = "strangely_charming:greater_invisibility".into();
        }
    }
    let hovered = inventory_effects::paint(batch, &game.gui.atlas, &panels,
        [game.cursor.0 as i32, game.cursor.1 as i32]);
    std::ops::ControlFlow::Break(hovered.map(|hovered| game.effect_tooltip(batch, hovered)))
}

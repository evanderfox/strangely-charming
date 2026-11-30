fn hook(game: &Game<'_>, batch: &mut HudBatch) -> std::ops::ControlFlow<()> {
    use std::ops::ControlFlow::{Break, Continue};
    let effects = &game.potions.effects.list;
    let greater = |effect: &EffectInstance| effect.id == "invisibility"
        && effect.amplifier == strangely_charming::mechanics::GREATER_AMPLIFIER;
    if !effects.iter().any(greater) { return Continue(()); }
    if !game.screen_shows_active_effects(batch) {
        let icons: Vec<_> = effects.iter().map(|effect| {
            let mut icon = hud_overlays::EffectIcon::from(effect);
            if greater(effect) { icon.id = "strangely_charming:greater_invisibility".into(); }
            icon
        }).collect();
        let draws = hud_overlays::effects(batch.width as i32, false, &icons);
        hud_layout::paint(batch, &game.gui.atlas, &draws);
    }
    Break(())
}

fn render_player(
    game: &Game<'_>,
    player: &MobRender<'_>,
    who: &PlayerRender<'_>,
    canceled: &mut bool,
) {
    if who.local {
        *canceled |= game
            .potions
            .effects
            .get("invisibility")
            .is_some_and(|effect| {
                effect.amplifier == strangely_charming::mechanics::GREATER_AMPLIFIER
            });
    } else if let Some(remote) = &game.remote
        && let Some(uuid) = game.remote_player_uuid(player.id)
        && let Some(data) = remote.attachments.get(&mod_api::Holder::Player(uuid))
    {
        const HIDDEN: sunrise_mod_runtime::attachments::AttachmentType<bool> =
            sunrise_mod_runtime::attachments::AttachmentType {
                namespace: "strangely_charming",
                name: "greater_invisibility",
                default: || false,
                codec: Some(strangely_charming::mechanics::HIDDEN_CODEC),
                copy_on_death: false,
                sync_codec: Some(strangely_charming::mechanics::HIDDEN_CODEC),
            };
        *canceled |= data.entry(HIDDEN.namespace, HIDDEN.name).ok().flatten()
            .and_then(|entry| entry.read(&HIDDEN).ok()).copied().unwrap_or(false);
    }
}

fn upload_offline_ear_textures(game: &mut Game<'_>) {
    const OFFLINE: &str = "sunrise/offline_skin";
    if game.player_model.as_ref().and_then(|mob| mob.skin.as_deref()) == Some(OFFLINE) {
        super::remote::sc_skin_atlas::keep_ear_textures(game, OFFLINE);
    }
}

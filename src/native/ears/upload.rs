fn upload(game: &mut Game<'_>, location: String, rgba: Vec<u8>) {
    let Some((slot, evicted)) = game.skin_slots.place(location.clone()) else { return };
    if let Some(evicted) = evicted { game.gui.atlas.sprites.remove(&evicted); }
    let Some(mut rect) = game.gui.atlas.sprites.get(&::std::format!("sunrise/skin{slot}")).copied()
        else { return };
    let width = game.gui.atlas.width as f32;
    let height = game.gui.atlas.height as f32;
    let patch = crate::game::remote::sc_skin_atlas::fix_ears_pixels(&location, sunrise_client::font::Patch {
        x: (rect.u0 * width).round() as u32,
        y: (rect.v0 * height).round() as u32,
        width: 64,
        height: 64,
        rgba,
    });
    game.map_patches.push(patch);
    if location.starts_with("capes/") { rect.v1 = (rect.v0 + rect.v1) / 2.0; }
    game.gui.atlas.sprites.insert(location, rect);
}


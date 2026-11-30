// The pinned client reads its placement catalog from vanilla prepared data.
fn load_handshake(game: &mut Game<'_>) {
    const ID: &str = "strangely_charming:the_handshake";
    if game.painting_variants.get(ID).is_some() {
        return;
    }
    let asset = "assets/strangely_charming/painting_variant/the_handshake.json";
    let data = "data/strangely_charming/painting_variant/the_handshake.json";
    if let Ok(bytes) = game.pack.source.read(asset).or_else(|_| game.pack.data_source.read(data))
        && let Ok(definition) = serde_json::from_slice(&bytes)
        && let Ok(variant) = paintings::Variant::decode(ID, &definition)
    {
        game.painting_variants.placeable.push(variant.id.clone());
        game.painting_variants.all.push(variant);
    }
}

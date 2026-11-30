fn filter_legacy_creative(game: &mut Game<'_>) {
    let root = &game.options.resources;
    let Ok(bytes) = std::fs::read(root.join("creative-inventory.json")) else {
        return;
    };
    let Ok(mut catalog) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return;
    };
    let Some(tabs) = catalog["tabs"].as_array_mut() else {
        return;
    };
    let mut removed = false;
    for tab in tabs {
        let Some(metadata) = tab["search_metadata"].as_array_mut() else { continue };
        let count = metadata.len();
        metadata.retain(|row| {
            !row["stack"].as_str()
                .and_then(|stack| stack.split_once("id:\""))
                .and_then(|(_, id)| id.split_once('"'))
                .is_some_and(|(id, _)| strangely_charming::creative_catalog::hide_legacy(id))
        });
        removed |= metadata.len() != count;
    }
    if removed && let Ok(mut creative) = sunrise_client::creative::Creative::from_json(&catalog) {
        creative.set_pack_modifiers(sunrise_client::polytone_creative_tabs::TabModifier::read_all(root));
        game.creative_screen = creative;
    }
}

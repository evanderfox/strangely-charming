use std::cell::RefCell;
use std::collections::BTreeMap;
use super::Game;

thread_local! {
    static PENDING_EAR_TEXTURES: RefCell<BTreeMap<String, Vec<u8>>> =
        const { RefCell::new(BTreeMap::new()) };
}

pub fn keep_ear_textures(game: &Game<'_>, location: &str) {
    if let Some(skin) = strangely_charming::ears_skin::get(location) {
        for (kind, pixels) in &skin.textures {
            let name = strangely_charming::ears_skin::texture_name(location, kind);
            if !game.gui.atlas.sprites.contains_key(&name) {
                PENDING_EAR_TEXTURES.with_borrow_mut(|pending| {
                    pending.entry(name.clone()).or_insert_with(|| pixels.clone());
                });
            }
            game.skin_downloads.borrow_mut().drawn(&name);
        }
    }
}

pub fn flush_ear_textures(game: &mut Game<'_>) {
    for (name, pixels) in PENDING_EAR_TEXTURES.with_borrow_mut(std::mem::take) {
        if !game.gui.atlas.sprites.contains_key(&name) {
            game.store_skin(name, pixels);
        }
    }
}

pub fn fix_ears_pixels(location: &str, mut patch: sunrise_client::font::Patch) -> sunrise_client::font::Patch {
    use std::io::Read;

    let file = if let Some(digest) = location.strip_prefix("skins/") {
        if digest.len() != 40 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return patch;
        }
        std::path::Path::new("assets/skins").join(&digest[..2]).join(digest)
    } else if location == "sunrise/offline_skin" {
        let Some(path) = std::env::var_os("SUNRISE_OFFLINE_SKIN") else {
            return patch;
        };
        path.into()
    } else {
        return patch;
    };
    let mut bytes = Vec::new();
    if !std::fs::File::open(file).is_ok_and(|file| {
        file.take(1024 * 1024 + 1).read_to_end(&mut bytes).is_ok()
    }) || !(24..=1024 * 1024).contains(&bytes.len())
        || &bytes[..24] != b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x40\0\0\0\x40"
    {
        return patch;
    }
    let Ok((width, height, raw)) = sunrise_client::hud::decode_bytes(&bytes) else {
        return patch;
    };
    let decoder = |bytes: &[u8]| sunrise_client::hud::decode_bytes(bytes).ok();
    let pixels = strangely_charming::ears_skin::process(width, height, &raw, &patch.rgba, decoder);
    if let Some(pixels) = pixels {
        strangely_charming::ears_skin::bind(location, &pixels);
        patch.rgba = pixels;
    }
    patch
}

use crate::ears_format::{self as format, Bits, Features};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex, OnceLock},
};
#[derive(Clone)]
pub struct Skin {
    pub features: Features,
    pub textures: HashMap<String, Vec<u8>>,
}
#[derive(Default)]
struct Cache {
    pixels: HashMap<u64, (Vec<u8>, Arc<Skin>)>,
    order: VecDeque<u64>,
    names: HashMap<String, Arc<Skin>>,
    name_order: VecDeque<String>,
}
fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}
fn digest(bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}
pub fn get(name: &str) -> Option<Arc<Skin>> {
    cache().lock().ok()?.names.get(name).cloned()
}
pub fn bind(name: &str, pixels: &[u8]) -> Option<Arc<Skin>> {
    if name.contains("/strangely_charming/") {
        return None;
    }
    let mut c = cache().lock().ok()?;
    let entry = c
        .pixels
        .get(&digest(pixels))
        .filter(|(stored, _)| stored == pixels)
        .map(|(_, s)| s.clone());
    if let Some(s) = &entry {
        if !c.names.contains_key(name) {
            c.name_order.push_back(name.into());
        }
        c.names.insert(name.into(), s.clone());
        while c.name_order.len() > 512 {
            if let Some(old) = c.name_order.pop_front() {
                c.names.remove(&old);
            }
        }
    } else {
        c.names.remove(name);
    }
    entry
}
pub fn texture_name(skin: &str, kind: &str) -> String {
    format!("{skin}/strangely_charming/{kind}")
}
fn embedded(bytes: &[u8], kind: &str, decode: impl Fn(&[u8]) -> Option<(u32, u32, Vec<u8>)>) -> Option<Vec<u8>> {
    // Alfalfa itself is skin-size bounded. Inspect PNG dimensions before decoding
    // to avoid allocating for arbitrary dimensions declared by a malformed skin.
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    let valid = match kind {
        "wing" => (w, h) == (20, 16) || (w, h) == (12, 12),
        "cape" => (w, h) == (20, 16),
        _ => false,
    };
    if !valid {
        return None;
    }
    let (dw, dh, rgba) = decode(bytes)?;
    if (dw, dh) != (w, h) || rgba.len() != (w * h * 4) as usize {
        return None;
    }
    let mut canvas = vec![0; 64 * 64 * 4];
    let yoff = usize::from(kind == "wing" && w == 12) * 2;
    for y in 0..h as usize {
        let start = (y + yoff) * 64 * 4;
        canvas[start..start + w as usize * 4]
            .copy_from_slice(&rgba[y * w as usize * 4..(y + 1) * w as usize * 4]);
    }
    Some(canvas)
}
pub fn process(
    width: u32,
    height: u32,
    original: &[u8],
    vanilla: &[u8],
    decode: impl Fn(&[u8]) -> Option<(u32, u32, Vec<u8>)> + Copy,
) -> Option<Vec<u8>> {
    let mut features = format::decode(width, height, original)?;
    let mut rgba = vanilla.to_vec();
    // Vanilla's large opaque rectangles include otherwise unused pixels that
    // Ears uses for ears, tails and other features. Keep body-face opacity but
    // restore source alpha outside the precise base-skin UV islands (Ears'
    // SkinRegion FORCE_OPAQUE regions). Do this before erasure/texture splitting.
    const BODY: [(usize, usize, usize, usize); 12] = [
        (8, 0, 24, 8),
        (0, 8, 32, 16),
        (4, 16, 12, 20),
        (0, 20, 16, 32),
        (20, 16, 36, 20),
        (16, 20, 40, 32),
        (44, 16, 52, 20),
        (40, 20, 56, 32),
        (20, 48, 28, 52),
        (16, 52, 32, 64),
        (36, 48, 44, 52),
        (32, 52, 48, 64),
    ];
    for y in 0..64 {
        for x in 0..64 {
            if !BODY
                .iter()
                .any(|&(x0, y0, x1, y1)| x >= x0 && x < x1 && y >= y0 && y < y1)
            {
                let alpha = (y * 64 + x) * 4 + 3;
                rgba[alpha] = original[alpha];
            }
        }
    }
    let alfalfa = format::alfalfa(original).unwrap_or_default();
    let mut textures = HashMap::new();
    for kind in ["wing", "cape"] {
        if let Some(png) = alfalfa.get(kind).and_then(|b| embedded(b, kind, decode)) {
            textures.insert(kind.into(), png);
        }
    }
    if !textures.contains_key("wing") {
        features.wings = 0;
    }
    if !textures.contains_key("cape") {
        features.cape = false;
    }
    if let Some(erase) = alfalfa.get("erase") {
        let mut b = Bits::new(erase);
        while let (Some(x), Some(y), Some(w), Some(h)) =
            (b.read(6), b.read(6), b.read(5), b.read(5))
        {
            for py in y..(y + h + 1).min(64) {
                for px in x..(x + w + 1).min(64) {
                    rgba[(py as usize * 64 + px as usize) * 4
                        ..(py as usize * 64 + px as usize) * 4 + 4]
                        .fill(0);
                }
            }
        }
    }
    if features.swap_jacket_tail {
        let before = rgba.clone();
        for y in 0..12 {
            for x in 0..8 {
                let tail = ((16 + y) * 64 + 56 + x) * 4;
                let jacket = ((36 + y) * 64 + 32 + x) * 4;
                let flipped = ((47 - y) * 64 + 32 + x) * 4;
                rgba[tail..tail + 4].copy_from_slice(&before[flipped..flipped + 4]);
                rgba[jacket..jacket + 4].copy_from_slice(&before[tail..tail + 4]);
            }
        }
    }
    if features.legs != 0 {
        let mut displaced = vec![0; 64 * 64 * 4];
        for (u, v) in [(0, 16), (0, 32), (0, 48), (16, 48)] {
            let mut regions = vec![(u, v + 10, 16, 6), (u + 8, v, 4, 4)];
            if features.legs == 2 {
                regions.extend([(u, v + 4, 16, 6), (u + 4, v, 4, 4)]);
            }
            for (x, y, w, h) in regions {
                for py in y..y + h {
                    for px in x..x + w {
                        let i = (py * 64 + px) * 4;
                        displaced[i..i + 4].copy_from_slice(&rgba[i..i + 4]);
                        rgba[i..i + 4].fill(0);
                    }
                }
            }
        }
        textures.insert("displaced".into(), displaced);
    }
    if features.emissive {
        let mut palette = Vec::new();
        for y in 32..36 {
            for x in 52..56 {
                let p = &original[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
                if p[3] != 0 {
                    palette.push([p[0], p[1], p[2]]);
                }
            }
        }
        let split = |pixels: &mut [u8]| {
            let mut glow = pixels.to_vec();
            for (p, g) in pixels.chunks_exact_mut(4).zip(glow.chunks_exact_mut(4)) {
                if palette.contains(&[p[0], p[1], p[2]]) {
                    p.fill(0);
                } else {
                    g.fill(0);
                }
            }
            glow
        };
        if palette.is_empty() {
            features.emissive = false;
        } else {
            textures.insert("emissive_skin".into(), split(&mut rgba));
            for kind in ["wing", "displaced"] {
                if let Some(pixels) = textures.get_mut(kind) {
                    let glow = split(pixels);
                    textures.insert(format!("emissive_{kind}"), glow);
                }
            }
        }
    }
    let id = digest(&rgba);
    if let Ok(mut c) = cache().lock() {
        if !c.pixels.contains_key(&id) {
            c.order.push_back(id);
        }
        c.pixels
            .insert(id, (rgba.clone(), Arc::new(Skin { features, textures })));
        while c.order.len() > 512 {
            if let Some(old) = c.order.pop_front() {
                c.pixels.remove(&old);
            }
        }
    }
    Some(rgba)
}


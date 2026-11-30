//! Shared by terrain generation and the engine's saved quart-biome writer.
pub const NAMES: [&str; 5] = [
    "briar_fields",
    "moonhollow",
    "thunderwaste",
    "blighted_city",
    "roseveil",
];
pub const LABELS: [&str; 5] = [
    "Briar Fields",
    "Moonhollow",
    "Thunderwaste",
    "Blighted City",
    "Roseveil",
];
pub const SPACING: i32 = 1536;
pub fn noise(seed: i64, x: i32, z: i32, period: i32) -> f64 {
    let (a, b) = (x.div_euclid(period), z.div_euclid(period));
    let smooth = |v: f64| v * v * (3. - 2. * v);
    let u = smooth(x.rem_euclid(period) as f64 / period as f64);
    let v = smooth(z.rem_euclid(period) as f64 / period as f64);
    let n = |a, b| (hash(seed, a, b) % 65536) as f64 / 65535.;
    let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
    mix(
        mix(n(a, b), n(a + 1, b), u),
        mix(n(a, b + 1), n(a + 1, b + 1), u),
        v,
    )
}

pub fn hash(seed: i64, x: i32, z: i32) -> u64 {
    let mut n = seed as u64
        ^ (x as u64).wrapping_mul(0x9e3779b185ebca87)
        ^ (z as u64).wrapping_mul(0xc2b2ae3d27d4eb4f);
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    n = (n ^ (n >> 27)).wrapping_mul(0x94d049bb133111eb);
    n ^ (n >> 31)
}
pub fn center(seed: i64, gx: i32, gz: i32) -> [i32; 2] {
    if gx == 0 && gz == 0 {
        return [0, 0];
    }
    let n = hash(seed ^ 8172, gx, gz);
    [
        gx * SPACING + (n % 321) as i32 - 160,
        gz * SPACING + ((n >> 19) % 321) as i32 - 160,
    ]
}
pub fn main_kind(gx: i32, gz: i32) -> usize {
    (gx.rem_euclid(2) + 2 * gz.rem_euclid(2)) as usize
}
pub fn rose(seed: i64, gx: i32, gz: i32) -> Option<([i32; 2], i32)> {
    let n = hash(seed ^ 0x7a943, gx, gz);
    if (gx, gz) == (0, 0) || n % 4 != 0 {
        return None;
    }
    let [a, b] = center(seed, gx, gz);
    Some((
        [
            a + ((n >> 17) % 161) as i32 - 80,
            b + ((n >> 29) % 161) as i32 - 80,
        ],
        320 + ((n >> 40) % 121) as i32,
    ))
}
#[derive(Clone, Copy, Debug)]
pub struct RegionSample {
    pub kind: usize,
    pub weights: [f64; 5],
    pub edge: f64,
    pub rose: Option<[i32; 2]>,
}
pub const TRANSITION: f64 = 150.;
pub fn at(seed: i64, x: i32, z: i32) -> usize {
    sample(seed, x, z).kind
}
pub fn sample(seed: i64, x: i32, z: i32) -> RegionSample {
    sample_with_width(seed, x, z, TRANSITION)
}
pub fn sky_weights(seed: i64, x: i32, z: i32) -> [f64; 5] {
    sample_with_width(seed, x, z, 800.).weights
}
fn sample_with_width(seed: i64, x: i32, z: i32, width: f64) -> RegionSample {
    // Match the engine's 4-block biome cells exactly, including negative positions.
    let (x, z) = (x.div_euclid(4) * 4 + 2, z.div_euclid(4) * 4 + 2);
    // Broad smooth bends retain large regions while softening the district lattice.
    let warp = |salt: i64, a: i32, b: i32| {
        let span = 640;
        let (gx, gz) = (a.div_euclid(span), b.div_euclid(span));
        let smooth = |v: f64| v * v * (3. - 2. * v);
        let u = smooth(a.rem_euclid(span) as f64 / span as f64);
        let v = smooth(b.rem_euclid(span) as f64 / span as f64);
        let n = |x, z| (hash(seed ^ salt, x, z) % 65536) as f64 / 65535.;
        let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
        ((mix(
            mix(n(gx, gz), n(gx + 1, gz), u),
            mix(n(gx, gz + 1), n(gx + 1, gz + 1), u),
            v,
        ) - 0.5)
            * 360.) as i32
    };
    let (x, z) = (x + warp(0x442, x, z), z + warp(0x771, x, z));

    let (gx, gz) = (
        (x + SPACING / 2).div_euclid(SPACING),
        (z + SPACING / 2).div_euclid(SPACING),
    );
    let mut best = (i64::MAX, 0, 0);
    let mut distances = [f64::INFINITY; 4];
    for a in gx - 1..=gx + 1 {
        for b in gz - 1..=gz + 1 {
            let [cx, cz] = center(seed, a, b);
            let d = (x as i64 - cx as i64).pow(2) + (z as i64 - cz as i64).pow(2);
            let k = main_kind(a, b);
            distances[k] = distances[k].min((d as f64).sqrt());
            if d < best.0 {
                best = (d, a, b);
            }
        }
    }
    let (_, a, b) = best;
    let mut kind = main_kind(a, b);
    let d = distances[kind];
    let mut weights = [0.; 5];
    let mut sum = 0.;
    let mut edge = f64::INFINITY;
    for k in 0..4 {
        let v = (1. - (distances[k] - d) / width).clamp(0., 1.).powi(2);
        weights[k] = v;
        sum += v;
        if k != kind {
            edge = edge.min((distances[k] - d).abs() / 2.);
        }
    }
    for v in &mut weights {
        *v /= sum;
    }
    if let Some(([cx, cz], r)) = rose(seed, a, b) {
        let dist = (((x - cx) as f64).powi(2) + ((z - cz) as f64).powi(2)).sqrt();
        let t = ((r as f64 + width / 2. - dist) / width).clamp(0., 1.);
        let t = t * t * (3. - 2. * t);
        for v in &mut weights[..4] {
            *v *= 1. - t;
        }
        weights[4] = t;
        edge = edge.min((dist - r as f64).abs());
        if dist < r as f64 {
            kind = 4;
        }
    }
    RegionSample {
        kind,
        weights,
        edge,
        rose: (kind == 4).then_some([a, b]),
    }
}
/// Correlated surface patches rather than a salt-and-pepper block boundary.
pub fn surface_kind(seed: i64, x: i32, z: i32) -> usize {
    let sample = sample(seed, x, z);
    let roll = noise(seed ^ 0x5c901, x, z, 11);
    let mut sum = 0.;
    for k in 0..5 {
        sum += sample.weights[k];
        if roll < sum {
            return k;
        }
    }
    sample.kind
}

pub fn preview(seed: i64, kind: usize, x: i32, z: i32) -> [i32; 2] {
    let (gx, gz) = (x.div_euclid(SPACING), z.div_euclid(SPACING));
    let mut found = (i64::MAX, [0, 0]);
    for a in gx - 10..=gx + 10 {
        for b in gz - 10..=gz + 10 {
            let site = if kind == 4 {
                rose(seed, a, b).map(|p| p.0)
            } else if main_kind(a, b) == kind {
                Some(center(seed, a, b))
            } else {
                None
            };
            let Some(p) = site else { continue };
            if at(seed, p[0], p[1]) != kind {
                continue;
            }
            let d = (p[0] as i64 - x as i64).pow(2) + (p[1] as i64 - z as i64).pow(2);
            if d < found.0 {
                found = (d, p);
            }
        }
    }
    found.1
}

/// Native biome registration keeps saved quart-biomes and terrain on the same map.
pub struct Source(pub Vec<mod_api::BiomeKey>);
impl mod_api::BiomeSource for Source {
    fn possible_biomes(&self) -> Vec<mod_api::BiomeKey> {
        self.0.clone()
    }
    fn noise_biome(&self, p: [i32; 3], seed: i64) -> u16 {
        at(seed, p[0] * 4, p[2] * 4) as u16
    }
}

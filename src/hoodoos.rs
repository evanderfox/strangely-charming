//! Original seeded sandstone landforms. Dimensions, erosion and strata vary independently.
use crate::{
    regions::{self, hash, noise},
    world,
};
pub const SPACING: i32 = 38;
#[derive(Clone, Copy, Debug)]
pub struct Hoodoo {
    pub x: i32,
    pub z: i32,
    pub base: i32,
    pub height: i32,
    pub salt: u64,
    pub width: f64,
    pub scale: f64,
    pub arch: bool,
    pub host: bool,
}
fn raw(seed: i64, gx: i32, gz: i32) -> Option<Hoodoo> {
    let n = hash(seed ^ 0x943b, gx, gz);
    let (x, z) = (
        gx * SPACING + 19 + (n % 11) as i32 - 5,
        gz * SPACING + 19 + ((n >> 14) % 11) as i32 - 5,
    );
    let sample = regions::sample(seed, x, z);
    if sample.kind != 2 || n % 11 == 0 || sample.edge < 42. {
        return None;
    }
    let arch = n % 29 == 0;
    let width = 0.70 + ((n >> 35) % 101) as f64 / 100.;
    let bound = if arch {
        18. + ((n >> 8) % 23) as f64
    } else {
        width * 14. + 6.
    };
    // Verify the entire footing plus the clear border band, not just the center.
    let clear = |distance: f64| {
        (0..24).all(|i| {
            let a = i as f64 * std::f64::consts::TAU / 24.;
            regions::at(
                seed,
                x + (a.cos() * distance).round() as i32,
                z + (a.sin() * distance).round() as i32,
            ) == 2
        })
    };
    if sample.edge < 150. && !clear(42.) {
        return None;
    }
    let mut clearance = if sample.edge >= 150. { 150. } else { 42. };
    for d in [
        47., 52., 57., 62., 67., 72., 77., 82., 87., 92., 97., 102., 107.,
    ] {
        if sample.edge >= 150. {
            break;
        }
        if clear(d) {
            clearance = d;
        } else {
            break;
        }
    }
    let scale = ((clearance - 40.) / (bound + 20.)).clamp(0., 1.);
    if scale < 0.18 {
        return None;
    }
    let height = ((18 + ((n >> 23) % 102) as i32) as f64 * scale)
        .round()
        .max(5.) as i32;
    Some(Hoodoo {
        x,
        z,
        base: world::ground(seed, x, z),
        height,
        salt: n,
        width,
        scale,
        arch,
        host: false,
    })
}
thread_local! {static HOSTS:std::cell::RefCell<std::collections::HashMap<(i64,i32,i32),Option<Hoodoo>>>=std::cell::RefCell::new(std::collections::HashMap::new());}
pub fn circle_host(seed: i64, cx: i32, cz: i32) -> Option<Hoodoo> {
    HOSTS.with(|cache| {
        let key = (seed, cx, cz);
        if let Some(h) = cache.borrow().get(&key) {
            return *h;
        }
        let h = select_host(seed, cx, cz);
        let mut cache = cache.borrow_mut();
        if cache.len() > 4096 {
            cache.clear();
        }
        cache.insert(key, h);
        h
    })
}
fn select_host(seed: i64, cx: i32, cz: i32) -> Option<Hoodoo> {
    let mut selected: Option<(u64, Hoodoo)> = None;
    for gx in (cx * 192).div_euclid(SPACING)..=((cx + 1) * 192 - 1).div_euclid(SPACING) {
        for gz in (cz * 192).div_euclid(SPACING)..=((cz + 1) * 192 - 1).div_euclid(SPACING) {
            let Some(h) = raw(seed, gx, gz) else { continue };
            if h.x.div_euclid(192) != cx
                || h.z.div_euclid(192) != cz
                || h.arch
                || h.scale < 0.99
                || h.width < 1.05
            {
                continue;
            }
            let rank = hash(seed ^ 0x7bad1, gx, gz);
            if selected.is_none_or(|(n, _)| rank < n) {
                selected = Some((rank, h));
            }
        }
    }
    selected.map(|(_, mut h)| {
        h.host = true;
        h
    })
}
pub fn at(seed: i64, gx: i32, gz: i32) -> Option<Hoodoo> {
    let mut h = raw(seed, gx, gz)?;
    // Only the grid cell whose original circle belongs to Thunderwaste may host a circle.
    let (cx, cz) = (h.x.div_euclid(192), h.z.div_euclid(192));
    let (a, _, b, _) = crate::terrain::circle_layout(seed, cx * 192 + 8, cz * 192 + 8);
    if regions::at(seed, a, b) == 2 {
        h.host = circle_host(seed, cx, cz).is_some_and(|p| p.x == h.x && p.z == h.z);
    }
    Some(h)
}
impl Hoodoo {
    pub fn bound(&self) -> i32 {
        ((if self.arch {
            18. + ((self.salt >> 8) % 23) as f64 + 8.
        } else {
            self.width * 14. + 7.
        }) * self.scale)
            .ceil() as i32
    }
    pub fn contains(&self, seed: i64, x: i32, y: i32, z: i32) -> bool {
        let t = y as f64 / self.height as f64;
        if !(0.0..=1.0).contains(&t) {
            return false;
        }
        let (dx, dz) = ((x - self.x) as f64, (z - self.z) as f64);
        let phase = ((self.salt >> 42) % 6283) as f64 / 1000.;
        if self.arch {
            let angle = ((self.salt >> 19) % 6283) as f64 / 1000.;
            let (sn, cs) = angle.sin_cos();
            let (u, v) = (
                (dx * cs + dz * sn) / self.scale,
                (-dx * sn + dz * cs) / self.scale,
            );
            let span = 18. + ((self.salt >> 8) % 23) as f64;
            let peak = (self.height as f64 / self.scale)
                * (0.55 + 0.45 * (1. - (u / span).abs().powf(1.4)).max(0.));
            let yy = y as f64 / self.scale;
            let opening = span * (0.46 + ((self.salt >> 31) % 24) as f64 / 100.);
            let inner = (self.height as f64 / self.scale)
                * (0.64 + 0.16 * (self.salt % 9) as f64 / 8.)
                * (1. - (u / opening).powi(2)).max(0.).sqrt();
            let depth = 2. + ((self.salt >> 44) % 5) as f64 + (t * 9. + phase).sin().abs();
            return u.abs() <= span
                && v.abs() <= depth
                && yy <= peak + (noise(seed ^ 881, x, z, 7) - 0.5) * 3.
                && yy >= inner;
        }
        let shape = (self.salt >> 30) % 6;
        let radius = self.width
            * self.scale
            * match shape {
                0 => 11. * (1. - t).powf(0.72) + 0.8,
                1 => 6. + 2. * (t * 19. + phase).sin() + 1.5 * (t * 37.).cos(),
                2 => 3. + 10. * (-((t - 0.55) / 0.31).powi(2)).exp(),
                3 => 8. - 5. * t + 3. * (-((t - 0.80) / 0.10).powi(2)).exp(),
                4 => 12. * (1. - t).powf(0.30),
                _ => 4. + 3. * (t * 10. + phase).sin().abs() + 2. * (1. - t),
            };
        let crown = if self.host {
            9.8 * ((t - 0.67) / 0.23).clamp(0., 1.)
        } else {
            0.
        };
        let (sx, sz) = if self.host {
            (0., 0.)
        } else {
            (
                (t * 5. + phase).sin() * t * 4. * self.scale,
                (t * 4. - phase).cos() * t * 3. * self.scale,
            )
        };
        let theta = dz.atan2(dx);
        let rib = (theta * 5. + phase).sin() * 0.6;
        let erosion = (noise(seed ^ 914, x + y / 9, z, 5) - 0.5) * 1.2;
        (dx - sx).hypot(dz - sz) <= radius.max(crown) + rib + erosion
    }
    pub fn material(&self, seed: i64, x: i32, y: i32, z: i32) -> usize {
        // Uneven, non-repeating strata with offsets shared across the formation.
        let warp = (noise(seed ^ self.salt as i64, x, z, 13) * 11.) as i32;
        let layer =
            (y + warp + (self.salt % 97) as i32).div_euclid(2 + ((self.salt >> 17) % 5) as i32);
        let n = hash(seed ^ self.salt as i64, layer, 0) % 100;
        if n < 13 {
            1
        } else if n < 16 {
            2
        } else {
            0
        }
    }
}

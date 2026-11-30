//! Seeded coastline fields and detached fragments; independent of chunk visitation order.
use crate::regions::{hash, noise};
pub fn edge(
    seed: i64,
    k: u64,
    cx: i32,
    cz: i32,
    rx: i32,
    rz: i32,
    x: i32,
    z: i32,
    temple: bool,
) -> f64 {
    let angle = ((k >> 7) % 6283) as f64 / 1000.;
    let (sin, cos) = angle.sin_cos();
    let (dx, dz) = ((x - cx) as f64, (z - cz) as f64);
    let (u, v) = (
        (dx * cos + dz * sin) / rx as f64,
        (-dx * sin + dz * cos) / rz as f64,
    );
    let theta = v.atan2(u);
    let phase = ((k >> 33) % 6283) as f64 / 1000.;
    let lobes = 2. + ((k >> 25) % 4) as f64;
    let rim = 1. + 0.12 * (theta * lobes + phase).sin() + 0.07 * (theta * 7. - phase).sin();
    let warp = (noise(seed ^ 0x8482, x, z, 17) - 0.5) * 0.15;
    let mut e = 1. - (u * u + v * v) / (rim * rim) + warp;
    if !temple {
        match (k >> 43) % 4 {
            1 => {
                let cut = ((u - 0.83).powi(2) + (v - 0.15).powi(2)).sqrt();
                e = e.min((cut - 0.50) * 2.);
            }
            2 => {
                e += 0.25 * (u * 5. + phase).sin() * (v * 3.).sin();
            }
            3 => {
                e -= 0.38 * (-((u + 0.25) / 0.24).powi(2)).exp() * (v.abs() - 0.25).max(0.);
            }
            _ => {}
        }
    }
    // Architectural cores remain sound; the coast outside them stays natural.
    if temple && dx.abs() <= 23. && dz.abs() <= 23. {
        e = e.max(0.30);
    }
    e
}
pub fn thickness(seed: i64, x: i32, z: i32, rx: i32, rz: i32, edge: f64) -> i32 {
    (edge.clamp(0., 1.).powf(1.55) * (rx.min(rz) as f64 * 0.34 + 7.)
        + noise(seed ^ 955, x, z, 11) * 3.)
        .round()
        .max(2.) as i32
}
#[derive(Clone, Copy, Debug)]
pub struct Fragment {
    pub center: [i32; 3],
    pub radius: [i32; 3],
    pub salt: u64,
}
pub fn fragments(seed: i64, k: u64, cx: i32, cz: i32, top: i32, rx: i32, rz: i32) -> Vec<Fragment> {
    let mut out = Vec::new();
    for tier in 0..5 {
        for i in 0..(3 + tier) {
            let n = hash(seed ^ (k as i64) ^ 0x9ec3, tier, i);
            let angle = (n % 6283) as f64 / 1000.;
            let spread = 0.20 + ((n >> 15) % 56) as f64 / 100.;
            let x = cx + (angle.cos() * rx as f64 * spread) as i32;
            let z = cz + (angle.sin() * rz as f64 * spread) as i32;
            let size = match tier {
                0 => 5 + ((n >> 24) % 4) as i32,
                1 => 3 + ((n >> 24) % 3) as i32,
                2 => 2 + ((n >> 24) % 2) as i32,
                3 => 1,
                _ => 0,
            };
            let column = edge(seed, k, cx, cz, rx, rz, x, z, false);
            if column < 0.08 {
                continue;
            }
            let bottom = top - thickness(seed, x, z, rx, rz, column);
            let y = bottom - size - 4 - tier * 9 - ((n >> 37) % 4) as i32;
            out.push(Fragment {
                center: [x, y, z],
                radius: [
                    size,
                    (size * 3 / 4).max(0),
                    ((size as f64) * (0.65 + ((n >> 41) % 60) as f64 / 100.)).round() as i32,
                ],
                salt: n,
            });
        }
    }
    out
}

impl Fragment {
    /// Flat intersecting fracture planes make angular broken earth, never ellipsoids.
    pub fn contains(&self, [x, y, z]: [i32; 3]) -> bool {
        let [cx, cy, cz] = self.center;
        if self.radius[0] == 0 {
            return [x, y, z] == self.center;
        }
        let [rx, ry, rz] = self.radius.map(|v| v as f64 + 0.35);
        let (u, v, w) = (
            (x - cx) as f64 / rx,
            (y - cy) as f64 / ry,
            (z - cz) as f64 / rz,
        );
        let flip = if self.salt & 1 == 0 { 1. } else { -1. };
        let skew = 0.12 + ((self.salt >> 8) % 21) as f64 / 100.;
        (u + v * skew).abs() <= 1.
            && (w - v * skew * flip).abs() <= 1.
            && v.abs() <= 1.
            && u * flip * 0.72 + v * 0.65 + w * 0.63 <= 1.13
            && -u * 0.51 - v * 0.73 + w * flip * 0.87 <= 1.24
            && u * 0.88 - v * 0.38 - w * 0.72 <= 1.25
            && -u * flip * 0.79 + v * 0.81 - w * 0.39 <= 1.29
    }
}

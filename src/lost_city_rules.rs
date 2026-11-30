//! MIT: McJty, Lost Cities. DamageArea's seeded explosions/attenuation and
//! QualityRandom are ported; the host replaces Java's block palette and city predicate.
use crate::regions;
pub struct JavaRandom(u64);
impl JavaRandom {
    pub fn new(seed: i64) -> Self {
        Self((seed as u64 ^ 0x5deece66d) & ((1 << 48) - 1))
    }
    fn bits(&mut self, n: u32) -> u32 {
        self.0 = (self.0.wrapping_mul(0x5deece66d).wrapping_add(11)) & ((1 << 48) - 1);
        (self.0 >> (48 - n)) as u32
    }
    pub fn float(&mut self) -> f64 {
        self.bits(24) as f64 / (1 << 24) as f64
    }
    pub fn int(&mut self, b: u32) -> i32 {
        if b.is_power_of_two() {
            return ((b as u64 * self.bits(31) as u64) >> 31) as i32;
        }
        loop {
            let bits = self.bits(31);
            let v = bits % b;
            if bits.wrapping_sub(v).wrapping_add(b - 1) < 1 << 31 {
                return v as i32;
            }
        }
    }
}
pub struct QualityRandom {
    u: u64,
    v: u64,
    w: u64,
}
impl QualityRandom {
    pub fn new(seed: i64) -> Self {
        let mut r = Self {
            u: seed as u64 ^ 4101842887655102017,
            v: 4101842887655102017,
            w: 1,
        };
        r.long();
        r.v = r.u;
        r.long();
        r.w = r.v;
        r.long();
        r
    }
    pub fn long(&mut self) -> u64 {
        self.u = self
            .u
            .wrapping_mul(2862933555777941757)
            .wrapping_add(7046029254386353087);
        self.v ^= self.v >> 17;
        self.v ^= self.v << 31;
        self.v ^= self.v >> 8;
        self.w = 4294957665u64
            .wrapping_mul(self.w & 0xffffffff)
            .wrapping_add(self.w >> 32);
        let mut x = self.u ^ (self.u << 21);
        x ^= x >> 35;
        x ^= x << 4;
        x.wrapping_add(self.v) ^ self.w
    }
    pub fn float(&mut self) -> f64 {
        (self.long() >> 40) as f64 / (1 << 24) as f64
    }
    pub fn int(&mut self, b: u32) -> i32 {
        if b.is_power_of_two() {
            return ((b as u64 * (self.long() >> 33)) >> 31) as i32;
        }
        loop {
            let bits = (self.long() >> 33) as u32;
            let v = bits % b;
            if bits.wrapping_sub(v).wrapping_add(b - 1) < 1 << 31 {
                return v as i32;
            }
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Explosion {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub radius: i32,
}
pub fn explosions(seed: i64, cx: i32, cz: i32) -> Vec<Explosion> {
    let mut out = Vec::new();
    for x in cx - 3..=cx + 3 {
        for z in cz - 3..=cz + 3 {
            if regions::at(seed, x * 16 + 8, z * 16 + 8) != 3 {
                continue;
            }
            for (zs, xs, chance, minr, maxr, miny, maxy) in [
                (295075153i64, 797003437i64, 0.045, 15, 35, 79, 105),
                (1400305337, 573259391, 0.25, 5, 17, 77, 120),
            ] {
                let mut r = JavaRandom::new(
                    seed.wrapping_add((z as i64).wrapping_mul(zs))
                        .wrapping_add((x as i64).wrapping_mul(xs)),
                );
                if r.float() < chance {
                    let radius = minr + r.int((maxr - minr) as u32);
                    let a = x * 16 + r.int(16);
                    let y = miny + r.int((maxy - miny) as u32);
                    let b = z * 16 + r.int(16);
                    out.push(Explosion {
                        x: a,
                        y,
                        z: b,
                        radius,
                    });
                }
            }
        }
    }
    out
}
pub fn damage(explosions: &[Explosion], x: i32, y: i32, z: i32) -> f64 {
    explosions
        .iter()
        .map(|e| {
            let d = (((x - e.x) as f64 + 0.5).powi(2)
                + ((y - e.y) as f64 + 0.5).powi(2)
                + ((z - e.z) as f64 + 0.5).powi(2))
            .sqrt();
            3. * (1. - d / e.radius as f64).max(0.)
        })
        .sum()
}
// Railway's default ten-chunk lattice and three floor depth. The Java branch
// selector's bends are represented by a connected native orthogonal junction.
pub fn railway(cx: i32, cz: i32) -> (bool, bool, bool) {
    let mx = (cx + 1).rem_euclid(20);
    let mz = (cz + 1).rem_euclid(20);
    (
        mz == 0 || mz == 10,
        mx == 0 || mx == 10,
        (mx == 0 && mz == 10) || (mx == 10 && (mz == 0 || mz == 10)),
    )
}

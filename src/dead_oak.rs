//! Rare, tall skeletal pale oaks with curved limbs and pointed twigs.
use crate::regions::hash;
pub fn tree(seed: i64, x: i32, y: i32, z: i32) -> Vec<([i32; 3], &'static str)> {
    let n = hash(seed ^ 0x5deca, x, z);
    let height = 15 + (n % 8) as i32;
    let mut blocks = Vec::new();
    for dy in 1..=height {
        blocks.push(([x, y + dy, z], "y"));
        if dy < height / 2 {
            blocks.push(([x + 1, y + dy, z], "y"));
        }
    }
    for i in 0..6 {
        let k = hash(seed ^ n as i64, i, 1);
        let angle = i as f64 * std::f64::consts::TAU / 6. + ((k % 50) as f64 / 100.);
        let length = 7. + ((k >> 12) % 7) as f64;
        let root = y + height / 3 + ((k >> 25) % (height as u64 / 3)) as i32;

        for step in 0..=28 {
            let t = step as f64 / 28.;
            let at = [
                x + (angle.cos() * length * t).round() as i32,
                root + (2. * t + (height as f64 * 0.48) * t * t).round() as i32,
                z + (angle.sin() * length * t).round() as i32,
            ];
            // One voxel at each curve sample; diagonal end twigs may meet at edges.
            // A short thicker root tapers into thin single-voxel limbs.
            blocks.push((at, "y"));
            if t < 0.30 {
                blocks.push(([at[0], at[1] - 1, at[2]], "y"));
            }

            if step == 17 || step == 22 {
                let q = [
                    at[0] - (angle.sin() * 2.).round() as i32,
                    at[1] + 3,
                    at[2] + (angle.cos() * 2.).round() as i32,
                ];
                for j in 1..=3 {
                    let t = j as f64 / 3.;
                    blocks.push((
                        std::array::from_fn(|i| {
                            (at[i] as f64 + (q[i] - at[i]) as f64 * t).round() as i32
                        }),
                        "y",
                    ));
                }
            }
        }
    }
    blocks
}

//! Bent redbark boughs and layered, broad crowns, shared by saplings and worldgen.
use crate::terrain::hash;
use std::collections::BTreeMap;
pub type Pos = [i32; 3];
// 0 vertical log, 1 X bough, 2 Z bough, 3 leaf, 4 fruit, 5..8 attached vines.
pub fn shape(seed: i64, root: Pos, hanging: bool) -> Vec<(Pos, usize)> {
    let [x, y, z] = root;
    let roll = hash(seed, x, z);
    let turn = (roll % 4) as usize;
    let rotate = |a: i32, b: i32| match turn {
        0 => (a, b),
        1 => (-b, a),
        2 => (-a, -b),
        _ => (b, -a),
    };
    let mut out = BTreeMap::new();
    // Three lopsided umbrella crowns, with long outward branches and visible sky gaps.
    let crowns = [(2, 6, 0, 4), (-2, 5, 1, 3), (0, 7, -2, 3)];
    for (cx, cy, cz, r) in crowns {
        for dx in -r..=r {
            for dz in -r..=r {
                for dy in -1i32..=1 {
                    if dx * dx + dz * dz + dy.abs() * 5 > r * r {
                        continue;
                    }
                    let (a, b) = rotate(cx + dx, cz + dz);
                    let p = [x + a, y + cy + dy, z + b];
                    let n = hash(seed ^ i64::from(cy + dy), p[0], p[2]);
                    if dy == 1 && n % 6 == 0 {
                        continue;
                    }
                    out.insert(p, if n % 9 == 0 { 4 } else { 3 });
                }
            }
        }
    }
    // A crooked lower trunk, then three forked branches supporting the canopy.
    for (a, h, b) in [
        (0, 0, 0),
        (0, 1, 0),
        (0, 2, 0),
        (1, 2, 0),
        (1, 3, 0),
        (1, 4, 0),
        (1, 5, 0),
        (2, 5, 0),
        (3, 5, 0),
        (-1, 2, 0),
        (-1, 3, 0),
        (-2, 3, 0),
        (-2, 4, 0),
        (-2, 4, 1),
        (0, 3, 0),
        (0, 4, 0),
        (0, 4, -1),
        (0, 4, -2),
        (0, 5, -2),
        (0, 6, -2),
    ] {
        let (a, b) = rotate(a, b);
        let axis = if h < 3 {
            0
        } else if a.abs() > b.abs() {
            1
        } else {
            2
        };
        out.insert([x + a, y + h, z + b], axis);
    }
    if hanging {
        let leafs: Vec<_> = out
            .iter()
            .filter(|(_, v)| **v >= 3)
            .map(|(p, _)| *p)
            .collect();
        for p in leafs {
            if hash(seed ^ 713, p[0], p[2]) % 4 != 0 {
                continue;
            }
            for (dx, dz, face) in [(1, 0, 7), (-1, 0, 8), (0, 1, 5), (0, -1, 6)] {
                let q = [p[0] + dx, p[1], p[2] + dz];
                if out.contains_key(&q) || out.contains_key(&[q[0], q[1] + 1, q[2]]) {
                    continue;
                }
                for drop in 0..2 + (hash(seed, q[0], q[2]) % 3) as i32 {
                    let v = [q[0], q[1] - drop, q[2]];
                    if out.contains_key(&v) {
                        break;
                    }
                    out.insert(v, face);
                }
            }
        }
    }
    out.into_iter().collect()
}
pub const STATES: [&str; 9] = [
    "strangely_charming:redbark_log[axis=y]",
    "strangely_charming:redbark_log[axis=x]",
    "strangely_charming:redbark_log[axis=z]",
    "strangely_charming:redbark_leaves[persistent=true]",
    "strangely_charming:redbark_leaves_fruiting[persistent=true]",
    "minecraft:vine[north=true]",
    "minecraft:vine[south=true]",
    "minecraft:vine[west=true]",
    "minecraft:vine[east=true]",
];

//! The generator and the gates use the same world-space landmarks. There is no
//! nearest-structure scan, chunk ticket, or second copy of a destination.
use crate::{
    rooms::Rooms,
    terrain::{circle, hash, surface},
};
use mod_api::{BlockKey, BlockState, ChunkAccess, Registrar};
use crate::temple_masonry::{Masonry, arch_rise};
pub type Pos = [i32; 3];
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Sanctuary,
    Vault,
    Cairn,
    Circle,
    Chambers,
    Oasis,
    Ship,
    Shrine,
}
use Kind::*;
pub const ROUTES: [Kind; 8] = [
    Sanctuary, Vault, Cairn, Circle, Chambers, Oasis, Ship, Shrine,
];
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Sanctuary => "Floating Sanctuary",
            Vault => "Progenitor Vault",
            Cairn => "Cairn Temple",
            Circle => "Briar Rune Circle",
            Chambers => "Buried Jungle Chambers",
            Oasis => "Strange Water Oasis",
            Ship => "Redbark Airship",
            Shrine => "Eight Arch Shrine",
        }
    }
}
#[derive(Clone, Copy)]
pub struct Site {
    pub kind: Kind,
    pub center: Pos,
}
pub fn add([x, y, z]: Pos, [a, b, c]: Pos) -> Pos {
    [x + a, y + b, z + c]
}
impl Site {
    pub fn landing(self) -> Pos {
        let dz = match self.kind {
            Sanctuary => 9,
            Vault => -4,
            Cairn => 8,
            Oasis => 11,
            Ship => 2,
            _ => 0,
        };
        add(self.center, [0, 1, dz])
    }
    pub fn key(self) -> Pos {
        add(self.landing(), [2, 0, 0])
    }
}
fn grid(v: i32, offset: i32) -> i32 {
    (v - offset + 192).div_euclid(384) * 384 + offset
}
pub fn local_circle(seed: i64, x: i32, z: i32) -> Site {
    let (a, y, b, _) = circle(seed, x, z);
    Site {
        kind: Circle,
        center: [a, y, b],
    }
}
// A loose district grid guarantees all eight trips exist. Vary the sites within
// each district, leaving the original circle and landing plaza clear.
fn center_xz(seed: i64, x: i32, z: i32, ox: i32, oz: i32, spread: i32) -> (i32, i32) {
    let (a, b) = (grid(x, ox), grid(z, oz));
    let fits = |x, z| {
        [-64, 0, 64].iter().all(|dx| {
            [-64, 0, 64]
                .iter()
                .all(|dz| crate::regions::at(seed, x + dx, z + dz) == 0)
        })
    };
    let (a, b) = if fits(a, b) {
        (a, b)
    } else {
        let mut candidates: Vec<_> = (-7i32..=7)
            .flat_map(|dx| (-7i32..=7).map(move |dz| (dx, dz)))
            .collect();
        candidates.sort_by_key(|&(dx, dz)| dx * dx + dz * dz);
        candidates
            .into_iter()
            .map(|(dx, dz)| (a + dx * 384, b + dz * 384))
            .find(|&(x, z)| fits(x, z))
            .unwrap_or((a, b))
    };
    let roll = hash(seed ^ 0x62d4, a, b);
    let span = (spread * 2 + 1) as u64;
    (
        a + (roll % span) as i32 - spread,
        b + ((roll >> 24) % span) as i32 - spread,
    )
}
pub fn island_conflicts(seed: i64, x: i32, top: i32, z: i32, radius: i32) -> bool {
    let (a, b) = center_xz(seed, x, z, 192, 192, 5);
    (a - x).abs() < radius + 39
        && (b - z).abs() < radius + 35
        && top - 32 < surface(seed, a, b) + 72
}
pub fn sanctuary(seed: i64, gx: i32, gz: i32) -> Option<Site> {
    let k = hash(seed ^ 48319, gx, gz);
    if (gx, gz) != (0, 0) && k % 4 != 0 {
        return None;
    }
    let (x, z, y, _, _) = crate::terrain::island(seed, gx, gz)?;
    Some(Site {
        kind: Sanctuary,
        center: [x, y, z],
    })
}

/// Vaults share the exact circle candidate and eligibility rules used at the surface.
/// Enumerate every nearby anchor so loot initialization never depends on which
/// district a player approaches from.
pub fn vaults_near(seed: i64, x: i32, z: i32, radius: i32) -> Vec<Site> {
    let mut sites = Vec::new();
    for gx in (x - radius).div_euclid(192)..=(x + radius).div_euclid(192) {
        for gz in (z - radius).div_euclid(192)..=(z + radius).div_euclid(192) {
            let (a, _, b, k) = circle(seed, gx * 192 + 8, gz * 192 + 8);
            if (a - x).abs() <= radius
                && (b - z).abs() <= radius
                && crate::regions::at(seed, a, b) == 0
                && crate::runic_sites::allowed(seed, a, b, k)
            {
                sites.push(Site { kind: Vault, center: [a, 18, b] });
            }
        }
    }
    sites
}

pub fn destination(k: Kind, seed: i64, x: i32, z: i32) -> Option<Site> {
    if k == Vault {
        let (a, b) = center_xz(seed, x, z, 96, 18, 24);
        return crate::runic_sites::nearest(seed, a, b)
            .filter(|[cx, _, cz]| crate::regions::at(seed, *cx, *cz) == 0)
            .map(|[cx, _, cz]| Site { kind: Vault, center: [cx, 18, cz] });
    }
    if k == Circle {
        // Pair adjacent cells so this route never points back into the same ring.
        let paired = local_circle(seed, (x.div_euclid(192) ^ 1) * 192, z);
        let fits = |site: Site| {
            RING_TEST.iter().all(|&(dx, dz)| {
                crate::regions::at(seed, site.center[0] + dx, site.center[2] + dz) == 0
            })
        };
        const RING_TEST: [(i32, i32); 5] = [(0, 0), (10, 10), (10, -10), (-10, 10), (-10, -10)];
        if fits(paired) && {
            let (a, _, b, k) = circle(seed, paired.center[0], paired.center[2]);
            crate::runic_sites::allowed(seed, a, b, k)
        } {
            return Some(paired);
        }
        return (-12..=12)
            .flat_map(|dx| (-12..=12).map(move |dz| local_circle(seed, x + dx * 192, z + dz * 192)))
            .filter(|s| s.center[0] != x || s.center[2] != z)
            .filter(|s| {
                fits(*s) && {
                    let (a, _, b, k) = circle(seed, s.center[0], s.center[2]);
                    crate::runic_sites::allowed(seed, a, b, k)
                }
            })
            .min_by_key(|s| {
                (s.center[0] as i64 - x as i64).pow(2) + (s.center[2] as i64 - z as i64).pow(2)
            });
    }
    if k == Sanctuary {
        let (gx, gz) = (
            x.div_euclid(crate::terrain::ISLAND_SPACING),
            z.div_euclid(crate::terrain::ISLAND_SPACING),
        );
        return Some((-4..=4)
            .flat_map(|a| (-4..=4).filter_map(move |b| sanctuary(seed, gx + a, gz + b)))
            .min_by_key(|s| (s.center[0] - x).pow(2) + (s.center[2] - z).pow(2))
            .unwrap_or(Site {
                kind: k,
                center: [58, 162, 44],
            }));
    }
    let (ox, oz) = match k {
        Vault => (96, 18),
        Cairn => (192, 192),
        Chambers => (292, 70),
        Oasis => (0, 192),
        Ship => (192, 0),
        Shrine => (0, 96),
        _ => unreachable!(),
    };
    let spread = match k {
        Vault | Chambers | Ship => 24,
        Cairn => 5,
        _ => 7,
    };
    let (a, b) = center_xz(seed, x, z, ox, oz, spread);
    let y = match k {
        Vault => 18,
        Chambers => 24,
        Ship => 228,
        Cairn => surface(seed, a, b) + 47,
        _ => surface(seed, a, b),
    };
    Some(Site {
        kind: k,
        center: [a, y, b],
    })
}
pub const GUARDS: [Pos; 3] = [[-4, 0, 3], [12, 0, 0], [0, 0, 24]];
const MATERIALS: &[&str] = &[
    "minecraft:air",
    "strangely_charming:temple_ashlar_bricks",
    "strangely_charming:temple_ashlar_cracked",
    "strangely_charming:temple_ashlar_pillar",
    "strangely_charming:temple_ashlar_chiseled",
    "strangely_charming:temple_ashlar_polished",
    "minecraft:tuff",
    "minecraft:grass_block",
    "minecraft:podzol",
    "minecraft:water",
    "minecraft:calcite",
    "strangely_charming:redbark_planks",
    "strangely_charming:redbark_log",
    "minecraft:red_wool",
    "minecraft:ochre_froglight",
    "minecraft:mangrove_fence",
    "minecraft:stone_bricks",
    "strangely_charming:sentinel_seal",
    "minecraft:smooth_basalt",
    "minecraft:cyan_stained_glass",
    "minecraft:dirt",
    "minecraft:stone_bricks",
    "minecraft:ladder",
    "minecraft:iron_trapdoor",
    "minecraft:short_grass",
    "minecraft:leaf_litter",
    "strangely_charming:red_briar",
    "strangely_charming:red_mud",
    "strangely_charming:packed_red_mud",
    "strangely_charming:temple_ashlar_polished",
    "strangely_charming:temple_ashlar_mossy",
    "strangely_charming:temple_ashlar_debris",
    "strangely_charming:temple_ashlar_brazier",
    "strangely_charming:ashlar_rune_surface",
    "strangely_charming:temple_ashlar_wall",
];
pub fn site_cache(seed: i64, site: Site) -> bool {
    let (salt, chance) = match site.kind {
        Chambers => (0x1421f, 42),
        Ship => (0x29751, 27),
        Cairn => (0x1826a, 15),
        Shrine => (0x133c2, 12),
        Oasis => (0x82d91, 7),
        _ => return false,
    };
    crate::outerlands_cache::selected(seed, site.center, salt, chance)
}

pub fn cairn_trial(site: Site) -> Pos {
    add(site.center, [4, 1, 4])
}

pub struct Builder {
    keys: Vec<BlockKey>,
    fixtures: [BlockKey; 2],
    retinue_seal: BlockKey,
    tree_keys: Vec<BlockKey>,
    vault: Rooms,
    jungle: Rooms,
}
impl Builder {
    pub fn new(r: &mut dyn Registrar) -> Self {
        Self {
            keys: MATERIALS.iter().map(|s| r.block_key(s)).collect(),
            fixtures: ["minecraft:chest", "strangely_charming:castle_boss"]
                .map(|id| r.block_key(id)),
            retinue_seal: r.block_key(crate::briar_rituals::RETINUE_SEAL),
            tree_keys: crate::trees::STATES
                .iter()
                .map(|s| r.block_key(s.split('[').next().unwrap()))
                .collect(),
            vault: Rooms::new(r, crate::structure_data::VAULT),
            jungle: Rooms::new(r, crate::structure_data::JUNGLE),
        }
    }
    fn grove(&self, c: &mut dyn ChunkAccess, site: Site, seed: i64) {
        let [cx, _, cz] = site.center;
        let states: Vec<_> = crate::trees::STATES
            .iter()
            .zip(&self.tree_keys)
            .map(|(id, &key)| {
                let props = id.split_once('[').unwrap().1.trim_end_matches(']');
                let (k, v) = props.split_once('=').unwrap();
                c.state_with(key, &[(k, v)])
            })
            .collect();
        let (bx, bz) = (c.pos().x * 16, c.pos().z * 16);
        // Normal eleven-block grove anchors, rooted on the actual reshaped shore.
        for gx in (bx - 9).div_euclid(11)..=(bx + 24).div_euclid(11) {
            for gz in (bz - 9).div_euclid(11)..=(bz + 24).div_euclid(11) {
                let roll = hash(seed ^ 733, gx, gz);
                if roll % 4 == 0 {
                    continue;
                }
                let x = gx * 11 + (roll % 9) as i32;
                let z = gz * 11 + ((roll >> 12) % 9) as i32;
                let radius = ((x - cx) as f64).hypot((z - cz) as f64);
                if !(17.0..=41.0).contains(&radius) {
                    continue;
                }
                let ground = surface(seed, x, z);
                let edge = oasis_edge(x - cx, z - cz);
                let coast = ((radius - edge) / 5.).clamp(0., 1.);
                let y =
                    site.center[1] + ((ground - site.center[1]) as f64 * coast).round() as i32 + 1;
                for (p, m) in crate::trees::shape(seed, [x, y, z], true) {
                    c.set_block(p, states[m]);
                }
            }
        }
    }

    // The highest-surface teleport rule must still lead into buried sites.
    fn entrance(&self, c: &mut dyn ChunkAccess, site: Site, seed: i64) {
        let [x, bottom, z] = site.landing();
        let top = surface(seed, x, z);
        let support = c.state(self.keys[21]);
        let air = c.state(self.keys[0]);
        let ladder = c.state_with(self.keys[22], &[("facing", "west")]);
        let hatch = c.state_with(
            self.keys[23],
            &[("half", "bottom"), ("open", "true"), ("facing", "west")],
        );
        for y in bottom..=top {
            c.set_block([x + 1, y, z], support);
            c.set_block([x, y, z], ladder);
            c.set_block([x - 1, y, z], air);
        }
        c.set_block([x, top + 1, z], hatch);
        c.set_block([x + 1, top + 1, z], air);
    }

    pub fn caches(&self) -> Vec<(Kind, Pos)> {
        self.vault
            .caches
            .iter()
            .map(|&v| (Vault, v))
            .chain(self.jungle.caches.iter().map(|&v| (Chambers, v)))
            .collect()
    }
    pub fn generate(&self, c: &mut dyn ChunkAccess, masonry: &Masonry) {
        let seed = c.seed();
        let (bx, bz) = (c.pos().x * 16, c.pos().z * 16);
        let states: Vec<_> = self.keys.iter().map(|&k| c.state(k)).collect();
        let cx = bx + 8;
        let cz = bz + 8;
        // No shaft or hatch: the circle above is the only surface landmark.
        for site in vaults_near(seed, cx, cz, 54) {
            self.vault.place(c, site.center);
            for guard in GUARDS {
                c.set_block(add(site.center, guard), states[17]);
            }
        }
        for kind in [Cairn, Chambers, Oasis, Ship, Shrine] {
            let Some(site) = destination(kind, seed, cx, cz) else { continue; };
            let [a, _, b] = site.center;
            if (a - cx).abs() > 54 || (b - cz).abs() > 54 {
                continue;
            }
            match kind {
                Chambers => {
                    self.jungle.place(c, site.center);
                    for &offset in &self.jungle.caches {
                        let at = add(site.center, offset);
                        if site_cache(seed, site) {
                            crate::outerlands_cache::spawner(
                                c, add(at, [0, 0, -2]), "minecraft:cave_spider", true,
                            );
                        } else {
                            c.set_block(at, states[0]);
                        }
                    }
                }
                Ship => crate::ships::place(c, site),
                _ => {
                    for x in bx..bx + 16 {
                        for z in bz..bz + 16 {
                            landscape(c, &states, masonry, site, seed, x, z);
                        }
                    }
                }
            }
            if matches!(kind, Cairn | Shrine) {
                c.set_block(crate::briar_rituals::seal(site), c.state(self.retinue_seal));
            }
            if site_cache(seed, site) && matches!(kind, Cairn | Shrine | Oasis) {
                let chest = c.state(self.fixtures[0]);
                let at = add(site.center, if kind == Oasis { [0, 1, 12] } else { [4, 1, 0] });
                let below = |[x, y, z]: Pos| [x, y - 1, z];
                c.set_block(below(at), states[1]);
                crate::outerlands_cache::chest(c, at, chest, 0);
                if kind == Oasis {
                    let guard = add(at, [2, 0, 0]);
                    c.set_block(below(guard), states[1]);
                    crate::outerlands_cache::spawner(c, guard, "minecraft:husk", true);
                }
            }
            if kind == Cairn && crate::outerlands_cache::selected(seed, site.center, 0x494e1, 21) {
                c.set_block(cairn_trial(site), c.state(self.fixtures[1]));
            }
            // Buried vaults retain their sealed archaeological entrance; no surface ladder.
            if kind == Chambers {
                self.entrance(c, site, seed);
            }
            if kind == Oasis {
                self.grove(c, site, seed);
            }
        }
    }
}
// Write one clipped world column. Local offsets keep structure silhouettes consistent across chunk edges.
fn landscape(
    c: &mut dyn ChunkAccess,
    s: &[BlockState],
    masonry: &Masonry,
    site: Site,
    seed: i64,
    x: i32,
    z: i32,
) {
    let [cx, base, cz] = site.center;
    let (dx, dz) = (x - cx, z - cz);
    let (ax, az) = (dx.abs(), dz.abs());
    let r = (dx as f64).hypot(dz as f64);
    let grain = hash(seed, x, z);
    let stone = if grain % 8 == 0 { 2 } else { 1 };
    if matches!(site.kind, Cairn | Oasis | Shrine) {
        let (a, _, b, _) = circle(seed, x, z);
        if (x - a).abs().max((z - b).abs()) <= 10 {
            return;
        }
    }
    let put = |c: &mut dyn ChunkAccess, dy: i32, m: usize| {
        c.set_block([x, base + dy, z], s[m]);
    };
    match site.kind {
        Cairn => {
            let extent = 42. + 2. * (dx as f64 * 0.23).sin() + 1.6 * (dz as f64 * 0.29).cos();
            if r > extent {
                return;
            }
            let ground = surface(seed, x, z) - base;
            let slope = ((extent - r) / (extent - 15.)).clamp(0., 1.);
            let top = (ground as f64 * (1. - slope)).round() as i32;
            for y in ground.min(top)..=top {
                put(
                    c,
                    y,
                    if y == top && r > 18. {
                        if grain % 5 == 0 { 6 } else { 7 }
                    } else if y >= top - 2 && r < 19. {
                        if y == top && (14. ..=17.).contains(&r) {
                            if grain % 5 == 0 { 27 } else { 28 }
                        } else if y == top && r >= 17. && grain % 5 == 0 {
                            31
                        } else {
                            stone
                        }
                    } else {
                        6
                    },
                );
            }
            for y in top + 1..=(ground + 10).max(top + 3) {
                put(c, y, 0);
            }
            if ax <= 12 && az <= 11 {
                put(c, 0, if ax <= 2 { 29 } else { stone });
            }
            if (az == 9 || az == 10) && ax <= 12 {
                let inner = arch_rise(10, ax);
                let outer = arch_rise(12, ax);
                let low = if ax >= 10 { 1 } else { 10 + inner };
                for y in low..=10 + outer {
                    let state = if (1..10).contains(&ax) && y == low {
                        masonry.soffit(false, dx, arch_rise(10, ax - 1) > inner)
                    } else if ax > 1 && az == 10 && y == 10 + outer {
                        masonry.coping(dx, arch_rise(12, ax - 1) > outer)
                    } else if ax == 10 && dz == 9 && y == 3 {
                        s[33]
                    } else if ax >= 10 && y < 10 {
                        s[3]
                    } else if dx == 0 {
                        s[4]
                    } else {
                        s[stone]
                    };
                    c.set_block([x, base + y, z], state);
                }
            }
            if ax == 8 && [0, 5].contains(&az) {
                put(c, 1, 32);
            }
            if ax == 11 && (2..=5).contains(&az) {
                put(c, 1, 34);
            }
            if ax <= 3 && az <= 2 {
                put(c, 1, if dz == 0 { 29 } else { 4 });
                if dx == 0 && dz == 0 {
                    put(c, 2, 5);
                }
            }
            if (10..=13).contains(&ax) && (11..=13).contains(&az) && grain % 5 < 2 {
                c.set_block([x, base + top + 1, z], masonry.fallen_stone(grain >> 12));
            }
        }
        Oasis => {
            let edge = oasis_edge(dx, dz);
            if r > edge + 5. {
                return;
            }
            let ground = surface(seed, x, z) - base;
            let coast = ((r - edge) / 5.).clamp(0., 1.);
            let top = (ground as f64 * coast).round() as i32;
            let wet_floor = oasis_wet_floor(dx, dz);
            let water = wet_floor.is_some();
            let floor = wet_floor.unwrap_or(top);
            let side_floor = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                .into_iter().filter_map(|(ox, oz)| oasis_wet_floor(dx + ox, dz + oz)).min();
            for y in ground.min(floor) - 2..=floor {
                put(
                    c,
                    y,
                    if (y == floor && water) || (y >= floor - 2 && y <= -1 && side_floor.is_some_and(|bed| bed < y)) {
                        27
                    } else if y == floor {
                        7
                    } else if y >= floor - 2 {
                        20
                    } else {
                        6
                    },
                );
            }
            for y in floor + 1..=(ground + 10).max(top + 3) {
                put(c, y, if water && y <= -1 { 9 } else { 0 });
            }
            // Replant after shore grading, which would otherwise erase the base vegetation.
            if !water && r > edge - 1. && grain % 3 != 0 {
                put(
                    c,
                    floor + 1,
                    if grain % 11 == 0 {
                        26
                    } else if grain % 4 == 0 {
                        25
                    } else {
                        24
                    },
                );
            }
        }
        Ship => {}
        Shrine => {
            if r > 14. {
                return;
            }
            let ground = surface(seed, x, z) - base;
            let edge = ((r - 10.) / 4.).clamp(0., 1.);
            let top = (ground as f64 * edge).round() as i32;
            for y in ground.min(top)..=top {
                put(
                    c,
                    y,
                    if r < 4. {
                        29
                    } else if (7.5..9.5).contains(&r) {
                        if grain % 6 == 0 { 30 } else { stone }
                    } else if (5. ..7.5).contains(&r) && grain % 4 == 0 {
                        if grain % 8 == 0 { 27 } else { 28 }
                    } else {
                        8
                    },
                );
            }
            for y in top + 1..=(ground + 11).max(top + 2) {
                put(c, y, 0);
            }
            for (a, b) in [
                (0i32, -8i32),
                (6, -6),
                (8, 0),
                (6, 6),
                (0, 8),
                (-6, 6),
                (-8, 0),
                (-6, -6),
            ] {
                let along_z = a.abs_diff(0) > b.abs_diff(0);
                let (u, v) = if along_z {
                    (dz - b, dx - a)
                } else {
                    (dx - a, dz - b)
                };
                if v == 0 && u.abs() <= 2 {
                    if u.abs() == 2 {
                        for y in 1..=4 {
                            put(c, y, if y == 4 { 4 } else { 3 });
                        }
                    }
                    put(c, 5, if u == 0 { 33 } else { stone });
                    if u == 0 && (a == 0 || b == 0) {
                        put(c, 6, 32);
                    }
                    if u.abs() < 2 {
                        c.set_block([x, base + 4, z], masonry.soffit(along_z, u, u != 0));
                    }
                }
            }
        }
        _ => {}
    }
}

fn oasis_wet_floor(dx: i32, dz: i32) -> Option<i32> {
    let radius = f64::from(dx).hypot(f64::from(dz));
    let edge = oasis_edge(dx, dz);
    (radius < edge - 3. && !(dx.abs() < 4 && dz >= 8))
        .then_some(if radius < edge - 6. { -3 } else { -2 })
}

fn oasis_edge(dx: i32, dz: i32) -> f64 {
    15. + 1.3 * (dx as f64 * 0.3).sin() + 1.8 * (dz as f64 * 0.28).cos()
}

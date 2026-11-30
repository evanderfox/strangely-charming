//! A cap previews its seed-stable direction and distance. Only pearl travel searches or saves it.
use crate::{progression::Place, regions, terrain};
use mod_api::*;

const RADIUS: i64 = 400;
const CIRCLE: &str = "strangely_charming:rune_circle";
const PRIORITY: [&[&str]; 6] = [
    &["minecraft:stronghold"],
    &["minecraft:ancient_city"],
    &[CIRCLE],
    &[
        "minecraft:village_desert",
        "minecraft:village_plains",
        "minecraft:village_savanna",
        "minecraft:village_snowy",
        "minecraft:village_taiga",
    ],
    &["minecraft:trial_chambers"],
    &["minecraft:trail_ruins"],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, mod_serde::Serialize, mod_serde::Deserialize)]
#[serde(crate = "mod_serde", rename_all = "snake_case")]
pub enum Arrival {
    Stronghold,
    AncientCity,
    RuneCircle,
    Village,
    TrialChamber,
    TrailRuins,
    Other,
    Empty,
}

impl Arrival {
    pub fn caption(self, dimension: &str) -> Option<&'static str> {
        if self == Self::Empty && matches!(dimension, "minecraft:the_end" | "minecraft:the_nether") {
            None
        } else {
            Some(self.message())
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Stronghold => "stronghold",
            Self::AncientCity => "ancient city",
            Self::RuneCircle => "rune circle",
            Self::Village => "village",
            Self::TrialChamber => "trial chamber",
            Self::TrailRuins => "trail ruins",
            Self::Other => "structure",
            Self::Empty => "rune destination",
        }
    }

    fn message(self) -> &'static str {
        match self {
            Self::Stronghold => "You feel an otherworldly presence deep underground...",
            Self::AncientCity => "You feel a dark presence deep underground...",
            Self::RuneCircle => "You found another rune circle!",
            Self::Village => "The rune circle sent you to a quaint village!",
            Self::TrialChamber => "The wind feels strange here.",
            Self::TrailRuins => "You feel as though there are old ruins underfoot.",
            Self::Other => "You wonder why it sent you to this spot.",
            Self::Empty => "Maybe something used to be here.",
        }
    }
}

const MARKS: [Arrival; 6] = [
    Arrival::Stronghold,
    Arrival::AncientCity,
    Arrival::RuneCircle,
    Arrival::Village,
    Arrival::TrialChamber,
    Arrival::TrailRuins,
];

pub fn direction(dx: f64, dz: f64) -> &'static str {
    let index = (dx.atan2(-dz).to_degrees() / 45.).round() as i32;
    [
        "north",
        "northeast",
        "east",
        "southeast",
        "south",
        "southwest",
        "west",
        "northwest",
    ][index.rem_euclid(8) as usize]
}

fn horizontal_distance_sq(a: [i32; 3], b: [i32; 3]) -> i64 {
    (i64::from(a[0]) - i64::from(b[0])).pow(2) + (i64::from(a[2]) - i64::from(b[2])).pow(2)
}

pub fn preview(h: &dyn ServerHost, level: LevelRef, at: [i32; 3], glyph: u8) -> Option<Place> {
    let seed = level.seed(h)?;
    let dim = level.dimension_id();
    let (dx, dz) = terrain::RING
        .iter()
        .copied()
        .find(|&(dx, dz)| (at[0] - dx).rem_euclid(16) == 7 && (at[2] - dz).rem_euclid(16) == 7)
        .unwrap_or_else(|| {
            // A cap placed by Creative outside a ring faces back toward its imaginary center.
            let state = level.block_state(h, at);
            let meta = h.block_states();
            for (name, direction) in [
                ("north", (0, 1)),
                ("south", (0, -1)),
                ("east", (-1, 0)),
                ("west", (1, 0)),
            ] {
                if state.is_some_and(|state| {
                    state.property(&meta, "facing").ok().flatten() == Some(name)
                }) {
                    return direction;
                }
            }
            (0, -1)
        });
    let salt = match dim {
        "minecraft:the_nether" => 7949,
        "minecraft:the_end" => 15907,
        _ => 0,
    };
    let roll = regions::hash(
        seed ^ salt ^ (i64::from(at[1]) << 8) ^ i64::from(glyph),
        at[0],
        at[2],
    );
    let distance = if roll & 1 == 0 {
        300 + (roll >> 1) % 301
    } else {
        600 + (roll >> 1) % 601
    };
    let scale = distance as f64 / f64::from(dx * dx + dz * dz).sqrt();
    let mut pos = [
        at[0] + (f64::from(dx) * scale).round() as i32,
        0,
        at[2] + (f64::from(dz) * scale).round() as i32,
    ];
    if let Some([min_x, min_z, max_x, max_z]) = level.world_border(h) {
        for (axis, low, high) in [(0, min_x, max_x), (2, min_z, max_z)] {
            let lower = (low.ceil() as i32 + 1).max(-29_999_983);
            let upper = (high.floor() as i32 - 1).min(29_999_983);
            if lower <= upper {
                pos[axis] = pos[axis].clamp(lower, upper);
            }
        }
    }
    Some(Place {
        dimension: dim.into(),
        pos,
        ..Default::default()
    })
}

pub fn resolve(
    cap: [i32; 3],
    mut destination: Place,
    border: Option<[f64; 4]>,
    other: &[String],
    locate: impl Fn(&str, [i32; 3], i32) -> Option<[i32; 3]>,
) -> Place {
    let origin = destination.pos;
    let locate = &locate;
    let within_range = |p: [i32; 3]| {
        horizontal_distance_sq(origin, p) <= RADIUS * RADIUS
            && border.is_none_or(|[x1, z1, x2, z2]| {
                f64::from(p[0]) > x1
                    && f64::from(p[0]) < x2
                    && f64::from(p[2]) > z1
                    && f64::from(p[2]) < z2
            })
    };
    // The locator uses placement cells, not blocks. A bounded search around the center
    // and overlapping samples covers the boundary where vanilla stops at its first ring.
    let nearest = |ids: &[&str], rings| {
        ids.iter()
            .flat_map(|&id| {
                let eligible = |p| {
                    within_range(p) && (id != CIRCLE || horizontal_distance_sq(cap, p) > 18 * 18)
                };
                let center = locate(id, origin, rings).filter(|&p| eligible(p));
                if center.is_some() || id == "minecraft:stronghold" {
                    return center.into_iter().collect::<Vec<_>>();
                }
                [-288, 0, 288]
                    .into_iter()
                    .flat_map(|dx| {
                        [-288, 0, 288].into_iter().filter_map(move |dz| {
                            if dx == 0 && dz == 0 {
                                return None;
                            }
                            let at = [origin[0] + dx, origin[1], origin[2] + dz];
                            locate(id, at, 0).filter(|&p| eligible(p))
                        })
                    })
                    .collect()
            })
            .min_by_key(|&p| horizontal_distance_sq(origin, p))
    };
    for (ids, mark) in PRIORITY.into_iter().zip(MARKS) {
        if let Some(pos) = nearest(ids, 2) {
            destination.pos = if mark == Arrival::RuneCircle {
                [pos[0].div_euclid(16) * 16 + 7, pos[1], pos[2].div_euclid(16) * 16 + 7]
            } else {
                pos
            };
            destination.rune_arrival = Some(mark);
            return destination;
        }
    }
    let selectors = other.iter().map(String::as_str).collect::<Vec<_>>();
    if let Some(pos) = nearest(&selectors, 3) {
        destination.pos = pos;
        destination.rune_arrival = Some(Arrival::Other);
    } else {
        destination.rune_arrival = Some(Arrival::Empty);
    }
    destination
}

pub fn other_structures(h: &dyn ServerHost) -> Vec<String> {
    let mut other = Vec::new();
    let _ = h.visit_registry_entries("minecraft:worldgen/structure", &mut |id| {
        if !PRIORITY.iter().any(|list| list.contains(&id)) {
            other.push(id.to_owned());
        }
        std::ops::ControlFlow::Continue(())
    });
    other
}

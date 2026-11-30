//! Walkable, labeled design samples built with the same masonry as the dungeon.
use super::{
    build::{self, Fixture, Kind, SEAL},
    layout::{self, Basin, FLOORS, LADDER_X, Pos, Rect},
    trial,
};
use mod_api::*;

pub const LEVEL: &str = "strangely_charming:labyrinth_gallery";
pub const WALK: i32 = 65;
pub const ROOF: i32 = WALK + 14;
const BAY: i32 = 64;
const ROW: i32 = 88;
const AISLE: i32 = 31;
pub const CAPTIONS: [[&str; 2]; FLOORS] = [
    ["Everbloom", "Cloister"],
    ["Blackwater", "Ossuary"],
    ["The", "Cinderworks"],
    ["The Hollow", "Crown"],
];

#[derive(Clone, Copy)]
pub enum Design {
    Antechamber,
    Refuge,
    Cache,
    Gauntlet,
    Crossing,
    Nest,
    GuardHall,
    OuterGallery,
    Arena,
    Vault,
}
const DESIGNS: [Design; 10] = [
    Design::Antechamber,
    Design::Refuge,
    Design::Cache,
    Design::Gauntlet,
    Design::Crossing,
    Design::Nest,
    Design::GuardHall,
    Design::OuterGallery,
    Design::Arena,
    Design::Vault,
];
impl Design {
    fn name(self) -> &'static str {
        match self {
            Self::Antechamber => "Antechamber",
            Self::Refuge => "Rest Refuge",
            Self::Cache => "Supply Cache",
            Self::Gauntlet => "Gauntlet Hall",
            Self::Crossing => "Hazard Crossing",
            Self::Nest => "Spawner Nest",
            Self::GuardHall => "Guard Hall",
            Self::OuterGallery => "Outer Gallery",
            Self::Arena => "Boss Arena",
            Self::Vault => "Treasure Vault",
        }
    }
    pub fn center(self) -> i32 {
        match self {
            Self::Antechamber => -LADDER_X,
            Self::Arena => 100,
            Self::Vault => 138,
            _ => 0,
        }
    }
    pub fn bounds(self) -> Rect {
        match self {
            Self::Antechamber => Rect::around([-LADDER_X, 0], 10, 11),
            Self::Gauntlet => Rect::new(-3, 3, -22, 22),
            Self::OuterGallery => Rect::around([0, 0], 16, 17),
            Self::Arena => Rect::new(79, 120, -21, 21),
            Self::Vault => Rect::new(121, 154, -11, 12),
            _ => Rect::around([0, 0], 16, 16),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Exhibit {
    pub floor: usize,
    slot: usize,
    pub design: Design,
}
impl Exhibit {
    pub fn center(self) -> [i32; 2] {
        [self.slot as i32 * BAY, self.floor as i32 * ROW]
    }
    pub fn anchor(self) -> [i32; 2] {
        let [x, z] = self.center();
        [x - self.design.center() * Basin::sign(self.floor), z]
    }
    pub fn at(self, x: i32, y: i32, z: i32) -> Pos {
        layout::world_at(self.anchor(), self.floor, x, y, z)
    }
    pub fn sign(self) -> Pos {
        let [x, z] = self.center();
        [x + 2, WALK, z + self.design.bounds().south + 3]
    }
    pub fn fixtures(self) -> Vec<Fixture> {
        let cells: &[(i32, i32, i32, Kind)] = match self.design {
            Design::Antechamber => &[(-LADDER_X - 7, 0, -6, Kind::Rest)],
            Design::Refuge => &[(7, 0, -7, Kind::Rest)],
            Design::Cache => &[(4, 0, 4, Kind::Supplies)],
            Design::Gauntlet => &[(2, 1, 0, Kind::Nest)],
            Design::Crossing if self.floor == 2 => {
                &[(-8, 3, -8, Kind::Archer), (8, 3, 8, Kind::Magma)]
            }
            Design::Crossing => &[(-8, 3, -8, Kind::Archer), (8, 3, 8, Kind::Archer)],
            Design::Nest if self.floor >= 2 => &[(-4, 0, -4, Kind::Nest), (4, 0, 4, Kind::Nest)],
            Design::Nest => &[(-4, 0, -4, Kind::Nest)],
            Design::GuardHall => &[(-6, 1, -6, Kind::Nest)],
            Design::OuterGallery => &[(-7, 0, -5, Kind::Nest), (8, 0, 6, Kind::Supplies)],
            Design::Arena => &[(100, 1, 0, Kind::Trial)],
            Design::Vault if self.floor == FLOORS - 1 => &[
                (129, 0, -6, Kind::Treasure),
                (136, 0, 7, Kind::Treasure),
                (149, 0, -6, Kind::Treasure),
                (146, 0, 0, Kind::ReturnSign),
            ],
            Design::Vault => &[
                (129, 0, -6, Kind::Treasure),
                (136, 0, 7, Kind::Treasure),
                (149, 0, -6, Kind::Treasure),
            ],
        };
        cells
            .iter()
            .map(|&(x, y, z, kind)| Fixture {
                at: self.at(x, WALK + y, z),
                kind,
            })
            .collect()
    }
}
pub fn exhibits() -> impl Iterator<Item = Exhibit> {
    (0..FLOORS).flat_map(|floor| {
        DESIGNS
            .into_iter()
            .enumerate()
            .map(move |(slot, design)| Exhibit {
                floor,
                slot,
                design,
            })
    })
}
pub fn aisle(z: i32) -> bool {
    (0..FLOORS).any(|f| (z - f as i32 * ROW - AISLE).abs() <= 2)
}
pub fn register(r: &mut dyn Registrar) {
    let generator = build::Gallery::new(r);
    r.register_chunk_generator("labyrinth_gallery", generator);
    r.register_dimension(
        "labyrinth_gallery",
        DimensionSettings {
            min_y: 0,
            height: 256,
            logical_height: 256,
            generator: LEVEL.into(),
            biome: "minecraft:plains".into(),
            has_fixed_time: true,
            day_cycle: "none".into(),
            sky_light_level: 15.,
            ambient_light: 0.18,
            ..Default::default()
        },
    );
}
pub fn enter(h: &mut dyn ServerHost, player: PlayerRef) {
    if let Some(name) = player.name(h).map(str::to_owned) {
        h.commands().run_command(&format!(
            "execute in {LEVEL} run tp {name} 0.5 {WALK} {AISLE}.5 180 0"
        ));
    }
}
fn nearby(players: &[[i32; 3]], [x, _, z]: Pos) -> bool {
    players
        .iter()
        .any(|p| (p[0] - x).abs().max((p[2] - z).abs()) <= 34)
}
pub fn tick(h: &mut dyn ServerHost, t: u64) {
    if t % 20 != 0 {
        return;
    }
    let Some(l) = h.level(LEVEL) else { return };
    let players: Vec<_> = h
        .players()
        .server_players()
        .into_iter()
        .filter(|p| p.level(h).is_some_and(|v| v.dimension_id() == LEVEL))
        .filter_map(|p| p.entity().block_position(h))
        .collect();
    if players.is_empty() {
        return;
    }
    let seed = l.seed(h).unwrap_or(7112026);
    for e in exhibits().filter(|e| nearby(&players, e.sign())) {
        let [x, y, z] = e.sign();
        if l.block(h, [x, y, z]).is_some_and(|b| b.id(h).owned_id() == SEAL) {
            let code = format!("F{}.{:02}", e.floor + 1, e.slot + 1);
            let title = e.design.name();
            let [a, b] = CAPTIONS[e.floor];
            let lines = [code.as_str(), title, a, b].map(|text| mod_json::json!({ "text": text }));
            let text = mod_json::json!({ "messages": lines, "has_glowing_text": true });
            h.commands().run_command(&format!(
                "execute in {LEVEL} run setblock {x} {y} {z} minecraft:dark_oak_sign[rotation=0]{{front_text:{text},back_text:{text}}}"
            ));
        }
        for f in e.fixtures() {
            trial::gallery_fixture(h, l, seed, e.floor, f);
        }
        if t % 40 == 0 && matches!(e.design, Design::Antechamber | Design::Refuge) {
            let [x, y, z] = e.at(e.design.center(), WALK, -5);
            h.commands().run_command(&format!(
                "execute in {LEVEL} run particle minecraft:campfire_cosy_smoke {} {y} {} 1.5 0.06 0.6 0.007 4",
                x as f64 + 0.5,
                z as f64 + 0.5,
            ));
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _};

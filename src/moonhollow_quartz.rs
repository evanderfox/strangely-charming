//! Quartz crystal substrate rules and continuous, seeded underground seams.
use crate::regions;
use mod_api::*;

pub const COLORS: [&str; 16] = [
    "black", "blue", "brown", "cyan", "gray", "green", "light_blue", "light_gray",
    "lime", "magenta", "orange", "pink", "purple", "red", "white", "yellow",
];
pub const SHAFT: &str = "strangely_charming:moonhollow_quartz";
pub const CRYSTAL: &str = "strangely_charming:branching_quartz_crystal";

struct Crystal;
#[mod_api::sunrise_part]
impl BlockPart for Crystal {
    fn can_survive(&self, side: LevelSide<'_>, event: &mut CanSurviveEvent) -> Option<bool> {
        let level = match side {
            LevelSide::Server(level) | LevelSide::Client(level) => level,
        };
        let below = level.block_state([event.pos.x, event.pos.y - 1, event.pos.z])?;
        let name = level.state_block(below)?;
        if matches!(name, "strangely_charming:ash_soil" | "strangely_charming:olivine_sand") {
            Some(true)
        } else {
            None
        }
    }
}

pub fn register(r: &mut dyn Registrar) {
    let crystal = r.block_key(CRYSTAL);
    r.block_part(crystal, Crystal);
}

#[derive(Clone, Copy)]
pub struct Seam {
    height: f64,
    thickness: f64,
    colors: [usize; 2],
}

impl Seam {
    pub fn sample(seed: i64, x: i32, z: i32) -> Option<Self> {
        const CELL: i32 = 128;
        let (gx, gz) = (x.div_euclid(CELL), z.div_euclid(CELL));
        for a in gx - 1..=gx + 1 {
            for b in gz - 1..=gz + 1 {
                let roll = regions::hash(seed ^ 0x669c_2148, a, b);
                if roll % 4 != 0 { continue; }
                let cx = a * CELL + 32 + ((roll >> 4) & 63) as i32;
                let cz = b * CELL + 32 + ((roll >> 10) & 63) as i32;
                let dx = f64::from(x - cx);
                let dz = f64::from(z - cz);
                if dx.abs() > 82. || dz.abs() > 82. { continue; }
                let angle = ((roll >> 16) & 255) as f64 * std::f64::consts::TAU / 256.;
                let (sin, cos) = angle.sin_cos();
                let along = dx * cos + dz * sin;
                let cross = dx * -sin + dz * cos;
                let taper = (1. - (along / 72.).powi(2)).max(0.);
                let bend = regions::noise(seed ^ 0x447d, x, z, 39) * 13.;
                let width = 7. * taper.sqrt();
                if width <= 0. || (cross - bend).abs() >= width { continue; }
                let depth = 18. + ((roll >> 24) & 15) as f64;
                let height = depth + regions::noise(seed ^ 0x1928, x, z, 43) * 9. + along * 0.09;
                let first = ((roll >> 40) & 15) as usize;
                let next = ((roll >> 44) % 15 + 1) as usize;
                let thickness = (1. - ((cross - bend) / width).powi(2)).sqrt() * 2.9;
                return Some(Self { height, thickness, colors: [first, (first + next) % 16] });
            }
        }
        None
    }

    pub fn at(self, seed: i64, x: i32, y: i32, z: i32) -> Option<usize> {
        if (f64::from(y) - self.height).abs() >= self.thickness { return None; }
        let roll = regions::hash(seed ^ (i64::from(y) * 3957), x, z);
        (roll % 100 < 59).then_some(self.colors[((roll >> 16) & 1) as usize])
    }
}

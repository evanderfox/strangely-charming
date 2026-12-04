//! Seeded ground-level hoodoo caves and one-time resident/chest initialization.
use crate::{
    hoodoos::{self, Hoodoo},
    regions,
};
use mod_api::*;

pub fn cache(seed: i64, den: Den) -> bool {
    crate::outerlands_cache::selected(seed, [den.x, den.y, den.z], 0x59c13, 12)
}
const GUARD: &str = "sc_kobold_den_guard";
#[derive(Clone, Copy, Debug)]
pub struct Den {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub radius: i32,
    pub axis: i32,
    pub sign: i32,
}
pub fn at(seed: i64, h: Hoodoo) -> Option<Den> {
    if h.host || h.arch || h.height < 30 || h.scale < 0.95 || h.salt % 9 != 0 {
        return None;
    }
    let radius = (h.width * 4.).round().clamp(4., 7.) as i32;
    // Test the actual eroded hull at floor, walls and roof, not the nominal width.
    // A three-block shell prevents cutting a chamber into a narrow supporting stalk.
    for dy in 0..=8 {
        for dx in -radius-3..=radius+3 {
            for dz in -radius-3..=radius+3 {
                if dx*dx+dz*dz <= (radius+3).pow(2)
                    && !h.contains(seed,h.x+dx,dy,h.z+dz) { return None; }
            }
        }
    }
    Some(Den { x:h.x, y:h.base+1, z:h.z, radius,
        axis:((h.salt>>9)%2) as i32,
        sign:if h.salt & 256 == 0 {1} else {-1} })
}
pub struct Caves {
    keys: [BlockKey; 5],
}
impl Caves {
    pub fn new(r: &mut dyn Registrar) -> Self {
        Self {
            keys: [
                "minecraft:air",
                "minecraft:coarse_dirt",
                "strangely_charming:kobold_den_seal",
                "strangely_charming:kobold_den_cache",
                "strangely_charming:olivine_sand",
            ]
            .map(|id| r.block_key(id)),
        }
    }
    pub fn carve(&self, c: &mut dyn ChunkAccess, h: Hoodoo) {
        let Some(d) = at(c.seed(), h) else { return };
        let s = self.keys.map(|k| c.state(k));
        let (bx, bz) = (c.pos().x * 16, c.pos().z * 16);
        for x in bx..bx + 16 {
            for z in bz..bz + 16 {
                let (dx, dz) = (x - d.x, z - d.z);
                let inside = dx * dx + dz * dz <= d.radius * d.radius;
                let (along, across) = if d.axis == 0 {
                    (dx * d.sign, dz)
                } else {
                    (dz * d.sign, dx)
                };
                let tunnel = (0..=h.bound() + 2).contains(&along) && across.abs() <= 1;
                if !inside && !tunnel {
                    continue;
                }
                c.set_block([x, d.y - 1, z], s[if inside { 1 } else { 4 }]);
                let height = if inside && dx * dx + dz * dz < (d.radius - 1).pow(2) {
                    4
                } else {
                    3
                };
                for dy in 0..height {
                    c.set_block([x, d.y + dy, z], s[0]);
                }
            }
        }
        c.set_block([d.x, d.y - 1, d.z], s[2]);
        crate::outerlands_cache::spawner(
            c, [d.x - 2, d.y, d.z - 2], "minecraft:husk", false,
        );
        if cache(c.seed(), d) {
            c.set_block([d.x + 2, d.y, d.z + 2], s[3]);
        }
    }
}
pub fn on_join(h: &mut dyn ServerHost, e: EntityRef) {
    if !e.tags(h).is_some_and(|tags| tags.contains(GUARD)) {
        return;
    }
    if let Some(m) = h.mob(e) {
        m.set_persistence_required(h);
        for goal in m.goals(h).unwrap_or_default() {
            if goal.id.contains("stroll")
                || goal.id.contains("wander")
                || goal.id.contains("village")
            {
                m.remove_goal(h, &goal.id);
            }
        }
        if let Some(p) = e.position(h) {
            m.restrict_to(h, p.map(|v| v.floor() as i32), 10);
        }
    }
}
pub fn tick(h: &mut dyn ServerHost, tick: u64) {
    if tick % 100 != 0 {
        return;
    }
    for p in h.players().server_players() {
        let (Some(l), Some(pos)) = (p.level(h), p.entity().position(h)) else {
            continue;
        };
        if l.dimension_id() != crate::LEVEL {
            continue;
        }
        let seed = l.seed(h).unwrap_or(0);
        for gx in (pos[0] as i32 - 96).div_euclid(hoodoos::SPACING)
            ..=(pos[0] as i32 + 96).div_euclid(hoodoos::SPACING)
        {
            for gz in (pos[2] as i32 - 96).div_euclid(hoodoos::SPACING)
                ..=(pos[2] as i32 + 96).div_euclid(hoodoos::SPACING)
            {
                let Some(d) = hoodoos::at(seed, gx, gz).and_then(|h| at(seed, h)) else {
                    continue;
                };
                if l.block(h, [d.x, d.y - 1, d.z])
                    .is_none_or(|k| k.id(h).owned_id() != "strangely_charming:kobold_den_seal")
                {
                    continue;
                }
                if ![-3, 3]
                    .iter()
                    .all(|dx| l.is_loaded(h, [d.x + dx, d.y, d.z + 3]))
                {
                    continue;
                }
                let mut made = Vec::new();
                let mut ok = true;
                for i in 0..3 {
                    if let Some(e) = l.spawn_mob(
                        h,
                        "minecraft:husk",
                        [
                            (d.x + i as i32 - 1) as f64 + 0.5,
                            d.y as f64,
                            (d.z - 1) as f64 + 0.5,
                        ],
                        SpawnReason::Structure,
                    ) {
                        e.add_tag(h, GUARD);
                        on_join(h, e);
                        made.push(e);
                    } else {
                        ok = false;
                        break;
                    }
                }
                if !ok {
                    for e in made {
                        e.discard(h);
                    }
                    continue;
                }
                for dx in [-2, 2] {
                    h.commands().run_command(&format!("execute in {} run setblock {} {} {} minecraft:chest{{LootTable:\"strangely_charming:chests/kobold_den\"}}",crate::LEVEL,d.x+dx,d.y,d.z+2));
                }
                h.commands().run_command(&format!(
                    "execute in {} run setblock {} {} {} minecraft:coarse_dirt",
                    crate::LEVEL,
                    d.x,
                    d.y - 1,
                    d.z
                ));
            }
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _};

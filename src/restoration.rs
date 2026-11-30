//! Restoration preserves a circle's original eight glyphs; crafted replacements do not qualify.
use crate::{progression as p, terrain};
use mod_api::*;
use std::{
    collections::BTreeMap,
    sync::{LazyLock, Mutex},
};
#[derive(Clone)]
struct Ritual {
    dim: String,
    center: [i32; 3],
    glyphs: [u8; 8],
    due: Option<i64>,
    capstones: bool,
}
static ARMED: LazyLock<Mutex<BTreeMap<u128, Ritual>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));
static INVALID_WARNING: Mutex<BTreeMap<u128, i64>> = Mutex::new(BTreeMap::new());

pub fn reset() {
    ARMED.lock().unwrap().clear();
    INVALID_WARNING.lock().unwrap().clear();
}

pub fn waiting(uuid: u128) -> bool {
    ARMED
        .lock()
        .unwrap()
        .get(&uuid)
        .is_some_and(|r| r.due.is_none())
}
fn original(h: &dyn ServerHost, l: LevelRef, at: [i32; 3]) -> Option<Ritual> {
    let seed = l.seed(h)?;
    let (x, y, z, k) = if l.dimension_id() == crate::LEVEL {
        terrain::circle(seed, at[0], at[2])
    } else {
        let x = at[0].div_euclid(16) * 16 + 7;
        let z = at[2].div_euclid(16) * 16 + 7;
        let y = at[1] - 3;
        let k = crate::regions::hash(seed, at[0].div_euclid(16), at[2].div_euclid(16));
        (x, y, z, k)
    };
    let glyphs = std::array::from_fn(|n| (((k % 26) as usize + 7 * n) % 26) as u8);
    let id = l.block(h, at)?.id(h).owned_id();
    let capstones = id.starts_with("strangely_charming:runic_capstone_");
    let glyph = crate::experimentation::circle_glyph(&id)?;
    let qualifies = terrain::RING.iter().enumerate().any(|(n, (a, b))| {
        [x + a, y + 3, z + b] == at && glyph == glyphs[n]
    });
    qualifies.then_some(Ritual {
        dim: l.dimension_id().into(),
        center: [x, y, z],
        glyphs,
        due: None,
        capstones,
    })
}
fn damage(h: &dyn Host, l: LevelRef, r: &Ritual) -> bool {
    terrain::RING.iter().enumerate().any(|(i, (dx, dz))| {
        l.block(h, [r.center[0] + dx, r.center[1] + 3, r.center[2] + dz])
            .is_none_or(|b| {
                crate::experimentation::circle_glyph(&b.id(h).owned_id()) != Some(r.glyphs[i])
            })
    })
}
pub fn clicked(h: &mut dyn ServerHost, player: PlayerRef, e: &BlockClick<'_>) -> bool {
    if !crate::config::game().circle_restoration {
        return false;
    }
    if !e
        .stack
        .is_some_and(|s| s.item().id(h).owned_id() == "strangely_charming:restoration_pearl")
    {
        return false;
    }
    let Some(l) = player.level(h) else {
        return false;
    };
    if l.block(h, e.pos).and_then(|block| {
        crate::experimentation::circle_glyph(&block.id(h).owned_id())
    }).is_none() {
        let now = l.game_time(h).unwrap_or_default();
        let mut warnings = INVALID_WARNING.lock().unwrap();
        if warnings.get(&player.uuid()).is_none_or(|&until| now >= until) {
            warnings.insert(player.uuid(), now + 200);
            p::msg(h, player, "This can only be used on damaged rune circles.");
        }
        return true;
    }
    let Some(r) = original(h, l, e.pos) else {
        p::msg(
            h,
            player,
            "At least one original rune must survive to restore its circle.",
        );
        return true;
    };
    if !damage(h, l, &r) {
        p::msg(h, player, "this circle is fully intact");
        return true;
    }
    ARMED.lock().unwrap().insert(player.uuid(), r);
    p::sync(h, player, true);
    true
}
pub fn confirm(h: &mut dyn ServerHost, player: PlayerRef, yes: bool) {
    let mut a = ARMED.lock().unwrap();
    let Some(r) = a.get_mut(&player.uuid()) else {
        return;
    };
    if r.due.is_some() {
        return;
    }
    if !yes {
        a.remove(&player.uuid());
        drop(a);
        p::msg(h, player, "restoral abandoned");
        p::sync(h, player, false);
        return;
    }
    let Some(l) = player.level(h).filter(|l| l.dimension_id() == r.dim) else {
        return;
    };
    let Some(pos) = player.entity().block_position(h) else {
        return;
    };
    if (pos[0] - r.center[0]).abs() > 20 || (pos[2] - r.center[2]).abs() > 20 {
        return;
    }
    if !p::consume(h, player, "strangely_charming:restoration_pearl", 1) {
        return;
    }
    r.due = Some(l.game_time(h).unwrap_or(0) + 100);
    let now = r.center;
    h.commands()
        .run_command(&format!("execute in {} run weather thunder", r.dim));
    p::msg(h, player, "You hear thunder overhead...");
    let _ = now;
    drop(a);
    p::sync(h, player, false);
}
pub fn tick(h: &mut dyn ServerHost) {
    let mut a = ARMED.lock().unwrap();
    let mut done = vec![];
    for (&uuid, r) in a.iter() {
        let Some(due) = r.due else { continue };
        let Some(l) = h.level(&r.dim) else { continue };
        if l.game_time(h).unwrap_or(0) < due {
            continue;
        }
        let [x, y, z] = r.center;
        if ![-9, 9]
            .iter()
            .all(|dx| [-9, 9].iter().all(|dz| l.is_loaded(h, [x + dx, y, z + dz])))
        {
            continue;
        }
        let state = |h: &dyn Host, s: &str| h.block_state_id(s);
        let (Some(air), Some(brick), Some(amethyst), Some(shaft)) = (
            state(h, "minecraft:air"),
            state(h, "minecraft:stone_bricks"),
            state(h, "minecraft:amethyst_block"),
            state(h, crate::ancient_columns::IDS[0]),
        ) else {
            continue;
        };
        let seed = l.seed(h).unwrap_or(0);
        let kind = if r.dim == crate::LEVEL {
            crate::regions::at(seed, x, z)
        } else {
            4
        };
        let material = ["ashlar", "calcite", "terracotta", "tuff", "stone"][kind as usize];
        let height = l.height(h).map(|(min, height)| min + height).unwrap_or(256);
        for dx in -9i32..=9 {
            for dz in -9i32..=9 {
                for yy in y..=y + 5 {
                    let block = if yy == y {
                        if dx.abs().max(dz.abs()) == 4 {
                            amethyst
                        } else if dx.abs().max(dz.abs()) == 9 {
                            shaft
                        } else {
                            brick
                        }
                    } else {
                        air
                    };
                    let _ = l.set_block(h, [x + dx, yy, z + dz], block, BlockUpdateFlags::CLIENTS);
                }
                for yy in y + 6..height {
                    if l.block(h, [x + dx, yy, z + dz]).is_some_and(|b| {
                        let id = b.id(h).owned_id();
                        crate::dev_compat::block_in_tag(h, b, "minecraft:leaves") == Some(true)
                            || matches!(
                                id.as_str(),
                                "minecraft:sand" | "minecraft:red_sand" | "minecraft:gravel"
                            )
                    }) {
                        let _ =
                            l.set_block(h, [x + dx, yy, z + dz], air, BlockUpdateFlags::CLIENTS);
                    }
                }
            }
        }
        for (n, (dx, dz)) in terrain::RING.iter().enumerate() {
            for dy in 0..3 {
                let _ = l.set_block(
                    h,
                    [x + dx, y + dy, z + dz],
                    shaft,
                    BlockUpdateFlags::CLIENTS,
                );
            }
            let rune = r.glyphs[n];
            let facing = crate::runic_sites::facing(*dx, *dz);
            let id = if r.capstones {
                format!("strangely_charming:runic_capstone_{rune}[facing={facing}]")
            } else {
                format!("strangely_charming:runestone_{material}_{rune}[facing={facing}]")
            };
            if let Some(glyph) = state(h, &id) {
                let _ = l.set_block(h, [x + dx, y + 3, z + dz], glyph, BlockUpdateFlags::CLIENTS);
            }
        }
        for (dx, dz) in [(-6, -6), (6, 6), (0, -7)] {
            l.strike_lightning(
                h,
                [(x + dx) as f64 + 0.5, (y + 4) as f64, (z + dz) as f64 + 0.5],
                true,
            );
        }
        h.commands().run_command(&format!(
            "execute in {} run particle minecraft:campfire_cosy_smoke {x} {} {z} 7 2 7 0.02 60",
            r.dim,
            y + 2
        ));
        if let Some(player) = h.player(uuid) {
            p::msg(h, player, "the rune circle has been fully restored!");
        }
        done.push(uuid);
    }
    for id in done {
        a.remove(&id);
    }
}

use crate::dev_compat::{OwnedResourceId as _};

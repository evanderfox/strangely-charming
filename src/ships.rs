//! Use the installed game's intact upright template, never redistribute vanilla NBT.
use mod_api::*;
use std::sync::OnceLock;
static KEYS: OnceLock<Vec<(String, BlockKey)>> = OnceLock::new();
struct Ship {
    blocks: Vec<([i32; 3], BlockState)>,
    chests: Vec<([i32; 3], Compound)>,
}
static SHIPS: OnceLock<Vec<Ship>> = OnceLock::new();
pub fn register(r: &mut dyn Registrar) {
    KEYS.get_or_init(|| {
        let mut keys = Vec::new();
        for kind in ["planks", "log", "stairs", "slab", "fence", "trapdoor"] {
            let id = format!("strangely_charming:redbark_{kind}");
            keys.push((id.clone(), r.block_key(&id)));
        }
        keys.push((
            "minecraft:mangrove_door".into(),
            r.block_key("minecraft:mangrove_door"),
        ));
        keys.push(("minecraft:air".into(), r.block_key("minecraft:air")));
        keys.push((
            "minecraft:red_wool".into(),
            r.block_key("minecraft:red_wool"),
        ));
        keys
    });
}
pub fn load(h: &mut dyn ServerHost) {
    if SHIPS.get().is_some() {
        return;
    }
    let mut all = Vec::new();
    for rotation in [
        StructureRotation::None,
        StructureRotation::Clockwise90,
        StructureRotation::Clockwise180,
        StructureRotation::Counterclockwise90,
    ] {
        let Some(level) = h.level(crate::LEVEL) else { return };
        let mut template = Vec::new();
        if level.visit_structure_template(h,
            "minecraft:shipwreck/with_mast",
            [0, 0, 0],
            rotation,
            StructureMirror::None,
            &mut |block| {
                template.push((block.pos, block.state, block.nbt.cloned()));
                std::ops::ControlFlow::Continue(())
            },
        ).is_err() {
            return;
        }
        let min = std::array::from_fn::<_, 3, _>(|i| {
            template.iter().map(|b| b.0[i]).min().unwrap_or(0)
        });
        let max = std::array::from_fn::<_, 3, _>(|i| {
            template.iter().map(|b| b.0[i]).max().unwrap_or(0)
        });
        let offset = [(min[0] + max[0]) / 2, 4, (min[2] + max[2]) / 2];
        let markers: std::collections::BTreeMap<_, _> = template.iter()
            .filter_map(|b| {
                if b.1.block().id(h).owned_id() != "minecraft:structure_block" {
                    return None;
                }
                let Tag::String(role) = b.2.as_ref()?.get(&"metadata".into())? else {
                    return None;
                };
                let loot = match role.to_string_lossy().as_ref() {
                    "map_chest" => "shipwreck_map",
                    "supply_chest" => "shipwreck_supply",
                    "treasure_chest" => "shipwreck_treasure",
                    _ => return None,
                };
                Some((
                    [b.0[0], b.0[1] - 1, b.0[2]],
                    format!("minecraft:chests/{loot}"),
                ))
            })
            .collect();
        let mut blocks = Vec::new();
        let mut chests = Vec::new();
        for b in template {
            let old = b.1.block().id(h).owned_id();
            if old == "minecraft:structure_block" {
                continue;
            }
            let replacement = if old.ends_with("_planks") {
                Some("redbark_planks")
            } else if old.ends_with("_log") {
                Some("redbark_log")
            } else if old.ends_with("_stairs") {
                Some("redbark_stairs")
            } else if old.ends_with("_slab") {
                Some("redbark_slab")
            } else if old.ends_with("_fence") {
                Some("redbark_fence")
            } else if old.ends_with("_trapdoor") {
                Some("redbark_trapdoor")
            } else if old.ends_with("_door") {
                Some("__mangrove_door")
            } else if old == "minecraft:white_wool" {
                Some("__red_wool")
            } else {
                None
            };
            let mut state = b.1;
            if let Some(id) = replacement {
                let id = if id == "__mangrove_door" {
                    "minecraft:mangrove_door".into()
                } else if id == "__red_wool" {
                    "minecraft:red_wool".into()
                } else {
                    format!("strangely_charming:{id}")
                };
                if let Some((_, key)) = KEYS
                    .get()
                    .and_then(|v| v.iter().find(|(name, _)| name == &id))
                {
                    let meta = h.block_states();
                    let props: Vec<_> = meta
                        .definition(b.1.block())
                        .into_iter()
                        .flat_map(|properties| properties.iter())
                        .filter_map(|p| {
                            b.1
                                .property(&meta, &p.name)
                                .ok()
                                .flatten()
                                .map(|v| StateConstraint::new(p.name, v))
                        })
                        .collect();
                    if let Ok(s) = BlockState::of(&meta, *key, &props) {
                        state = s;
                    }
                }
            }
            if let Ok(s) = state.with(&h.block_states(), "waterlogged", "false") {
                state = s;
            }
            let local = [
                b.0[0] - offset[0],
                b.0[1] - offset[1],
                b.0[2] - offset[2],
            ];
            if old == "minecraft:chest" {
                let mut nbt = b.2.unwrap_or_default();
                if let Some(table) = markers.get(&b.0) {
                    nbt.insert("LootTable".into(), Tag::String(table.as_str().into()));
                }
                chests.push((local, nbt));
            }
            blocks.push((
                [
                    b.0[0] - offset[0],
                    b.0[1] - offset[1],
                    b.0[2] - offset[2],
                ],
                state,
            ));
        }
        all.push(Ship { blocks, chests });
    }
    let _ = SHIPS.set(all);
}
pub fn place(c: &mut dyn ChunkAccess, site: crate::landmarks::Site) {
    let (Some(ships), Some(keys)) = (SHIPS.get(), KEYS.get()) else {
        return;
    };
    let center = site.center;
    let roll = crate::regions::hash(c.seed() ^ 0x519ab, center[0], center[2]);
    let ship = &ships[roll as usize % 4];
    let has_cache = crate::landmarks::site_cache(c.seed(), site);
    let chest = has_cache.then(|| ship.chests.iter().find(|(_, nbt)| {
        matches!(nbt.get(&"LootTable".into()), Some(Tag::String(s)) if s.to_string_lossy() == "minecraft:chests/shipwreck_treasure")
    }).or_else(|| ship.chests.first())).flatten().map(|entry| entry.0);
    let guard = ship.chests.iter().find(|(pos, _)| chest.is_some_and(|cache| *pos != cache))
        .map(|entry| entry.0);
    let state = |c: &dyn ChunkAccess, id| c.state(keys.iter().find(|(name, _)| name == id).unwrap().1);
    let air = state(c, "minecraft:air");
    for &(local, block) in &ship.blocks {
        let at = crate::landmarks::add(center, local);
        if Some(local) == chest {
            crate::outerlands_cache::chest(c, at, block, 0);
        } else if Some(local) == guard {
            crate::outerlands_cache::spawner(c, at, "minecraft:vindicator", true);
        } else if ship.chests.iter().any(|(pos, _)| *pos == local) {
            c.set_block(at, air);
        } else {
            c.set_block(at, block);
        }
    }
}

/// Keep the vanilla template's treasure NBT. The one-shot world ledger prevents a
/// drained chest (or a player's replacement at that position) from being restocked.
pub fn populate(h: &mut dyn ServerHost) {
    let (Some(ships), Some(root)) = (SHIPS.get(), h.world_dir()) else {
        return;
    };
    let dir = root.join("strangely_charming/outerlands/ship_loot");
    for p in h.players().server_players() {
        let (Some(l), Some([x, y, z])) = (p.level(h), p.entity().block_position(h)) else {
            continue;
        };
        if l.dimension_id() != crate::LEVEL {
            continue;
        }
        let seed = l.seed(h).unwrap_or(0);
        let Some(site) = crate::landmarks::destination(crate::landmarks::Kind::Ship, seed, x, z) else { continue; };
        if (site.center[0] - x).abs() > 64
            || (site.center[2] - z).abs() > 64
            || (site.center[1] - y).abs() > 40
        {
            continue;
        }
        let roll = crate::regions::hash(seed ^ 0x519ab, site.center[0], site.center[2]);
        for (offset, nbt) in &ships[roll as usize % 4].chests {
            let pos = crate::landmarks::add(site.center, *offset);
            let file = dir.join(format!("{}_{}_{}.done", pos[0], pos[1], pos[2]));
            if file.exists() || l.block(h, pos).is_none_or(|b| b.id(h).owned_id() != "minecraft:chest") {
                continue;
            }
            // A terrain writer writes states, not vanilla block entities. Initialize the
            // template chest through the ordinary placement path before loading its NBT.
            if h.block_entity(l,pos).is_none() {
                let Some(state)=l.block_state(h,pos).and_then(|s|h.block_state_string(s)) else {continue;};
                let [a,b,c]=pos;
                h.commands().run_command(&format!("execute in {} run setblock {a} {b} {c} minecraft:air",crate::LEVEL));
                h.commands().run_command(&format!("execute in {} run setblock {a} {b} {c} {state}",crate::LEVEL));
            }
            let Some(be)=h.block_entity(l,pos) else {continue;};
            let mut data = nbt.clone();
            data.insert(
                "LootTableSeed".into(),
                Tag::Long(crate::regions::hash(seed, pos[0], pos[2]) as i64),
            );
            let old = be.data(h).unwrap_or_default();
            let occupied = matches!(old.get(&"Items".into()),Some(Tag::List(v)) if !v.is_empty())
                || old.contains_key(&"LootTable".into());
            if (occupied || be.merge_data(h, data).is_ok()) && std::fs::create_dir_all(&dir).is_ok()
            {
                let _ = std::fs::write(file, b"Vanilla ship treasure initialized.\n");
            }
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _};

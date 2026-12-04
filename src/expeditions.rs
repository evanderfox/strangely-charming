//! Shared chunk-clipped masonry and one-shot, persistent structure residents.
use mod_api::*;
use std::collections::{HashMap, HashSet};
pub type Pos = [i32; 3];
const IDS: &[&str] = &[
    "air",
    "chest",
    "spawner",
    "yellow_terracotta",
    "stone",
    "tuff",
    "tuff_bricks",
    "tuff_brick_stairs",
    "tuff_brick_slab",
    "water",
    "dark_oak_planks",
    "dark_oak_log",
    "dark_oak_fence",
    "dark_oak_stairs",
    "rail",
    "cobweb",
    "campfire",
    "coarse_dirt",
    "ladder",
    "pale_oak_trapdoor",
    "quartz_bricks",
    "calcite",
    "smooth_quartz",
    "quartz_pillar",
    "quartz_stairs",
    "quartz_slab",
    "cyan_stained_glass",
    "sea_lantern",
    "iron_bars",
    "chiseled_quartz_block",
    "polished_diorite",
    "bookshelf",
    "chiseled_bookshelf",
    "oak_planks",
    "red_carpet",
    "lantern",
    "iron_chain",
    "hanging_roots",
    "glow_lichen",
    "pale_moss_carpet",
    "pale_moss_block",
];
const MARKERS: &[&str] = &[
    "zombie_spawner_marker",
    "camp_residents",
    "reservoir_residents",
    "castle_residents",
    "castle_boss",
    "mine_cache",
    "sewer_cache",
    "castle_cache",
    "castle_treasure",
];
pub struct Structures {
    keys: HashMap<String, BlockKey>,
}
impl Structures {
    pub fn new(r: &mut dyn Registrar) -> Self {
        Self {
            keys: IDS
                .iter()
                .map(|s| format!("minecraft:{s}"))
                .chain(
                    [
                        "olivine_sand",
                        "calcite_bricks",
                        "calcite_brick_stairs",
                        "calcite_brick_slab",
                        "calcite_brick_wall",
                        "moonstone_white",
                        "moonhollow_wizard_statue",
                    ]
                    .iter()
                    .map(|s| format!("strangely_charming:{s}")),
                )
                .chain(MARKERS.iter().map(|s| format!("strangely_charming:{s}")))
                .map(|id| {
                    let k = r.block_key(&id);
                    (id, k)
                })
                .collect(),
        }
    }
    pub fn generate(&self, c: &mut dyn ChunkAccess) {
        let mut defaults = HashMap::new();
        for (id, key) in &self.keys {
            let state = c.state(*key);
            defaults.insert(id.clone(), state);
            if let Some(short) = id.strip_prefix("minecraft:") {
                defaults.insert(short.to_owned(), state);
            }
        }
        let mut b = Brush {
            c,
            keys: &self.keys,
            defaults,
        };
        crate::mines::generate(&mut b);
        crate::sewers::generate(&mut b);
        crate::castle::generate(&mut b);
    }
}
pub struct Brush<'a> {
    pub c: &'a mut dyn ChunkAccess,
    keys: &'a HashMap<String, BlockKey>,
    defaults: HashMap<String, BlockState>,
}
impl Brush<'_> {
    pub fn bounds(&self) -> (i32, i32) {
        (self.c.pos().x * 16, self.c.pos().z * 16)
    }
    pub fn set(&mut self, p: Pos, id: &str) {
        self.props(p, id, &[])
    }
    pub fn props(&mut self, p: Pos, id: &str, props: &[(&str, &str)]) {
        let (x, z) = self.bounds();
        if !(x..x + 16).contains(&p[0]) || !(z..z + 16).contains(&p[2]) {
            return;
        }
        if props.is_empty() {
            if let Some(&state) = self.defaults.get(id) {
                self.c.set_block(p, state);
            }
            return;
        }
        let id = if id.contains(':') {
            id.to_owned()
        } else {
            format!("minecraft:{id}")
        };
        if let Some(&key) = self.keys.get(&id) {
            let state = self.c.state_with(key, props);
            self.c.set_block(p, state);
        }
    }
    pub fn chest(&mut self, p: Pos, biome: usize, waterlogged: bool) {
        let state = if waterlogged {
            self.c.state_with(self.keys["minecraft:chest"], &[("waterlogged", "true")])
        } else {
            self.defaults["chest"]
        };
        crate::outerlands_cache::chest(self.c, p, state, biome);
    }

    pub fn spawner(&mut self, p: Pos, mob: &str, lit: bool) {
        crate::outerlands_cache::spawner(self.c, p, mob, lit);
    }

    pub fn column(&mut self, x: i32, z: i32, lo: i32, hi: i32, id: &str) {
        for y in lo..=hi {
            self.set([x, y, z], id);
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub at: Pos,
    pub kind: u8,
}
// 0 mine, 1 reservoir, 2 castle patrol, 3 top guardian.
pub fn rooms(seed: i64, x: i32, z: i32) -> Vec<Room> {
    let mut out = Vec::new();
    for gx in
        (x - 150).div_euclid(crate::mines::SPACING)..=(x + 150).div_euclid(crate::mines::SPACING)
    {
        for gz in (z - 150).div_euclid(crate::mines::SPACING)
            ..=(z + 150).div_euclid(crate::mines::SPACING)
        {
            if let Some(m) = crate::mines::site(seed, gx, gz) {
                out.extend(m.camps().into_iter().map(|at| Room { at, kind: 0 }));
            }
        }
    }
    for gx in (x - 64 - 8).div_euclid(32)..=(x + 64 - 8).div_euclid(32) {
        for gz in (z - 64 - 8).div_euclid(32)..=(z + 64 - 8).div_euclid(32) {
            if crate::sewers::reservoir(seed, gx, gz) {
                out.push(Room {
                    at: [gx * 32 + 8, 61, gz * 32 + 8],
                    kind: 1,
                });
            } else if crate::sewers::active(seed, gx, gz)
                && crate::regions::hash(seed ^ 0x715, gx, gz) % 7 == 0
            {
                out.push(Room {
                    at: [gx * 32 + 8, 61, gz * 32 + 8],
                    kind: 4,
                });
            }
        }
    }
    for s in crate::castle::near(seed, x, z) {
        out.extend(s.residents());
        out.extend(s.wing_caches());
    }
    out
}
pub fn allowed(h: &dyn ServerHost, e: EntityRef, id: &str) -> bool {
    if matches!(id, "minecraft:illusioner" | "minecraft:drowned")
        && e.tags(h).is_some_and(|tags| tags.contains("sc_expedition_resident"))
    {
        return true;
    }
    let Some([x, y, z]) = e.block_position(h) else {
        return false;
    };
    let Some(seed) = h.level(crate::LEVEL).and_then(|l| l.seed(h)) else {
        return false;
    };
    if id == "minecraft:illusioner" {
        return crate::castle::near(seed, x, z).iter().any(|s| {
            (s.x - x).abs() <= 38 && (s.z - z).abs() <= 38 && (s.y..s.y + 58).contains(&y)
        });
    }
    if id == "minecraft:drowned" {
        let gx = (x - 8 + 16).div_euclid(32);
        let gz = (z - 8 + 16).div_euclid(32);
        return crate::sewers::reservoir(seed, gx, gz)
            && (x - gx * 32 - 8).abs() <= 13
            && (z - gz * 32 - 8).abs() <= 13
            && (55..=65).contains(&y);
    }
    false
}
fn marker(kind: u8) -> &'static str {
    [
        "camp_residents",
        "reservoir_residents",
        "castle_residents",
        "castle_boss",
    ][kind as usize]
}
fn chests(r: Room) -> Vec<(Pos, &'static str)> {
    let [x, y, z] = r.at;
    match r.kind {
        0 => vec![
            ([x - 5, y, z + 4], "mine_cache"),
            ([x + 5, y, z + 4], "mine_cache"),
        ],
        1 => vec![
            ([x - 9, 61, z + 9], "sewer_cache"),
            ([x + 6, 57, z - 6], "sewer_cache"),
        ],
        5 => vec![(r.at, "castle_cache")],
        4 => vec![([x + 2, y, z + 2], "sewer_cache")],
        2 => vec![([x - 6, y, z + 5], "castle_cache")],
        _ => vec![
            ([x - 5, y, z + 5], "castle_treasure"),
            ([x + 5, y, z + 5], "castle_treasure"),
        ],
    }
}
pub fn tick(h: &mut dyn ServerHost, tick: u64) {
    if tick % 40 != 0 {
        return;
    }
    let mut handled = HashSet::new();
    for p in h.players().server_players() {
        let (Some(l), Some([x, _, z])) = (p.level(h), p.entity().block_position(h)) else {
            continue;
        };
        if l.dimension_id() != crate::LEVEL {
            continue;
        }
        let seed = l.seed(h).unwrap_or(0);
        // Resolve one-shot generation markers into real, saved vanilla spawners.
        for gx in (x - 96 - 8).div_euclid(32)..=(x + 96 - 8).div_euclid(32) {
            for gz in (z - 96 - 8).div_euclid(32)..=(z + 96 - 8).div_euclid(32) {
                let at = [gx * 32 + 6, 60, gz * 32 + 10];
                if l.block(h, at)
                    .is_some_and(|b| b.id(h).owned_id() == "strangely_charming:zombie_spawner_marker")
                {
                    h.commands().run_command(&format!("execute in {} run setblock {} {} {} minecraft:spawner{{SpawnData:{{entity:{{id:\"minecraft:zombie\"}}}},Delay:200s,MinSpawnDelay:400s,MaxSpawnDelay:800s,SpawnCount:2s,MaxNearbyEntities:6s,RequiredPlayerRange:16s,SpawnRange:4s}}",crate::LEVEL,at[0],at[1],at[2]));
                }
            }
        }
        for r in rooms(seed, x, z) {
            if !handled.insert(r.at) {
                continue;
            }
            let [a, y, c] = r.at;
            if (a - x).abs() > 128 || (c - z).abs() > 128 {
                continue;
            }
            match r.kind {
                0 => crate::dungeon_bosses::open_marker(h, l, [a, y, c - 5],
                    crate::dungeon_bosses::Boss::StormSentinel),
                1 => crate::dungeon_bosses::open_marker(h, l, [a - 7, 61, c + 7],
                    crate::dungeon_bosses::Boss::DrownedForeman),
                _ => {}
            }
            for (pos, name) in chests(r) {
                let want = format!("strangely_charming:{name}");
                if l.block(h, pos).is_some_and(|b| b.id(h).owned_id() == want) {
                    let [i, j, k] = pos;
                    h.commands().run_command(&format!("execute in {} run setblock {i} {j} {k} minecraft:chest{{LootTable:\"strangely_charming:chests/{name}\",LootTableSeed:{}L}}",crate::LEVEL,crate::regions::hash(seed^j as i64,i,k) as i64));
                }
            }
            if r.kind >= 3 {
                continue;
            }
            let seal = [a, if r.kind == 1 { 54 } else { y - 1 }, c];
            let id = format!("strangely_charming:{}", marker(r.kind));
            if l.difficulty(h) == Some("peaceful") || l.block(h, seal).is_none_or(|b| b.id(h).owned_id() != id)
            {
                continue;
            }
            if ![-12, 12].iter().all(|dx| {
                [-12, 12]
                    .iter()
                    .all(|dz| l.is_loaded(h, [a + dx, y, c + dz]))
            }) {
                continue;
            }
            if r.kind == 1 {
                // Persistent vanilla spawners replace the former one-shot residents.
                // The center seal is removed only after both spawners are observed.
                for dx in [-4, 4] {
                    let q = [a + dx, 59, c];
                    if l.block(h, q)
                        .is_some_and(|b| b.id(h).owned_id() != "minecraft:spawner")
                    {
                        h.commands().run_command(&format!("execute in {} run setblock {} {} {} minecraft:spawner{{SpawnData:{{entity:{{id:\"minecraft:drowned\"}}}},Delay:200s,MinSpawnDelay:300s,MaxSpawnDelay:600s,SpawnCount:2s,MaxNearbyEntities:6s,RequiredPlayerRange:16s,SpawnRange:4s}}", crate::LEVEL,q[0],q[1],q[2]));
                    }
                }
                if [-4, 4].iter().all(|dx| {
                    l.block(h, [a + dx, 59, c])
                        .is_some_and(|b| b.id(h).owned_id() == "minecraft:spawner")
                }) {
                    if let Some(state) = h.block_state_id("minecraft:tuff_bricks") {
                        let _ = l.set_block(h, seal, state, BlockUpdateFlags::CLIENTS);
                    }
                }
                continue;
            }
            let slots: Vec<(String, Pos)> = match r.kind {
                0 => [
                    (-3, -2, "minecraft:husk"),
                    (3, -2, "minecraft:pillager"),
                    (-3, 2, "minecraft:wither_skeleton"),
                    (3, 2, "minecraft:husk"),
                ]
                .into_iter()
                .map(|(dx, dz, mob)| (mob.into(), [a + dx, y, c + dz]))
                .collect(),
                _ => vec![
                    ("minecraft:illusioner".into(), [a - 4, y, c - 3]),
                    ("minecraft:illusioner".into(), [a - 4, y, c + 3]),
                ]
                .into_iter()
                .collect(),
            };
            let mut made = Vec::new();
            let mut ok = true;
            for (index, (id, pos)) in slots.into_iter().enumerate() {
                if l.block(h, pos).is_none_or(|b| {
                    !matches!(b.id(h).owned_id().as_str(), "minecraft:air" | "minecraft:water")
                }) {
                    ok = false;
                    break;
                }
                if let Some(e) =
                    l.spawn_mob(h, &id, pos.map(|v| v as f64 + 0.5), SpawnReason::Structure)
                {
                    e.add_tag(h, "sc_expedition_resident");
                    if let Some(m) = h.mob(e) {
                        m.set_persistence_required(h);
                        m.restrict_to(h, r.at, if r.kind == 1 { 10 } else { 18 });
                    }
                    if r.kind == 0 && id == "minecraft:husk" {
                        e.add_tag(h, "sc_kobold_den_guard");
                        crate::dens::on_join(h, e);
                    }
                    if id == "minecraft:illusioner" {
                        let tag = format!("sc_castle_{}_{}_{}_{}", a, y, c, index);
                        e.add_tag(h, &tag);
                        h.commands().run_command(&format!("execute in {} run item replace entity @e[tag={tag},sort=nearest,limit=1] weapon.mainhand with minecraft:bow",crate::LEVEL));
                    }
                    made.push(e);
                } else {
                    ok = false;
                    break;
                }
            }
            let material = if r.kind == 0 {
                "minecraft:coarse_dirt"
            } else if r.kind == 1 {
                "minecraft:tuff_bricks"
            } else {
                "minecraft:quartz_bricks"
            };
            let done = ok
                && h.block_state_id(material).is_some_and(|s| {
                    l.set_block(
                        h,
                        seal,
                        s,
                        BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS,
                    )
                    .is_ok()
                });
            if !done {
                for e in made {
                    e.discard(h);
                }
            }
            if done && r.kind == 0 && h.block_entity(l, r.at).is_none() {
                h.commands().run_command(&format!(
                    "execute in {} run setblock {a} {y} {c} minecraft:air",
                    crate::LEVEL
                ));
                h.commands().run_command(&format!(
                    "execute in {} run setblock {a} {y} {c} minecraft:campfire[lit=true]",
                    crate::LEVEL
                ));
            }
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _};

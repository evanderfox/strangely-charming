//! Natural Thunderwaste patrols. A saved pack tag keeps unrelated patrols independent.
use crate::{LEVEL, regions, world};
use mod_api::*;
use std::collections::{BTreeMap, BTreeSet};
const PREFIX: &str = "strangely_charming:kobold_";
const TAG: &str = "sc_kobold_pack_";
const BIOME: &str = "strangely_charming:thunderwaste";
const ROLES: [&str; 3] = ["melee", "archer", "shaman"];
const SLOTS: [(i32, i32); 5] = [(0, 0), (3, 0), (-2, 2), (1, -3), (-3, -2)];

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}
fn surface(h: &dyn ServerHost, level: LevelRef, seed: i64, x: i32, z: i32) -> Option<[f64; 3]> {
    let y = world::ground(seed, x, z);
    if !level.is_loaded(h, [x, y, z]) || level.biome_at(h, [x, y, z]).as_deref() != Some(BIOME) {
        return None;
    }
    for floor in (y - 2..=y + 2).rev() {
        let Some(block) = level.block(h, [x, floor, z]) else {
            continue;
        };
        if !matches!(
            block.id(h).owned_id().as_str(),
            "strangely_charming:olivine_sand"
                | "minecraft:red_sand"
                | "minecraft:terracotta"
                | "minecraft:yellow_terracotta"
                | "minecraft:white_terracotta"
                | "minecraft:brown_terracotta"
                | "minecraft:gravel"
                | "minecraft:coarse_dirt"
                | "minecraft:stone"
        ) {
            continue;
        }
        if [1, 2].iter().all(|dy| {
            level
                .block(h, [x, floor + dy, z])
                .is_some_and(|b| b.id(h).owned_id() == "minecraft:air")
        }) && level.can_see_sky(h, [x, floor + 1, z]) == Some(true)
        {
            return Some([x as f64 + 0.5, (floor + 1) as f64, z as f64 + 0.5]);
        }
    }
    None
}
pub fn try_spawn(
    h: &mut dyn ServerHost,
    level: LevelRef,
    seed: i64,
    roll: u64,
    x: i32,
    z: i32,
    nearby: &[EntityRef],
    players: &[PlayerRef],
) -> bool {
    let count = nearby
        .iter()
        .filter(|e| e.kind(h).map(|k|k.id(h).owned_id()).is_some_and(|id| id.starts_with(PREFIX)))
        .count();
    let size = 3 + ((roll >> 19) % 3) as usize;
    if count + size > 12 {
        return false;
    }
    let spots: Option<Vec<_>> = SLOTS[..size]
        .iter()
        .map(|(dx, dz)| surface(h, level, seed, x + dx, z + dz))
        .collect();
    let Some(spots) = spots else { return false };
    if players
        .iter()
        .filter(|p| p.level(h) == Some(level))
        .filter_map(|p| p.entity().position(h))
        .any(|p| spots.iter().any(|s| distance(p, *s) < 24. * 24.))
    {
        return false;
    }
    let suffix = ["", "_warm", "_cold"][(roll as usize >> 8) % 3];
    let tag = format!("{TAG}{roll:016x}");
    let mut created = Vec::new();
    for (i, spot) in spots.into_iter().enumerate() {
        let role = ROLES[((roll >> 32) as usize + i) % 3];
        if let Some(entity) = level.spawn_mob(
            h,
            &format!("{PREFIX}{role}{suffix}"),
            spot,
            SpawnReason::Natural,
        ) {
            created.push(entity);
            if entity.add_tag(h, &tag) {
                continue;
            }
        }
        for entity in created {
            entity.discard(h);
        }
        return false;
    }
    true
}

struct Member {
    entity: EntityRef,
    mob: MobRef,
    pos: [f64; 3],
    shaman: bool,
}
pub fn patrol(h: &mut dyn ServerHost, tick: u64) {
    let mut packs: BTreeMap<String, Vec<Member>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for p in h.players().server_players() {
        let (Some(level), Some([x, y, z])) = (p.level(h), p.entity().position(h)) else {
            continue;
        };
        if level.dimension_id() != LEVEL {
            continue;
        }
        for e in level
            .entities_in(h, [x - 96., y - 48., z - 96.], [x + 96., y + 48., z + 96.])
            .unwrap_or_default()
        {
            if !seen.insert(e.id()) {
                continue;
            }
            let Some(id) = e.kind(h).map(|k|k.id(h).owned_id()).filter(|v| v.starts_with(PREFIX)) else {
                continue;
            };
            let (Some(mob), Some(pos)) = (h.mob(e), e.position(h)) else {
                continue;
            };
            if mob.living().alive(h) != Some(true) || mob.no_ai(h) == Some(true) {
                continue;
            }
            let tag = e
                .tags(h)
                .into_iter()
                .flat_map(|tags| tags.iter_utf16().map(String::from_utf16_lossy))
                .find(|s| s.starts_with(TAG));
            if let Some(tag) = tag {
                packs.entry(tag).or_default().push(Member {
                    entity: e,
                    mob,
                    pos,
                    shaman: id.contains("shaman"),
                });
            }
        }
    }
    for (tag, mut pack) in packs {
        pack.sort_by_key(|m| m.entity.id());
        let leader = &pack[0];
        let Some(level) = leader.entity.level(h) else {
            continue;
        };
        let seed = level.seed(h).unwrap_or_default();
        let patrol = u64::from_str_radix(&tag[TAG.len()..], 16).unwrap_or(0);
        if tick % 120 == 0 && leader.mob.target(h).is_none() {
            let roll = regions::hash(
                seed ^ (patrol ^ tick) as i64,
                leader.pos[0] as i32,
                leader.pos[2] as i32,
            );
            let angle = (roll % 360) as f64 * std::f64::consts::PI / 180.;
            let x = (leader.pos[0] + 10. * angle.cos()).floor() as i32;
            let z = (leader.pos[2] + 10. * angle.sin()).floor() as i32;
            if let Some(goal) = surface(h, level, seed, x, z) {
                leader.mob.move_to(h, goal, 1.);
            }
        }
        for (i, m) in pack.iter().enumerate() {
            if m.shaman && tick % 100 == 0 {
                let ally = pack
                    .iter()
                    .filter(|a| {
                        distance(a.pos, m.pos) < 17. * 17.
                            && a.mob.living().health(h) < a.mob.living().max_health(h)
                    })
                    .min_by(|a, b| {
                        a.mob
                            .living()
                            .health(h)
                            .partial_cmp(&b.mob.living().health(h))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                if let Some(a) = ally
                    && a.mob.living().heal(h, 4.)
                {
                    a.entity
                        .play_sound(h, "strangely_charming:kobold.shaman.spiritsheal", 0.8, 1.);
                }
            }
            if i > 0 && m.mob.target(h).is_none() && distance(m.pos, leader.pos) > 4. * 4. {
                let (dx, dz) = SLOTS[i % SLOTS.len()];
                m.mob.move_to(
                    h,
                    [
                        leader.pos[0] + f64::from(dx) * 0.5,
                        leader.pos[1],
                        leader.pos[2] + f64::from(dz) * 0.5,
                    ],
                    1.18,
                );
            }
        }
    }
}

/// Damage hooks supply the owner (`causing`), not the arrow (`direct`). Defer writes
/// until the full server host is available; only the saved pack tag shares revenge.
#[derive(Default)]
pub struct Alerts(std::sync::Mutex<Vec<(i32,i32)>>);
impl Alerts {
    pub fn hit(&self,e:&LivingDamagePostEvent<'_>) {
        if e.kind.starts_with(PREFIX) && e.source.causing!=0 {
            self.0.lock().unwrap().push((e.entity,e.source.causing));
        }
    }
    pub fn tick(&self,h:&mut dyn ServerHost) {
        let hits=std::mem::take(&mut *self.0.lock().unwrap());
        for (id,owner) in hits {
            let (Some(victim),Some(attacker))=(h.entity(id as u32),h.entity(owner as u32))else{continue};
            if attacker.kind(h).is_some_and(|k|k.id(h).owned_id().starts_with(PREFIX)) {
                if let Some(m)=h.mob(victim) {m.set_target(h,None);m.set_aggressive(h,false);}
                continue;
            }
            if attacker.kind(h).map(|k|k.id(h).owned_id()).as_deref()!=Some("minecraft:player"){continue;}
            let Some(target)=h.living(attacker).filter(|a|a.alive(h)==Some(true))else{continue};
            let (Some(level),Some(pos))=(victim.level(h),victim.position(h))else{continue};
            let tag = victim.tags(h).into_iter()
                .flat_map(|tags| tags.iter_utf16().map(String::from_utf16_lossy))
                .find(|s| s.starts_with(TAG));
            for member in level.entities_in(h,[pos[0]-64.,pos[1]-32.,pos[2]-64.],[pos[0]+64.,pos[1]+32.,pos[2]+64.]).unwrap_or_default() {
                if member.id()!=id as u32 && (!tag.as_deref().is_some_and(|tag| member.tags(h).is_some_and(|tags| tags.contains(tag)))){continue;}
                if !member.kind(h).map(|k|k.id(h).owned_id()).is_some_and(|k|k.starts_with(PREFIX)){continue;}
                if let Some(m)=h.mob(member){m.set_target(h,Some(target));m.set_aggressive(h,true);}
            }
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _, EntitySnapshot as _};

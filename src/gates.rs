//! Pearl interactions, sharing one server-authoritative research route.
use crate::{
    LEVEL,
    landmarks::{self, Kind, Pos, add},
    terrain,
};
use mod_api::*;
use std::{collections::BTreeMap, sync::Mutex};
static RUNE_PEARLS: Mutex<BTreeMap<u32, i64>> = Mutex::new(BTreeMap::new());
pub fn clicked(h: &mut dyn ServerHost, p: PlayerRef, e: &BlockClick<'_>) -> bool {
    if !crate::config::game().pearl_research {
        return false;
    }
    let Some(stack) = e.stack else { return false };
    let id = stack.item().id(h).owned_id();
    if !matches!(
        id.as_str(),
        "minecraft:ender_pearl" | "strangely_charming:rune_pearl"
    ) {
        return false;
    }
    if !p
        .level(h)
        .and_then(|l| l.block(h, e.pos))
        .is_some_and(|b| crate::experimentation::circle_glyph(&b.id(h).owned_id()).is_some())
    {
        return false;
    }
    if p.has_item_cooldown(h, "minecraft:ender_pearl") == Some(true) {
        return true;
    }
    if !crate::gateway::can_start(h, p) {
        return true;
    }

    if crate::experimentation::use_pearl(h, p, e.pos, id == "strangely_charming:rune_pearl") {
        crate::progression::consume(h, p, &id, 1);
        p.set_item_cooldown(h, "minecraft:ender_pearl", 20);
    }
    true
}
#[derive(Default)]
pub struct Impacts(Mutex<BTreeMap<(u32, u32), Pos>>);
impl Impacts {
    pub fn observe(&self, h: &dyn ServerHost, e: &ProjectileImpactEvent<'_>) {
        if !crate::config::game().pearl_research {
            return;
        }
        if e.entity.is_some() || e.kind != "minecraft:ender_pearl" {
            return;
        }
        let Some(p) = h
            .players()
            .server_players()
            .into_iter()
            .find(|p| p.entity().id() == e.owner)
        else {
            return;
        };
        if p.level(h)
            .and_then(|l| l.block(h, e.block))
            .is_some_and(|b| crate::experimentation::circle_glyph(&b.id(h).owned_id()).is_some())
        {
            self.0
                .lock()
                .unwrap()
                .insert((e.owner, e.projectile), e.block);
        }
    }
    pub fn landed(&self, h: &mut dyn ServerHost, e: &mut EnderPearlTeleportEvent<'_>) -> Flow {
        let rune = RUNE_PEARLS.lock().unwrap().remove(&e.pearl).is_some();
        if rune {
            e.damage = 0.;
        }
        let Some(at) = self.0.lock().unwrap().remove(&(e.owner.id(), e.pearl)) else {
            if rune {
                if let Some(p) = h
                    .players()
                    .server_players()
                    .into_iter()
                    .find(|p| p.entity() == e.owner)
                {
                    if h.living(p.entity())
                        .is_some_and(|l| l.alive(h) == Some(true))
                        && e.target.iter().all(|v| v.is_finite())
                    {
                        if let (Some(name), Some(level)) = (p.name(h).map(str::to_owned), p.level(h)) {
                            h.commands().run_command(&format!(
                                "execute in {} run tp {name} {} {} {}",
                                level.dimension_id(),
                                e.target[0],
                                e.target[1],
                                e.target[2]
                            ));
                            p.entity()
                                .play_sound(h, "minecraft:entity.player.teleport", 1., 1.);
                        }
                    }
                }
                return Flow::Cancel;
            }
            return Flow::Continue;
        };
        if let Some(p) = h
            .players()
            .server_players()
            .into_iter()
            .find(|p| p.entity() == e.owner)
        {
            crate::experimentation::use_pearl(h, p, at, rune);
        }
        Flow::Cancel
    }
    pub fn clear(&self) {
        self.0.lock().unwrap().clear();
    }
}
pub fn throw_rune_pearl(h: &mut dyn ServerHost, click: &ItemClick<'_>) -> bool {
    if click.stack.item().id(h).owned_id() != "strangely_charming:rune_pearl" {
        return false;
    }
    let Some(p) = h.player(click.player) else {
        return true;
    };
    let Some(owner) = h.living(p.entity()) else {
        return true;
    };
    if p.has_item_cooldown(h, "minecraft:ender_pearl") == Some(true) {
        return true;
    }
    if let Some(projectile) = h.spawn_projectile_from_rotation(
        owner,
        &Identifier::parse("minecraft:ender_pearl").unwrap(),
        click.stack,
        0.,
        2.,
        0.5,
    ) {
        let expiry = p.level(h).and_then(|l| l.game_time(h)).unwrap_or(0) + 12000;
        RUNE_PEARLS
            .lock()
            .unwrap()
            .insert(projectile.entity().id(), expiry);
        if p.game_mode(h) != Some(GameMode::Creative) {
            let _ = owner.set_hand_item(h, click.hand, click.stack.clone().shrink(1));
        }
        p.set_item_cooldown(h, "minecraft:ender_pearl", 20);
        if let Some((level, mut at)) = p.level(h).zip(p.entity().position(h)) {
            at[1] += 1.62;
            let pitch = level.with_random(h, |rng| 0.4 / (rng.next_float() * 0.4 + 0.8)).unwrap_or(0.4);
            level.play_sound(h, "minecraft:entity.ender_pearl.throw", at, SoundSource::Players, 0.5, pitch, None);
        }
    }
    true
}
pub fn populate(h: &mut dyn ServerHost, caches: &[(Kind, Pos)]) {
    for p in h.players().server_players() {
        let (Some(l), Some([x, y, z])) = (p.level(&*h), p.entity().block_position(&*h)) else {
            continue;
        };
        if l.dimension_id() != LEVEL {
            continue;
        }
        let Some(seed) = l.seed(&*h) else {
            continue;
        };
        if let Some(cairn) = landmarks::destination(Kind::Cairn, seed, x, z) {
            crate::dungeon_bosses::open_marker(h, l, landmarks::cairn_trial(cairn),
                crate::dungeon_bosses::Boss::BriarPrior);
        }
        let mut sites = landmarks::vaults_near(seed, x, z, 65);
        sites.extend(landmarks::destination(Kind::Chambers, seed, x, z));
        for site in sites {
            let kind = site.kind;
            let [a, b, c] = site.center;
            if (a - x).abs() > 54 || (b - y).abs() > 32 || (c - z).abs() > 65 {
                continue;
            }
            let execute = |h: &mut dyn ServerHost, op: &str| {
                h.commands()
                    .run_command(&format!("execute in {LEVEL} run {op}"))
            };
            for &(_, off) in caches.iter().filter(|(k, _)| *k == kind) {
                let pos = add(site.center, off);
                let [x, y, z] = pos;
                if l.block(&*h, pos)
                    .is_none_or(|k| k.id(&*h).owned_id() != "strangely_charming:sealed_cache")
                {
                    continue;
                }
                let roll = terrain::hash(seed ^ i64::from(y), x, z) as i64;
                let table = if kind == Kind::Vault { "overgrown_vault" } else { "buried_chambers" };
                let cache = format!(
                    r#"minecraft:chest{{LootTable:"strangely_charming:chests/{table}",LootTableSeed:{roll}L}}"#
                );
                execute(h, &format!("setblock {x} {y} {z} {cache}"));
            }
            if kind == Kind::Vault {
                crate::briar_rituals::vault_cages(h, l, site, seed);
            }
        }
    }
}

pub fn cleanup(h: &dyn ServerHost) {
    let now = h
        .level("minecraft:overworld")
        .and_then(|l| l.game_time(h))
        .unwrap_or(0);
    RUNE_PEARLS.lock().unwrap().retain(|_, until| now < *until);
}
pub fn reset() {
    RUNE_PEARLS.lock().unwrap().clear();
}

use crate::dev_compat::{OwnedResourceId as _};

use mod_api::*;
use std::{collections::BTreeSet, sync::OnceLock};

type TradingPlayers = BTreeSet<u128>;
static TRADING_PLAYERS: OnceLock<AttachmentKey<TradingPlayers>> = OnceLock::new();

pub fn register(registrar: &mut dyn Registrar) {
    TRADING_PLAYERS.get_or_init(|| {
        registrar
            .register_attachment_type(
                AttachmentDescriptor::new(
                    "strangely_charming:trading_players",
                    TradingPlayers::new,
                )
                .serialize(AttachmentCodec {
                    encode: |players| {
                        let uuids = players
                            .iter()
                            .flat_map(|id| [(*id >> 64) as i64, *id as i64])
                            .collect();
                        Ok([("players".into(), Tag::LongArray(uuids))].into())
                    },
                    decode: |tag| {
                        let Some(Tag::LongArray(uuids)) = tag.get(&"players".into()) else {
                            return Ok(TradingPlayers::new());
                        };
                        Ok(uuids
                            .chunks_exact(2)
                            .map(|uuid| {
                                (u128::from(uuid[0] as u64) << 64) | u128::from(uuid[1] as u64)
                            })
                            .collect())
                    },
                }),
            )
            .expect("register Strangely Charming villager trade protection")
    });
}

pub fn traded(host: &mut dyn ServerHost, event: &TradeWithVillagerEvent<'_>) {
    if event.kind != "minecraft:villager" {
        return;
    }
    let Some(player) = host.players().acting_player().map(|player| player.uuid()) else {
        return;
    };
    let Some(key) = TRADING_PLAYERS.get() else {
        return;
    };
    let holder = Holder::Entity(event.merchant);
    if let Ok(mut players) =
        key.get_existing(host, holder, |players| players.cloned().unwrap_or_default())
        && players.insert(player)
    {
        let _ = key.set(host, holder, players);
    }
}

pub fn protects(host: &mut dyn HitHost, event: &LivingIncomingDamageEvent<'_>) -> bool {
    if event.kind != "minecraft:villager" {
        return false;
    }
    let source = event.source;
    let melee = source.direct == source.causing
        && matches!(
            source.damage_type,
            "minecraft:player_attack" | "minecraft:mace_smash" | "minecraft:spear"
        );
    let projectile = source.direct != 0
        && source.direct != source.causing
        && (matches!(
            source.damage_type,
            "minecraft:arrow"
                | "minecraft:trident"
                | "minecraft:thrown"
                | "minecraft:fireworks"
                | "minecraft:wind_charge"
                | "minecraft:fireball"
        ) || source.damage_type == "minecraft:indirect_magic"
            && matches!(
                source.direct_type,
                Some("minecraft:splash_potion" | "minecraft:lingering_potion")
            ));
    if !melee && !projectile {
        return false;
    }
    let Some(Holder::Player(player)) = host.causing().and_then(|entity| entity.holder()) else {
        return false;
    };
    TRADING_PLAYERS.get().is_some_and(|key| {
        key.get_existing_in(host, Holder::Entity(event.entity as u32), |players| {
            players.is_some_and(|players| players.contains(&player))
        })
        .unwrap_or(false)
    })
}

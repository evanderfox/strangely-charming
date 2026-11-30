//! Per-player water exposure lives in saved attachments; the effect itself owns its linger.
use mod_api::*;
use std::sync::OnceLock;
static EFFECT: OnceLock<EffectKey> = OnceLock::new();
static BENEFITS: OnceLock<EffectKey> = OnceLock::new();
static FLUID: OnceLock<FluidKey> = OnceLock::new();
static EXPOSURE: std::sync::OnceLock<AttachmentKey<i32>> = std::sync::OnceLock::new();
pub fn register(r: &mut dyn Registrar) {
    EXPOSURE.get_or_init(|| {
        r.register_attachment_type(
            AttachmentDescriptor::new("strangely_charming:rosewater_exposure", || 0)
                .serialize(AttachmentCodec {
                    encode: |v| Ok([("ticks".into(), Tag::Int(*v))].into()),
                    decode: |tag| Ok(match tag.get(&"ticks".into()) {
                        Some(Tag::Int(v)) => (*v).clamp(0, 2400),
                        _ => 0,
                    }),
                }),
        ).expect("register Rosewater exposure")
    });
    BENEFITS.get_or_init(|| r.effect_key("strangely_charming:rosewater_benefits"));
    EFFECT.get_or_init(|| r.effect_key("strangely_charming:rosewater_euphoria"));
    FLUID.get_or_init(|| r.fluid_key("strangely_charming:rosewater"));
}
pub fn effect() -> Option<EffectKey> {
    EFFECT.get().copied()
}
pub fn benefits() -> Option<EffectKey> {
    BENEFITS.get().copied()
}
pub fn touching(h: &dyn Host, entity: EntityRef) -> bool {
    let (Some(fluid), Some(level), Some([min, max])) =
        (FLUID.get(), entity.level(h), entity.bounding_box(h))
    else {
        return false;
    };
    for x in min[0].floor() as i32..=(max[0] - 0.001).floor() as i32 {
        for y in min[1].floor() as i32..=(max[1] - 0.001).floor() as i32 {
            for z in min[2].floor() as i32..=(max[2] - 0.001).floor() as i32 {
                if level.fluid_state(h, [x, y, z]).is_some_and(|f| {
                    f.fluid == *fluid && y as f64 + f.amount as f64 / 9. > min[1] + 0.001
                }) {
                    return true;
                }
            }
        }
    }
    false
}

pub fn tick(h: &mut dyn ServerHost) {
    let Some(effect) = EFFECT.get() else {
        return;
    };
    for player in h.players().server_players() {
        let (Some(living), Some(level)) = (h.living(player.entity()), player.level(h)) else {
            continue;
        };
        if living.alive(h) != Some(true) || player.game_mode(h) == Some(GameMode::Spectator) {
            continue;
        }
        let old = living.effect(h, *effect);
        let holder = Holder::Player(player.uuid());
        if touching(h, player.entity()) {
            let stored = if old.is_none() {
                0
            } else {
                EXPOSURE.get().expect("registered attachment").get(h, holder, |value| *value).unwrap_or(0)
            };
            let ticks = (stored + 1).min(2400);
            let tier = (ticks / 600).min(4);
            if tier >= 1 { crate::loremaster::tracking::bathing(h, player, tier); }
            if ticks % 20 == 0
                || old.as_ref().is_none_or(|e| e.amplifier != tier)
                || ticks == 2400 && level.game_time(h).unwrap_or(0) % 20 == 0
            {
                living.add_effect(
                    h,
                    &ActiveEffect::new(*effect, 9600, tier, false, false, true),
                );
            }
            if let Some(benefits) = BENEFITS.get() {
                if level.game_time(h).unwrap_or(0) % 10 == 0
                    || living.effect(h, *benefits).is_none()
                {
                    living.add_effect(h, &ActiveEffect::new(*benefits, 30, 0, false, false, false));
                }
            }
            let _ = EXPOSURE.get().expect("registered attachment").set(h, holder, ticks);
        } else {
            crate::loremaster::tracking::bath_exit(h, player);
            if let Some(benefits) = BENEFITS.get() {
                living.remove_effect(h, *benefits);
            }
            if old.is_none() {
                let _ = EXPOSURE.get().expect("registered attachment").remove(h, holder);
            }
        }
    }
}

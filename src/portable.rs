//! Features hosted by the public mod API; tiny native helpers supply only unavailable inputs.
use mod_api::*;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
static RUNEBREAKER: OnceLock<ItemKey> = OnceLock::new();
static SKELETONS: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static FLEAS: OnceLock<EffectKey> = OnceLock::new();
static STINKY: OnceLock<EffectKey> = OnceLock::new();
static WIND: OnceLock<EffectKey> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    RUNEBREAKER.get_or_init(|| r.item_key("strangely_charming:runebreaker"));
    FLEAS.get_or_init(|| r.effect_key("minecraft:slowness"));
    STINKY.get_or_init(|| r.effect_key("strangely_charming:stinky"));
    WIND.get_or_init(|| r.effect_key("strangely_charming:strong_winds"));
}

pub fn tick(h: &mut dyn ServerHost) {
    let Some(&stinky) = STINKY.get() else { return };
    for p in h.players().server_players() {
        let (Some(l), Some(at), Some(body)) =
            (p.level(h), p.entity().position(h), h.living(p.entity()))
        else { continue };
        let feet = [
            at[0].floor() as i32,
            (at[1] + 0.15).floor() as i32,
            at[2].floor() as i32,
        ];
        if let Some(&wind) = WIND.get() {
            let windy = l.dimension_id() == crate::LEVEL
                && l.seed(h).is_some_and(|seed|
                    matches!(crate::regions::at(seed, feet[0], feet[2]), 0 | 2));
            if windy && body.effect(h, wind).is_none_or(|e| e.duration < 205) {
                body.add_effect(h, &ActiveEffect::new(wind, 240, 0, false, false, true));
            } else if !windy && body.effect(h, wind).is_some() {
                body.remove_effect(h, wind);
            }
        }
        if body.effect(h, stinky).is_some()
            && l.fluid_state(h, feet).is_some_and(|f| {
                matches!(
                    f.fluid.id(h).owned_id().as_str(),
                    "minecraft:water"
                        | "minecraft:flowing_water"
                        | "strangely_charming:strange_water"
                        | "strangely_charming:rosewater"
                ) && feet[1] as f64 + f.amount as f64 / 9. > at[1] + 0.15
            })
        {
            body.remove_effect(h, stinky);
            crate::loremaster::tracking::stinky_washed(h, p);
        }
    }
}
pub fn destroyed(h: &mut dyn ServerHost, e: &PlayerDestroyedBlockEvent) {
    let Some(age) = (0..=3).find(|n| {
        h.block_state_id(&format!("strangely_charming:red_briar[age={n}]")) == Some(e.state)
    }) else {
        return;
    };
    let Some(p) = h.players().acting_player() else {
        return;
    };
    if p.game_mode(h) == Some(GameMode::Creative) {
        return;
    }
    let Some(body) = h.living(p.entity()) else {
        return;
    };
    let tool = body.equipment(h, EquipmentSlot::MainHand).is_some_and(|s| {
        h.item_default_component(s.item(), "minecraft:tool")
            .is_some()
            || matches!(
                s.item().id(h).owned_id().as_str(),
                "minecraft:brush"
                    | "minecraft:fishing_rod"
                    | "minecraft:flint_and_steel"
                    | "minecraft:carrot_on_a_stick"
                    | "minecraft:warped_fungus_on_a_stick"
            )
    });
    if !tool
        && p.entity().hurt(
            h,
            "minecraft:sweet_berry_bush",
            0.25 * (age + 1) as f32,
            None,
            None,
        ) == Some(true)
    {
        if let Some(&effect) = FLEAS.get() {
            body.add_effect(h, &ActiveEffect::new(effect, 200, 0, false, true, true));
        }
    }
}
/// Tag membership is read on the server, rather than hard-coding vanilla skeleton kinds.
/// Reload invalidates it before the next authoritative tick.
pub fn invalidate_tags() {
    *SKELETONS.lock().unwrap() = None;
}
pub fn refresh_tags(h: &dyn ReloadContext) {
    let mut cache = SKELETONS.lock().unwrap();
    if cache.is_none() {
        *cache = Some(
            h.entity_type_keys()
                .into_iter()
                .filter_map(|k| h.entity_type_key_id(k).map(|id| id.as_ref().to_owned()))
                .filter(|id| h.entity_type_in_tag(id, "minecraft:skeletons"))
                .collect(),
        );
    }
}
pub fn skeleton_damage(_: &dyn HitHost, e: &mut LivingIncomingDamageEvent<'_>) {
    if matches!(
        e.source.damage_type,
        "minecraft:player_attack" | "minecraft:mob_attack"
    ) && SKELETONS
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|ids| ids.contains(e.kind))
        && e.causing_weapon
            .is_some_and(|s| Some(&s.item()) == RUNEBREAKER.get())
    {
        e.container.set_new_damage(e.container.new_damage() * 1.5);
    }
}

// The Nightly hit host only lends an event snapshot. Capture the player state
// around the authoritative motion tick, then apply contact effects afterward.
#[derive(Clone, Copy)]
struct MotionEffects {
    player: u32,
    wind: bool,
    near_briar: bool,
    briar_hit: bool,
}
thread_local! {
    static MOTION_EFFECTS: std::cell::Cell<Option<MotionEffects>> = const { std::cell::Cell::new(None) };
}

pub fn flight_begin(h: &dyn ServerHost, player: PlayerRef) {
    let entity = player.entity();
    let wind = WIND.get().is_some_and(|&key|
        h.living(entity).is_some_and(|living| living.effect(h, key).is_some()));
    let near_briar = entity.block_position(h).zip(player.level(h)).is_some_and(|([x,y,z], level)| {
        (-1..=1).any(|dx| (-1..=1).any(|dz| (0..=1).any(|dy|
            level.block(h, [x + dx, y + dy, z + dz]).is_some_and(|block|
                block.id(h).owned_id() == "strangely_charming:red_briar"))))
    });
    MOTION_EFFECTS.set(Some(MotionEffects { player: entity.id(), wind, near_briar, briar_hit: false }));
}

pub fn wind_wall_damage(event: &mut LivingIncomingDamageEvent<'_>) {
    if event.source.damage_type == "minecraft:fly_into_wall"
        && MOTION_EFFECTS.get().is_some_and(|e| e.player == event.entity as u32 && e.wind)
    {
        event.container.set_new_damage(event.container.new_damage() * 0.25);
    }
}

pub fn briar_contact(event: &LivingDamagePostEvent<'_>) {
    if event.source.damage_type != "minecraft:sweet_berry_bush"
        || event.container.health_damage() <= 0.0
    {
        return;
    }
    if let Some(mut motion) = MOTION_EFFECTS.get()
        && motion.player == event.entity as u32 && motion.near_briar
    {
        motion.briar_hit = true;
        MOTION_EFFECTS.set(Some(motion));
    }
}

pub fn flight_end(h: &mut dyn ServerHost, player: PlayerRef) {
    if MOTION_EFFECTS.take().is_some_and(|motion|
        motion.player == player.entity().id() && motion.briar_hit)
        && let (Some(&slowness), Some(living)) = (FLEAS.get(), h.living(player.entity()))
    {
        living.add_effect(h, &ActiveEffect::new(slowness, 200, 0, false, true, true));
    }
}

static ROCKET_TICK: Mutex<Option<i64>> = Mutex::new(None);
pub fn rocket_pulse(tick: i64) {
    *ROCKET_TICK.lock().unwrap() = Some(tick);
}
pub fn reset_view() {
    *ROCKET_TICK.lock().unwrap() = None;
}
fn flying(h: &dyn ClientHost) -> bool {
    let Some(e) = h.local_player().map(|p| p.entity()) else {
        return false;
    };
    let Some(l) = h.living(e) else { return false };
    l.is_gliding(h) == Some(true) && WIND.get().is_some_and(|&k| l.effect(h, k).is_some())
}
pub fn fov(h: &dyn ClientHost, e: &mut ComputeFovModifierEvent) {
    if flying(h) {
        e.modifier *= 1.04;
    }
}
pub fn draw(h: &dyn ClientHost, e: &mut RenderGuiPostEvent<'_>) {
    if h.hud_mode() != HudMode::AllVisible || h.mod_screen().is_some() || !flying(h) {
        return;
    }
    let (Some(now), Some(start)) = (h.clock(), *ROCKET_TICK.lock().unwrap()) else {
        return;
    };
    let elapsed = now.game_time - start;
    if !(0..24).contains(&elapsed) {
        return;
    }
    let intensity = ((24 - elapsed) as f32 / 12.).min(1.);
    let [w, h] = e.draw.size();
    let time = now.game_time as f32;
    for i in 0..18 {
        let phase = (time * 0.045 + i as f32 * 0.173).rem_euclid(1.);
        let angle = i as f32 * 2.399963;
        let (ax, ay) = (angle.cos(), angle.sin());
        let radius = 0.54 + phase * 0.44;
        let (cx, cy) = (w * 0.5, h * 0.5);
        let (x, y) = (cx + ax * cx * radius, cy + ay * cy * radius);
        let alpha = ((phase * std::f32::consts::PI).sin() * 150. * intensity) as u32;
        let color = if i == 3 { 0xc77c69 } else { 0xd2d5ce };
        for step in 0..(4. + phase * 12.) as u32 {
            e.draw.fill(
                [x + ax * step as f32, y + ay * step as f32, 1., 1.],
                (alpha << 24) | color,
            );
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _, OwnedEquipment as _};

pub fn has_wind_in_flight(h: &dyn Host, living: LivingRef) -> bool {
    living.is_gliding(h) == Some(true)
        && WIND.get().is_some_and(|&key| living.effect(h, key).is_some())
}

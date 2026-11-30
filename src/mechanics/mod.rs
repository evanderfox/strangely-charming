use mod_api::*;

mod blast;
pub mod hive;
pub mod hive_menu;
mod machines;
mod redbark;

pub use blast::{SafeBlast, queue_safe_prime, take_safe_prime};

pub const GREATER_AMPLIFIER: i32 = 17;
const EFFECT: &str = "minecraft:invisibility";
const CONSUME: &str = "strangely_charming:greater_invisibility";
const LONG_CONSUME: &str = "strangely_charming:long_greater_invisibility";

static HIDDEN: std::sync::OnceLock<AttachmentKey<bool>> = std::sync::OnceLock::new();
pub const HIDDEN_CODEC: AttachmentCodec<bool> = AttachmentCodec {
    encode: |hidden| Ok([("hidden".into(), Tag::Byte(i8::from(*hidden)))].into()),
    decode: |data| match data.get(&"hidden".into()) {
        Some(Tag::Byte(n)) => Ok(*n != 0),
        _ => Err(AttachmentError::Decode),
    },
};
fn register_hidden(r: &mut dyn Registrar) -> AttachmentKey<bool> {
    r.register_attachment_type(
        AttachmentDescriptor::new(CONSUME, || false).serialize(HIDDEN_CODEC).sync(HIDDEN_CODEC)
    ).expect("register Greater Invisibility visibility")
}

fn greater(host: &dyn Host, player: LivingRef) -> bool {
    host.effect_key(EFFECT)
        .and_then(|key| player.effect(host, key))
        .is_some_and(|effect| effect.amplifier == GREATER_AMPLIFIER)
}

fn clear_attackers(host: &mut dyn ServerHost, player: EntityRef) {
    let Some(level) = player.level(host) else {
        return;
    };
    let Some(position) = player.position(host) else {
        return;
    };
    let Some(nearby) = level.entities_in(
        host,
        position.map(|coordinate| coordinate - 256.0),
        position.map(|coordinate| coordinate + 256.0),
    ) else {
        return;
    };
    for entity in nearby {
        if let Some(mob) = host.mob(entity)
            && mob
                .target(host)
                .is_some_and(|target| target.entity() == player)
        {
            mob.set_target(host, None);
        }
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    machines::register(registrar);
    machines::register_screens(registrar);
    redbark::register(registrar);
    hive::register(registrar);
    hive_menu::register(registrar);
    HIDDEN.get_or_init(|| register_hidden(registrar));
}

pub fn consume_effect(host: &mut dyn ServerHost, event: &mut ConsumeEffectEvent<'_>) {
    let duration = match event.kind {
        CONSUME => 20 * 90,
        LONG_CONSUME => 20 * 240,
        _ => return,
    };
    let Some(user) = host.players().acting_player().map(|player| player.entity()) else {
        return;
    };
    let Some(player) = host.living(user) else {
        return;
    };
    let Some(key) = host.effect_key(EFFECT) else {
        return;
    };
    player.add_effect(
        host,
        &ActiveEffect::new(key, duration, GREATER_AMPLIFIER, false, false, true),
    );
    clear_attackers(host, user);
}

pub fn player_tick_post(host: &mut dyn ServerHost, player: PlayerRef) {
    hive_menu::tick(host, player);
    let holder = Holder::Player(player.uuid());
    let hidden = host
        .living(player.entity())
        .is_some_and(|player| greater(host, player));
    if hidden {
        if !HIDDEN.get().expect("registered attachment")
            .get_existing(host, holder, |value| value.copied())
            .ok()
            .flatten()
            .unwrap_or(false)
        {
            clear_attackers(host, player.entity());
            let _ = HIDDEN.get().expect("registered attachment").set(host, holder, true);
        }
    } else if HIDDEN.get().expect("registered attachment").has(host, holder).unwrap_or(false) {
        let _ = HIDDEN.get().expect("registered attachment").remove(host, holder);
    }
}

pub fn living_change_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) {
    if event.new_target.is_some_and(|target| greater(host, target)) {
        *event.new_target = None;
    }
}

thread_local! {
    static DRAGON_COMBAT_VIEW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn begin_dragon_combat_view() {
    DRAGON_COMBAT_VIEW.set(true);
}

pub fn take_dragon_combat_view() -> bool {
    DRAGON_COMBAT_VIEW.replace(false)
}

pub fn waterproof(name: &str) -> bool {
    if matches!(
        name,
        "strangely_charming:player_only_pressure_plate"
            | "strangely_charming:rune_torch"
            | "strangely_charming:rune_wall_torch"
    ) {
        return true;
    }
    matches!(
        name.strip_prefix("strangely_charming:waterproof_"),
        Some("lever" | "stone_button" | "repeater" | "comparator" | "stone_pressure_plate")
    )
}

thread_local! {
    static TNT_RENDER_ID: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}

pub fn mark_tnt_render_id(id: u32) {
    TNT_RENDER_ID.set(Some(id));
}

pub fn take_tnt_render_id() -> Option<u32> {
    TNT_RENDER_ID.take()
}

use crate::dev_compat::{EntitySnapshot as _};

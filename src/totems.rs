use mod_api::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const RETURNING: &str = "strangely_charming:totem_of_returning";
pub const RETURNING_WORN: &str = "strangely_charming:totem_of_returning_worn";
const SHIELDING: &str = "strangely_charming:totem_of_shielding";
const TRANSPOSE: &str = "strangely_charming:totem_of_transposition";
const SHIELDING_WORN: &str = "strangely_charming:totem_of_shielding_worn";
const TRANSPOSE_WORN: &str = "strangely_charming:totem_of_transposition_worn";
const GEAR: &str = "strangely_charming:totem_of_instant_gear";
const EXPERIENCE: &str = "strangely_charming:totem_of_experience";
const FLYING: &str = "strangely_charming:totem_of_flying";

const CUSTOM: &str = "minecraft:custom_data";
const DESTINATION: &str = "sc_return";
const BLOCK: &str = "sc_block";
const ITEMS: &str = "sc_gear";
const XP: &str = "strangely_charming:experience";
const MEMORIAL: &str = "sc_gear_memorial";
// Color indices are those of the shared legendary glint renderer.
const BLUE_GLINT: i8 = 1;
const GREEN_GLINT: i8 = 5;
const PURPLE_GLINT: i8 = 6;
const LEGACY_WEAR: &str = "sc_totem_wear";
const SHIELD_USES: u32 = 128;
const RETURN_USES: u32 = 5;
const TRANSPOSE_USES: u32 = 20;
const LEGACY_TRANSPOSE_LORE: &str = "Can be used to relocate spawners, full chests, and more";

fn transpose_cost(block: &str) -> u32 {
    if block == "minecraft:spawner" {
        TRANSPOSE_USES
    } else {
        1
    }
}

fn base_id(id: &str) -> &str {
    match crate::item_id_migration::canonical(id) {
        RETURNING_WORN => RETURNING,
        SHIELDING_WORN => SHIELDING,
        TRANSPOSE_WORN => TRANSPOSE,
        current => current,
    }
}

fn original(id: &str) -> bool {
    matches!(
        base_id(id),
        RETURNING | SHIELDING | TRANSPOSE | GEAR | EXPERIENCE | FLYING
    )
}

pub fn tooltip_id(h: &dyn Host, stack: &ItemStack) -> Option<Identifier> {
    let id = stack.item().id(h).owned_id();
    original(&id).then(|| Identifier::parse(base_id(&id)).ok()).flatten()
}

pub fn tooltip(h: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
    use mod_api::text::{TextContent, TextStyle};
    match base_id(&event.stack.item().id(h).owned_id()) {
        RETURNING => {
            returning_tooltip(event);
            return;
        }
        TRANSPOSE => {}
        _ => return,
    }
    let Some(stack) = event.stack.project() else { return };
    let payload = data(&stack);
    let stored = compound(&payload, BLOCK).and_then(|block| string(block, "id"));
    let translation = stored
        .as_ref()
        .map(|id| format!("block.{}", id.replace(':', ".")));
    event.lines.retain(|line| {
        let Ok((line, _)) = line else { return true };
        match &line.content {
        TextContent::Literal(text) => text != LEGACY_TRANSPOSE_LORE,
        TextContent::Translatable { key, .. } => Some(key) != translation.as_ref(),
        _ => true,
        }
    });
    let charges = TRANSPOSE_USES.saturating_sub(wear(&stack));
    if let Some(key) = translation {
        let mut style = TextStyle::default();
        style.color = Some("aqua".into());
        let _ = event.lines.push(Text::translate(key, vec![]).with_style(style), 0xffffffff);
    }
    let mut detail = TextStyle::default();
    detail.color = Some("gray".into());
    for line in [
        format!("Charges: {charges} / {TRANSPOSE_USES}"),
        "Sneak-use to move blocks".into(),
        "Spawner: 20 charges".into(),
    ] {
        let _ = event.lines.push(Text::literal(line).with_style(detail.clone()), 0xffffffff);
    }
}

fn returning_tooltip(event: &mut ItemTooltipEvent<'_>) {
    use mod_api::text::{TextContent, TextStyle};
    let Some(stack) = event.stack.project() else { return };
    let Some((dimension, [x, y, z])) = binding(&data(&stack)) else {
        return;
    };
    let old = format!("{dimension} · {x}, {y}, {z}");
    event.lines.retain(|line| {
        let Ok((line, _)) = line else { return true };
        !matches!(&line.content, TextContent::Literal(text) if text == &old)
    });
    let dimension = match dimension.as_str() {
        "minecraft:overworld" => "overworld",
        "minecraft:the_nether" => "the nether",
        "minecraft:the_end" => "the end",
        crate::LEVEL => "the outerlands",
        _ => dimension.as_str(),
    };
    let mut style = TextStyle::default();
    style.color = Some("gray".into());
    for line in ["Returns to:".into(), format!("{dimension} · {x}, {y}, {z}")] {
        let _ = event.lines.push(Text::literal(line).with_style(style.clone()), 0xffffffff);
    }
}

pub fn break_sound(h: &mut dyn ServerHost, player: PlayerRef) {
    player_sound(h, player, "minecraft:block.decorated_pot.shatter", 1.0);
}

fn player_sound(h: &mut dyn ServerHost, player: PlayerRef, sound: &str, volume: f32) {
    if let (Some(level), Some(at)) = (player.level(h), player.entity().position(h)) {
        level.play_sound(h, sound, at, SoundSource::Players, volume, 1.0, None);
    }
}

fn custom_data(stack: &ItemStack) -> Option<&Compound> {
    match stack
        .components()
        .and_then(|c| c.as_nbt().get(&CUSTOM.into()))
    {
        Some(Tag::Compound(data)) => Some(data),
        _ => None,
    }
}

fn data(stack: &ItemStack) -> Compound {
    custom_data(stack).cloned().unwrap_or_default()
}

fn string(data: &Compound, key: &str) -> Option<String> {
    match data.get(&key.into())? {
        Tag::String(value) => Some(value.to_string_lossy()),
        _ => None,
    }
}

fn compound<'a>(data: &'a Compound, key: &str) -> Option<&'a Compound> {
    match data.get(&key.into())? {
        Tag::Compound(value) => Some(value),
        _ => None,
    }
}

fn number(data: &Compound, key: &str) -> i32 {
    match data.get(&key.into()) {
        Some(Tag::Int(n)) => *n,
        _ => 0,
    }
}

fn wear(stack: &ItemStack) -> u32 {
    let legacy = custom_data(stack).map_or(0, |data| number(data, LEGACY_WEAR).max(0) as u32);
    legacy.max(stack.damage())
}

const MAX_STACK: &str = "minecraft:max_stack_size";
const MAX_DAMAGE: &str = "minecraft:max_damage";
const DAMAGE: &str = "minecraft:damage";

static DURABLE_KEYS: OnceLock<BTreeMap<&'static str, [ItemKey; 2]>> = OnceLock::new();

fn with_wear(h: &dyn Host, stack: &ItemStack, amount: u32, maximum: u32) -> Option<ItemStack> {
    let worn = amount > 0;
    let keys = DURABLE_KEYS.get()?.get(base_id(&stack.item().id(h).owned_id()))?;
    let mut updated = ItemStack::new(keys[usize::from(worn)], if worn { 1 } else { stack.count() })?;
    let mut patch = stack.components().map(|v| v.as_nbt().clone()).unwrap_or_default();
    for key in [MAX_DAMAGE, DAMAGE, MAX_STACK] {
        patch.remove(&key.into());
        patch.remove(&format!("!{key}").as_str().into());
    }
    if let Some(Tag::Compound(payload)) = patch.get_mut(&CUSTOM.into())
        && payload.remove(&LEGACY_WEAR.into()).is_some()
        && payload.is_empty()
    {
        patch.remove(&CUSTOM.into());
    }
    updated.apply_components(&patch).ok()?;
    if worn {
        updated.set_damage(amount.min(maximum - 1));
    }
    Some(updated)
}

fn needs_wear_migration(h: &dyn Host, stack: &ItemStack) -> bool {
    let id = stack.item().id(h).owned_id();
    let worn = base_id(&id) != id;
    let overrides_base = stack.components().is_some_and(|parts| {
        [MAX_STACK, MAX_DAMAGE].iter().any(|key| parts.as_nbt().contains_key(&(*key).into()))
    });
    custom_data(stack).is_some_and(|data| data.contains_key(&LEGACY_WEAR.into()))
        || (stack.damage() != 0) != worn
        || (worn && stack.count() > 1)
        || overrides_base
}

fn normalize_inventory_wear(
    h: &mut dyn ServerHost,
    player: PlayerRef,
    slot: u32,
    stack: ItemStack,
    maximum: u32,
) -> ItemStack {
    if !needs_wear_migration(h, &stack) {
        return stack;
    }
    let amount = wear(&stack);
    let Some(updated) = with_wear(h, &stack, amount, maximum) else {
        return stack;
    };
    let ok = h.transaction(|h, _| {
    let mut remaining = stack.count() - updated.count();
    let mut ok = player.set_inventory_slot(h, slot, Some(updated.clone())).is_ok();
    while ok && remaining > 0 {
        ok = player.give_stack(h, updated.clone()).is_ok();
        remaining -= 1;
    }
        ok.then_some(()).ok_or(())
    }).is_ok();
    if ok { updated } else { stack }
}

// Keep the changed totem in the active slot and put the remainder back into
// inventory. The engine drops only the remainder if the inventory is full.
fn update_one(
    h: &mut dyn ServerHost,
    p: PlayerRef,
    slot: u32,
    old: &ItemStack,
    mut updated: Option<ItemStack>,
) -> bool {
    if updated.as_ref() == Some(old) {
        return true;
    }
    let written = h.transaction(|h, _| {
        (|| -> Option<()> {
        let mut remainder = old.clone().split(1).remainder;
        if let Some(stack) = updated.as_mut() {
            stack.set_count(1).ok()?;
        } else {
            updated = remainder.take();
        }
        p.set_inventory_slot(h, slot, updated).ok()?;
        if let Some(stack) = remainder {
            p.give_stack(h, stack).ok()?;
        }
        Some(())
        })().ok_or(())
    }).is_ok();
    written
}

fn lore(key: &str, value: &str, color: &str, italic: bool) -> Tag {
    Tag::Compound(
        [
            (key.into(), Tag::String(value.into())),
            ("color".into(), Tag::String(color.into())),
            ("italic".into(), Tag::Byte(i8::from(italic))),
        ]
        .into(),
    )
}

fn styled(
    mut stack: ItemStack,
    mut data: Compound,
    dye: Option<i8>,
    lines: Vec<Tag>,
) -> Option<ItemStack> {
    data.remove(&"sc_glint_dye".into());
    if let Some(dye) = dye {
        data.insert("sc_glint_dye".into(), Tag::Byte(dye));
    }
    let mut components: Compound = [
        (CUSTOM.into(), Tag::Compound(data)),
        ("minecraft:lore".into(), Tag::List(lines.into())),
    ]
    .into();
    if dye.is_some()
        || stack.components().is_some_and(|c| {
            c.as_nbt()
                .get(&"minecraft:enchantment_glint_override".into())
                .is_some()
        })
    {
        components.insert(
            "minecraft:enchantment_glint_override".into(),
            Tag::Byte(i8::from(dye.is_some())),
        );
    }
    stack.apply_components(&components).ok()?;
    Some(stack)
}

fn hand_slot(h: &dyn Host, p: PlayerRef, hand: Hand) -> Option<u32> {
    if hand == Hand::Off {
        Some(40)
    } else {
        p.selected_slot(h).map(|slot| slot as u32)
    }
}

fn message(h: &mut dyn ServerHost, p: PlayerRef, text: &str) {
    crate::progression::msg(h, p, text);
}

pub(crate) fn xp_base(level: i64) -> i64 {
    match level {
        0..=16 => level * (level + 6),
        17..=31 => (5 * level * level - 81 * level + 720) / 2,
        _ => (9 * level * level - 325 * level + 4440) / 2,
    }
}

fn xp_balance(h: &dyn Host, player: PlayerRef) -> Option<i32> {
    let xp = player.experience(h)?;
    if !(0..=21864).contains(&xp.level) || !xp.progress.is_finite() {
        return None;
    }
    let level = i64::from(xp.level);
    let spent =
        (f64::from(xp.progress) * (xp_base(level + 1) - xp_base(level)) as f64).round() as i64;
    i32::try_from(xp_base(level) + spent.max(0)).ok()
}

fn set_xp(h: &mut dyn ServerHost, player: PlayerRef, total: i32) -> bool {
    let (mut low, mut high) = (0, 21865);
    while high - low > 1 {
        let mid = (low + high) / 2;
        if xp_base(mid) <= i64::from(total) {
            low = mid;
        } else {
            high = mid;
        }
    }
    player.set_experience_levels(h, low as i32)
        && player.set_experience_points(h, total - xp_base(low) as i32)
        && player.set_total_experience(h, total)
}

fn experience(h: &mut dyn ServerHost, p: PlayerRef, slot: u32, stack: &ItemStack, sneak: bool) {
    let mut payload = data(stack);
    let stored = number(&payload, XP).max(0);
    let balance = if sneak {
        let Some(balance) = xp_balance(h, p) else {
            return;
        };
        balance
    } else {
        0
    };
    let released = if sneak {
        0
    } else {
        stored.min(xp_base(5) as i32)
    };
    if released == 0 && balance == 0 {
        return;
    }
    let Some(value) = stored.checked_add(balance).map(|total| total - released) else {
        return;
    };
    if value == 0 {
        payload.remove(&XP.into());
    } else {
        payload.insert(XP.into(), Tag::Int(value));
    }
    let lines = (value > 0).then(|| {
        lore(
            "text",
            &format!("Stored experience: {value} XP"),
            "green",
            false,
        )
    });
    let stamp = if crate::loremaster::active(h, p, "borrowed_experience").is_some() {
        let stamp = crate::loremaster::custom_string(stack, "sc_xp_quest")
            .unwrap_or_else(crate::loremaster::tracking::nonce);
        payload.insert("sc_xp_quest".into(), Tag::String(stamp.as_str().into()));
        Some(stamp)
    } else {
        None
    };
    let Some(updated) = styled(
        stack.clone(),
        payload,
        (value > 0).then_some(GREEN_GLINT),
        lines.into_iter().collect(),
    ) else {
        return;
    };
    let ok = h.transaction(|h, _| {
    let ok = update_one(h, p, slot, stack, Some(updated))
        && if sneak {
            set_xp(h, p, 0)
        } else {
            release_experience(h, p, released)
        };
    if sneak && !ok {
        // The XP setters are immediate, while slot and orb writes are journaled.
        set_xp(h, p, balance);
    }
        ok.then_some(()).ok_or(())
    }).is_ok();
    if ok && let Some(stamp) = stamp {
        crate::loremaster::tracking::xp_exchange(h, p, &stamp, balance as u32, released as u32);
    }
    if ok && sneak {
        player_sound(h, p, "minecraft:entity.experience_orb.pickup", 1.0);
    }
}

fn release_experience(h: &mut dyn ServerHost, p: PlayerRef, points: i32) -> bool {
    let (Some(level), Some([x, y, z])) = (p.level(h), p.entity().position(h)) else {
        return false;
    };
    level.award_experience(h, x, y + 0.5, z, points as u32)
}

fn bound(stack: ItemStack, dimension: &str, pos: [i32; 3]) -> Option<ItemStack> {
    let mut payload = data(&stack);
    payload.insert(
        DESTINATION.into(),
        Tag::Compound(
            [
                ("dimension".into(), Tag::String(dimension.into())),
                ("pos".into(), Tag::IntArray(pos.to_vec())),
            ]
            .into(),
        ),
    );
    styled(stack, payload, Some(PURPLE_GLINT), Vec::new())
}

pub fn journal_return(h: &mut dyn ServerHost, p: PlayerRef, dimension: &str, pos: [i32; 3]) {
    if let Some((slot, stack)) = p
        .inventory_slots(h)
        .unwrap_or_default()
        .into_iter()
        .find(|(_, stack)| base_id(&stack.item().id(h).owned_id()) == RETURNING)
    {
        travel(h, p, slot, &stack, dimension, pos);
    }
}

fn return_to(h: &mut dyn ServerHost, p: PlayerRef, slot: u32, stack: &ItemStack, sneak: bool) {
    let Some(level) = p.level(h) else { return };
    if sneak {
        if let Some(at) = p.entity().block_position(h) {
            if let Some(updated) = bound(stack.clone(), level.dimension_id(), at) {
                if update_one(h, p, slot, stack, Some(updated)) {
                    message(h, p, "Bound the Totem of Returning to this location.");
                }
            }
        }
        return;
    }
    let Some((dimension, at)) = binding(&data(stack)) else {
        message(h, p, "Sneak-use to bind this totem to your location.");
        return;
    };
    travel(h, p, slot, stack, &dimension, at);
}

fn binding(payload: &Compound) -> Option<(String, [i32; 3])> {
    let target = compound(payload, DESTINATION)?;
    let dimension = string(target, "dimension")?;
    let Tag::IntArray(coords) = target.get(&"pos".into())? else {
        return None;
    };
    Some((dimension, coords.as_slice().try_into().ok()?))
}

fn upgrade_inventory(h: &mut dyn ServerHost, p: PlayerRef) {
    if RETURNS.lock().unwrap().contains_key(&p.uuid()) {
        return;
    }
    for (slot, stack) in p.inventory_slots(h).unwrap_or_default() {
        let id = stack.item().id(h).owned_id();
        let maximum = match base_id(&id) {
            RETURNING => RETURN_USES,
            SHIELDING => SHIELD_USES,
            TRANSPOSE => TRANSPOSE_USES,
            _ => continue,
        };
        let stack = normalize_inventory_wear(h, p, slot, stack, maximum);
        if base_id(&id) != RETURNING {
            continue;
        }
        let payload = data(&stack);
        if !payload.contains_key(&"sc_glint_dye".into())
            && let Some((dimension, at)) = binding(&payload)
            && let Some(updated) = bound(stack, &dimension, at)
        {
            let _ = p.set_inventory_slot(h, slot, Some(updated));
        }
    }
}

struct ReturnTrip {
    dimension: String,
    pos: [i32; 3],
    slot: u32,
    stack: ItemStack,
    queued: Instant,
    going: Option<[f64; 3]>,
}

static RETURNS: Mutex<BTreeMap<u128, ReturnTrip>> = Mutex::new(BTreeMap::new());
static RETURN_TICKET: OnceLock<TicketController> = OnceLock::new();

fn return_ticket(h: &mut dyn ServerHost, uuid: u128, trip: &ReturnTrip, force: bool) {
    if let (Some(ticket), Some(level)) = (RETURN_TICKET.get(), h.level(&trip.dimension)) {
        let [x, _, z] = trip.pos;
        if let Some(chunk) = level.chunk_ref(h, [x.div_euclid(16), z.div_euclid(16)]) {
            chunk.set_mod_forced(h, *ticket, TicketOwner::Entity(uuid), force, false);
        }
    }
}

fn travel(
    h: &mut dyn ServerHost,
    p: PlayerRef,
    slot: u32,
    stack: &ItemStack,
    dimension: &str,
    pos: [i32; 3],
) {
    if Identifier::parse(dimension).is_err() || RETURNS.lock().unwrap().contains_key(&p.uuid()) {
        return;
    }
    if h.level(dimension).is_none() {
        h.commands()
            .run_command(&format!("execute in {dimension} run forceload query"));
    }
    let Some(level) = h.level(dimension) else {
        message(h, p, "The totem's destination is unavailable.");
        return;
    };
    let [x, _, z] = pos.map(f64::from);
    if level
        .world_border(h)
        .is_some_and(|[left, front, right, back]| x < left || x >= right || z < front || z >= back)
    {
        message(h, p, "The totem's destination is outside the world border.");
        return;
    }
    let trip = ReturnTrip {
        dimension: dimension.into(),
        pos,
        slot,
        stack: stack.clone(),
        queued: Instant::now(),
        going: None,
    };
    if level.is_loaded(h, pos) {
        depart(h, p, level, trip);
    } else {
        return_ticket(h, p.uuid(), &trip, true);
        RETURNS.lock().unwrap().insert(p.uuid(), trip);
    }
}

fn centered([x, y, z]: [i32; 3]) -> [f64; 3] {
    [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5]
}

fn clear_arrival(h: &dyn ServerHost, level: LevelRef, [x, y, z]: [i32; 3]) -> bool {
    let [cx, cy, cz] = centered([x, y, z]);
    if !level.is_loaded(h, [x, y, z])
        || level.world_border(h).is_some_and(|[left, front, right, back]| {
            cx - 0.3 < left || cx + 0.3 >= right || cz - 0.3 < front || cz + 0.3 >= back
        })
    {
        return false;
    }
    let clear = [y, y.saturating_add(1)].into_iter().all(|y| {
        level.in_world_bounds(h, [x, y, z]) != Some(false)
            && level.block(h, [x, y, z]).is_some_and(|block| {
                matches!(block.id(h).owned_id().as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
            })
    });
    clear && level.has_collisions(h, [
        cx - 0.3, cy, cz - 0.3, cx + 0.3, cy + 1.8, cz + 0.3,
    ]) != Some(true)
}

pub(crate) fn safe_return(h: &dyn ServerHost, level: LevelRef, original: [i32; 3]) -> Option<[f64; 3]> {
    if clear_arrival(h, level, original) {
        return Some(centered(original));
    }
    const RADIUS: i32 = 6;
    static OFFSETS: OnceLock<Vec<[i32; 3]>> = OnceLock::new();
    let offsets = OFFSETS.get_or_init(|| {
        let mut offsets = Vec::new();
        for x in -RADIUS..=RADIUS {
            for y in -RADIUS..=RADIUS {
                for z in -RADIUS..=RADIUS {
                    let distance = x*x + y*y + z*z;
                    if (1..=RADIUS*RADIUS).contains(&distance) {
                        offsets.push([x, y, z]);
                    }
                }
            }
        }
        offsets.sort_by_key(|&[x, y, z]| (x*x + y*y + z*z, y.abs()));
        offsets
    });
    offsets.iter().find_map(|delta| {
        let [x,y,z] = std::array::from_fn(|i| original[i].saturating_add(delta[i]));
        let floor = [x,y.saturating_sub(1),z];
        if !clear_arrival(h, level, [x,y,z])
            || level.block_face_sturdy(h, floor, BlockFace::Up, SupportType::Full) != Some(true)
            || level.fluid_state(h, floor).is_some_and(|fluid| fluid.amount > 0)
            || level.block(h, floor).is_none_or(|block| matches!(
                block.id(h).owned_id().as_str(),
                "minecraft:magma_block" | "minecraft:campfire" | "minecraft:soul_campfire"
                    | "minecraft:cactus" | "minecraft:powder_snow"
            ))
        {
            return None;
        }
        Some(centered([x,y,z]))
    })
}

fn depart(h: &mut dyn ServerHost, p: PlayerRef, level: LevelRef, mut trip: ReturnTrip) {
    let Some(to) = safe_return(h, level, trip.pos) else {
        return_ticket(h, p.uuid(), &trip, false);
        message(h, p, "The totem's destination is obstructed.");
        return;
    };
    let same_dimension = p
        .level(h)
        .is_some_and(|l| l.dimension_id() == trip.dimension);
    if !crate::labyrinth::travel_allowed(h, p.entity(), to, !same_dimension) {
        return_ticket(h, p.uuid(), &trip, false);
        return;
    }
    if same_dimension {
        if p.entity().teleport_to(h, to, None) {
            finish_return(h, p, &trip);
        }
        return_ticket(h, p.uuid(), &trip, false);
    } else {
        trip.going = Some(to);
        let dimension = trip.dimension.clone();
        RETURNS.lock().unwrap().insert(p.uuid(), trip);
        if !p.entity().teleport_to_level(h, &dimension, to, None) {
            cancel_return(h, p.uuid());
        }
    }
}

fn finish_return(h: &mut dyn ServerHost, p: PlayerRef, trip: &ReturnTrip) {
    if !still_holding(h, p, trip) {
        return;
    }
    let amount = wear(&trip.stack).saturating_add(1);
    let broke = amount >= RETURN_USES;
    let updated = if broke {
        None
    } else {
        let Some(updated) = with_wear(h, &trip.stack, amount, RETURN_USES) else { return };
        Some(updated)
    };
    if update_one(h, p, trip.slot, &trip.stack, updated) {
        if let (Some(body), Some(effect)) =
            (h.living(p.entity()), h.effect_key("minecraft:slow_falling"))
        {
            body.add_effect(h, &ActiveEffect::new(effect, 40, 0, false, false, false));
        }
        player_sound(h, p, "minecraft:entity.enderman.teleport", 0.35);
        if broke {
            break_sound(h, p);
        }
    }
}

fn still_holding(h: &dyn Host, p: PlayerRef, trip: &ReturnTrip) -> bool {
    p.inventory_slots(h).is_some_and(|items| {
        items
            .iter()
            .any(|(slot, item)| *slot == trip.slot && item == &trip.stack)
    })
}

fn cancel_return(h: &mut dyn ServerHost, uuid: u128) {
    let trip = RETURNS.lock().unwrap().remove(&uuid);
    if let Some(trip) = trip {
        return_ticket(h, uuid, &trip, false);
    }
}

pub fn returned(h: &mut dyn ServerHost, e: &mut PlayerTeleportedEvent<'_>) {
    let uuid = e.player;
    let matched = RETURNS.lock().unwrap().get(&uuid).is_some_and(|trip| {
        trip.dimension == e.dimension
            && trip
                .going
                .is_some_and(|at| at.into_iter().zip(e.to).all(|(a, b)| (a - b).abs() < 0.25))
    });
    if matched {
        let trip = RETURNS.lock().unwrap().remove(&uuid);
        if let Some(trip) = trip {
            if let Some(player) = h.player(uuid) {
                finish_return(h, player, &trip);
            }
            return_ticket(h, uuid, &trip, false);
        }
    }
}

fn tick_returns(h: &mut dyn ServerHost) {
    let plans = std::mem::take(&mut *RETURNS.lock().unwrap());
    for (uuid, trip) in plans {
        let Some(player) = h.player(uuid) else {
            return_ticket(h, uuid, &trip, false);
            continue;
        };
        if !still_holding(h, player, &trip) {
            return_ticket(h, uuid, &trip, false);
        } else if trip.queued.elapsed() > Duration::from_secs(20) {
            return_ticket(h, uuid, &trip, false);
            message(h, player, "The totem could not reach its destination.");
        } else if trip.going.is_none()
            && let Some(level) = h.level(&trip.dimension)
            && level.is_loaded(h, trip.pos)
        {
            depart(h, player, level, trip);
        } else {
            RETURNS.lock().unwrap().insert(uuid, trip);
        }
    }
}

fn transpose(
    h: &mut dyn ServerHost,
    p: PlayerRef,
    slot: u32,
    stack: &ItemStack,
    click: &BlockClick<'_>,
) {
    let Some(level) = p.level(h) else { return };
    if p.may_build(h) != Some(true) {
        return;
    }
    let mut payload = data(stack);
    let stored_id = compound(&payload, BLOCK).and_then(|block| string(block, "id"));
    if stored_id.is_none()
        && level.block(h, click.pos)
            .is_some_and(|block| crate::config::blocks_transposition(h, block, &block.id(h).owned_id()))
    {
        message(h, p, "This block cannot be captured.");
        return;
    }
    let available = TRANSPOSE_USES.saturating_sub(wear(stack));
    let moved_id = stored_id
        .clone()
        .or_else(|| level.block(h, click.pos).map(|b| b.id(h).owned_id()));
    let cost = moved_id.as_deref().map(transpose_cost).unwrap_or(1);
    if available < cost {
        let hint = if cost == TRANSPOSE_USES {
            "A spawner takes all 20 charges. Use a fresh Totem of Transposition."
        } else {
            "This Totem of Transposition has no charges left."
        };
        message(h, p, hint);
        return;
    }
    let mut placed = None;
    let ok = h.transaction(|h, _| {
        (|| -> Option<()> {
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        if let Some(saved) = compound(&payload, BLOCK) {
            let pos = std::array::from_fn(|i| click.pos[i] + click.hit.face[i]);
            if !level.is_loaded(h, pos)
                || !crate::labyrinth::can_break(h, level, pos)
                || !level
                    .block_state(h, pos)
                    .and_then(|s| h.block_states().replaceable(s))
                    .unwrap_or(false)
                || h.block_entity(level, pos).is_some()
            {
                return None;
            }
            // Disallow placing the stored block into the player's body.
            let [x, y, z] = pos.map(f64::from);
            if let Some([low, high]) = p.entity().bounding_box(h) {
                if (0..3).all(|i| low[i] < [x, y, z][i] + 1.0 && high[i] > [x, y, z][i]) {
                    return None;
                }
            }
            let key = h.block_key(&string(saved, "id")?)?;
            let properties = compound(saved, "properties")?;
            let values: Vec<_> = properties
                .iter()
                .filter_map(|(name, tag)| {
                    let Tag::String(value) = tag else { return None };
                    Some(StateConstraint::new(
                        name.to_string_lossy(),
                        value.to_string_lossy(),
                    ))
                })
                .collect();
            let state = BlockState::of(&h.block_states(), key, &values).ok()?;
            if !level.set_block(h, pos, state, flags).ok()? {
                return None;
            }
            if let Some(contents) = compound(saved, "contents") {
                let entity = h.block_entity(level, pos)?;
                if entity.data(h).as_ref() != Some(contents)
                    && !entity.replace_data(h, contents.clone()).ok()?
                {
                    return None;
                }
            }
            let broke = available == cost;
            let replacement = if broke {
                None
            } else {
                payload.remove(&BLOCK.into());
                let empty = styled(stack.clone(), payload.clone(), None, vec![])?;
                Some(with_wear(h, &empty, wear(stack) + cost, TRANSPOSE_USES)?)
            };
            update_one(h, p, slot, stack, replacement).then_some(())?;
            placed = Some((pos, state, broke));
            return Some(());
        }
        if !crate::labyrinth::can_break(h, level, click.pos) {
            return None;
        }
        let block = level.block(h, click.pos)?;
        let id = block.id(h).owned_id();
        let state = level.block_state(h, click.pos)?;
        let meta = h.block_states();
        if meta.destroy_speed(state).unwrap_or(-1.0) < 0.0
            || meta.replaceable(state) == Some(true)
            || id.contains("portal")
            || id.contains("tombstone")
            || id.contains("grave")
            || id.ends_with("_door")
            || id.ends_with("_bed")
            || id.ends_with("_piston")
            || id.ends_with("structure_block")
            || id.ends_with("moving_piston")
            || id.ends_with("piston_head")
            || id.ends_with("jigsaw")
            || id.ends_with("trial_spawner")
            || id.ends_with(":vault")
            || (matches!(id.as_str(), "minecraft:chest" | "minecraft:trapped_chest")
                && state
                    .property(&meta, "type")
                    .ok()
                    .flatten()
                    .is_some_and(|value| value != "single"))
        {
            return None;
        }
        let key = h.block_key(&id)?;
        let properties: Compound = meta
            .definition(key)
            .into_iter()
            .flat_map(|properties| properties.iter())
            .filter_map(|property| {
                Some((
                    property.name.into(),
                    Tag::String(state.property(&meta, &property.name).ok().flatten()?.into()),
                ))
            })
            .collect();
        let mut saved: Compound = [
            ("id".into(), Tag::String(id.as_str().into())),
            ("properties".into(), Tag::Compound(properties)),
        ]
        .into();
        if let Some(entity) = h.block_entity(level, click.pos) {
            if entity.viewers(h).is_some_and(|viewers| !viewers.is_empty()) {
                return None;
            }
            saved.insert("contents".into(), Tag::Compound(entity.data(h)?));
        }
        payload.insert(BLOCK.into(), Tag::Compound(saved));
        let transposition_lines = vec![lore(
            "translate",
            &format!("block.{}", id.replace(':', ".")),
            "aqua",
            false,
        )];
        let updated = styled(
            stack.clone(),
            payload,
            Some(BLUE_GLINT),
            transposition_lines,
        )?;
        let air = h.block_state_id("minecraft:air")?;
        if !level
            .set_block(
                h,
                click.pos,
                air,
                flags | BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS,
            )
            .ok()?
        {
            return None;
        }
        update_one(h, p, slot, stack, Some(updated)).then_some(())?;
        Some(())
        })().ok_or(())
    }).is_ok();
    if ok {
        if let Some((pos, state, broke)) = placed {
            if let Some(sound) = h.block_states().sound(state) {
                level.play_sound(
                    h,
                    sound.place.as_str(),
                    pos.map(|value| f64::from(value) + 0.5),
                    SoundSource::Blocks,
                    (sound.volume + 1.) / 2.,
                    sound.pitch * 0.8,
                    None,
                );
            }
            if broke {
                break_sound(h, p);
            }
        } else {
            player_sound(h, p, "minecraft:entity.sniffer.eat", 1.0);
        }
    } else {
        message(h, p, "The totem could not move that block.");
    }
}

fn item_list(payload: &Compound) -> Option<&[Tag]> {
    match payload.get(&ITEMS.into())? {
        Tag::List(list) if !list.is_empty() => Some(list),
        _ => None,
    }
}

type GearItem = (Option<u32>, ItemStack);

fn denied_gear(h: &dyn Host, item: &ItemStack) -> bool {
    let id = item.item().id(h).owned_id();
    [":bundle", "_bundle", ":shulker_box", "_shulker_box"]
        .iter()
        .any(|suffix| id.ends_with(suffix))
}

fn pack(h: &dyn Host, stack: ItemStack, items: &[GearItem], memorial: bool) -> Option<ItemStack> {
    let mut payload = data(&stack);
    payload.remove(&MEMORIAL.into());
    if items.is_empty() {
        payload.remove(&ITEMS.into());
        return styled(stack, payload, None, vec![]);
    }
    let entries = items
        .iter()
        .map(|(slot, item)| {
            let mut encoded = item.to_nbt(h)?;
            if let Some(slot) = slot {
                encoded.insert("sc_slot".into(), Tag::Int(*slot as i32));
            }
            Some(Tag::Compound(encoded))
        })
        .collect::<Option<Vec<_>>>()?;
    let mut summary = vec![lore(
        "text",
        &format!("Stored gear: {} stacks", entries.len()),
        "light_purple",
        false,
    )];
    for item in items
        .iter()
        .map(|(_, item)| item)
        .filter(|s| {
            let id = s.item().id(h).owned_id();
            [
                "helmet",
                "chestplate",
                "leggings",
                "boots",
                "sword",
                "pickaxe",
                "axe",
                "shield",
                "bow",
                "elytra",
            ]
            .iter()
            .any(|kind| id.ends_with(kind))
        })
        .take(3)
    {
        summary.push(lore(
            "translate",
            &format!("item.{}", item.item().id(h).owned_id().replace(':', ".")),
            "gray",
            false,
        ));
    }
    payload.insert(ITEMS.into(), Tag::List(entries.into()));
    if memorial {
        payload.insert(MEMORIAL.into(), Tag::Byte(1));
    }
    styled(stack, payload, Some(PURPLE_GLINT), summary)
}

fn gear(h: &mut dyn ServerHost, p: PlayerRef, slot: u32, stack: &ItemStack, sneak: bool) {
    let payload = data(stack);
    let saved = if let Some(entries) = item_list(&payload) {
        let Some(entries) = entries
            .iter()
            .map(|tag| {
                let Tag::Compound(encoded) = tag else {
                    return None;
                };
                let mut encoded = encoded.clone();
                let slot = match encoded.remove(&"sc_slot".into()) {
                    Some(Tag::Int(index @ 0..=42)) => Some(index as u32),
                    _ => None,
                };
                Some((slot, ItemStack::from_nbt(h, &encoded)?))
            })
            .collect::<Option<Vec<GearItem>>>()
        else {
            return;
        };
        entries
    } else if sneak {
        Vec::new()
    } else {
        return;
    };
    let Some(current) = p.inventory_slots(h) else {
        return;
    };
    let (totems, swappable): (Vec<_>, Vec<_>) = current
        .into_iter()
        .partition(|(_, item)| item.item().id(h).owned_id() == GEAR);
    if swappable.is_empty() && saved.is_empty() {
        return;
    }
    let mut drops = Vec::new();
    let mut capture = Vec::new();
    let cleared: Vec<_> = swappable.iter().map(|(index, _)| *index).collect();
    for (index, item) in swappable {
        if denied_gear(h, &item) {
            drops.push(item);
        } else {
            capture.push((Some(index), item));
        }
    }
    let Some(packed) = pack(h, stack.clone(), &capture, false) else {
        return;
    };
    let mut used: std::collections::BTreeSet<_> =
        totems.into_iter().map(|(slot, _)| slot).collect();
    let ok = h.transaction(|h, _| {
        (|| -> Option<()> {
        for index in cleared {
            p.set_inventory_slot(h, index, None).ok()?;
        }
        for (index, item) in saved {
            if let Some(index) = index
                && !denied_gear(h, &item)
                && used.insert(index)
            {
                p.set_inventory_slot(h, index, Some(item)).ok()?;
            } else {
                // Old stateless payloads and occupied totem slots release safely at the feet.
                drops.push(item);
            }
        }
        update_one(h, p, slot, stack, Some(packed)).then_some(())?;
        if !drops.is_empty() {
            let level = p.level(h)?;
            let [x, y, z] = p.entity().position(h)?;
            for item in drops {
                level
                    .spawn_item_with_motion(h, x, y + 0.25, z, item, [0.0; 3], 40)
                    .ok()??;
            }
        }
        Some(())
        })().ok_or(())
    }).is_ok();
    if ok {
        player_sound(h, p, "minecraft:item.armor.equip_generic", 1.0);
    }
}

thread_local! {
    static DEATH_SLOTS: RefCell<Option<(u32, Vec<(u32, ItemStack)>)>> = const { RefCell::new(None) };
}

pub fn snapshot_gear_death(h: &dyn ServerHost, entity: u32) {
    let snapshot = h
        .players()
        .server_players()
        .into_iter()
        .find(|player| player.entity().id() == entity)
        .and_then(|player| player.inventory_slots(h))
        .filter(|slots| slots.iter().any(|(_, item)| item.item().id(h).owned_id() == GEAR));
    DEATH_SLOTS.replace(snapshot.map(|slots| (entity, slots)));
}

pub fn memorial(h: &dyn Host, entity: u32, items: &[ItemStack]) -> Option<(usize, ItemStack)> {
    let index = items
        .iter()
        .position(|stack| stack.item().id(h).owned_id() == GEAR && item_list(&data(stack)).is_none())?;
    let mut original = DEATH_SLOTS
        .take()
        .filter(|(id, _)| *id == entity)
        .map(|(_, slots)| slots)
        .unwrap_or_default();
    let contents: Vec<_> = items
        .iter()
        .filter(|stack| stack.item().id(h).owned_id() != GEAR && !denied_gear(h, stack))
        .map(|item| {
            let slot = original
                .iter()
                .position(|(_, known)| known == item)
                .map(|index| original.remove(index).0);
            (slot, item.clone())
        })
        .collect();
    if contents.is_empty() {
        return None;
    }
    Some((index, pack(h, items[index].clone(), &contents, true)?))
}

pub fn drops(h: &mut dyn ServerHost, e: &mut LivingDropsEvent<'_>) {
    let Some(uuid) = e.player else { return };
    // Work with the collected drops so Keep Inventory and vanishing are honored.
    let items: Vec<_> = e.drops.iter().map(|drop| drop.stack.clone()).collect();
    let Some((index, packed)) = memorial(h, e.entity, &items) else {
        return;
    };
    let position = e.drops.remove(index).position;
    e.drops
        .retain(|drop| drop.stack.item().id(h).owned_id() == GEAR || denied_gear(h, &drop.stack));
    e.drops.push(
        ItemDrop::new(packed, position, [0.0; 3], 10)
            .with_no_gravity(true)
            .with_age(ItemDrop::UNLIMITED_LIFETIME),
    );
    if let Some(player) = h.player(uuid) {
        message(
            h,
            player,
            "Your Totem of Instant Gear preserved your belongings where you died.",
        );
    }
}

pub fn protect_drop(h: &mut dyn ServerHost, entity: u32) {
    let Some(entity) = h.entity(entity) else {
        return;
    };
    let Some(item) = h.item_entity(entity) else {
        return;
    };
    let Some(mut stack) = item.with_stack(h, |stack| stack.project()).flatten() else {
        return;
    };
    if stack.item().id(h).owned_id() == GEAR && data(&stack).contains_key(&MEMORIAL.into()) {
        entity.set_invulnerable(h, true);
    }
    if crate::legendary::marked(&stack) {
        // Relics dropped from existing saves may carry the older explosion-only component.
        let resistance = Tag::Compound(
            [(
                "types".into(),
                Tag::String("#strangely_charming:legendary_item_damage".into()),
            )]
            .into(),
        );
        if stack
            .components()
            .and_then(|c| c.as_nbt().get(&"minecraft:damage_resistant".into()))
            != Some(&resistance)
            && stack
                .apply_components(&[("minecraft:damage_resistant".into(), resistance)].into())
                .is_ok()
        {
            let _ = item.set_stack(h, Some(stack));
        }
    }
}

pub fn expires(h: &dyn Host, e: &mut ItemExpireEvent) {
    if e.item.with_stack(h, |stack| original(&stack.item().id(h).owned_id())).unwrap_or(false) {
        e.extra_life = 32766;
    }
}

pub fn use_item(h: &mut dyn ServerHost, p: PlayerRef, hand: Hand, stack: &ItemStack) -> bool {
    let Some(slot) = hand_slot(h, p, hand) else {
        return false;
    };
    let sneak = p.is_secondary_use_active(h) == Some(true);
    match base_id(&stack.item().id(h).owned_id()) {
        RETURNING => return_to(h, p, slot, stack, sneak),
        EXPERIENCE => experience(h, p, slot, stack, sneak),
        GEAR => gear(h, p, slot, stack, sneak),
        _ => return false,
    }
    true
}

pub fn use_block(h: &mut dyn ServerHost, p: PlayerRef, click: &BlockClick<'_>) -> bool {
    let (Some(stack), Some(slot)) = (click.stack, hand_slot(h, p, click.hand)) else {
        return false;
    };
    if base_id(&stack.item().id(h).owned_id()) == TRANSPOSE {
        if p.is_secondary_use_active(h) == Some(true) {
            transpose(h, p, slot, stack, click);
            return true;
        }
        return false;
    }
    if base_id(&stack.item().id(h).owned_id()) == RETURNING && p.is_secondary_use_active(h) == Some(true) {
        return_to(h, p, slot, stack, true);
        return true;
    }
    false
}

pub fn anvil(side: HostSide<'_>, e: &mut AnvilUpdateEvent<'_>) -> Flow {
    let h: &dyn Host = match &side {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    };
    let item = e.inputs.left.item().id(h).owned_id();
    let Some(right) = e.inputs.right else {
        return Flow::Continue;
    };
    if !original(&item) {
        return Flow::Continue;
    }
    if base_id(&item) != RETURNING || e.inputs.left.count() != 1 || right.item().id(h).owned_id() != "minecraft:enchanted_book" {
        return Flow::Cancel;
    }
    let Some(Tag::Compound(book)) = right
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:stored_enchantments".into()))
    else {
        return Flow::Cancel;
    };
    if !book.contains_key(&"minecraft:mending".into()) {
        return Flow::Cancel;
    }
    let mut result = e.inputs.left.clone();
    if result
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:enchantments".into()))
        .is_some_and(
            |tag| matches!(tag, Tag::Compound(v) if v.contains_key(&"minecraft:mending".into())),
        )
    {
        return Flow::Cancel;
    }
    let enchantment = [("minecraft:mending".into(), Tag::Int(1))].into();
    if result
        .apply_components(&[("minecraft:enchantments".into(), Tag::Compound(enchantment))].into())
        .is_err()
    {
        return Flow::Cancel;
    }
    e.edits.output = StackResult::Set(Some(result));
    e.edits.xp_cost = 2;
    e.edits.material_cost = 1;
    Flow::Continue
}

#[derive(Default)]
struct Flight {
    ground: bool,
    started: Option<u64>,
}

static FLIGHT: Mutex<BTreeMap<u128, Flight>> = Mutex::new(BTreeMap::new());

pub fn reset() {
    RETURNS.lock().unwrap().clear();
    DEATH_SLOTS.replace(None);
    FLIGHT.lock().unwrap().clear();
}

pub fn logout(h: &mut dyn ServerHost, uuid: u128) {
    cancel_return(h, uuid);
    let state = FLIGHT.lock().unwrap().remove(&uuid);
    if state.is_some_and(|state| state.started.is_some()) {
        if let Some(player) = h.player(uuid) {
            stop_flight(h, player);
        }
    }
}

fn stop_flight(h: &mut dyn ServerHost, player: PlayerRef) {
    if matches!(
        player.game_mode(h),
        Some(GameMode::Survival | GameMode::Adventure)
    ) {
        if let Some(mut abilities) = player.abilities(h) {
            abilities.flying = false;
            abilities.may_fly = false;
            player.set_abilities(h, abilities);
        }
    }
}

pub fn tick(h: &mut dyn ServerHost, tick: u64) {
    tick_returns(h);
    for p in h.players().server_players() {
        if tick % 20 == 0 {
            upgrade_inventory(h, p);
        }
        let entity = p.entity();
        let Some(body) = h.living(entity) else {
            continue;
        };
        let ground = entity.on_ground(h) == Some(true);
        let held = [Hand::Main, Hand::Off].into_iter().any(|hand| {
            body.hand_item(h, hand)
                .is_some_and(|item| item.item().id(h).owned_id() == FLYING)
        });
        let allowed = held
            && body.alive(h) == Some(true)
            && matches!(
                p.game_mode(h),
                Some(GameMode::Survival | GameMode::Adventure)
            )
            && crate::labyrinth::travel_allowed(h, entity, [0.0; 3], true);
        let mut state = FLIGHT.lock().unwrap().remove(&p.uuid()).unwrap_or_default();
        let jumped = state.ground && !ground && entity.velocity(h).is_some_and(|v| v[1] > 0.10);
        state.ground = ground;
        let points = allowed.then(|| xp_balance(h, p)).flatten().unwrap_or(0);
        if let Some(started) = state.started {
            if !allowed || points == 0 || (ground && tick.saturating_sub(started) > 3) {
                state.started = None;
                stop_flight(h, p);
            } else if tick.saturating_sub(started) % 20 == 0 {
                set_xp(h, p, points - 1);
            }
        } else if allowed && jumped && points > 0 {
            if let Some(mut abilities) = p.abilities(h).filter(|abilities| !abilities.may_fly) {
                abilities.may_fly = true;
                abilities.flying = true;
                if p.set_abilities(h, abilities) {
                    state.started = Some(tick);
                }
            }
        }
        if held || state.started.is_some() {
            FLIGHT.lock().unwrap().insert(p.uuid(), state);
        }
    }
}

pub fn end_city(e: &mut LootTableLoadEvent<'_>) {
    if e.id != "minecraft:chests/end_city_treasure" {
        return;
    }
    let mut entry = e.table.clone();
    let Some(object) = entry.as_object_mut() else {
        return;
    };
    object.clear();
    let mut condition = entry.clone();
    let mut pool = entry.clone();
    entry["type"] = "minecraft:item".into();
    entry["name"] = EXPERIENCE.into();
    condition["type"] = "minecraft:random_chance".into();
    condition["chance"] = 0.125.into();
    pool["rolls"] = 1.into();
    pool["condition"] = condition;
    pool["entries"] = vec![entry].into();
    if let Some(pools) = e.table["pools"].as_array_mut() {
        let mut returning = pool.clone();
        returning["entries"][0]["name"] = RETURNING.into();
        returning["condition"]["chance"] = 0.1.into();
        pools.push(pool);
        pools.push(returning);
    }
}

struct NoCombine;
#[mod_api::sunrise_part]
impl ItemPart for NoCombine {
    fn is_combine_repairable(&self, _: &dyn LoopContext, event: &mut IsCombineRepairableEvent<'_>) {
        event.repairable = false;
    }

    fn can_grindstone_repair(&self, _: &dyn LoopContext, event: &mut CanGrindstoneRepairEvent<'_>) {
        event.can_repair = false;
    }
}

struct TotemCondition {
    maximum: u32,
    rosewater_repairs: bool,
}

#[mod_api::sunrise_part]
impl ItemPart for TotemCondition {
    fn on_entity_item_update(
        &self,
        e: &mut OnEntityItemUpdateEvent<'_>,
    ) -> Flow {
        let Some((entity, Some(stack))) = e.subject.with_view(|view| (
            view.handle().entity(), view.with_stack(|stack| stack.project()).flatten()
        )) else { return Flow::Continue };
        let h = e.subject.host();
        let Some(item) = h.item_entity(entity) else { return Flow::Continue };
        let amount = wear(&stack);
        let repairs = self.rosewater_repairs && amount > 0 && crate::rosewater::touching(h, entity);
        // Any old stack of worn totems in a save is split during inventory
        // migration after pickup. A fully repaired stack can stay together.
        if !(repairs || (stack.count() == 1 && needs_wear_migration(h, &stack))) {
            return Flow::Continue;
        }
        let amount = if repairs { 0 } else { amount };
        let quest = if repairs && base_id(&stack.item().id(h).owned_id()) == SHIELDING {
            item.owner(h).and_then(|owner| h.players().server_players().into_iter()
                .find(|p| p.entity() == owner && crate::loremaster::active(h, *p, "face_in_the_fog").is_some()))
                .map(|p| (p, crate::loremaster::tracking::nonce()))
        } else { None };
        if let Some(mut updated) = with_wear(h, &stack, amount, self.maximum) {
            if let Some((_, stamp)) = quest.as_ref() {
                let mut payload = data(&updated);
                payload.insert("sc_quench".into(), Tag::String(stamp.as_str().into()));
                let _ = updated.apply_components(&[(CUSTOM.into(), Tag::Compound(payload))].into());
            }
            if item.set_stack(h, Some(updated)) == Ok(true) && repairs {
                if let (Some(level), Some(at)) = (entity.level(h), entity.position(h)) {
                    level.play_sound(
                        h, "minecraft:entity.glow_squid.ambient", at, SoundSource::Neutral, 1.0, 1.0, None,
                    );
                }
                if let Some((player, stamp)) = quest {
                    crate::loremaster::tracking::rose_repair(h, player, &stamp);
                }
            }
        }
        Flow::Continue
    }
}

struct Memorial(ParticleKey);
#[mod_api::sunrise_part]
impl ItemPart for Memorial {
    fn on_entity_item_update(
        &self,
        e: &mut OnEntityItemUpdateEvent<'_>,
    ) -> Flow {
        let Some((entity, Some(stack))) = e.subject.with_view(|view| (
            view.handle().entity(), view.with_stack(|stack| stack.project()).flatten()
        )) else { return Flow::Continue };
        let h = e.subject.host();
        let Some(item) = h.item_entity(entity) else { return Flow::Continue };
        if entity.tick_count(h).is_some_and(|tick| tick % 10 == 0)
            && data(&stack).contains_key(&MEMORIAL.into())
            && let (Some(level), Some(at)) = (entity.level(h), entity.position(h))
        {
            level.send_particles(
                h,
                &ParticleOptions::simple(self.0),
                None,
                at,
                [0.2, 0.3, 0.2],
                0.01,
                4,
            );
        }
        Flow::Continue
    }
}

pub fn register(r: &mut dyn Registrar) {
    RETURN_TICKET.get_or_init(|| r.register_ticket_controller("returning_totem", Some(std::sync::Arc::new(crate::dev_compat::clear_travel_tickets))));
    let mut keys = BTreeMap::new();
    for (pristine, worn, maximum, rosewater_repairs) in [
        (RETURNING, RETURNING_WORN, RETURN_USES, true),
    ] {
        let pair = [r.item_key(pristine), r.item_key(worn)];
        for key in pair {
            r.item_part(key, NoCombine);
            r.item_part(key, TotemCondition { maximum, rosewater_repairs });
        }
        keys.insert(pristine, pair);
    }
    let _ = DURABLE_KEYS.set(keys);
}

struct ShieldTick {
    entity: u32,
    stacks: Vec<(u32, ItemStack, u32)>,
}

// The hit's host cannot access the victim's inventory. Between this player's
// pre/post hooks the same server thread applies environmental damage to their
// body. Keep a scoped wear budget and write it back to the original stacks.
thread_local! {
    static SHIELD_TICK: RefCell<Option<ShieldTick>> = const { RefCell::new(None) };
}

pub fn shielding_tick_active(entity: u32) -> bool {
    SHIELD_TICK.with_borrow(|state| state.as_ref().is_some_and(|s| s.entity == entity))
}

pub fn shield_begin(h: &dyn ServerHost, p: PlayerRef) {
    let state = if matches!(
        p.game_mode(h),
        Some(GameMode::Survival | GameMode::Adventure)
    ) {
        let stacks = p
            .inventory_slots(h)
            .unwrap_or_default()
            .into_iter()
            .filter(|(slot, stack)| (*slot < 36 || *slot == 40) && base_id(&stack.item().id(h).owned_id()) == SHIELDING)
            .map(|(slot, stack)| {
                let damage = wear(&stack);
                (slot, stack, damage)
            })
            .collect::<Vec<_>>();
        (!stacks.is_empty()).then_some(ShieldTick {
            entity: p.entity().id(),
            stacks,
        })
    } else {
        None
    };
    SHIELD_TICK.replace(state);
}

pub fn shield_end(h: &mut dyn ServerHost, p: PlayerRef) {
    let Some(state) = SHIELD_TICK
        .take()
        .filter(|state| state.entity == p.entity().id())
    else {
        return;
    };
    if state
        .stacks
        .iter()
        .all(|(_, stack, damage)| wear(stack) == *damage)
    {
        return;
    }
    let current = p.inventory_slots(h).unwrap_or_default();
    for (slot, old, damage) in state.stacks {
        if wear(&old) != damage
            && let Some((slot, stack)) = current
                .iter()
                .find(|(index, current)| *index == slot && current == &old)
                .cloned()
        {
            let broke = damage >= SHIELD_USES;
            let updated = if broke {
                None
            } else {
                let Some(updated) = with_wear(h, &stack, damage, SHIELD_USES) else { continue };
                Some(updated)
            };
            if update_one(h, p, slot, &stack, updated) && broke {
                break_sound(h, p);
            }
        }
    }
}

pub fn shield_hit(h: &mut dyn HitHost, e: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    let amount = e.container.new_damage();
    if e.kind != "minecraft:player"
        || !amount.is_finite()
        || amount <= 0.0
        || e.source.damage_type == "minecraft:generic_kill"
    {
        return Flow::Continue;
    }
    let absorbed = SHIELD_TICK.with_borrow_mut(|state| {
        let Some(state) = state.as_mut().filter(|s| s.entity == e.entity as u32) else {
            return false;
        };
        let Some((_, _, used)) = state.stacks.iter_mut().find(|(_, _, damage)| *damage < SHIELD_USES)
        else {
            return false;
        };
        *used = used.saturating_add((amount * 0.5).ceil() as u32);
        true
    });
    if absorbed {
        h.play_sound_at(
            "minecraft:item.shield.block",
            e.victim.position,
            SoundSource::Players,
            1.0,
            1.0,
        );
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

use crate::dev_compat::{OwnedResourceId as _, OwnedInventory as _, OwnedEquipment as _};

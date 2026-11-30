//! Reversible, collision-free four-dimension addresses and persistent player gates.
use crate::{grand_frame, rune_landing};
use crate::{loremaster::tracking::{self as quest, TripOrigin}, progression::{self as p, Place}};
use mod_api::*;
use mod_serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{LazyLock, Mutex, OnceLock},
};
pub const DIMS: [&str; 4] = [
    "minecraft:overworld",
    "minecraft:the_nether",
    "minecraft:the_end",
    crate::LEVEL,
];
const WIDTH: u64 = 60_000_000;
pub fn encode(dim: &str, x: i32, z: i32) -> Option<[u8; 12]> {
    if !p::valid_dim(dim) { return None; }
    let d = DIMS.iter().position(|s| *s == dim)? as u64;
    if !(-30_000_000..30_000_000).contains(&x) || !(-30_000_000..30_000_000).contains(&z) {
        return None;
    }
    let mut n = d + 4 * ((x as i64 + 30_000_000) as u64 + WIDTH * (z as i64 + 30_000_000) as u64);
    let mut a = [0; 12];
    for g in &mut a {
        *g = (n % 26) as u8;
        n /= 26;
    }
    if n > 0 { None } else { Some(a) }
}
pub fn decode(a: &[u8; 12]) -> Option<Place> {
    let mut n = 0u64;
    for &g in a.iter().rev() {
        if g >= 26 {
            return None;
        }
        n = n.checked_mul(26)?.checked_add(g as u64)?;
    }
    let d = (n % 4) as usize;
    n /= 4;
    if n >= WIDTH * WIDTH {
        return None;
    }
    if !p::valid_dim(DIMS[d]) { return None; }
    Some(Place {
        dimension: DIMS[d].into(),
        pos: [
            (n % WIDTH) as i32 - 30_000_000,
            0,
            (n / WIDTH) as i32 - 30_000_000,
        ],
        ..Default::default()
    })
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub struct Gate {
    pub dimension: String,
    pub base: [i32; 3],
    pub axis: usize,
    #[serde(default)]
    pub reverse: bool,
    pub size: i32,
    pub glyphs: Vec<Option<u8>>,
    pub target: Place,
    pub grand: bool,
    #[serde(default)]
    pub sculpted: bool,
    #[serde(default)]
    pub unknown: bool,
}
impl Gate {
    pub fn at(&self, a: i32, y: i32) -> [i32; 3] {
        let mut p = self.base;
        p[self.axis] += if self.reverse { self.size - 1 - a } else { a };
        p[1] += y;
        p
    }
    pub fn contains(&self, p: [i32; 3]) -> bool {
        if p[2 - self.axis] != self.base[2 - self.axis] { return false; }
        if self.sculpted {
            let x = p[self.axis] - self.base[self.axis];
            let y = p[1] - self.base[1];
            return grand_frame::slots(b'P').any(|cell| cell == (x, y));
        }
        p[self.axis] > self.base[self.axis]
            && p[self.axis] < self.base[self.axis] + self.size - 1
            && p[1] > self.base[1]
            && p[1] < self.base[1] + self.size - 1
    }
    fn cells(&self) -> Vec<[i32; 3]> {
        if self.sculpted { return grand_frame::opening(self).collect(); }
        (1..self.size - 1)
            .flat_map(|x| (1..self.size - 1).map(move |y| self.at(x, y)))
            .collect()
    }
    pub(crate) fn ring(&self) -> Vec<[i32; 3]> {
        if self.sculpted { return grand_frame::slots(b'#').map(|(x,y)| self.at(x,y)).collect(); }

        let n = self.size;
        let mut v = vec![];
        for a in 1..n - 1 {
            v.push(self.at(a, 0));
        }
        for y in 1..n - 1 {
            v.push(self.at(n - 1, y));
        }
        for a in (1..n - 1).rev() {
            v.push(self.at(a, n - 1));
        }
        for y in (1..n - 1).rev() {
            v.push(self.at(0, y));
        }
        v
    }
}
#[derive(Default)]
struct State {
    clock: u64,
    root: Option<PathBuf>,
    gates: Vec<Gate>,
    cooldown: BTreeMap<u128, u64>,
    pending: BTreeMap<u128, Jump>,
    portal_graves: BTreeMap<u128, p::PortalGrave>,
}
struct Jump {
    from: Place,
    to: Place,
    glyph: Option<u8>,
    learn: bool,
    extra: bool,
    mishap: bool,
    grave_outside: Option<Place>,
    capstone_arrival: Option<crate::onboarding::CapstoneArrival>,
    route: Option<TripOrigin>,
    start: u64,
    exact_y: bool,
    landing: Option<rune_landing::Search>,
    controller: TicketController,
}
static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));
static TICKET: OnceLock<TicketController> = OnceLock::new();
static GRAVE_TICKET: OnceLock<TicketController> = OnceLock::new();
pub fn register(r: &mut dyn Registrar) {
    TICKET.get_or_init(|| r.register_ticket_controller("travel", Some(std::sync::Arc::new(crate::dev_compat::clear_travel_tickets))));
    GRAVE_TICKET.get_or_init(|| r.register_ticket_controller("unknown_portal_grave", Some(std::sync::Arc::new(crate::dev_compat::clear_travel_tickets))));
}
fn load(h: &dyn ServerHost, s: &mut State) -> bool {
    let Some(root) = h.world_dir() else {
        return false;
    };
    if s.root.as_ref() == Some(&root) {
        return true;
    }
    let path = root.join("strangely_charming/gateways.json");
    let gates = match fs::read(&path) {
        Ok(bytes) => match mod_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("SC: gateway file unreadable, preserving original: {e}");
                return false;
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
        Err(_) => return false,
    };
    *s = State {
        root: Some(root),
        gates,
        ..Default::default()
    };
    true
}
fn save(s: &State) -> bool {
    let Some(root) = &s.root else { return false };
    let path = root.join("strangely_charming/gateways.json");
    let result = (|| -> std::io::Result<()> {
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(
            path.with_extension("tmp"),
            mod_json::to_vec_pretty(&s.gates)?,
        )?;
        fs::rename(path.with_extension("tmp"), path)
    })();
    result.is_ok()
}
fn air(h: &dyn Host, l: LevelRef, q: [i32; 3]) -> bool {
    l.block(h, q).is_some_and(|b| {
        matches!(
            b.id(h).owned_id().as_str(),
            "minecraft:air"
                | "minecraft:cave_air"
                | "minecraft:short_grass"
                | "minecraft:fern"
                | "minecraft:vine"
                | "minecraft:fire"
                | "minecraft:dead_bush"
                | "strangely_charming:runic_gateway"
        )
    })
}
pub fn activate(h: &mut dyn ServerHost, player: PlayerRef, e: &BlockClick<'_>) -> bool {
    if !crate::config::game().runic_gateways {
        return false;
    }
    if !e
        .stack
        .is_some_and(|s| s.item().id(h).owned_id() == "minecraft:flint_and_steel")
    {
        return false;
    }
    let Some(l) = player.level(h) else {
        return false;
    };
    let Some(block) = l.block_state(h, e.pos) else { return false };
    let id = block.block().id(h) .owned_id();
    let carved = p::glyph(&id).is_some();
    if !carved && !id.starts_with("strangely_charming:moonstone_")
        && crate::inscription::material(h, l, e.pos, block).is_none()
    {
        return false;
    }
    let Some(data) = p::read(h, player) else {
        return true;
    };
    let facing = l.block_property(h, e.pos, "facing");
    let clicked = match e.hit.face {
        [0, 0, -1] => "north",
        [0, 0, 1] => "south",
        [1, 0, 0] => "east",
        [-1, 0, 0] => "west",
        _ => "",
    };
    let inside = std::array::from_fn(|i| e.pos[i] + e.hit.face[i]);
    let mut diagnosis = None;
    for n in [5, grand_frame::SIZE] {
        let grand = n == grand_frame::SIZE;
        if !grand && !carved { continue; }
        let height = if grand { grand_frame::HEIGHT } else { n };
        for axis in [0, 2] {
            let faces = if axis == 0 { ["north","south"] } else { ["east","west"] };
            let front_click = faces.contains(&clicked);
            for offset in 0..n {
                for dy in 0..height {
                    let mut base = e.pos;
                    base[axis] -= offset;
                    base[1] -= dy;
                    let mut gate = Gate {
                        dimension: l.dimension_id().into(),
                        base,
                        axis,
                        reverse: false,
                        size: n,
                        glyphs: vec![],
                        target: Place::default(),
                        grand,
                        sculpted: grand,
                        unknown: false,
                    };
                    let ring = gate.ring();
                    if !ring.contains(&e.pos)
                        && !(grand && grand_frame::corners(&gate).any(|pos| pos == e.pos)) {
                        continue;
                    }
                    if !(front_click || gate.contains(inside)) { continue; }
                    let face = if front_click {
                        clicked
                    } else if let Some(face) = facing.as_deref().filter(|face| faces.contains(face)) {
                        face
                    } else {
                        let first = ring.iter().find_map(|&pos| {
                            l.block(h, pos).and_then(|b| p::glyph(&b.id(h).owned_id()))?;
                            l.block_property(h, pos, "facing")
                        });
                        if first.as_deref() == Some(faces[1]) { faces[1] } else { faces[0] }
                    };
                    gate.reverse = face == faces[0];
                    if gate.grand {
                        let Some(check) = grand_frame::inspect(h, l, &gate, face, &data.names) else { continue };
                        if let Some(issue) = check.issue {
                            if diagnosis.as_ref().is_none_or(|(score, _)| check.score > *score) {
                                diagnosis = Some((check.score, issue));
                            }
                            continue;
                        }
                        if !carved && front_click { continue; }
                        gate.glyphs = check.glyphs;
                        if data.known != p::ALL {
                            let message = grand_frame::missing_names(data.known, &data.names)
                                .map_or("Learn all 26 runes before igniting a Grand Gate.".into(),
                                        |names| format!("Learn these glyphs before igniting the gate: {names}."));
                            p::msg(h, player, &message);
                            return true;
                        }
                        gate.target = Place {
                            dimension: crate::LEVEL.into(),
                            pos: [8, 0, 8],
                            ..Default::default()
                        };
                    } else {
                        if facing.as_deref().is_some_and(|side| side != face) { continue; }
                        for pos in gate.ring() {
                            let Some(glyph) = l.block(h, pos).and_then(|b| p::glyph(&b.id(h).owned_id())) else { break };
                            gate.glyphs.push(Some(glyph));
                        }
                        if gate.glyphs.len() != 12 { continue; }
                        let a: [u8; 12] = gate
                            .glyphs
                            .iter()
                            .map(|g| g.unwrap())
                            .collect::<Vec<_>>()
                            .try_into()
                            .unwrap();
                        gate.unknown = decode(&a).is_none();
                        gate.target = decode(&a).unwrap_or(Place {
                            dimension: "minecraft:the_end".into(),
                            pos: [0, 0, 0],
                            ..Default::default()
                        });
                    }
                    let cells = gate.cells();
                    let blocked: Vec<_> = cells.iter().copied().filter(|&pos| !air(h, l, pos)).collect();
                    if !blocked.is_empty() {
                        crate::frame_builder::show_errors(h, player, l, &blocked);
                        p::msg(h, player, "Clear the highlighted blocks from the portal opening.");
                        return true;
                    }
                    let mut state = STATE.lock().unwrap();
                    if !load(h, &mut state) {
                        p::msg(h, player, "Could not load the gateway registry.");
                        return true;
                    }
                    let before = state.gates.clone();
                    state.gates.retain(|g| {
                        !(g.dimension == gate.dimension && g.base == gate.base && g.axis == axis)
                    });
                    state.gates.push(gate.clone());
                    if !gate.grand && !gate.unknown {
                        quest::portal_lit(h, player, &gate.dimension, gate.base);
                    }
                    if !save(&state) {
                        state.gates = before;
                        p::msg(h, player, "Could not save this gateway.");
                        return true;
                    }
                    drop(state);
                    let Some(block) = h.block_state_id(&format!(
                        "strangely_charming:runic_gateway[axis={}]",
                        if axis == 0 { "x" } else { "z" }
                    )) else {
                        return true;
                    };
                    for pos in cells {
                        let _ = l.set_block(h, pos, block, BlockUpdateFlags::CLIENTS);
                    }
                    crate::portal_visuals::server(h);
                    player
                        .entity()
                        .play_sound(h, "minecraft:block.portal.trigger", 0.5, 1.);
                    if player.game_mode(h) != Some(GameMode::Creative) {
                        let slot = match e.hand {
                            Hand::Main => EquipmentSlot::MainHand,
                            Hand::Off => EquipmentSlot::OffHand,
                        };
                        if let Some(living) = h.living(player.entity()) {
                            living.hurt_and_break(h, slot, 1);
                        }
                    }
                    p::msg(h, player, "The runic gateway awakens.");
                    return true;
                }
            }
        }
    }
    if let Some((_, (message, blocks))) = diagnosis {
        crate::frame_builder::show_errors(h, player, l, &blocks);
        p::msg(h, player, &message);
        return true;
    }
    if carved {
        if !clicked.is_empty() && facing.as_deref().is_some_and(|side| side != clicked) {
            crate::frame_builder::show_errors(h, player, l, &[e.pos]);
            p::msg(h, player, "Use the carved face or a face inside the opening.");
            return true;
        }
        p::msg(h, player, "This is not a complete runic portal frame.");
    }
    carved
}
fn ticket(
    h: &mut dyn ServerHost,
    player: u128,
    to: &Place,
    controller: TicketController,
    on: bool,
) {
    if let Some(l) = h.level(&to.dimension) {
        let (x, z) = (to.pos[0].div_euclid(16), to.pos[2].div_euclid(16));
        for a in -1..=1 {
            for b in -1..=1 {
                if let Some(c) = l.chunk_ref(h, [x + a, z + b]) {
                    c.set_mod_forced(h, controller, TicketOwner::Entity(player), on, false);
                }
            }
        }
    }
}
pub fn research_allows_entry(h: &mut dyn ServerHost, player: PlayerRef) -> bool {
    if p::read(h, player).is_some_and(|data| data.known == p::ALL) { return true; }
    p::msg(h, player, "I don't have the required runic research to enter the Outerlands yet.");
    false
}

pub fn queue(
    h: &mut dyn ServerHost,
    player: PlayerRef,
    to: Place,
    glyph: Option<u8>,
    learn: bool,
    extra: bool,
    mishap: bool,
    route: Option<TripOrigin>,
) -> bool {
    schedule(h, player, to, glyph, learn, extra, mishap, route, false, rune_landing::Mode::Natural, None)
}

pub fn queue_capstone(
    h: &mut dyn ServerHost,
    player: PlayerRef,
    to: Place,
    glyph: Option<u8>,
    learn: bool,
    extra: bool,
    route: Option<TripOrigin>,
    arrival: crate::onboarding::CapstoneArrival,
) -> bool {
    schedule(h, player, to, glyph, learn, extra, false, route, false, rune_landing::Mode::Natural, Some(arrival))
}

fn release_grave_ticket(host: &mut dyn ServerHost, state: &mut State, owner: u128) {
    if let (Some(grave), Some(&controller)) = (state.portal_graves.remove(&owner), GRAVE_TICKET.get()) {
        ticket(host, owner, &grave.outside, controller, false);
    }
}

fn hold_grave_ticket(host: &mut dyn ServerHost, state: &mut State, owner: u128, grave: p::PortalGrave) {
    if let Some(&controller) = GRAVE_TICKET.get() {
        release_grave_ticket(host, state, owner);
        ticket(host, owner, &grave.outside, controller, true);
        state.portal_graves.insert(owner, grave);
    }
}

pub(crate) fn reconnect_grave(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(grave) = p::active_portal_grave(host, player) else { return; };
    let mut state = STATE.lock().unwrap();
    if load(host, &mut state) {
        hold_grave_ticket(host, &mut state, player.uuid(), grave);
    }
}

pub fn return_is_pending(player: u128) -> bool {
    STATE.lock().unwrap().pending.contains_key(&player)
}

pub fn recall(h: &mut dyn ServerHost, player: PlayerRef, to: Place) -> bool {
    schedule(h, player, to, None, false, false, false, None, true, rune_landing::Mode::Natural, None)
}

pub fn landing_test(h: &mut dyn ServerHost, player: PlayerRef, mode: &str) -> bool {
    let Some((to, mode)) = rune_landing::test_target(mode) else { return false };
    schedule(h, player, to, None, false, false, false, None, false, mode, None)
}

fn schedule(
    h: &mut dyn ServerHost,
    player: PlayerRef,
    mut to: Place,
    glyph: Option<u8>,
    learn: bool,
    extra: bool,
    mishap: bool,
    route: Option<TripOrigin>,
    exact_y: bool,
    mode: rune_landing::Mode,
    capstone_arrival: Option<crate::onboarding::CapstoneArrival>,
) -> bool {
    if to.dimension == crate::LEVEL && !research_allows_entry(h, player) { return false; }
    if !p::valid_dim(&to.dimension) {
        return false;
    }
    let Some(controller) = TICKET.get().copied() else {
        return false;
    };
    let Some(from) = p::place(h, player) else {
        return false;
    };
    let Some(l) = player.level(h) else {
        return false;
    };
    let _ = l;
    let mut state = STATE.lock().unwrap();
    if !load(h, &mut state)
        || state.pending.contains_key(&player.uuid())
        || state
            .cooldown
            .get(&player.uuid())
            .is_some_and(|t| state.clock < *t)
    {
        return false;
    }
    if h.level(&to.dimension).is_none() {
        h.commands()
            .run_command(&format!("execute in {} run forceload query", to.dimension));
    }
    if let Some(l) = h.level(&to.dimension) {
        if let Some([min_x, min_z, max_x, max_z]) = l.world_border(h) {
            let bound = |v: i32, a: f64, b: f64| {
                let low = (a.ceil() as i32 + 1).max(-29_999_983);
                let high = (b.floor() as i32 - 1).min(29_999_983);
                if low > high {
                    ((a + b) / 2.).floor() as i32
                } else {
                    v.clamp(low, high)
                }
            };
            to.pos[0] = bound(to.pos[0], min_x, max_x);
            to.pos[2] = bound(to.pos[2], min_z, max_z);
        }
    }
    ticket(h, player.uuid(), &to, controller, true);
    let now = state.clock;
    let landing = if exact_y || mishap { None } else { rune_landing::Search::new(&to, mode) };
    let grave_outside = if mishap {
        state.gates.iter().find(|gate| gate.dimension == from.dimension && gate.contains(from.pos))
            .map(|gate| {
                let mut outside = from.clone();
                outside.pos[1] = gate.base[1] + 1;
                outside.pos[2 - gate.axis] += 1;
                outside
            })
    } else {
        None
    };
    state.pending.insert(
        player.uuid(),
        Jump {
            from,
            to,
            glyph,
            learn,
            extra,
            mishap,
            grave_outside,
            capstone_arrival,
            route,
            start: now,
            exact_y,
            landing,
            controller,
        },
    );
    true
}
fn highest(h: &dyn Host, l: LevelRef, x: i32, z: i32) -> Option<i32> {
    let (min, height) = l.height(h)?;
    let nether = l.dimension_id() == "minecraft:the_nether";
    let top = min + height - 2;
    // The vanilla Nether roof encloses the playable world. Search down
    // through the roof's solid layers until there is a safe cave landing.
    let top = if nether { top.min(124) } else { top };
    for y in (min..top).rev() {
        let position = [x, y, z];
        let id = l.block(h, position)?.id(h).owned_id();
        if air(h, l, position) || id == "minecraft:void_air" {
            continue;
        }
        let hazard = id.contains("lava") || id.contains("fire")
            || id.ends_with("cactus") || id.contains("briar");
        let headroom = air(h, l, [x, y + 1, z]) && air(h, l, [x, y + 2, z]);
        if nether {
            let supported = !hazard && id != "minecraft:bedrock" && headroom
                && l.block_face_sturdy(h, position, BlockFace::Up, SupportType::Full) == Some(true)
                && l.fluid_state(h, position).is_none_or(|f| f.amount == 0);
            if supported {
                return Some(y + 1);
            }
        } else {
            return (!hazard && headroom).then_some(y + 1);
        }
    }
    None
}

pub fn tick(h: &mut dyn ServerHost, t: u64) {
    let mut s = STATE.lock().unwrap();
    if !load(h, &mut s) {
        return;
    }
    s.clock = t;
    if let Some(now) = p::world_ticks(h) {
        let expired: Vec<_> = s.portal_graves.iter()
            .filter_map(|(&owner, grave)| (now >= grave.until).then_some(owner))
            .collect();
        for owner in expired {
            release_grave_ticket(h, &mut s, owner);
        }
    }
    let mut armed_graves = vec![];
    let mut completed = vec![];
    for (&uuid, j) in s.pending.iter_mut() {
        let Some(player) = h.player(uuid) else {
            completed.push(uuid);
            continue;
        };
        let Some(level) = h.level(&j.to.dimension) else {
            continue;
        };
        if j.mishap {
            if p::tp(h, player, &j.to) {
                if let Some(outside) = j.grave_outside.clone()
                    && let Some(grave) = p::log_unknown_portal(h, player, j.from.clone(), outside, None)
                {
                    armed_graves.push((uuid, grave));
                }
                p::msg(h, player, "that didn't go according to plan!");
                completed.push(uuid);
            }
            continue;
        }
        if j.exact_y {
            if !level.is_loaded(h, j.to.pos) {
                if t.saturating_sub(j.start) > 300 {
                    p::msg(h, player, "The Return Ruby could not load your destination.");
                    completed.push(uuid);
                }
                continue;
            }
            let safe = crate::totems::safe_return(h, level, j.to.pos);
            if let Some(arrival) = safe {
                let mut to = j.to.clone();
                to.pos = arrival.map(|value| value.floor() as i32);
                if p::tp(h, player, &to) {
                    p::finish_recall(h, player, j.from.clone(), to);
                }
            } else {
                p::msg(h, player, "The Return Ruby's destination is obstructed.");
            }
            completed.push(uuid);
            continue;
        }
        let expects_circle = j.to.rune_arrival == Some(crate::rune_routes::Arrival::RuneCircle);
        let circle = if expects_circle {
            crate::rune_circle::arrival(h, level, j.to.pos)
        } else {
            None
        };
        let (landing, result) = if let Some(pos) = circle {
            (pos, None)
        } else if let Some(search) = &mut j.landing {
            let [x, _, z] = j.to.pos;
            match search.step(h, level, [x, z], t, t.saturating_sub(j.start)) {
                rune_landing::Step::Wait => continue,
                rune_landing::Step::Move([nx, nz]) => {
                    if [nx, nz] != [x, z] {
                        ticket(h, uuid, &j.to, j.controller, false);
                        j.to.pos = [nx, 0, nz];
                        ticket(h, uuid, &j.to, j.controller, true);
                    }
                    j.start = t;
                    continue;
                }
                rune_landing::Step::Arrive(pos, result) => (pos, Some(result)),
            }
        } else {
            let [x, _, z] = j.to.pos;
            let surface = highest(h, level, x, z).map(|y| [x, y, z]).or_else(|| {
                if j.to.rune_arrival.is_none() || !level.is_loaded(h, [x, 64, z]) { return None; }
                for radius in 1_i32..=7 {
                    for dx in -radius..=radius {
                        for dz in -radius..=radius {
                            if dx.abs().max(dz.abs()) != radius { continue; }
                            if let Some(y) = highest(h, level, x + dx, z + dz) {
                                return Some([x + dx, y, z + dz]);
                            }
                        }
                    }
                }
                None
            });
            let Some(landing) = surface else {
                if t.saturating_sub(j.start) > 200 {
                    if j.to.rune_arrival.is_some() {
                        p::msg(h, player, "The rune could not find a safe place to arrive.");
                        completed.push(uuid);
                        continue;
                    }
                    // Retry a neighboring column; never leave the player at an unchecked landing.
                    ticket(h, player.uuid(), &j.to, j.controller, false);
                    let n = crate::regions::hash(t as i64, uuid as i32, j.to.pos[0]);
                    j.to.pos[0] = (j.to.pos[0] + (n % 129) as i32 - 64).clamp(-29_999_983, 29_999_983);
                    j.to.pos[2] =
                        (j.to.pos[2] + ((n >> 8) % 129) as i32 - 64).clamp(-29_999_983, 29_999_983);
                    j.start = t;
                    ticket(h, player.uuid(), &j.to, j.controller, true);
                }
                continue;
            };
            (landing, None)
        };
        // Keep the ticket anchor until cleanup, including when a nearby landing
        // crosses a chunk edge. The persistent rune destination is never rewritten.
        let mut arrival = j.to.clone();
        arrival.pos = landing;
        if expects_circle && circle.is_none() {
            // A saved circle can be buried, destroyed, or inaccessible.
            // Keep the binding, but don't claim the area has no structures.
            arrival.rune_arrival = None;
        }
        if p::tp(h, player, &arrival) {
            if let Some(search) = &j.landing
                && search.simulate()
                && let Some(result) = result
            {
                rune_landing::report_test(h, player, &arrival.dimension, landing, result);
                completed.push(uuid);
                continue;
            }
            if let Some(outcome) = j.capstone_arrival {
                crate::onboarding::arrived(h, player, outcome);
            }
            p::log(h, player, j.from.clone(), arrival.clone(), j.glyph);
            if let Some(route) = &j.route { quest::travelled(h, player, &j.from, &arrival, route); }
            if let Some(message) = arrival.rune_arrival.and_then(|kind| kind.caption(&arrival.dimension)) {
                p::feedback(h, player, mod_json::json!({"rune_arrival":message}));
            }
            if j.learn && let Some(g) = j.glyph {
                p::learn_from_pearl(h, player, g, j.extra.then_some(t));
            }
            completed.push(uuid);
        }
    }
    for (owner, grave) in armed_graves {
        hold_grave_ticket(h, &mut s, owner, grave);
    }
    for id in completed {
        if let Some(j) = s.pending.remove(&id) {
            ticket(h, id, &j.to, j.controller, false);
            s.cooldown.insert(id, t + 60);
        }
    }
    // Validate each loaded frame once a second; every cell belongs to one registry record.
    if t % 20 == 0 {
        let mut dead = vec![];
        for (i, g) in s.gates.iter().enumerate() {
            let Some(l) = h.level(&g.dimension) else {
                continue;
            };
            if !g.ring().iter().all(|&q| l.is_loaded(h, q)) {
                continue;
            }
            if g.cells().into_iter().any(|pos| l.block(h, pos)
                .is_some_and(|b| b.id(h).owned_id() != "strangely_charming:runic_gateway"))
                || (g.sculpted && grand_frame::corners(g)
                    .filter_map(|pos| l.block(h, pos).map(|b| b.id(h).owned_id()))
                    .filter(|id| id.starts_with("strangely_charming:moonstone_"))
                    .collect::<std::collections::BTreeSet<_>>().len() != 4) || g.ring().iter().zip(&g.glyphs).any(|(&q, glyph)| {
                l.block(h, q).is_none_or(|b| {
                    if let Some(g) = glyph {
                        p::glyph(&b.id(h).owned_id()) != Some(*g)
                    } else {
                        air(h, l, q)
                    }
                })
            }) {
                dead.push(i);
                l.play_sound(
                    h,
                    "minecraft:block.glass.break",
                    g.at(g.size / 2, g.size / 2).map(|v| v as f64),
                    SoundSource::Blocks,
                    1.,
                    0.8,
                    None,
                );
                if let Some(air) = h.block_state_id("minecraft:air") {
                    for pos in g.cells() {
                        if l.block(h, pos)
                            .is_some_and(|b| b.id(h).owned_id() == "strangely_charming:runic_gateway")
                        {
                            let _ = l.set_block(h, pos, air, BlockUpdateFlags::CLIENTS);
                        }
                    }
                }
            }
        }
        if !dead.is_empty() {
            for i in dead.into_iter().rev() {
                s.gates.remove(i);
            }
            save(&s);
        }
    }
    let settings = crate::config::game();
    if !settings.runic_gateways {
        return;
    }
    let players = h.players().server_players();
    let mut entered = vec![];
    for player in players {
        if s.pending.contains_key(&player.uuid())
            || s.cooldown.get(&player.uuid()).is_some_and(|end| t < *end)
        {
            continue;
        }
        let Some(at) = p::place(h, player) else {
            continue;
        };
        if let Some(g) = s.gates.iter().find(|g| {
            g.dimension == at.dimension
                && g.contains(at.pos)
                && h.level(&g.dimension)
                    .and_then(|l| l.block(h, at.pos))
                    .is_some_and(|b| b.id(h).owned_id() == "strangely_charming:runic_gateway")
        }) {
            let Some(data) = p::read(h, player) else {
                continue;
            };
            let unknown = g.unknown
                || (!g.grand && g.glyphs.iter().flatten().any(|g| !p::learned(&data, *g)));
            if unknown && !(settings.mishaps && settings.unknown_portal_mishaps) {
                s.cooldown.insert(player.uuid(), t + 60);
                p::msg(h, player, "I can't enter an unknown portal.");
                continue;
            }
            let to = if unknown {
                let n = crate::regions::hash(t as i64, player.uuid() as i32, at.pos[0]);
                Place {
                    dimension: "minecraft:the_end".into(),
                    pos: [
                        (n % 10000) as i32 - 5000,
                        80,
                        ((n >> 20) % 10000) as i32 - 5000,
                    ],
                    ..Default::default()
                }
            } else {
                g.target.clone()
            };
            entered.push((
                player,
                to,
                g.glyphs.get(((g.size - 2) / 2) as usize).copied().flatten(),
                unknown,
                TripOrigin::Portal { anchor: g.base, grand: g.grand },
            ));
        }
    }
    drop(s);
    for (player, to, glyph, unknown, route) in entered {
        queue(h, player, to, glyph, false, false, unknown, Some(route));
    }
}
pub fn display(h: &dyn ServerHost, player: PlayerRef, at: [i32; 3]) -> Option<Place> {
    let mut s = STATE.lock().unwrap();
    if !load(h, &mut s) {
        return None;
    }
    let dim = player.dimension(h)?.to_string();
    s.gates
        .iter()
        .find(|g| g.dimension == dim && g.contains(at))
        .map(|g| g.target.clone())
}

pub fn return_landing(h: &dyn ServerHost, to: &Place) -> Place {
    let mut result = to.clone();
    let mut s = STATE.lock().unwrap();
    if load(h, &mut s) {
        if let Some(g) = s
            .gates
            .iter()
            .find(|g| g.dimension == to.dimension && g.contains(to.pos))
        {
            let sign = if g.axis == 0 {
                if g.reverse { -1 } else { 1 }
            } else {
                if g.reverse { 1 } else { -1 }
            };
            result.pos[2 - g.axis] += 2 * sign;
        }
    }
    result
}
pub fn arrival_grace(h: &dyn ServerHost, p: PlayerRef) {
    let _ = h;
    let mut s = STATE.lock().unwrap();
    let time = s.clock;
    s.cooldown.insert(p.uuid(), time + 100);
}

pub fn view(
    h: &dyn ServerHost,
    p: PlayerRef,
    at: [i32; 3],
) -> Option<(Vec<[i32; 3]>, Place, bool, bool)> {
    let mut s = STATE.lock().unwrap();
    if !load(h, &mut s) {
        return None;
    }
    let dim = p.dimension(h)?.to_string();
    let g = s
        .gates
        .iter()
        .find(|g| g.dimension == dim && g.contains(at))?;
    let data = crate::progression::read(h, p)?;
    let known = !g.unknown
        && (g.grand
            || g.glyphs
                .iter()
                .flatten()
                .all(|g| crate::progression::learned(&data, *g)));
    let cells = g.cells();
    Some((cells, g.target.clone(), known, g.grand))
}

pub fn reset() {
    *STATE.lock().unwrap() = State::default();
}
pub fn disconnected(h: &mut dyn ServerHost, id: u128) {
    if let Some(j) = STATE.lock().unwrap().pending.remove(&id) {
        ticket(h, id, &j.to, j.controller, false);
    }
}
pub fn nearby(h: &dyn ServerHost, p: PlayerRef) -> Vec<Gate> {
    let Some(at) = p::place(h, p) else {
        return vec![];
    };
    let mut s = STATE.lock().unwrap();
    if !load(h, &mut s) {
        return vec![];
    }
    s.gates
        .iter()
        .filter(|g| {
            g.dimension == at.dimension
                && (g.base[0] - at.pos[0]).abs() < 96
                && (g.base[2] - at.pos[2]).abs() < 96
        })
        .take(24)
        .cloned()
        .collect()
}

pub fn can_start(h: &dyn ServerHost, p: PlayerRef) -> bool {
    let mut s = STATE.lock().unwrap();
    load(h, &mut s)
        && !s.pending.contains_key(&p.uuid())
        && !s
            .cooldown
            .get(&p.uuid())
            .is_some_and(|until| s.clock < *until)
}

use crate::dev_compat::{OwnedResourceId as _};

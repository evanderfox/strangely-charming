use super::*;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, VecDeque};

pub(super) const WIRE: &str = "strangely_charming:instant_wire";
const RELAY: &str = "strangely_charming:rune_dust_block";
pub(super) const BUTTON: &str = "strangely_charming:waterproof_stone_button";
const HORIZONTAL: [(Direction, &str); 4] = [
    (Direction::North, "north"),
    (Direction::East, "east"),
    (Direction::South, "south"),
    (Direction::West, "west"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Wire,
    Relay,
    Dust,
}

type Pos = (i32, i32, i32);

thread_local! {
    static DIRTY: RefCell<HashMap<sunrise_core::LevelKey, BTreeSet<Pos>>> = RefCell::default();
    static BUTTONS: RefCell<HashMap<sunrise_core::LevelKey, BTreeSet<Pos>>> = RefCell::default();
    static SETTLING: Cell<bool> = const { Cell::new(false) };
    // This map is only installed during probes of the network's next state.
    static PROBE: RefCell<Option<(HashMap<Pos, i32>, bool)>> = const { RefCell::new(None) };
}

fn kind(name: &str) -> Option<Kind> {
    match name {
        WIRE => Some(Kind::Wire),
        RELAY => Some(Kind::Relay),
        "minecraft:redstone_wire" => Some(Kind::Dust),
        _ => None,
    }
}

fn block((x, y, z): Pos) -> BlockPos {
    BlockPos::new(x, y, z)
}
fn coords(pos: BlockPos) -> Pos {
    (pos.x, pos.y, pos.z)
}

fn local((x, y, z): Pos) -> impl Iterator<Item = Pos> {
    (-2i32..=2).flat_map(move |dy| {
        (-2i32..=2).flat_map(move |dx| {
            (-2i32..=2).filter_map(move |dz| {
                (dx.abs() + dy.abs() + dz.abs() <= 2).then_some((x + dx, y + dy, z + dz))
            })
        })
    })
}

fn offset((x, y, z): Pos, direction: Direction) -> Pos {
    let [dx, dy, dz] = direction.normal();
    (x + dx, y + dy, z + dz)
}

fn at(level: &GameLevel<'_>, pos: Pos) -> BlockStateId {
    level.block_state(block(pos))
}

fn prop<'a>(level: &'a GameLevel<'_>, state: BlockStateId, key: &str) -> Option<&'a str> {
    level
        .registry
        .state(state)?
        .properties
        .get(key)
        .map(String::as_str)
}

pub(super) fn supports_wire(level: &GameLevel<'_>, state: BlockStateId) -> bool {
    let name = level.facts.get(state).name.as_ref();
    name == "minecraft:hopper"
        || (name != WIRE && level.behaviours.is_face_sturdy(state, Direction::Up))
}

pub(super) fn support(level: &GameLevel<'_>, pos: BlockPos, state: BlockStateId) -> Option<bool> {
    (level.facts.get(state).name.as_ref() == WIRE)
        .then(|| supports_wire(level, at(level, offset(coords(pos), Direction::Down))))
}

/// Same-level wire, a downhill run at an open side, or a wire over the
/// neighboring support when the ceiling does not block the climb.
fn link(
    level: &GameLevel<'_>,
    pos: Pos,
    dir: Direction,
    channel: Kind,
) -> Option<(Pos, &'static str)> {
    let side = offset(pos, dir);
    let side_state = at(level, side);
    let facts = level.facts.get(side_state);
    let above = offset(side, Direction::Up);
    if !level
        .behaviours
        .is_redstone_conductor(at(level, offset(pos, Direction::Up)))
        && (facts.name.ends_with("_trapdoor") || supports_wire(level, side_state))
        && read_kind(level, above) == Some(channel)
    {
        let shape = if level.behaviours.is_face_sturdy(side_state, dir.opposite()) {
            "up"
        } else {
            "side"
        };
        return Some((above, shape));
    }
    if read_kind(level, side) == Some(channel) {
        return Some((side, "side"));
    }
    let below = offset(side, Direction::Down);
    (!level.behaviours.is_redstone_conductor(side_state)
        && read_kind(level, below) == Some(channel))
    .then_some((below, "side"))
}

fn faces(level: &GameLevel<'_>, pos: Pos, state: BlockStateId) -> [&'static str; 4] {
    let mut arms = HORIZONTAL.map(|(dir, name)| {
        if let Some((_, shape)) = link(level, pos, dir, Kind::Wire) {
            return shape;
        }
        let neighbor = at(level, offset(pos, dir));
        let facts = level.facts.get(neighbor);
        let facing = prop(level, neighbor, "facing");
        let connected = match kind(&facts.name) {
            Some(Kind::Dust | Kind::Wire) => false,
            Some(Kind::Relay) => true,
            None if facts.name.ends_with("observer") => facing == Some(name),
            None if facts.name.ends_with("repeater") || facts.name.ends_with("comparator") => {
                let opposite = HORIZONTAL
                    .iter()
                    .find(|(d, _)| *d == dir.opposite())
                    .unwrap()
                    .1;
                facing == Some(name) || facing == Some(opposite)
            }
            None => level.adjust_signal_source(
                neighbor,
                level.behaviours.facts(neighbor).flags
                    & sunrise_world::level::data::state_flags::SIGNAL_SOURCE
                    != 0,
            ),
        };
        if connected { "side" } else { "none" }
    });
    let north_south = arms[0] != "none" || arms[2] != "none";
    let east_west = arms[1] != "none" || arms[3] != "none";
    if !north_south && !east_west && prop(level, state, "dot") == Some("true") {
        return arms;
    }
    for (indices, extend) in [([0, 2], !east_west), ([1, 3], !north_south)] {
        if extend {
            for index in indices {
                if arms[index] == "none" {
                    arms[index] = "side";
                }
            }
        }
    }
    arms
}

pub(super) fn changed_state(
    level: &GameLevel<'_>,
    pos: BlockPos,
    old: BlockStateId,
    new: BlockStateId,
) {
    changed(level, pos);
    if level.native_authoritative
        && level.facts.get(new).name.as_ref() == BUTTON
        && prop(level, new, "powered") == Some("true")
        && (level.facts.get(old).name.as_ref() != BUTTON
            || prop(level, old, "powered") != Some("true"))
    {
        BUTTONS.with_borrow_mut(|buttons| {
            buttons
                .entry(level.dimension.key())
                .or_default()
                .insert(coords(pos))
        });
    }
}

pub(super) fn changed(level: &GameLevel<'_>, pos: BlockPos) {
    if level.native_authoritative {
        DIRTY.with_borrow_mut(|dirty| {
            dirty
                .entry(level.dimension.key())
                .or_default()
                .insert(coords(pos));
        });
    }
}

pub(super) fn is_signal_source(level: &GameLevel<'_>, state: BlockStateId) -> bool {
    matches!(
        kind(&level.facts.get(state).name),
        Some(Kind::Wire | Kind::Relay)
    )
}

pub(super) fn signal(
    level: &GameLevel<'_>,
    pos: BlockPos,
    state: BlockStateId,
    direction: Direction,
    direct: bool,
    vanilla: i32,
) -> i32 {
    let Some(kind) = kind(&level.facts.get(state).name) else {
        return vanilla;
    };
    if kind == Kind::Relay && direct || kind != Kind::Relay && direction == Direction::Down {
        return 0;
    }
    let receiver = read_kind(level, offset(coords(pos), direction.opposite()));
    if matches!(
        (kind, receiver),
        (Kind::Wire, Some(Kind::Dust)) | (Kind::Dust, Some(Kind::Wire))
    ) {
        return 0;
    }
    if kind == Kind::Wire
        && direction != Direction::Up
        && HORIZONTAL
            .iter()
            .position(|(dir, _)| *dir == direction.opposite())
            .is_some_and(|index| faces(level, coords(pos), state)[index] == "none")
    {
        return 0;
    }
    if let Some(power) = PROBE.with_borrow(|probe| {
        let (powers, ignore_dust) = probe.as_ref()?;
        Some(if *ignore_dust && kind == Kind::Dust {
            0
        } else if kind == Kind::Dust
            && direction != Direction::Up
            && HORIZONTAL
                .iter()
                .find(|(dir, _)| *dir == direction.opposite())
                .is_some_and(|(_, name)| prop(level, state, name) == Some("none"))
        {
            0
        } else {
            powers.get(&coords(pos)).copied().unwrap_or(0)
        })
    }) {
        return power;
    }
    if kind == Kind::Dust {
        return vanilla;
    }
    level
        .registry
        .state(state)
        .and_then(|state| state.properties.get("power"))
        .and_then(|power| power.parse().ok())
        .unwrap_or(0)
}

fn read_kind(level: &GameLevel<'_>, at: Pos) -> Option<Kind> {
    kind(&level.facts.get(level.block_state(block(at))).name)
}

fn solve(b: &Behaviours, level: &mut GameLevel<'_>, ticks: &mut Ticks, seeds: BTreeSet<Pos>) {
    let mut nodes = HashMap::new();
    let mut seen = std::collections::HashSet::new();
    let mut frontier: VecDeque<_> = seeds.into_iter().flat_map(local).collect();
    while let Some(at) = frontier.pop_front() {
        if seen.insert(at)
            && let Some(kind) = read_kind(level, at)
        {
            nodes.insert(at, kind);
            frontier.extend(local(at));
        }
    }
    if nodes.values().all(|kind| *kind == Kind::Dust) {
        return;
    }

    // Start at zero so power previously emitted by this network cannot keep it latched.
    PROBE.with_borrow_mut(|probe| *probe = Some((HashMap::new(), false)));
    let mut queue: VecDeque<_> = nodes.keys().copied().collect();
    while let Some(at @ (x, y, z)) = queue.pop_front() {
        let kind = nodes[&at];
        PROBE.with_borrow_mut(|probe| probe.as_mut().unwrap().1 = kind == Kind::Dust);
        let input = b.best_neighbor_signal(level, ticks, block(at));
        let power = match kind {
            Kind::Wire => {
                let same_line = HORIZONTAL
                    .into_iter()
                    .filter_map(|(dir, _)| {
                        link(level, at, dir, Kind::Wire).map(|(neighbor, _)| neighbor)
                    })
                    .map(probe_power)
                    .max()
                    .unwrap_or(0);
                input.max(same_line)
            }
            Kind::Relay => {
                let quasi = b.best_neighbor_signal(level, ticks, block((x, y + 1, z)));
                if input.max(quasi) > 0 { 15 } else { 0 }
            }
            Kind::Dust => {
                let attenuated = HORIZONTAL
                    .into_iter()
                    .filter_map(|(dir, _)| {
                        link(level, at, dir, Kind::Dust).map(|(neighbor, _)| neighbor)
                    })
                    .map(probe_power)
                    .max()
                    .unwrap_or(0)
                    .saturating_sub(1);
                input.max(attenuated)
            }
        };
        if power > probe_power(at) {
            PROBE.with_borrow_mut(|probe| {
                probe.as_mut().unwrap().0.insert(at, power);
            });
            queue.extend(local(at).filter(|other| *other != at && nodes.contains_key(other)));
        }
    }
    let powers = PROBE.with_borrow_mut(|probe| probe.take().unwrap().0);

    // Publish every changed output first. Vanilla neighbors see one consistent network state.
    let mut updates = BTreeSet::new();
    for (at, kind) in nodes {
        if kind == Kind::Dust {
            continue;
        }
        let pos = block(at);
        let current = level.block_state(pos);
        let Some(mut next) = level.registry.state(current).cloned() else {
            continue;
        };
        next.properties.insert(
            "power".to_owned(),
            powers.get(&at).copied().unwrap_or(0).to_string(),
        );
        if kind == Kind::Wire {
            for ((_, name), connection) in HORIZONTAL.into_iter().zip(faces(level, at, current)) {
                next.properties
                    .insert(name.to_owned(), connection.to_owned());
            }
        }
        if let Ok(next) = level.registry.resolve(&next)
            && b.set_block(level, ticks, pos, next, 2 | 16)
        {
            updates.insert(at);
        }
    }
    for at in updates {
        let pos = block(at);
        let source = b.block(level.block_state(pos));
        b.update_neighbors_at(level, ticks, pos, source);
        // Strong power can change what is read on the far side of a conductor.
        for around in local(at) {
            if around != at {
                b.neighbor_changed_at(level, ticks, block(around), source);
            }
        }
    }
}

fn probe_power(at: Pos) -> i32 {
    PROBE.with_borrow(|probe| probe.as_ref().unwrap().0.get(&at).copied().unwrap_or(0))
}

pub(super) fn settle(game: &mut Game<'_>) {
    if SETTLING.with(Cell::get) {
        return;
    }
    let dimension = game.dim.level().key();
    if let Some(buttons) = BUTTONS.with_borrow_mut(|buttons| buttons.remove(&dimension)) {
        use sunrise_core::ticks::{TickArea, TickPriority};
        game.with_level(|b, level, ticks| {
            let time = level.game_time();
            for at in buttons {
                let pos = block(at);
                let state = level.block_state(pos);
                if level.facts.get(state).name.as_ref() == BUTTON
                    && prop(level, state, "powered") == Some("true")
                {
                    ticks.blocks.clear_area(TickArea::new(pos, pos));
                    ticks.schedule_block(time, pos, b.block(state), 40, TickPriority::Normal);
                }
            }
        });
    }
    if !DIRTY.with_borrow(|dirty| dirty.contains_key(&dimension)) {
        return;
    }
    SETTLING.with(|settling| settling.set(true));
    for _ in 0..32 {
        let Some(seeds) = DIRTY.with_borrow_mut(|dirty| dirty.remove(&dimension)) else {
            break;
        };
        game.with_level(|b, level, ticks| solve(b, level, ticks, seeds));
    }
    SETTLING.with(|settling| settling.set(false));
}

pub(super) fn rune_control_sound(game: &Game<'_>, pos: [i32; 3], sound: &str) -> bool {
    let sound = sound.trim_start_matches("minecraft:");
    if sound != "block.lever.click"
        && !sound.ends_with("_button.click_on")
        && !sound.ends_with("_button.click_off")
    {
        return false;
    }
    local((pos[0], pos[1], pos[2])).any(|(x, y, z)| {
        matches!(
            game.res
                .facts()
                .get(game.world.block(x, y, z))
                .name
                .as_ref(),
            WIRE | RELAY
        )
    })
}

//! On-demand placement of two source-assembled Outerlands dungeons.
use crate::dev_compat::OwnedResourceId as _;
use crate::{LEVEL, castle, charmonium_music, dungeon_bosses::{self as bosses, Boss}, regions, scenery};
use mod_api::*;
use mod_serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    fs,
    path::PathBuf,
    sync::{
        Arc, LazyLock, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

type Pos = [i32; 3];
type Chunk = [i32; 2];
const DUNGEON_Y: i32 = 4;
const TIMEOUT: u64 = 2400;
const FOG_LEAD: u64 = 12;
pub(crate) const WIZARD: &str = "strangely_charming:moonhollow_wizard_statue";
pub(crate) const WIZARD_FACING: &str = "east";
const LAYOUT_REVISION: u8 = 2;
const RC40_ONION_ARRIVAL: Pos = [102, 13, -43];
const RC40_ONION_EXIT: Pos = [107, 13, -43];
const RC40_ONION_REFUGE: [Pos; 2] = [[97, 11, -48], [108, 17, -38]];
const RC40_ARCANE_BOSS: Pos = [53, 12, 60];
const RC40_ARCANE_BOSS_EXIT: Pos = [50, 12, 59];
const OLD_ONION_ARRIVAL: Pos = [87, 15, -45];
const OLD_ONION_EXIT: Pos = [92, 15, -45];
const OLD_ARCANE_BUTTON: Pos = [-92, 13, -69];
const ARCANE_CACHE_GUARDS: [Pos; 8] = [
    [-74, 12, -69], [-68, 12, -56], [-74, 12, -21], [-68, 12, -8],
    [-74, 12, 27], [-68, 12, 40], [5, 12, 55], [65, 5, 60],
];
static RUNTIME: LazyLock<Mutex<Runtime>> = LazyLock::new(Mutex::default);
static TICKETS: OnceLock<TicketController> = OnceLock::new();
static SAVES: AtomicU64 = AtomicU64::new(0);
static CLIENT_FOG: Mutex<Option<Instant>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "mod_serde", rename_all = "snake_case")]
enum Kind {
    Arcane,
    Onion,
}

struct Tile {
    offset: Pos,
    size: Pos,
    bytes: &'static [u8],
    walls: &'static [u8],
}

struct Layout {
    bounds: [Pos; 2],
    refuge: [Pos; 2],
    arrival: Pos,
    exit: Pos,
    marker: Pos,
    boss: Pos,
    boss_exit: Pos,
    boss_guards: &'static [Pos],
    yaw: f32,
    mask: &'static [u8],
    tiles: &'static [Tile],
    wall_states: &'static [&'static str],
}

include!("dungeon_layouts.rs");

impl Kind {
    fn layout(self) -> &'static Layout {
        match self {
            Self::Arcane => &ARCANE,
            Self::Onion => &ONION,
        }
    }
}

fn offset(a: Pos, b: Pos) -> Pos {
    std::array::from_fn(|i| a[i] + b[i])
}

fn contains([min, max]: [Pos; 2], p: Pos) -> bool {
    (0..3).all(|i| (min[i]..=max[i]).contains(&p[i]))
}

fn centered([x, y, z]: Pos) -> [f64; 3] {
    [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
struct Site {
    kind: Kind,
    origin: Pos,
    surface: Pos,
    #[serde(default)]
    revision: u8,
}

impl Site {
    fn at(self, rel: Pos) -> Pos {
        offset(self.origin, rel)
    }

    fn arrival(self) -> (Pos, f32) {
        match (self.kind, self.revision) {
            (Kind::Onion, 0) => (OLD_ONION_ARRIVAL, 90.),
            (Kind::Onion, 1) => (RC40_ONION_ARRIVAL, 90.),
            _ => {
                let layout = self.kind.layout();
                (layout.arrival, layout.yaw)
            }
        }
    }

    fn exits(self) -> [(Pos, bool); 2] {
        let layout = self.kind.layout();
        let entry = if self.kind == Kind::Onion && self.revision == 1 {
            RC40_ONION_EXIT
        } else {
            layout.exit
        };
        let (_, boss_exit) = self.boss_fixture();
        [(entry, false), (boss_exit, true)]
    }

    fn boss_fixture(self) -> (Pos, Pos) {
        if self.kind == Kind::Arcane && self.revision == 1 {
            (RC40_ARCANE_BOSS, RC40_ARCANE_BOSS_EXIT)
        } else {
            let layout = self.kind.layout();
            (layout.boss, layout.boss_exit)
        }
    }

    fn spawn_area(self, pos: Pos) -> bool {
        let layout = self.kind.layout();
        let relative = std::array::from_fn(|i| pos[i] - self.origin[i]);
        let old_refuge = self.kind == Kind::Onion
            && self.revision < LAYOUT_REVISION
            && contains(RC40_ONION_REFUGE, relative);
        !old_refuge && !contains(layout.refuge, relative) && self.interior(relative)
    }

    fn interior(self, relative: Pos) -> bool {
        let layout = self.kind.layout();
        if !contains(layout.bounds, relative) {
            return false;
        }
        let [low, high] = layout.bounds;
        let width = (high[0] - low[0] + 1) as usize;
        let length = (high[2] - low[2] + 1) as usize;
        let [x, y, z] = std::array::from_fn(|i| (relative[i] - low[i]) as usize);
        let bit = (y * length + z) * width + x;
        layout.mask[bit / 8] & (1 << (bit % 8)) != 0
    }

    fn boss(self) -> Boss {
        match self.kind {
            Kind::Arcane => Boss::Tempest,
            Kind::Onion => Boss::Underwarden,
        }
    }

    fn chunks(self) -> Vec<Chunk> {
        let mut chunks = BTreeSet::new();
        for tile in self.kind.layout().tiles {
            let at = self.at(tile.offset);
            let high = offset(at, tile.size.map(|n| n - 1));
            for x in at[0].div_euclid(16)..=high[0].div_euclid(16) {
                for z in at[2].div_euclid(16)..=high[2].div_euclid(16) {
                    chunks.insert([x, z]);
                }
            }
        }
        chunks.into_iter().collect()
    }
}

fn spring_site(seed: i64, clicked: scenery::Pond, complete: &[Site]) -> Option<Site> {
    let district = regions::sample(seed, clicked.x, clicked.z).rose?;
    // A district that already has an Abyss keeps its installed location and player edits.
    if let Some(&site) = complete.iter().find(|site| {
        site.kind == Kind::Arcane
            && regions::sample(seed, site.surface[0], site.surface[2]).rose == Some(district)
    }) {
        return Some(site);
    }
    let (center, radius) = regions::rose(seed, district[0], district[1])?;
    let lo = center.map(|n| (n - radius - 184).div_euclid(96));
    let hi = center.map(|n| (n + radius + 184).div_euclid(96));
    let [min, max] = ARCANE.bounds;
    let mut eligible = Vec::new();
    for x in lo[0]..=hi[0] {
        for z in lo[1]..=hi[1] {
            let Some(pond) = scenery::pond(seed, x, z) else {
                continue;
            };
            if pond.kind != 4 || regions::sample(seed, pond.x, pond.z).rose != Some(district) {
                continue;
            }
            let origin = [pond.x, DUNGEON_Y, pond.z];
            // The source rooms must stay underground even where the Roseveil terrain slopes.
            let underground = [min[0], 0, max[0]].iter().all(|&dx| {
                [min[2], 0, max[2]].iter().all(|&dz| {
                    crate::world::ground(seed, pond.x + dx, pond.z + dz) > DUNGEON_Y + max[1] + 4
                })
            });
            if underground {
                eligible.push((
                    (pond.x - center[0]).pow(2) + (pond.z - center[1]).pow(2),
                    Site {
                        kind: Kind::Arcane,
                        revision: LAYOUT_REVISION,
                        origin,
                        surface: [pond.x - 1, pond.level + 1, pond.z - 1],
                    },
                ));
            }
        }
    }
    // A single copy serves the springs of this district, including the one directly above it.
    eligible
        .into_iter()
        .min_by_key(|(distance, site)| (*distance, site.origin))
        .map(|(_, site)| site)
}

fn generated_spring(seed: i64, pos: Pos) -> Option<scenery::Pond> {
    let p = scenery::pond(seed, pos[0].div_euclid(96), pos[2].div_euclid(96))?;
    let part = [pos[0] - p.x, pos[1] - p.level - 2, pos[2] - p.z];
    (p.kind == 4
        && crate::harp_statue_parts::PARTS_2
            .iter()
            .any(|&(offset, _)| offset == part))
    .then_some(p)
}

fn manor_site(manor: castle::Castle) -> Site {
    Site {
        kind: Kind::Onion,
        revision: LAYOUT_REVISION,
        origin: [manor.x, DUNGEON_Y, manor.z],
        surface: [manor.x - 2, manor.y + 46, manor.z],
    }
}

pub(crate) fn manor_wizard(manor: castle::Castle) -> Pos {
    [manor.x - 4, manor.y + 46, manor.z]
}

fn wizard_cells(base: Pos) -> impl Iterator<Item = (Pos, &'static str)> {
    crate::harp_statue_parts::WIZARD_PARTS_1
        .iter()
        .map(move |&(part, id)| (offset(base, part), id))
}

fn wizard_at(h: &dyn Host, level: LevelRef, base: Pos) -> bool {
    wizard_cells(base).all(|(pos, part)| {
        is_block(h, level, pos, WIZARD)
            && level.block_property(h, pos, "part").as_deref() == Some(part)
    })
}

fn ensure_tower_wizard(h: &mut dyn ServerHost, level: LevelRef, manor: castle::Castle) -> bool {
    let base = manor_wizard(manor);
    if wizard_at(h, level, base) {
        return true;
    }
    if !is_block(
        h,
        level,
        offset(base, [0, -1, 0]),
        "strangely_charming:calcite_bricks",
    ) || !wizard_cells(base).all(|(pos, _)| is_block(h, level, pos, "minecraft:air"))
    {
        return false;
    }
    let states: Option<Vec<_>> = wizard_cells(base)
        .map(|(pos, part)| {
            let state =
                h.block_state_id(&format!("{WIZARD}[facing={WIZARD_FACING},part={part}]"))?;
            Some((pos, state))
        })
        .collect();
    states.is_some_and(|cells| {
        cells.into_iter().all(|(pos, state)| {
            level
                .set_block(h, pos, state, BlockUpdateFlags::CLIENTS)
                .is_ok()
        })
    })
}

fn tower_spawner(manor: castle::Castle) -> Pos {
    [manor.x, manor.y + 46, manor.z]
}

fn unlocked(h: &dyn Host, level: LevelRef, at: Pos) -> bool {
    is_block(h, level, offset(at, [0, -1, 0]), "minecraft:polished_diorite")
}

pub fn unlock_tower(h: &mut dyn ServerHost, level: LevelRef, at: Pos) {
    let Some(manor) = level.seed(h).and_then(|seed| tower_at(seed, at)) else { return };
    if tower_spawner(manor) != at || unlocked(h, level, at) {
        return;
    }
    if ensure_tower_wizard(h, level, manor)
        && let Some(marker) = h.block_state_id("minecraft:polished_diorite")
    {
        let _ = level.set_block(h, offset(at, [0, -1, 0]), marker, BlockUpdateFlags::CLIENTS);
    }
}

fn tower_at(seed: i64, pos: Pos) -> Option<castle::Castle> {
    let [x, y, z] = pos;
    if y < 89 || regions::at(seed, x, z) != 1 {
        return None;
    }
    castle::near(seed, x, z).into_iter().find(|s| {
        (s.y + 42..=s.y + 55).contains(&y) && (x - s.x).pow(2) + (z - s.z).pow(2) <= 18 * 18
    })
}

#[derive(Clone, Copy)]
struct Visit {
    site: Site,
    entrance: Pos,
    fade: Option<u64>,
}

struct Install {
    site: Site,
    chunks: Vec<Chunk>,
    held: usize,
    tile: usize,
    wall_tile: usize,
    wall_states: Vec<BlockState>,
    started: u64,
    saving: Option<u64>,
}

impl Install {
    fn new(site: Site, now: u64) -> Self {
        Self {
            site,
            chunks: site.chunks(),
            held: 0,
            tile: 0,
            wall_tile: 0,
            wall_states: Vec::new(),
            started: now,
            saving: None,
        }
    }

    fn ticket(&self, h: &mut dyn ServerHost, level: LevelRef, pos: Chunk, hold: bool) {
        if let (Some(&controller), Some(chunk)) = (TICKETS.get(), level.chunk_ref(h, pos)) {
            chunk.set_mod_forced(
                h,
                controller,
                TicketOwner::Block(self.site.origin),
                hold,
                false,
            );
        }
    }

    fn release(&self, h: &mut dyn ServerHost, level: LevelRef) {
        for &pos in &self.chunks[..self.held] {
            self.ticket(h, level, pos, false);
        }
    }

    fn restore_wall_tile(
        &mut self,
        h: &mut dyn ServerHost,
        level: LevelRef,
        layout: &Layout,
    ) -> Result<bool, String> {
        if layout.wall_states.is_empty() {
            return Ok(false);
        }
        let Some(tile) = layout.tiles.get(self.wall_tile) else {
            return Ok(false);
        };
        if self.wall_states.is_empty() {
            self.wall_states = layout
                .wall_states
                .iter()
                .map(|name| {
                    h.block_state_id(name)
                        .ok_or_else(|| format!("missing authored wall state {name}"))
                })
                .collect::<Result<_, _>>()?;
        }
        let base = self.site.at(tile.offset);
        for cell in tile.walls.chunks_exact(5) {
            let index = u16::from_le_bytes([cell[3], cell[4]]) as usize;
            let state = self.wall_states[index];
            let pos = offset(
                base,
                [i32::from(cell[0]), i32::from(cell[1]), i32::from(cell[2])],
            );
            if level
                .block_state(h, pos)
                .is_some_and(|current| current != state)
            {
                level
                    .set_block(
                        h,
                        pos,
                        state,
                        BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE,
                    )
                    .map_err(|error| {
                        format!("could not restore authored wall at {pos:?}: {error:?}")
                    })?;
            }
        }
        self.wall_tile += 1;
        Ok(true)
    }

    fn tick(
        &mut self,
        h: &mut dyn ServerHost,
        level: LevelRef,
        now: u64,
        saves: u64,
    ) -> Result<bool, String> {
        if now.saturating_sub(self.started) >= TIMEOUT {
            return Err("timed out waiting for the dungeon chunks".into());
        }
        if let Some(epoch) = self.saving {
            return Ok(epoch != saves);
        }
        let layout = self.site.kind.layout();
        let marked = self.site.at(layout.marker);
        if let Some(tile) = layout.tiles.get(self.tile) {
            let end = (self.held + 12).min(self.chunks.len());
            for &pos in &self.chunks[self.held..end] {
                self.ticket(h, level, pos, true);
            }
            self.held = end;
            if self.held != self.chunks.len() {
                return Ok(false);
            }
            // Check the durable marker after the marker's chunk is loaded. This also
            // recovers a disk save completed immediately before a process shutdown.
            let [cx, cz] = [marked[0].div_euclid(16), marked[2].div_euclid(16)];
            if self.tile == 0 {
                if !loaded(h, level, [cx, cz]) {
                    return Ok(false);
                }
                if is_block(h, level, marked, "minecraft:lodestone") {
                    return Ok(true);
                }
            }
            let at = self.site.at(tile.offset);
            let high = offset(at, tile.size.map(|n| n - 1));
            if (at[0].div_euclid(16)..=high[0].div_euclid(16)).any(|x| {
                (at[2].div_euclid(16)..=high[2].div_euclid(16)).any(|z| !loaded(h, level, [x, z]))
            }) {
                return Ok(false);
            }
            let source = StructureTemplateSource::nbt(tile.bytes.to_vec());
            level
                .place_template(
                    h,
                    &source,
                    at,
                    at,
                    StructureRotation::None,
                    StructureMirror::None,
                )
                .map_err(|e| format!("could not place tile {} at {at:?}: {e:?}", self.tile))?;
            self.tile += 1;
            return Ok(false);
        }
        // Template placement shapes connected blocks against their temporary
        // neighbors. Restore the source wall properties after every tile is in.
        if self.restore_wall_tile(h, level, layout)? {
            return Ok(false);
        }
        if self.site.kind == Kind::Arcane {
            for (index, offset) in ARCANE_CACHE_GUARDS.into_iter().enumerate() {
                let kind = if index % 3 == 0 { "minecraft:breeze" } else { "minecraft:bogged" };
                if !crate::outerlands_cache::room_spawner(h, level, self.site.at(offset), kind) {
                    return Err(format!("could not place a cache guard at {offset:?}"));
                }
            }
        }
        if !bosses::init(h, level, self.site.at(layout.boss), self.site.boss()) {
            return Err("could not configure the trial spawner".into());
        }
        let marker = h
            .block_state_id("minecraft:lodestone")
            .ok_or("missing dungeon marker block")?;
        level
            .set_block(h, marked, marker, BlockUpdateFlags::CLIENTS)
            .map_err(|e| format!("could not record dungeon completion: {e:?}"))?;
        if !level.request_save(h) {
            return Err("could not request a save for the dungeon".into());
        }
        self.saving = Some(saves);
        Ok(false)
    }
}

fn loaded(h: &dyn Host, level: LevelRef, chunk: Chunk) -> bool {
    level
        .chunk_ref(h, chunk)
        .is_some_and(|handle| handle.loaded(h))
}

fn is_block(h: &dyn Host, level: LevelRef, at: Pos, id: &str) -> bool {
    level
        .block(h, at)
        .is_some_and(|block| block.id(h).owned_id() == id)
}

fn channel() -> PayloadId {
    PayloadId("strangely_charming:dungeon_fog".into())
}

struct FogReceiver;
impl IPayloadHandler for FogReceiver {
    fn handle(
        &self,
        payload: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if matches!(payload.0.as_slice(), [2]) && let Ok(host) = context.client_host() {
            charmonium_music::clear_entry(host);
        }
        if matches!(payload.0.as_slice(), [1]) && context.client_host().is_ok() {
            *CLIENT_FOG.lock().unwrap() = Some(Instant::now());
        }
        Ok(())
    }
}

pub fn fog(h: &dyn ClientHost, event: &mut RenderFogEvent<'_>) {
    if h.dimension() != LEVEL {
        return;
    }
    let Some(start) = *CLIENT_FOG.lock().unwrap() else {
        return;
    };
    let time = start.elapsed().as_secs_f32();
    let opacity = (time / 0.30).min((1.45 - time) / 0.50).clamp(0., 1.);
    if opacity == 0. {
        return;
    }
    let f = &mut event.fog;
    let fade = |value: f32, goal: f32| value + (goal - value) * opacity;
    for (c, goal) in f.color.iter_mut().zip([0.79, 0.68, 0.73, 1.]) {
        *c = fade(*c, goal);
    }
    f.environmental_start = fade(f.environmental_start, -2.);
    f.environmental_end = fade(f.environmental_end, 0.10);
    f.render_distance_start = fade(f.render_distance_start, -2.);
    f.render_distance_end = fade(f.render_distance_end, 0.10);
    f.sky_end = fade(f.sky_end, 0.10);
    f.cloud_end = fade(f.cloud_end, 0.10);
}

#[derive(Default)]
struct Runtime {
    file: Option<PathBuf>,
    complete: Vec<Site>,
    pending: HashMap<u128, Visit>,
    queue: VecDeque<Site>,
    job: Option<Install>,
    opened: bool,
}

impl Runtime {
    fn start(&mut self, h: &dyn ServerHost) {
        let Some(root) = h.world_dir() else { return };
        self.opened = true;
        let file = root.join("strangely_charming/source_dungeons.json");
        let complete = match fs::read(&file) {
            Ok(bytes) => mod_json::from_slice(&bytes).map_err(|err| err.to_string()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(err) => Err(err.to_string()),
        };
        match complete {
            Ok(complete) => {
                self.file = Some(file);
                self.complete = complete;
            }
            Err(err) => eprintln!(
                "SC dungeons: preserving unreadable {} ({err})",
                file.display()
            ),
        }
    }

    fn record(&mut self, site: Site) -> Result<(), String> {
        let file = self.file.as_ref().ok_or("no writable dungeon index")?;
        let mut next = self.complete.clone();
        next.push(site);
        fs::create_dir_all(file.parent().unwrap()).map_err(|err| err.to_string())?;
        let contents = mod_json::to_vec_pretty(&next).map_err(|err| err.to_string())?;
        let temp = file.with_extension("tmp");
        fs::write(&temp, contents)
            .and_then(|_| fs::rename(temp, file))
            .map_err(|err| err.to_string())?;
        self.complete = next;
        Ok(())
    }

    fn visit(&mut self, h: &mut dyn ServerHost, player: PlayerRef, site: Site, entrance: Pos) {
        let site = self.complete.iter().copied()
            .find(|saved| saved.kind == site.kind && saved.origin == site.origin).unwrap_or(site);
        if self.file.is_none() {
            let _ = player.action_bar(h, Text::literal("The dungeon index could not be opened."));
            return;
        }
        if self
            .pending
            .get(&player.uuid())
            .is_some_and(|visit| visit.site == site)
        {
            return;
        }
        self.pending.insert(
            player.uuid(),
            Visit {
                site,
                entrance,
                fade: None,
            },
        );
        if !self.complete.contains(&site) {
            if !self.queue.contains(&site) && self.job.as_ref().is_none_or(|job| job.site != site) {
                self.queue.push_back(site);
            }
            let _ = player.action_bar(h, Text::literal("The passage is opening…"));
        }
    }

    fn advance_install(
        &mut self,
        h: &mut dyn ServerHost,
        level: LevelRef,
        now: u64,
        players: &[PlayerRef],
    ) {
        if self.job.is_none() {
            self.job = self.queue.pop_front().map(|site| Install::new(site, now));
        }
        let Some(mut job) = self.job.take() else {
            return;
        };
        let site = job.site;
        let result = match job.tick(h, level, now, SAVES.load(Ordering::Relaxed)) {
            Ok(false) => {
                self.job = Some(job);
                return;
            }
            Ok(true) => self.record(site),
            Err(err) => Err(err),
        };
        job.release(h, level);
        if let Err(err) = result {
            eprintln!("SC dungeons: {:?} at {:?}: {err}", site.kind, site.origin);
            for &player in players {
                if self
                    .pending
                    .get(&player.uuid())
                    .is_some_and(|visit| visit.site == site)
                {
                    self.pending.remove(&player.uuid());
                    let _ = player.tell(
                        h,
                        Text::literal("The dungeon passage could not open. Try again in a moment."),
                    );
                }
            }
        } else {
            eprintln!(
                "SC dungeons: installed {:?} at {:?}",
                site.kind, site.origin
            );
        }
    }

    fn advance_visits(&mut self, h: &mut dyn ServerHost, now: u64, players: &[PlayerRef]) {
        self.pending.retain(|id, visit| {
            players.iter().any(|&player| {
                player.uuid() == *id
                    && player
                        .level(h)
                        .is_some_and(|level| level.dimension_id() == LEVEL)
                    && player.game_mode(h) != Some(GameMode::Spectator)
                    && player
                        .entity()
                        .block_position(h)
                        .is_some_and(|p| (0..3).all(|i| (p[i] - visit.entrance[i]).abs() <= 10))
            })
        });
        for &player in players {
            let id = player.uuid();
            let Some(visit) = self.pending.get_mut(&id) else {
                continue;
            };
            if !self.complete.contains(&visit.site) {
                continue;
            }
            if visit.site.kind == Kind::Arcane {
                let Some(start) = visit.fade else {
                    let _ = player.send_payload(h, &channel(), PayloadBytes(vec![1]));
                    visit.fade = Some(now);
                    continue;
                };
                if now.saturating_sub(start) < FOG_LEAD {
                    continue;
                }
            }
            let site = visit.site;
            let (arrival, yaw) = site.arrival();
            self.pending.remove(&id);
            if !player.entity().teleport_to_level(
                h,
                LEVEL,
                centered(site.at(arrival)),
                Some([yaw, 0.]),
            ) {
                let _ = player.tell(
                    h,
                    Text::literal("The dungeon entrance could not transport you."),
                );
            } else {
                let arcane = site.kind == Kind::Arcane;
                charmonium_music::entrance(h, player, arcane);
                crate::onboarding::milestone(h, player, if arcane { "roseveil_dungeon" } else { "moonhollow_dungeon" });
            }
        }
    }
}

pub fn register(r: &mut dyn Registrar) {
    TICKETS.get_or_init(|| {
        r.register_ticket_controller(
            "source_dungeons",
            Some(Arc::new(crate::dev_compat::clear_travel_tickets)),
        )
    });
    r.payload_handlers()
        .registrar("1")
        .optional()
        .play_to_client(channel(), Some(Arc::new(FogReceiver)));
    let illusioner = r.entity_type_key("minecraft:illusioner");
    let predicate = |_kind, ctx: &mut dyn SpawnPlacementContext, reason, pos| {
        reason != SpawnReason::Natural || ctx.is_dark_enough_to_spawn(pos)
    };
    let _ = r.register_spawn_placement(
        illusioner,
        Some(SpawnPlacementType::OnGround),
        Some(Heightmap::MotionBlockingNoLeaves),
        Arc::new(predicate),
        SpawnPlacementOperation::Replace,
    );
}

pub fn started(h: &dyn ServerHost) {
    let mut runtime = RUNTIME.lock().unwrap();
    *runtime = Runtime::default();
    runtime.start(h);
}

pub fn reset() {
    *RUNTIME.lock().unwrap() = Runtime::default();
    *CLIENT_FOG.lock().unwrap() = None;
}

pub fn saved() {
    // Saving is dispatched synchronously by the engine. The install tick's
    // request queues a later save and does not dispatch this event itself.
    SAVES.fetch_add(1, Ordering::Relaxed);
}

pub fn inside(at: Pos) -> bool {
    RUNTIME.lock().unwrap().complete.iter().copied().any(|site| {
        let relative = std::array::from_fn(|i| at[i] - site.origin[i]);
        contains(site.kind.layout().refuge, relative) || site.interior(relative)
    })
}

fn matching_harpist_part(host: &dyn Host, level: LevelRef, base: Pos, pos: Pos) -> bool {
    crate::harp_statue_parts::PARTS_2.iter().any(|&(delta, part)| {
        offset(base, delta) == pos && level.block_property(host, pos, "part").as_deref() == Some(part)
    })
}

fn leave(h: &mut dyn ServerHost, p: PlayerRef, level: LevelRef, site: Site, boss_exit: bool) {
    if boss_exit && (bosses::active(h, level, site.at(site.boss_fixture().0))
        || (site.kind == Kind::Arcane && !bosses::cleared(h, level, site.at(site.boss_fixture().0))))
    {
        let _ = p.action_bar(h, Text::literal(bosses::LOCKED));
        return;
    }
    let facing = (site.kind == Kind::Onion).then_some([-90., 0.]);
    if p.entity().teleport_to_level(h, LEVEL, centered(site.surface), facing) {
        let _ = p.send_payload(h, &channel(), PayloadBytes(vec![2]));
    }
}

pub fn ambience_at(at: Pos) -> Option<bool> {
    RUNTIME.lock().unwrap().complete.iter().copied().find_map(|site| {
        let relative = std::array::from_fn(|i| at[i] - site.origin[i]);
        // Include the underground space between template rooms, floors, and stairs.
        // Keep natural spawning on its existing walkable-interior mask.
        let in_dungeon = contains(site.kind.layout().bounds, relative)
            || (site.kind == Kind::Onion && site.revision == 1 && contains(RC40_ONION_REFUGE, relative));
        in_dungeon.then_some(site.kind == Kind::Arcane)
    })
}

fn refresh_harpist(h: &mut dyn ServerHost, level: LevelRef, base: Pos, visible: bool) {
    const HARPIST: &str = "strangely_charming:grand_harpist_statue";
    let cells = crate::harp_statue_parts::PARTS_2.iter()
        .map(|&(part, id)| (offset(base, part), id));
    if !cells.clone().all(|(at, _)| level.is_loaded(h, at)) {
        return;
    }
    let existing = |host: &dyn Host, at, part| {
        is_block(host, level, at, HARPIST)
            && level.block_property(host, at, "facing").as_deref() == Some("north")
            && level.block_property(host, at, "part").as_deref() == Some(part)
    };
    if visible {
        if !cells.clone().all(|(at, part)| {
            existing(h, at, part) || is_block(h, level, at, "minecraft:air")
                || is_block(h, level, at, "minecraft:cave_air")
        }) {
            return;
        }
        for (at, part) in cells {
            if !existing(h, at, part)
                && let Some(state) = h.block_state_id(&format!("{HARPIST}[facing=north,part={part}]"))
            {
                let _ = level.set_block(h, at, state, BlockUpdateFlags::CLIENTS);
            }
        }
    } else if let Some(air) = h.block_state_id("minecraft:air") {
        for (at, part) in cells {
            if existing(h, at, part) {
                let _ = level.set_block(h, at, air, BlockUpdateFlags::CLIENTS);
            }
        }
    }
}

pub fn clicked(h: &mut dyn ServerHost, p: PlayerRef, level: LevelRef, pos: Pos) -> bool {
    if level.dimension_id() != LEVEL || p.game_mode(h) == Some(GameMode::Spectator) {
        return false;
    }
    if is_block(h, level, pos, "minecraft:stone_button") {
        let site = RUNTIME.lock().unwrap().complete.iter().copied()
            .find(|site| site.kind == Kind::Arcane && site.revision == 0 && site.at(OLD_ARCANE_BUTTON) == pos);
        if let Some(site) = site {
            leave(h, p, level, site, false);
            return true;
        }
    }
    if is_block(h, level, pos, "strangely_charming:grand_harpist_statue") {
        let exit = RUNTIME.lock().unwrap().complete.iter().copied().find_map(|site| {
            if site.kind != Kind::Arcane || site.revision == 0 { return None; }
            site.exits().into_iter()
                .find(|&(at, _)| matching_harpist_part(h, level, site.at(at), pos))
                .map(|(_, boss)| (site, boss))
        });
        if let Some((site, boss)) = exit {
            leave(h, p, level, site, boss);
            return true;
        }
    }
    let Some(seed) = level.seed(h) else {
        return false;
    };
    if is_block(h, level, pos, WIZARD) {
        let mut runtime = RUNTIME.lock().unwrap();
        let clicked_base = match level.block_property(h, pos, "part").as_deref() {
            Some("p000") => pos,
            Some("p010") => offset(pos, [0, -1, 0]),
            _ => return false,
        };
        if !wizard_at(h, level, clicked_base) {
            return false;
        }
        if let Some((site, boss)) = runtime.complete.iter().copied().find_map(|site| {
            if site.kind != Kind::Onion { return None; }
            if site.revision == 0 {
                return (site.at(OLD_ONION_EXIT) == clicked_base).then_some((site, false));
            }
            site.exits().into_iter()
                .find(|&(at, _)| site.at(at) == clicked_base)
                .map(|(_, boss)| (site, boss))
        }) {
            drop(runtime);
            leave(h, p, level, site, boss);
            return true;
        }
        if let Some(manor) =
            tower_at(seed, pos).filter(|&manor| manor_wizard(manor) == clicked_base)
        {
            if unlocked(h, level, tower_spawner(manor)) {
                runtime.visit(h, p, manor_site(manor), pos);
            } else {
                let _ = p.action_bar(h, Text::literal(bosses::LOCKED));
            }
            return true;
        }
        return false;
    }
    if !is_block(h, level, pos, "strangely_charming:grand_harpist_statue") {
        return false;
    }
    let Some(pond) = generated_spring(seed, pos) else {
        return false;
    };
    let mut runtime = RUNTIME.lock().unwrap();
    let Some(site) = spring_site(seed, pond, &runtime.complete) else {
        let _ = p.action_bar(h, Text::literal("No clear passage lies under this spring."));
        return true;
    };
    runtime.visit(h, p, site, pos);
    true
}

pub fn tick(h: &mut dyn ServerHost, now: u64) {
    let Some(level) = h.level(LEVEL) else { return };
    let players = h.players().server_players();
    let mut runtime = RUNTIME.lock().unwrap();
    if !runtime.opened {
        runtime.start(h);
    }
    if now % 10 == 0 {
        for &site in &runtime.complete {
            if site.revision == 0 { continue; }
            let (boss, exit) = site.boss_fixture();
            let at = site.at(boss);
            if level.is_loaded(h, at) {
                bosses::refresh(h, level, at, Some(offset(site.at(exit), [0, -1, 0])));
                if site.kind == Kind::Arcane {
                    let visible = bosses::cleared(h, level, at);
                    refresh_harpist(h, level, site.at(exit), visible);
                    if site.revision == LAYOUT_REVISION {
                        bosses::tempest_guards(h, level, at, ARCANE.boss_guards);
                    }
                }
            }
        }
        if let Some(seed) = level.seed(h) {
            for player in &players {
                let Some(manor) = player.entity().block_position(h)
                    .filter(|_| player.level(h) == Some(level))
                    .and_then(|pos| tower_at(seed, pos))
                else { continue };
                let at = tower_spawner(manor);
                let floor = offset(at, [0, -1, 0]);
                if !bosses::trial(h, level, at)
                    && (is_block(h, level, floor, "strangely_charming:castle_boss")
                        || is_block(h, level, floor, "minecraft:quartz_bricks"))
                    && is_block(h, level, at, "minecraft:air")
                {
                    if wizard_at(h, level, manor_wizard(manor)) {
                        crate::harp_statue::shatter_wizard(h, level, manor_wizard(manor));
                    }
                    bosses::init(h, level, at, Boss::Castellan);
                }
                bosses::refresh(h, level, at, None);
            }
        }
    }
    runtime.advance_install(h, level, now, &players);
    runtime.advance_visits(h, now, &players);
}

pub fn spawns(event: &mut PotentialSpawnsEvent<'_>) {
    if event.dimension != LEVEL || event.category != "monster" || event.pos[1] > 55 {
        return;
    }
    let Ok(runtime) = RUNTIME.try_lock() else {
        return;
    };
    let Some(site) = runtime
        .complete
        .iter()
        .copied()
        .find(|site| site.spawn_area(event.pos))
    else {
        return;
    };
    let entry = |entity: &str, weight, max| SpawnEntry {
        entity: entity.into(),
        weight,
        min: 1,
        max,
        constant: max == 1,
    };
    event.entries.clear();
    event.entries.extend([
        entry("minecraft:skeleton", 100, 4),
        entry("minecraft:zombie", 100, 4),
        entry("minecraft:creeper", 100, 4),
    ]);
    if site.kind == Kind::Onion {
        event.entries.push(entry("minecraft:illusioner", 3, 1));
    }
}

pub fn illusioner(h: &dyn Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
    if event.dimension != LEVEL
        || event.kind != "minecraft:illusioner"
        || event.reason != SpawnReason::Natural
    {
        return;
    }
    let allowed = event.level.difficulty(h) != Some("peaceful")
        && RUNTIME.try_lock().is_ok_and(|state| {
            state.complete.iter().any(|site| {
                site.kind == Kind::Onion && site.spawn_area([event.pos.x, event.pos.y, event.pos.z])
            })
        });
    if !allowed {
        *event.result = SpawnCheck::Fail;
    }
}

//! Server-owned Survival research, journal, return travel and gem behavior.
//! Saved item/profession IDs remain stable across the gem/name changes.
use mod_api::*;
use mod_serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{Arc, LazyLock, Mutex},
};
pub const ALL: u32 = (1 << 26) - 1;
pub const NAMES: [&str; 26] = [
    "Un", "Pa", "Veh", "Gal", "Ged", "Na", "Graph", "Tal", "Gon", "Ur", "Van", "Med", "Drux",
    "Ger", "Mals", "Orth", "Pal", "Fam", "Don", "Ceph", "Vau", "Gisa", "Vauz", "Palce", "Giz",
    "Cephaz",
];
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
#[serde(default, crate = "mod_serde")]
pub struct Place {
    pub id: String,
    pub dimension: String,
    pub pos: [i32; 3],
    pub name: String,
    pub notes: String,
    pub color: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rune_arrival: Option<crate::rune_routes::Arrival>,
}
impl Place {
    fn unknown() -> Self {
        Self { name: "???".into(), ..Self::default() }
    }

    pub fn is_unknown(&self) -> bool {
        self.dimension.is_empty() && self.name == "???"
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(crate = "mod_serde")]
pub(crate) struct PortalGrave {
    pub outside: Place,
    pub until: i64,
}

pub(crate) fn world_ticks(host: &dyn ServerHost) -> Option<i64> {
    host.level("minecraft:overworld")?.game_time(host)
}

pub(crate) fn active_portal_grave(host: &dyn ServerHost, player: PlayerRef) -> Option<PortalGrave> {
    let grave = read(host, player)?.portal_grave?;
    (world_ticks(host)? < grave.until).then_some(grave)
}

#[derive(Clone, Default, Serialize, Deserialize, Debug)]
#[serde(crate = "mod_serde")]
pub struct Trip {
    pub from: Place,
    pub to: Place,
    pub glyph: Option<u8>,
    #[serde(default)]
    pub death: Option<String>,
    #[serde(default)]
    pub time: u64,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default, crate = "mod_serde")]
pub struct Research {
    pub version: u32,
    pub known: u32,
    pub learned_at: BTreeMap<u8, u64>,
    pub names: Vec<String>,
    pub journal_migrated: bool,
    pub journal_tour_seen: bool,
    pub journal_tutorial_complete: bool,
    pub recipes: bool,
    pub entered: bool,
    pub trips: Vec<Trip>,
    pub locations: Vec<Place>,
    pub return_ready: i64,
    pub grand_frame_ready: i64,
    pub quest: Option<Quest>,
    pub next_serial: u64,
    pub pending_offer: Option<crate::loremaster::Offer>,
    pub grave_waypoint: Option<GraveWaypoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) portal_grave: Option<PortalGrave>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(crate = "mod_serde")]
pub struct GraveWaypoint {
    pub at: Place,
    pub token: String,
    pub approached: bool,
}
impl Default for Research {
    fn default() -> Self {
        Self {
            version: 1,
            known: 0,
            learned_at: BTreeMap::new(),
            names: NAMES.iter().map(|s| s.to_string()).collect(),
            journal_migrated: false,
            journal_tour_seen: false,
            journal_tutorial_complete: false,
            recipes: false,
            entered: false,
            trips: vec![],
            locations: vec![],
            return_ready: 0,
            grand_frame_ready: 0,
            quest: None,
            next_serial: 1,
            pending_offer: None,
            grave_waypoint: None,
            portal_grave: None,
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(crate = "mod_serde")]
pub struct Quest {
    pub serial: u64,
    pub kind: String,
    pub progress: u32,
    pub ready: bool,
    #[serde(default)]
    pub scroll: Option<String>,
    #[serde(default)]
    pub issued_name: Option<String>,
    #[serde(default)]
    pub scroll_item: Option<String>,
    #[serde(default)]
    pub replace_at: u64,
    #[serde(default)]
    pub previous_scroll: Option<String>,
    #[serde(default)]
    pub overflow: Option<Place>,
    #[serde(default)]
    pub death_returned: Option<String>,
    #[serde(default)]
    pub admin_complete: bool,
    #[serde(default)]
    pub steps: BTreeMap<String, u32>,
    #[serde(default)]
    pub facts: BTreeMap<String, String>,
    #[serde(default)]
    pub seen: BTreeMap<String, Vec<String>>,
}
#[derive(Default)]
struct Store {
    root: Option<PathBuf>,
    players: BTreeMap<u128, Research>,
    failed: std::collections::BTreeSet<u128>,
}
static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| Mutex::new(Store::default()));
pub fn reset() {
    OUTSIDE_OUTERLANDS.lock().unwrap().clear();
    *STORE.lock().unwrap() = Store::default();
    crate::journal_store::reset();
}
fn file(h: &dyn ServerHost, p: PlayerRef) -> Option<PathBuf> {
    Some(
        h.world_dir()?
            .join("strangely_charming/research")
            .join(format!("{:032x}.json", p.uuid())),
    )
}
pub fn read(h: &dyn ServerHost, p: PlayerRef) -> Option<Research> {
    let p = h.player(p.uuid()).unwrap_or(p);
    let path = file(h, p)?;
    let mut s = STORE.lock().unwrap();
    if s.root.as_ref() != path.parent().map(|p| p.to_path_buf()).as_ref() {
        *s = Store::default();
        s.root = path.parent().map(|p| p.to_path_buf());
    }
    if s.failed.contains(&p.uuid()) {
        return None;
    }
    if !s.players.contains_key(&p.uuid()) {
        let persisted = p.persistent_data(h).and_then(|root| {
            let Tag::Compound(data) = root.get(&"PlayerPersisted".into())? else {
                return None;
            };
            let Tag::String(text) = data.get(&"strangely_charming:research".into())? else {
                return None;
            };
            Some(text.to_string_lossy())
        });
        let stored = if let Some(text) = persisted {
            Ok(text.into_bytes())
        } else {
            fs::read(&path)
        };
        let data = match stored {
            Ok(b) => match mod_json::from_slice::<Research>(&b) {
                Ok(v)
                    if v.version == 1
                        && v.names.len() == 26
                        && v.trips.len() <= 5
                        && v.locations.len() <= 30 =>
                {
                    v
                }
                _ => {
                    eprintln!(
                        "SC: unreadable research file {}; refusing to replace it",
                        path.display()
                    );
                    s.failed.insert(p.uuid());
                    return None;
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Research::default(),
            Err(e) => {
                eprintln!("SC research read: {e}");
                return None;
            }
        };
        s.players.insert(p.uuid(), data);
    }
    s.players.get(&p.uuid()).cloned()
}
/// Stage the authoritative quest and research in the same vanilla player save as inventory and XP.
pub fn write_player(h: &mut dyn ServerHost, p: PlayerRef, data: &Research) -> bool {
    let Ok(json) = mod_json::to_string(data) else { return false };
    let mut persisted = match p.persistent_data(h).and_then(|root| root.get(&"PlayerPersisted".into())).cloned() {
        Some(Tag::Compound(data)) => data,
        _ => Compound::default(),
    };
    persisted.insert("strangely_charming:research".into(), Tag::String(json.as_str().into()));
    p.set_persistent_data_key(h, &"PlayerPersisted".into(), Some(&Tag::Compound(persisted))).is_ok()
}

/// Publish in-memory and inspectable state only after the caller commits its inventory changes.
pub fn publish(h: &dyn ServerHost, p: PlayerRef, data: &Research) {
    STORE.lock().unwrap().players.insert(p.uuid(), data.clone());
    let Some(path) = file(h, p) else { return };
    let result = (|| -> std::io::Result<()> {
        let Some(parent) = path.parent() else { return Ok(()) };
        fs::create_dir_all(parent)?;
        let tmp = path.with_extension("tmp");
        {
            use std::io::Write;
            let mut f = fs::File::create(&tmp)?;
            mod_json::to_writer_pretty(&mut f, data)?;
            f.flush()?;
            f.sync_all()?;
        }
        if path.exists() {
            fs::copy(&path, path.with_extension("bak"))?;
        }
        fs::rename(tmp, &path)
    })();
    if let Err(error) = result {
        eprintln!("SC research mirror {}: {error}", path.display());
    }
}

pub fn save(h: &mut dyn ServerHost, p: PlayerRef, data: &Research) -> bool {
    if !write_player(h, p, data) { return false; }
    publish(h, p, data);
    if data.known == ALL {
        crate::onboarding::milestone(h, p, "rune_master");
    }
    true
}

pub fn quest_owner(h: &dyn ServerHost, owner: u128) -> Option<Research> {
    if let Some(player) = h.player(owner) { return read(h, player); }
    let path = h.world_dir()?.join("strangely_charming/research")
        .join(format!("{owner:032x}.json"));
    let data: Research = mod_json::from_slice(&fs::read(path).ok()?).ok()?;
    (data.version == 1 && data.names.len() == 26).then_some(data)
}
pub fn msg(h: &mut dyn ServerHost, p: PlayerRef, s: &str) {
    if let Ok(bytes) = mod_json::to_vec(&mod_json::json!({"notice":s})) {
        let _ = p.send_payload(h, &channel(), PayloadBytes(bytes));
    }
}
pub fn feedback(h: &mut dyn ServerHost, p: PlayerRef, value: mod_json::Value) -> bool {
    mod_json::to_vec(&value).ok()
        .is_some_and(|bytes| p.send_payload(h, &channel(), PayloadBytes(bytes)).is_ok())
}
pub fn place(h: &dyn ServerHost, p: PlayerRef) -> Option<Place> {
    Some(Place {
        id: String::new(),
        dimension: p.dimension(h)?.to_string(),
        pos: p.entity().block_position(h)?,
        name: "".into(),
        notes: "".into(),
        color: 0xffe5ba62,
        ..Default::default()
    })
}
pub fn learned(d: &Research, g: u8) -> bool {
    g < 26 && d.known & (1u32 << g) != 0
}
pub fn wall_time() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}
pub fn remember(data: &mut Research, glyph: u8) {
    data.known |= 1 << glyph;
    data.learned_at.entry(glyph).or_insert_with(wall_time);
}
pub fn learn_from_pearl(h: &mut dyn ServerHost, p: PlayerRef, glyph: u8, bonus_seed: Option<u64>) {
    let Some(mut data) = read(h, p) else { return };
    if glyph >= 26 || learned(&data, glyph) {
        return;
    }
    remember(&mut data, glyph);
    let mut discovered = vec![glyph];
    if let Some(seed) = bonus_seed {
        let unknown: Vec<_> = (0..26).filter(|&g| !learned(&data, g)).collect();
        if !unknown.is_empty() {
            let bonus = unknown[seed as usize % unknown.len()];
            remember(&mut data, bonus);
            discovered.push(bonus);
        }
    }
    if !save(h, p, &data) {
        msg(h, p, "Could not save rune knowledge. Try again.");
        return;
    }
    for &glyph in &discovered {
        crate::loremaster::tracking::learned(h, p, glyph);
    }
    let _ = feedback(h, p, mod_json::json!({"learned_glyphs":discovered}));
    sync(h, p, false);
}
pub fn log(
    h: &mut dyn ServerHost,
    p: PlayerRef,
    from: Place,
    to: Place,
    glyph: Option<u8>,
) -> bool {
    let Some(mut d) = read(h, p) else {
        return false;
    };
    d.entered |= to.dimension == crate::LEVEL;
    d.trips.insert(0, Trip { from, to, glyph, death: None, time: wall_time() });
    d.trips.truncate(5);
    if !save(h, p, &d) {
        return false;
    }
    sync(h, p, false);
    true
}
pub(crate) fn log_unknown_portal(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    from: Place,
    outside: Place,
    glyph: Option<u8>,
) -> Option<PortalGrave> {
    let mut data = read(host, player)?;
    let grave = PortalGrave { outside, until: world_ticks(host)? + 60 * 20 };
    data.portal_grave = Some(grave.clone());
    data.trips.insert(0, Trip { from, to: Place::unknown(), glyph, death: None, time: wall_time() });
    data.trips.truncate(5);
    if !save(host, player, &data) { return None; }
    sync(host, player, false);
    Some(grave)
}

pub fn log_death(
    h: &mut dyn ServerHost,
    player: PlayerRef,
    mut from: Place,
    mut to: Place,
    grave: Option<GraveWaypoint>,
    unknown_portal: bool,
) {
    let Some(mut data) = read(h, player) else { return };
    let token = grave.as_ref().map(|waypoint| waypoint.token.clone()).unwrap_or_default();
    if unknown_portal {
        if let Some(waypoint) = &grave {
            from = waypoint.at.clone();
        }
        to = Place::unknown();
    }
    data.portal_grave = None;
    if grave.is_some() { data.grave_waypoint = grave; }
    data.trips.insert(0, Trip { from, to, glyph: None, death: Some(token), time: wall_time() });
    data.trips.truncate(5);
    if save(h, player, &data) { sync(h, player, false); }
}

pub fn remove_death_trip(h: &mut dyn ServerHost, player: PlayerRef, token: &str) {
    let Some(mut data) = read(h, player) else { return };
    let previous = data.trips.len();
    data.trips.retain(|trip| trip.death.as_deref() != Some(token));
    let clear = data.grave_waypoint.as_ref().is_some_and(|waypoint| waypoint.token == token);
    if clear { data.grave_waypoint = None; }
    if (clear || previous != data.trips.len()) && save(h, player, &data) { sync(h, player, false); }
}

pub fn count(h:&dyn Host,p:PlayerRef,id:&str)->u32{
 if let Some(slots)=p.inventory_slots(h){slots.iter().filter(|(_,s)|s.item().id(h).owned_id()==id).map(|(_,s)|s.count()).sum()}else{
 p.inventory_slots(h).unwrap_or_default().iter().filter(|(_, s)|s.item().id(h).owned_id()==id).map(|(_,s)|s.count()).sum()
 }
}
pub fn consume(h: &mut dyn ServerHost, p: PlayerRef, id: &str, n: u32) -> bool {
    if p.game_mode(h) == Some(GameMode::Creative) {
        return true;
    }
    if count(h, p, id) < n {
        return false;
    }
    let mut left = n;
    for (slot, s) in p.inventory_slots(h).unwrap_or_default() {
        if left == 0 {
            break;
        }
        if s.item().id(h).owned_id() != id {
            continue;
        }
        let take = left.min(s.count());
        let remain = s.clone().shrink(take);
        if p.set_inventory_slot(h, slot, remain).is_err() {
            return false;
        }
        left -= take;
    }
    left == 0
}
pub fn give(h: &mut dyn ServerHost, p: PlayerRef, id: &str, n: u32) -> bool {
    let Some(key) = Identifier::parse(id).ok().and_then(|id| h.item_key(&id)) else {
        return false;
    };
    let Some(s) = ItemStack::new(key, n) else {
        return false;
    };
    p.give_stack(h, s).is_ok()
}
pub fn finish_recall(h: &mut dyn ServerHost, player: PlayerRef, from: Place, to: Place) {
    let Some(mut data) = read(h, player) else { return };
    let now = h.level("minecraft:overworld").and_then(|l| l.game_time(h)).unwrap_or(0);
    data.return_ready = now + 9600;
    data.trips.insert(0, Trip { from, to, glyph: None, death: None, time: wall_time() });
    data.trips.truncate(5);
    if save(h, player, &data) {
        sync(h, player, false);
        player.set_item_cooldown(h, "strangely_charming:return_ruby", 9600);
    }
}

pub fn tp(h: &mut dyn ServerHost, p: PlayerRef, to: &Place) -> bool {
    if !valid_dim(&to.dimension) || to.pos[0].abs() > 29_999_984 || to.pos[2].abs() > 29_999_984 {
        return false;
    }
    let Some(name) = p.name(h).map(str::to_owned) else { return false };
    if !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
        return false;
    }
    h.commands().run_command(&format!(
        "execute in {} run tp {name} {} {} {}",
        to.dimension,
        to.pos[0] as f64 + 0.5,
        to.pos[1],
        to.pos[2] as f64 + 0.5
    ))
}
pub fn valid_dim(id: &str) -> bool {
    matches!(
        id,
        "minecraft:overworld" | "minecraft:the_nether" | "minecraft:the_end" | crate::LEVEL
    )
}
pub const RUBY: &str = "strangely_charming:return_ruby";
pub const RUBY_CHARGE: u32 = 40;
pub const RUBY_RELEASE_LIMIT: u32 = 50;

struct RubyUse;

#[mod_api::sunrise_part]
impl ItemPart for RubyUse {
    fn release_using(&self, side: HostSide<'_>, event: &mut ReleaseUsingEvent<'_>) {
        let HostSide::Server(host) = side else { return; };
        let Some(player) = host.players().acting_player() else { return; };
        let ticks = 72_000i32.saturating_sub(event.time_left).max(0) as u32;
        release_ruby(host, player, ticks);
    }

    fn use_duration(&self, _: &dyn Host, event: &mut UseDurationEvent<'_>) {
        event.duration = 72_000;
    }
    fn use_animation(&self, _: &dyn Host, event: &mut UseAnimationEvent<'_>) {
        *event.animation = UseAnimation::Bow;
    }
}

pub fn register_ruby(r: &mut dyn Registrar) {
    let key = r.item_key(RUBY);
    r.item_part(key, RubyUse);
}

fn release_ruby(h: &mut dyn ServerHost, p: PlayerRef, ticks: u32) {
    if !crate::config::game().return_ruby || !(RUBY_CHARGE..=RUBY_RELEASE_LIMIT).contains(&ticks) {
        return;
    }
    let Some(d) = read(h, p) else { return; };
    let now = h.level("minecraft:overworld").and_then(|l| l.game_time(h)).unwrap_or(0);
    if now < d.return_ready {
        msg(h, p, &format!("Return Ruby recharges in {} seconds.", (d.return_ready - now + 19) / 20));
        return;
    }
    let Some(to) = d.trips.first().map(|t| crate::gateway::return_landing(h, &t.from)) else {
        msg(h, p, "You have no previous journey to return to.");
        return;
    };
    if !crate::gateway::recall(h, p, to) {
        msg(h, p, "Wait for the current journey to finish.");
    }
}

pub fn use_gem(h: &mut dyn ServerHost, p: PlayerRef, id: &str, hand: Hand, stack: &ItemStack) -> bool {
    match id {
        "strangely_charming:enlightenment_emerald" => {
            if !crate::config::game().enlightenment_emerald {
                return true;
            }
            let Some(mut d) = read(h, p) else { return true };
            if d.recipes {
                return true;
            }
            let Some(name) = p.name(h).map(str::to_owned) else { return true };
            let slot = match hand {
                Hand::Main => p.selected_slot(h).map(|slot| slot as u32),
                Hand::Off => Some(40),
            };
            let Some(slot) = slot else { return true };
            let creative = p.game_mode(h) == Some(GameMode::Creative);
            crate::quiet_unlock::arm();
            d.recipes = true;
            let applied: Result<(), TransactionError<()>> = h.transaction(|h, _| {
                if !creative {
                    p.set_inventory_slot(h, slot, stack.clone().shrink(1)).map_err(|_| ())?;
                }
                if !h.commands().run_command(&format!("recipe give {name} *")) {
                    return Err(());
                }
                save(h, p, &d).then_some(()).ok_or(())
            });
            if applied.is_ok() {
                sync(h, p, false);
                p.play_sound(h, "minecraft:entity.player.levelup", SoundSource::Players, 1.0, 1.0);
                msg(h, p, "All recipes unlocked.");
            } else {
                msg(h, p, "Could not unlock recipes. Your emerald was kept.");
            }
            true
        }
        "strangely_charming:crystallized_slime" => {
            if !crate::config::game().crystallized_slime {
                return true;
            }
            let (Some(l), Some([x, _, z])) = (p.level(h), p.entity().block_position(h)) else {
                return true;
            };
            // Vanilla Java slime RNG, including its signed wrapping seed arithmetic.
            if l.dimension_id() == "minecraft:overworld"
                && l.chunk_ref(h, [x.div_euclid(16), z.div_euclid(16)])
                    .and_then(|c| c.is_slime_chunk(h))
                    == Some(true)
            {
                p.entity()
                    .play_sound(h, "minecraft:entity.slime.jump", 1., 1.);
                msg(h, p, "this area feels slimy...");
                crate::loremaster::event(h, p, "slime", 1);
            }
            true
        }
        _ => false,
    }
}
pub fn glyph(id: &str) -> Option<u8> {
    if !(id.starts_with("strangely_charming:runestone_")
        || id.starts_with("strangely_charming:runic_capstone_")
        || id.starts_with("strangely_charming:inscribed_")
        || id.starts_with("strangely_charming:runic_amethyst_"))
    {
        return None;
    }
    id.rsplit('_')
        .next()?
        .parse::<u8>()
        .ok()
        .filter(|g| *g < 26)
}
fn channel() -> PayloadId {
    PayloadId("strangely_charming:research".into())
}
#[derive(Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub struct Snapshot {
    pub here: Option<Place>,
    pub options: crate::config::Gameplay,
    pub data: Research,
    pub open: bool,
    #[serde(default)]
    pub journal_tour: bool,
    #[serde(default)]
    pub capstone_attempted: bool,
    pub restoring: bool,
    pub inscribing: Option<u8>,
    pub offered: Option<String>,
    #[serde(default)]
    pub offer_nonce: Option<String>,
    #[serde(default)]
    pub offered_active: bool,
}
pub fn sync(h: &mut dyn ServerHost, p: PlayerRef, open: bool) {
    send_snapshot(h, p, open, false);
}

pub fn open_journal(h: &mut dyn ServerHost, p: PlayerRef) {
    send_snapshot(h, p, true, true);
}

fn send_snapshot(h: &mut dyn ServerHost, p: PlayerRef, open: bool, offer_tour: bool) {
    if let Some(mut data) = read(h, p) {
        data.portal_grave = None;
        if let Ok(b) = mod_json::to_vec(&Snapshot {
            here: place(h, p),
            options: crate::config::game(),
            offered_active: crate::loremaster::viewing_active(p.uuid(), data.quest.as_ref()),
            journal_tour: offer_tour && !data.journal_tour_seen,
            capstone_attempted: crate::onboarding::attempted(h, p),
            data,
            open,
            restoring: crate::restoration::waiting(p.uuid()),
            inscribing: crate::inscription::selected(p.uuid()),
            offered: crate::loremaster::offered(p.uuid()),
            offer_nonce: crate::loremaster::offered_nonce(p.uuid()),
        }) {
            let result = p.send_payload(h, &channel(), PayloadBytes(b));
            let _ = result;
        }
    }
}
struct ServerReceiver;
impl IPayloadHandler for ServerReceiver {
    fn handle(
        &self,
        b: PayloadBytes,
        c: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if b.0.len() > 8192 {
            return Ok(());
        }
        let p = c
            .player()
            .map_err(|e| PayloadHandleError::Failed(format!("{e:?}")))?;
        let h = c
            .server_host()
            .map_err(|e| PayloadHandleError::Failed(format!("{e:?}")))?;
        let Ok(request) = mod_json::from_slice::<Request>(&b.0) else {
            return Ok(());
        };
        match request {
            Request::PortableCrafting => { crate::legacy_tools::craft(h, p); return Ok(()); }
            Request::TidyInventory => { crate::legacy_tools::tidy(h, p); return Ok(()); }
            _ => {},
        }
        // Connection-derived identity; no player, position or knowledge is trusted from UI.
        let has_journal = count(h, p, "strangely_charming:strangely_charming_journal") > 0;
        if !has_journal
            && !matches!(
                request,
                Request::CommitBuild{..}|Request::CancelBuild|Request::Import|Request::Close|Request::Restore { .. }
                    | Request::FinishJournalTour
                    | Request::CancelInscribe
                    | Request::Accept { .. }
                    | Request::Reject { .. }
                    | Request::AbandonQuest { .. }
                    | Request::CancelNavigation
                    | Request::Inspect { .. }
                    | Request::LabelCapstone { .. }
            )
        {
            return Ok(());
        }
        let Some(mut d) = read(h, p) else {
            return Ok(());
        };
        match request {
            Request::Close | Request::PortableCrafting | Request::TidyInventory => {},
            Request::FinishJournalTour => {
                if !d.journal_tour_seen {
                    d.journal_tour_seen = true;
                    if save(h, p, &d) { sync(h, p, false); }
                }
            },
            Request::CompleteJournalTutorial => {
                let already_finished = d.journal_tutorial_complete;
                d.journal_tour_seen = true;
                d.journal_tutorial_complete = true;
                if already_finished || save(h, p, &d) {
                    crate::onboarding::tutorial_finished(h, p);
                    sync(h, p, false);
                }
            },
            Request::CancelBuild=>crate::frame_builder::cancel(p.uuid()),
            Request::CommitBuild{base,axis,reverse}=>crate::frame_builder::commit(h,p,base,axis,reverse),
            Request::SetInk { color } => { if let Some(at)=d.locations.last_mut(){at.color=color|0xff000000;}save(h,p,&d);sync(h,p,false); },
            Request::EditPlace {index,name,color} => {if index<d.locations.len()&&!name.is_empty()&&name.chars().count()<=48&&!name.chars().any(char::is_control){d.locations[index].name=name;d.locations[index].color=color|0xff000000;save(h,p,&d);sync(h,p,false);}},
            Request::Navigate { index } => {
                if let Some(at) = d.locations.get(index) { crate::loremaster::tracking::navigate(h, p, at); }
            },
            Request::CreativeTeleport { index } => {
                if p.game_mode(h) == Some(GameMode::Creative)
                    && let Some(at) = d.locations.get(index)
                    && valid_dim(&at.dimension)
                {
                    let [x, y, z] = at.pos;
                    let command = format!("execute in {} run tp @s {:.1} {} {:.1}",
                        at.dimension, f64::from(x) + 0.5, y, f64::from(z) + 0.5);
                    let _ = p.entity().run_command(h, &command, PermissionLevel::Gamemasters, true);
                }
            }
            Request::CancelNavigation => crate::loremaster::tracking::cancel_navigation(h, p),
            Request::AbandonQuest { serial } => crate::loremaster::abandon(h, p, serial),
            Request::Copy {index,medium} => {if let Some(at)=d.locations.get(index){crate::journal_store::copy(h,p,at,&medium);}},
            Request::Import => crate::journal_store::import(h,p),
            Request::Build {at} => crate::frame_builder::select(h,p,at,false),
            Request::BuildGrand => crate::frame_builder::select_grand(h, p),
            Request::Diagram {at} => crate::frame_builder::diagram(h,p,at),
            Request::LabelCapstone { caption } => crate::capstone_label::save(h, p, caption),
            Request::Inspect { pos } => {
                if let Some(hint) = crate::rune_hud::inspect(h, p, pos) {
                    if let Ok(b) = mod_json::to_vec(&mod_json::json!({"hint":hint})) {
                        let _ = p.send_payload(h, &channel(), PayloadBytes(b));
                    }
                }
            }
            Request::Reject { nonce } => crate::loremaster::discard_offer(h, p, nonce.as_deref()),
            Request::CancelInscribe => {
                crate::inscription::cancel(p.uuid());
                sync(h, p, false);
            }
            Request::Restore { yes } => crate::restoration::confirm(h, p, yes),
            Request::Refresh => sync(h, p, false),
            Request::Rename { glyph, name } => {
                if learned(&d, glyph)
                    && !name.is_empty()
                    && name.chars().count() <= 32
                    && !name.chars().any(char::is_control)
                {
                    d.names[glyph as usize] = name;
                    save(h, p, &d);
                    sync(h, p, false);
                }
            }
            Request::Record { name, color, photograph } => {
                if d.locations.len() < 30 && !name.is_empty() && name.chars().count() <= 48
                    && !name.chars().any(char::is_control)
                {
                    if let Some(mut at) = place(h, p) {
                        if !d
                            .locations
                            .iter()
                            .any(|v| v.pos == at.pos && v.dimension == at.dimension)
                        {
                            at.name = name;
                            if let Some(color) = color {
                                at.color = color | 0xff000000;
                            }
                            at.id=crate::journal_store::new_id(p,d.next_serial);
                            d.next_serial=d.next_serial.saturating_add(1);
                            d.locations.push(at.clone());
                            if save(h, p, &d) {
                                crate::loremaster::tracking::recorded(h, p, &at);
                                sync(h, p, false);
                                if let Some(nonce) = photograph
                                    && let Ok(bytes) = mod_json::to_vec(&mod_json::json!({
                                        "recorded_location": { "nonce": nonce, "id": at.id },
                                    }))
                                {
                                    let _ = p.send_payload(h, &channel(), PayloadBytes(bytes));
                                }
                            }
                        }
                    }
                }
            }
            Request::Delete { index } => {
                if index < d.locations.len() {
                    d.locations.remove(index);
                    save(h, p, &d);
                    sync(h, p, false);
                }
            }
            Request::Notes { index, notes } => {
                if index < d.locations.len() && notes.chars().count() <= 1024 {
                    d.locations[index].notes = notes;
                    save(h, p, &d);
                    sync(h, p, false);
                }
            }
            Request::Inscribe { glyph } => {
                if crate::config::game().rune_chisel && learned(&d, glyph) {
                    if count(h, p, "strangely_charming:rune_chisel") > 0 {
                        crate::inscription::select(h, p, glyph);
                    } else {
                        msg(h, p, crate::inscription::NEED_CHISEL);
                    }
                }
            }
            Request::Accept { kind, nonce } => crate::loremaster::accept(h, p, &kind, &nonce),
        }
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", crate = "mod_serde")]
pub enum Request {
    PortableCrafting,
    TidyInventory,
    Close,
    FinishJournalTour,
    CompleteJournalTutorial,
    CancelBuild,
    CommitBuild{base:[i32;3],axis:usize,reverse:bool},
    SetInk{color:u32},
    EditPlace{index:usize,name:String,color:u32},
    Copy{index:usize,medium:String},
    Import,
    Build{at:Place},
    BuildGrand,
    Diagram{at:Place},
    Inspect { pos: [i32; 3] },
    LabelCapstone { caption: crate::capstone_label::Caption },
    Reject { nonce: Option<String> },
    AbandonQuest { serial: u64 },
    Navigate { index: usize },
    CreativeTeleport { index: usize },
    CancelNavigation,
    CancelInscribe,
    Restore { yes: bool },
    Refresh,
    Rename { glyph: u8, name: String },
    Record {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        photograph: Option<u64>,
    },
    Delete { index: usize },
    Notes { index: usize, notes: String },
    Inscribe { glyph: u8 },
    Accept { kind: String, nonce: String },
}
// Journal packets use single-field feedback envelopes or a research snapshot.
#[derive(Deserialize)]
#[serde(crate = "mod_serde", rename_all = "snake_case")]
enum ClientFeedback {
    RecordedLocation { nonce: u64, id: String },
    EditCapstone(crate::capstone_label::Caption),
    CapstoneCaption(crate::capstone_label::Caption),
    LearnedGlyphs(Vec<u8>),
    RuneArrival(String),
    Notice(String),
    FrameErrors(crate::frame_builder::FrameErrors),
    Frame(Option<crate::frame_builder::Plan>),
    OpenResearch(mod_serde::de::IgnoredAny),
    Import(mod_serde::de::IgnoredAny),
    Portals(Vec<crate::portal_visuals::Window>),
    Hint(crate::rune_hud::Hint),
}

impl ClientFeedback {
    fn apply(self) {
        match self {
            Self::RecordedLocation { nonce, id } => crate::journal_photo::confirmed(nonce, &id),
            Self::EditCapstone(caption) => crate::capstone_label::receive(caption),
            Self::CapstoneCaption(caption) => crate::rune_hud::update_caption(caption),
            Self::LearnedGlyphs(glyphs) => crate::journal_feedback::learned(glyphs),
            Self::RuneArrival(message) => crate::journal_feedback::arrived(message),
            Self::Notice(message) => crate::status_text::receive(message),
            Self::FrameErrors(errors) => crate::frame_builder::receive_errors(errors),
            Self::Frame(plan) => crate::frame_builder::receive(plan),
            Self::OpenResearch(_) => crate::journal::open_research(),
            Self::Import(_) => crate::journal::import_prompt(),
            Self::Portals(windows) => crate::portal_visuals::receive(windows),
            Self::Hint(hint) => crate::rune_hud::receive(hint),
        }
    }
}

struct ClientReceiver;
impl IPayloadHandler for ClientReceiver {
    fn handle(
        &self,
        b: PayloadBytes,
        c: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        if b.0.len() > 262144 {
            return Ok(());
        }
        if let Ok(feedback) = mod_json::from_slice::<ClientFeedback>(&b.0) {
            feedback.apply();
            return Ok(());
        }
        let Ok(v) = mod_json::from_slice::<Snapshot>(&b.0) else {
            return Ok(());
        };
        crate::config::receive(v.options);
        crate::rune_hud::sync_attempt(v.capstone_attempted);
        crate::rune_hud::invalidate();
        crate::journal::receive(v);
        let _ = c;
        Ok(())
    }
}
#[cfg(test)]
#[test]
fn journal_feedback_decodes_the_existing_wire_format() {
    let caption = r#"{"dimension":"minecraft:overworld","pos":[1,2,3],"glyph":5,"text":"Home"}"#;
    let plan = r#"{"at":{},"base":[1,2,3],"axis":0,"reverse":false,"diagram":true}"#;
    let hint = r#"{"cells":[],"dimension":"minecraft:overworld","glyph":null,"known":false,"title":"Unknown","biome":"plains","to":null}"#;
    let packets = [
        r#"{"recorded_location":{"nonce":42,"id":"0123456789abcdef"}}"#.to_owned(),
        format!(r#"{{"edit_capstone":{caption}}}"#),
        format!(r#"{{"capstone_caption":{caption}}}"#),
        r#"{"learned_glyphs":[3,7]}"#.to_owned(),
        r#"{"rune_arrival":"The wind feels strange here."}"#.to_owned(),
        r#"{"notice":"Portal blocked."}"#.to_owned(),
        r#"{"frame_errors":{"dimension":"minecraft:overworld","positions":[[1,2,3]]}}"#.to_owned(),
        format!(r#"{{"frame":{plan}}}"#),
        r#"{"frame":null}"#.to_owned(),
        r#"{"open_research":true}"#.to_owned(),
        r#"{"import":true}"#.to_owned(),
        r#"{"portals":[]}"#.to_owned(),
        format!(r#"{{"hint":{hint}}}"#),
    ];
    for packet in packets {
        assert!(mod_json::from_str::<ClientFeedback>(&packet).is_ok(), "{packet}");
    }
    assert!(matches!(
        mod_json::from_str::<ClientFeedback>(r#"{"frame":null}"#),
        Ok(ClientFeedback::Frame(None))
    ));
    assert!(mod_json::from_str::<ClientFeedback>(r#"{"notice":{"message":"wrong type"}}"#).is_err());
}

pub fn register(r: &mut dyn Registrar) {
    r.payload_handlers().registrar("1").play_bidirectional(
        channel(),
        Arc::new(ServerReceiver),
        Some(Arc::new(ClientReceiver)),
    );
}
pub fn request(h: &mut dyn ClientHost, r: Request) {
    if let Ok(b) = mod_json::to_vec(&r) {
        let _ = h.send_payload_to_server(&channel(), PayloadBytes(b));
    }
}
// A dropped whole emerald stack converts once; count, owner and pickup delay survive.

static OUTSIDE_OUTERLANDS: std::sync::Mutex<std::collections::BTreeMap<u128, Place>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

pub fn enforce_outerlands_entry(h: &mut dyn ServerHost) {
    for player in h.players().server_players() {
        if !matches!(player.game_mode(h), Some(GameMode::Adventure | GameMode::Survival)) {
            continue;
        }
        let Some(location) = place(h, player) else { continue };
        if location.dimension != crate::LEVEL {
            if valid_dim(&location.dimension) {
                OUTSIDE_OUTERLANDS.lock().unwrap().insert(player.uuid(), location);
            }
            continue;
        }
        if read(h, player).is_some_and(|research| research.known == ALL)
            || crate::gateway::return_is_pending(player.uuid())
        {
            continue;
        }
        let saved = OUTSIDE_OUTERLANDS.lock().unwrap().get(&player.uuid()).cloned();
        let target = saved.or_else(|| {
            let spawn = h.level("minecraft:overworld")?.respawn_data(h)?;
            let pos = spawn.position.pos();
            Some(Place {
                dimension: "minecraft:overworld".into(),
                pos: [pos.x, pos.y, pos.z],
                ..Default::default()
            })
        });
        if let Some(target) = target {
            let target = crate::gateway::return_landing(h, &target);
            if crate::gateway::recall(h, player, target) {
                msg(h, player, "I don't have the required runic research to enter the Outerlands yet.");
            }
        }
    }
}

use crate::dev_compat::{OwnedResourceId as _, OwnedInventory as _};

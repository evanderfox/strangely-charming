//! Keep a collected grave on disk until a later session proves that the player save kept the gear.
//!
//! The world and each player save separately, so a crash can restore either one without the other.
//! A `.claimed` note next to the grave says who took the gear. After the world reopens, the receipt
//! in that player's data shows which side was saved.
use super::*;

#[derive(Clone, Deserialize, Serialize)]
#[serde(crate = "mod_serde")]
struct Claim {
    claimant: String,
    dimension: String,
    pos: [i32; 3],
    token: String,
    block: String,
}

thread_local! {
    /// Claims left by earlier sessions. Claims made in this session wait for the next one.
    static UNSETTLED: RefCell<BTreeMap<PathBuf, Claim>> = const { RefCell::new(BTreeMap::new()) };
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    /// Both sides were saved. The grave is finished.
    Forget,
    /// The gear was saved, but the old tombstone came back.
    ClearStone,
    /// Neither side was saved. The grave is as it was before the claim.
    Reopen,
    /// The tombstone's removal was saved, but the gear was not.
    RestoreStone,
}

fn step(received: bool, standing: bool) -> Step {
    match (received, standing) {
        (true, false) => Step::Forget,
        (true, true) => Step::ClearStone,
        (false, true) => Step::Reopen,
        (false, false) => Step::RestoreStone,
    }
}

fn note(path: &Path) -> PathBuf {
    path.with_extension("claimed")
}

pub(super) fn reset() {
    UNSETTLED.with_borrow_mut(BTreeMap::clear);
}

pub fn load(host: &dyn ServerHost) {
    let Some(root) = host.world_dir().map(|root| root.join("strangely_charming/sunrise-graves")) else { return };
    let mut found = BTreeMap::new();
    for folder in std::fs::read_dir(root).into_iter().flatten().flatten() {
        for entry in std::fs::read_dir(folder.path()).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|kind| kind != "claimed") { continue; }
            if let Some(claim) = std::fs::read(&path).ok()
                .and_then(|bytes| mod_json::from_slice::<Claim>(&bytes).ok())
            {
                found.insert(path.with_extension("json"), claim);
            }
        }
    }
    UNSETTLED.with_borrow_mut(|unsettled| *unsettled = found);
}

pub(super) fn begin(host: &dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3], path: &Path, token: &str) -> bool {
    let Some(block) = level.block(host, pos) else { return false };
    save(&note(path), &Claim {
        claimant: format!("{:032x}", player.uuid()),
        dimension: level.dimension_id().to_owned(),
        pos,
        token: token.to_owned(),
        block: block.id(host).owned_id(),
    }).is_ok()
}

pub(super) fn cancel(path: &Path) {
    let _ = std::fs::remove_file(note(path));
}

pub(super) fn receipts(host: &dyn ServerHost, player: PlayerRef) -> Compound {
    let root = player.persistent_data(host);
    match root
        .and_then(|root| match root.get(&"PlayerPersisted".into()) {
            Some(Tag::Compound(data)) => data.get(&RECEIPTS.into()),
            _ => None,
        })
        .or_else(|| root.and_then(|root| root.get(&RECEIPTS.into())))
    {
        Some(Tag::Compound(claims)) => claims.clone(),
        _ => Compound::default(),
    }
}

/// Returns false while the claimant is offline or the grave's chunk is not loaded.
fn settle_one(host: &mut dyn ServerHost, path: &Path, claim: &Claim) -> bool {
    let Some(player) = u128::from_str_radix(&claim.claimant, 16).ok().and_then(|uuid| host.player(uuid)) else {
        return false;
    };
    let Some(level) = host.level(&claim.dimension).filter(|level| level.is_loaded(host, claim.pos)) else {
        return false;
    };
    let received = receipts(host, player).contains_key(&claim.token.as_str().into());
    match step(received, marker(host, level, claim.pos)) {
        Step::Forget => {
            let _ = std::fs::remove_file(path);
            cancel(path);
            true
        }
        // The files stay for one more session, in case this change is lost to another crash.
        Step::ClearStone => clear_marker(host, level, claim.pos).is_ok(),
        Step::Reopen => {
            cancel(path);
            true
        }
        Step::RestoreStone => restore(host, level, path, claim),
    }
}

fn restore(host: &mut dyn ServerHost, level: LevelRef, path: &Path, claim: &Claim) -> bool {
    if !path.exists() {
        cancel(path);
        return true;
    }
    let vacant = level.block(host, claim.pos).is_some_and(|block| matches!(
        block.id(host).owned_id().as_str(),
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    ));
    if vacant {
        return write_grave_block(host, level, claim.pos, &claim.block, true);
    }
    // Something else stands there now, so the grave moves to the nearest safe place.
    let Some(pos) = site(host, level, claim.pos) else { return false };
    let Some(target) = file(host, level, pos) else { return false };
    let moved = Claim { pos, ..claim.clone() };
    if std::fs::copy(path, &target).is_err() || save(&note(&target), &moved).is_err()
        || !write_grave_block(host, level, pos, &claim.block, true)
    {
        let _ = std::fs::remove_file(&target);
        cancel(&target);
        return false;
    }
    let _ = std::fs::remove_file(path);
    cancel(path);
    true
}

pub fn settle(host: &mut dyn ServerHost) {
    let unsettled = UNSETTLED.take();
    if unsettled.is_empty() { return; }
    let waiting = unsettled.into_iter().filter(|(path, claim)| !settle_one(host, path, claim)).collect();
    UNSETTLED.set(waiting);
}

/// Settle this grave before anyone uses it. False means that its claimant must return first.
pub(super) fn ready(host: &mut dyn ServerHost, path: &Path) -> bool {
    let Some(claim) = UNSETTLED.with_borrow(|unsettled| unsettled.get(path).cloned()) else { return true };
    if !settle_one(host, path, &claim) { return false; }
    UNSETTLED.with_borrow_mut(|unsettled| unsettled.remove(path));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_never_loses_or_copies_gear() {
        assert_eq!(step(false, true), Step::Reopen);
        assert_eq!(step(false, false), Step::RestoreStone);
        assert_eq!(step(true, true), Step::ClearStone);
        assert_eq!(step(true, false), Step::Forget);
    }

    #[test]
    fn an_interrupted_write_does_not_block_the_next_one() {
        let folder = std::env::temp_dir().join(format!("sc-grave-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("1_-2_3.json");
        std::fs::write(path.with_extension("pending"), b"{\"owner\":").unwrap();
        let claim = Claim { claimant: "1".into(), dimension: "minecraft:overworld".into(), pos: [1, -2, 3], token: "g1".into(), block: MODELS[0].into() };
        save(&note(&path), &claim).unwrap();
        save(&note(&path), &claim).unwrap();
        assert_eq!(note(&path), folder.join("1_-2_3.claimed"));
        let read: Claim = mod_json::from_slice(&std::fs::read(note(&path)).unwrap()).unwrap();
        assert_eq!((read.pos, read.token.as_str()), ([1, -2, 3], "g1"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}

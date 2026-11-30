//! Player milestones backed by Sunrise's vanilla advancement state.
use mod_api::{BlockKey, Identifier, PlayerRef, ServerHost};
use std::sync::Mutex;

const ATTEMPT: &str = "strangely_charming:discovery/capstone_attempt";
struct CapstoneBreak {
    player: u128,
    dimension: String,
    pos: [i32; 3],
    block: BlockKey,
}

static CAPSTONE_BREAKS: Mutex<Vec<CapstoneBreak>> = Mutex::new(Vec::new());
#[derive(Clone, Copy)]
pub enum CapstoneArrival {
    Destination,
    Misdirection,
}

fn completed(h: &dyn ServerHost, player: PlayerRef, id: &str) -> Option<bool> {
    player.advancement_progress(h, &Identifier::parse(id).ok()?).map(|progress| progress.done)
}

fn award(h: &mut dyn ServerHost, player: PlayerRef, id: &str) -> bool {
    let Ok(id) = Identifier::parse(id) else { return false };
    player.award_advancement(h, &id, None).unwrap_or(false)
}

pub fn attempted(h: &dyn ServerHost, player: PlayerRef) -> bool {
    completed(h, player, ATTEMPT).unwrap_or(false)
}

pub fn attempt(h: &mut dyn ServerHost, player: PlayerRef) {
    if award(h, player, ATTEMPT) {
        crate::progression::sync(h, player, false);
    }
}

pub fn mishap(h: &mut dyn ServerHost, player: PlayerRef) {
    award(h, player, "strangely_charming:discovery/capstone_mishap");
}

pub fn arrived(h: &mut dyn ServerHost, player: PlayerRef, outcome: CapstoneArrival) {
    match outcome {
        CapstoneArrival::Destination => {
            award(h, player, "strangely_charming:discovery/capstone_travel");
        }
        CapstoneArrival::Misdirection => mishap(h, player),
    }
}

pub fn milestone(h: &mut dyn ServerHost, player: PlayerRef, name: &str) {
    award(h, player, &format!("strangely_charming:discovery/{name}"));
}

pub fn capstone_break(h: &dyn ServerHost, player: PlayerRef, pos: [i32; 3], block: BlockKey) {
    if let Some(level) = player.level(h) {
        CAPSTONE_BREAKS.lock().unwrap().push(CapstoneBreak {
            player: player.uuid(),
            dimension: level.dimension_id().to_owned(),
            pos,
            block,
        });
    }
}

pub fn confirm_breaks(h: &mut dyn ServerHost) {
    let breaks = std::mem::take(&mut *CAPSTONE_BREAKS.lock().unwrap());
    for pending in breaks {
        if let Some(player) = h.player(pending.player)
            && let Some(level) = h.level(&pending.dimension)
            && level.block(h, pending.pos).is_some_and(|block| block != pending.block)
        {
            milestone(h, player, "vandal");
        }
    }
}

pub fn tutorial_finished(h: &mut dyn ServerHost, player: PlayerRef) {
    const TUTORIAL: &str = "strangely_charming:discovery/journal_tutorial";
    if completed(h, player, TUTORIAL) == Some(true) {
        return;
    }
    // The console's vanilla grant targets this server-resolved player, including on LAN.
    let [a, b, c, d] = [96, 64, 32, 0].map(|shift| (player.uuid() >> shift) as i32);
    h.commands().run_command(&format!(
        "advancement grant @a[nbt={{UUID:[I;{a},{b},{c},{d}]}}] only {TUTORIAL} milestone"
    ));
}

pub fn reset() {
    CAPSTONE_BREAKS.lock().unwrap().clear();
}

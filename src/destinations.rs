//! A discovered natural rune keeps its destination across config changes and restarts.
//! This is a binding ledger; the small, disposable HUD cache lives in rune_hud.
use crate::progression::Place;
use mod_api::ServerHost;
use mod_serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{LazyLock, Mutex},
};
#[derive(Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
struct Ledger {
    version: u32,
    bindings: BTreeMap<String, Place>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    labels: BTreeMap<String, String>,
}
impl Default for Ledger {
    fn default() -> Self {
        Self {
            version: 1,
            bindings: BTreeMap::new(),
            labels: BTreeMap::new(),
        }
    }
}
#[derive(Default)]
struct State {
    root: Option<PathBuf>,
    ledger: Ledger,
    failed: bool,
}
static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));
pub fn reset() {
    *STATE.lock().unwrap() = State::default();
}
fn load(h: &dyn ServerHost, s: &mut State) -> Option<PathBuf> {
    let root = h.world_dir()?;
    let path = root.join("strangely_charming/rune_destinations.json");
    if s.root.as_ref() != Some(&root) {
        *s = State {
            root: Some(root),
            ..Default::default()
        };
        match fs::read(&path) {
            Ok(b) => match mod_json::from_slice::<Ledger>(&b) {
                Ok(v) if v.version == 1 => s.ledger = v,
                _ => {
                    s.failed = true;
                    eprintln!(
                        "SC: unreadable rune destination ledger; preserving {}",
                        path.display()
                    );
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                s.failed = true;
                eprintln!("SC: could not read rune destination ledger: {e}");
            }
        }
    }
    (!s.failed).then_some(path)
}
fn key(dim: &str, at: [i32; 3], glyph: u8) -> String {
    format!("{dim}/{},{},{}/{glyph}", at[0], at[1], at[2])
}

pub fn existing(h: &dyn ServerHost, dim: &str, at: [i32; 3], glyph: u8) -> Option<Place> {
    let mut state = STATE.lock().unwrap();
    load(h, &mut state)?;
    state.ledger.bindings.get(&key(dim, at, glyph)).cloned()
}

pub fn label(h: &dyn ServerHost, dim: &str, at: [i32; 3], glyph: u8) -> Option<String> {
    let mut state = STATE.lock().unwrap();
    load(h, &mut state)?;
    state.ledger.labels.get(&key(dim, at, glyph)).cloned()
}

pub fn set_label(h: &dyn ServerHost, dim: &str, at: [i32; 3], glyph: u8, text: &str) -> bool {
    let mut state = STATE.lock().unwrap();
    let Some(path) = load(h, &mut state) else { return false };
    let key = key(dim, at, glyph);
    if state.ledger.labels.get(&key).map(String::as_str).unwrap_or_default() == text {
        return true;
    }
    let previous = if text.is_empty() {
        state.ledger.labels.remove(&key)
    } else {
        state.ledger.labels.insert(key.clone(), text.to_owned())
    };
    if let Err(error) = persist(&path, &state.ledger) {
        state.ledger.labels.remove(&key);
        if let Some(previous) = previous {
            state.ledger.labels.insert(key, previous);
        }
        eprintln!("SC: could not save capstone label: {error}");
        return false;
    }
    true
}

fn persist(path: &std::path::Path, ledger: &Ledger) -> std::io::Result<()> {
    use std::io::Write;
    fs::create_dir_all(path.parent().unwrap())?;
    let temp = path.with_extension("tmp");
    let mut file = fs::File::create(&temp)?;
    file.write_all(&mod_json::to_vec(ledger)?)?;
    file.sync_all()?;
    fs::rename(temp, path)
}

pub fn bind(
    h: &dyn ServerHost,
    dim: &str,
    at: [i32; 3],
    glyph: u8,
    compute: impl FnOnce() -> Option<Place>,
) -> Option<Place> {
    let mut s = STATE.lock().unwrap();
    let path = load(h, &mut s)?;
    let key = key(dim, at, glyph);
    if let Some(v) = s.ledger.bindings.get(&key) {
        return Some(v.clone());
    }
    let to = compute()?;
    s.ledger.bindings.insert(key.clone(), to.clone());
    if let Err(e) = persist(&path, &s.ledger) {
        s.ledger.bindings.remove(&key);
        eprintln!("SC: could not save rune destination: {e}");
        return None;
    }
    Some(to)
}

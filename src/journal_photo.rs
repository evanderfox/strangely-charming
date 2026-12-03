//! Local Gazetteer photographs. Only the save request and its location ID cross the network.
use mod_api::{ClientHost, DrawContext, GuiBlitRegion, Identifier, ScreenshotImage};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        LazyLock, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};

pub const MAX_SIDE: u32 = 512;
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(8);
const RETRY_MISSING: Duration = Duration::from_secs(2);
const PREFIX: &str = ":strangely_charming-gazetteer-";
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

static NEXT: AtomicU64 = AtomicU64::new(1);
static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));
static SCREENSHOTS: OnceLock<PathBuf> = OnceLock::new();
static TEXTURE: LazyLock<Identifier> = LazyLock::new(|| {
    Identifier::parse("strangely_charming:gazetteer_photo").expect("valid texture ID")
});

#[derive(Default)]
struct State {
    captures: BTreeMap<u64, Capture>,
    armed: bool,
    requested: Option<String>,
    reading: Option<(String, Receiver<Option<ScreenshotImage>>)>,
    shown: Option<(String, [i32; 2])>,
    missing: Option<(String, Instant)>,
}

struct Capture {
    started: Instant,
    queued: bool,
    image: Option<ScreenshotImage>,
    id: Option<String>,
}

fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn request() -> Option<u64> {
    let mut state = STATE.lock().unwrap();
    state.expire();
    // Bound the number of awaiting GPU frames and server acknowledgements.
    if state.captures.len() >= 4 {
        return None;
    }
    let nonce = NEXT.fetch_add(1, Ordering::Relaxed);
    state.captures.insert(
        nonce,
        Capture {
            started: Instant::now(),
            queued: false,
            image: None,
            id: None,
        },
    );
    Some(nonce)
}

impl State {
    fn expire(&mut self) {
        self.captures
            .retain(|_, capture| capture.started.elapsed() < CAPTURE_TIMEOUT);
    }
}

pub fn set_screenshot_root(root: impl FnOnce() -> PathBuf) {
    SCREENSHOTS.get_or_init(root);
}

pub fn marker_nonce(path: &Path) -> Option<u64> {
    path.to_str()?.strip_prefix(PREFIX)?.parse().ok()
}

pub fn arm(existing: Option<&Path>, available: bool) -> Option<PathBuf> {
    let mut state = STATE.lock().unwrap();
    state.expire();
    state.armed = existing.and_then(marker_nonce).is_some();
    if existing.is_some() || !available {
        return None;
    }
    let (&nonce, capture) = state
        .captures
        .iter_mut()
        .find(|(_, capture)| !capture.queued)?;
    capture.queued = true;
    state.armed = true;
    Some(PathBuf::from(format!("{PREFIX}{nonce}")))
}

pub fn capturing_frame() -> bool {
    STATE.lock().unwrap().armed
}

pub fn after_frame() {
    STATE.lock().unwrap().armed = false;
}

pub fn captured(nonce: u64, image: ScreenshotImage) {
    let mut state = STATE.lock().unwrap();
    state.expire();
    if let Some(capture) = state.captures.get_mut(&nonce) {
        capture.image = Some(image);
        let _ = commit(&mut state, nonce);
    }
}

pub fn confirmed(nonce: u64, id: &str) {
    let _ = confirm(nonce, id);
}

fn confirm(nonce: u64, id: &str) -> Option<std::thread::JoinHandle<()>> {
    if !valid_id(id) {
        return None;
    }
    let mut state = STATE.lock().unwrap();
    state.expire();
    state.captures.get_mut(&nonce)?.id = Some(id.to_owned());
    commit(&mut state, nonce)
}

fn commit(state: &mut State, nonce: u64) -> Option<std::thread::JoinHandle<()>> {
    if let Some(capture) = state.captures.get(&nonce)
        && capture.image.is_some()
        && capture.id.is_some()
    {
        let Capture {
            image: Some(image),
            id: Some(id),
            ..
        } = state.captures.remove(&nonce).unwrap()
        else {
            unreachable!()
        };
        let root = SCREENSHOTS.get()?.clone();
        return std::thread::Builder::new()
            .name("gazetteer-photo-save".into())
            .spawn(move || {
                if save(&root, &id, nonce, image).is_some() {
                    STATE.lock().unwrap().missing = None;
                }
            })
            .ok();
    }
    None
}

fn photo_path(root: &Path, id: &str, create: bool) -> Option<PathBuf> {
    if !valid_id(id) {
        return None;
    }
    let directory = root.join("strangely_charming");
    for path in [root, &directory] {
        if create {
            match fs::create_dir(path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return None,
            }
        }
        // symlink_metadata leaves symlinks as symlinks, including those to directories.
        if !fs::symlink_metadata(path).ok()?.is_dir() {
            return None;
        }
    }
    Some(directory.join(format!("{id}.png")))
}

fn save(root: &Path, id: &str, nonce: u64, image: ScreenshotImage) -> Option<()> {
    let destination = photo_path(root, id, true)?;
    let temporary = destination.with_extension(format!("{}.{}.tmp", std::process::id(), nonce));
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .ok()?;
    let result = (|| {
        if image.width != image.height || image.width == 0 || image.width > MAX_SIDE {
            return None;
        }
        let mut output = BufWriter::new(file);
        let mut encoder = png::Encoder::new(&mut output, image.width, image.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&image.rgba).ok()?;
        writer.finish().ok()?;
        output.flush().ok()?;
        drop(output);
        // The server supplies the destination ID. Publish the finished PNG
        // only if the filename is still unused, including on a concurrent save.
        fs::hard_link(&temporary, destination).ok()
    })();
    let _ = fs::remove_file(temporary);
    result
}

fn read(root: &Path, id: &str) -> Option<ScreenshotImage> {
    let path = photo_path(root, id, false)?;
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let mut decoder = png::Decoder::new(BufReader::new(File::open(path).ok()?));
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    decoder.set_limits(png::Limits {
        bytes: 4 * 1024 * 1024,
    });
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    if info.width > MAX_SIDE || info.height > MAX_SIDE {
        return None;
    }
    let mut decoded = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut decoded).ok()?;
    decoded.truncate(frame.buffer_size());
    let rgba = match frame.color_type {
        png::ColorType::Rgba => decoded,
        png::ColorType::Rgb => decoded
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => decoded
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => decoded.into_iter().flat_map(|v| [v, v, v, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some(ScreenshotImage::new(frame.width, frame.height, rgba))
}

pub fn reset(h: &mut dyn ClientHost) {
    let mut state = STATE.lock().unwrap();
    if state.shown.is_some() {
        let _ = h.release_dynamic_texture(&TEXTURE);
    }
    *state = State::default();
}

pub fn tick(h: &mut dyn ClientHost) {
    let mut state = STATE.lock().unwrap();
    if let Some((_, reader)) = &state.reading {
        match reader.try_recv() {
            Err(TryRecvError::Empty) => return,
            result => {
                let (id, _) = state.reading.take().unwrap();
                if state.requested.as_ref() == Some(&id) {
                    if let Some(image) = result.ok().flatten() {
                        let uploaded = h
                            .update_dynamic_texture(
                                &TEXTURE,
                                image.width,
                                image.height,
                                &image.rgba,
                            )
                            .or_else(|_| {
                                h.create_dynamic_texture(
                                    &TEXTURE,
                                    image.width,
                                    image.height,
                                    &image.rgba,
                                )
                            });
                        if uploaded.is_ok() {
                            state.shown = Some((id, [image.width as i32, image.height as i32]));
                            return;
                        }
                    }
                    state.missing = Some((id, Instant::now()));
                }
            }
        }
    }
    let Some(id) = state.requested.as_ref() else {
        return;
    };
    if state.shown.as_ref().is_some_and(|(key, _)| key == id)
        || state
            .missing
            .as_ref()
            .is_some_and(|(key, at)| key == id && at.elapsed() < RETRY_MISSING)
    {
        return;
    }
    let Some(root) = SCREENSHOTS.get().cloned() else {
        return;
    };
    let (send, receive) = mpsc::channel();
    let id = id.clone();
    let loading = id.clone();
    if std::thread::Builder::new()
        .name("gazetteer-photo-read".into())
        .spawn(move || {
            let _ = send.send(read(&root, &loading));
        })
        .is_ok()
    {
        state.reading = Some((id, receive));
    }
}

pub fn draw(draw: &mut dyn DrawContext, id: &str, rect: [f32; 4]) -> bool {
    if !valid_id(id) {
        return false;
    }
    let mut state = STATE.lock().unwrap();
    if state.requested.as_deref() != Some(id) {
        state.requested = Some(id.to_owned());
    }
    let Some((key, [width, height])) = &state.shown else {
        return false;
    };
    if key != id {
        return false;
    }
    // Fill the Polaroid's 96 by 74 window with a centered crop at native aspect.
    let cropped_width = (*height * 96 / 74).clamp(1, *width);
    let cropped_height = (*width * 74 / 96).clamp(1, *height);
    let region = GuiBlitRegion::new(
        [
            (*width - cropped_width) as f32 / 2.,
            (*height - cropped_height) as f32 / 2.,
        ],
        [cropped_width, cropped_height],
        [*width, *height],
    );
    if draw
        .draw_gui(&mut |canvas| canvas.texture(&TEXTURE, rect, region, 0xffffffff))
        .is_err()
    {
        state.shown = None;
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acknowledgement_keeps_an_existing_photo() {
        struct Scratch(PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let scratch = Scratch(
            std::env::temp_dir().join(format!("sc-photo-test-{}-{stamp}", std::process::id())),
        );
        fs::create_dir(&scratch.0).unwrap();
        set_screenshot_root(|| scratch.0.clone());
        let first = "1".repeat(32);
        let second = "2".repeat(32);
        let blue = [0, 0, 255, 255];
        let green = [0, 255, 0, 255];
        let red = [255, 0, 0, 255];

        let acknowledge = |id: &str, rgba: [u8; 4]| {
            let nonce = request().unwrap();
            captured(nonce, ScreenshotImage::new(1, 1, rgba.to_vec()));
            confirm(nonce, id).unwrap().join().unwrap();
        };

        acknowledge(&first, blue);
        let original = photo_path(&scratch.0, &first, false).unwrap();
        let original_bytes = fs::read(&original).unwrap();
        acknowledge(&first, red);
        assert_eq!(fs::read(&original).unwrap(), original_bytes);
        assert_eq!(read(&scratch.0, &first).unwrap().rgba, blue);

        acknowledge(&second, green);
        assert_eq!(read(&scratch.0, &second).unwrap().rgba, green);
        assert_eq!(fs::read_dir(original.parent().unwrap()).unwrap().count(), 2);
    }
}

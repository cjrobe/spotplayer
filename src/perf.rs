//! Measurements and screenshots for the control channel (`--control`): the perf script records
//! every frame between `perf_start` and `perf_stop`, and `screenshot` saves a frame exactly as it
//! was rasterized. The shell reports each frame here (`frame_done`, `take_shot`); the app marks
//! when it handled a control command (`control_handled`).

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

#[derive(Default)]
pub struct Log {
    /// Per frame, in ms: [total, ui, tessellate, raster, present].
    pub frames: Vec<[f32; 5]>,
    /// Per control command: from its arrival on the socket to the end of the frame that handled
    /// it (painted and presented), in ms. The input-to-paint latency of scripted input.
    pub input_ms: Vec<f32>,
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);
/// When the last control command arrived. Scripted input stands in for a click or a key, so the
/// shell paces frames for it the way it does for real input (full rate, not the idle cap).
static CONTROL_AT: Mutex<Option<Instant>> = Mutex::new(None);

pub fn control_arrived() {
    *CONTROL_AT.lock().unwrap() = Some(Instant::now());
    CONTROL_PENDING.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// A control command arrived and no frame has been asked for it yet.
static CONTROL_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether a control command is waiting for its frame (and clears it). The shell paints for it
/// at once, as it does for the window's own input events, instead of at the next frame-limit
/// slot: otherwise a command arriving just after a paint (a click's release right after its
/// press) waits up to one slot (7 ms at 144 fps) that a real click never waits.
pub fn take_control_pending() -> bool {
    CONTROL_PENDING.swap(false, std::sync::atomic::Ordering::Relaxed)
}

pub fn control_recent(window: std::time::Duration) -> bool {
    CONTROL_AT.lock().unwrap().is_some_and(|t| t.elapsed() < window)
}
/// Arrival time of the control commands handled in the frame being built.
static HANDLED: Mutex<Vec<Instant>> = Mutex::new(Vec::new());
static SHOT: Mutex<Option<PathBuf>> = Mutex::new(None);
/// Scripted pointer and wheel events, added to the next frame's input exactly where the window's
/// own events go (cross-platform, and they reach egui the same way a real mouse does).
static INPUT: Mutex<Vec<egui::Event>> = Mutex::new(Vec::new());

pub fn inject(events: impl IntoIterator<Item = egui::Event>) {
    INPUT.lock().unwrap().extend(events);
}

/// The shell adds these to the frame's raw input.
pub fn take_input() -> Vec<egui::Event> {
    std::mem::take(&mut *INPUT.lock().unwrap())
}

pub fn start() {
    *LOG.lock().unwrap() = Some(Log::default());
}

pub fn stop() -> Option<Log> {
    LOG.lock().unwrap().take()
}

pub fn control_handled(arrived: Instant) {
    HANDLED.lock().unwrap().push(arrived);
}

/// Called by the shell once a frame is presented.
pub fn frame_done(times: [f32; 5]) {
    let handled: Vec<Instant> = std::mem::take(&mut *HANDLED.lock().unwrap());
    if let Some(log) = LOG.lock().unwrap().as_mut() {
        log.frames.push(times);
        log.input_ms.extend(handled.iter().map(|t| t.elapsed().as_secs_f32() * 1000.0));
    }
}

pub fn request_shot(path: PathBuf) {
    *SHOT.lock().unwrap() = Some(path);
}

/// The shell asks before presenting; a pending screenshot takes this frame.
pub fn take_shot() -> Option<PathBuf> {
    SHOT.lock().unwrap().take()
}

/// Encodes the frame (softbuffer's 0x00RRGGBB pixels) on its own thread, so the frame isn't held
/// up. Written to a temporary name and renamed, so a reader never sees half a file.
pub fn save_shot(path: PathBuf, pixels: Vec<u32>, width: u32, height: u32) {
    let _ = std::thread::Builder::new().name("spotplayer-shot".into()).spawn(move || {
        let mut rgb = Vec::with_capacity(pixels.len() * 3);
        for p in &pixels {
            rgb.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
        }
        let tmp = path.with_extension("tmp.png");
        let saved = image::RgbImage::from_raw(width, height, rgb)
            .ok_or_else(|| "size mismatch".to_string())
            .and_then(|img| img.save(&tmp).map_err(|e| e.to_string()))
            .and_then(|()| std::fs::rename(&tmp, &path).map_err(|e| e.to_string()));
        if let Err(e) = saved {
            log::warn!("[perf] screenshot {}: {e}", path.display());
        }
    });
}

#[cfg(test)]
mod tests {
    /// A control command asks for one immediate frame: the flag is taken once.
    #[test]
    fn control_command_asks_for_one_frame() {
        super::control_arrived();
        assert!(super::take_control_pending());
        assert!(!super::take_control_pending());
    }
}

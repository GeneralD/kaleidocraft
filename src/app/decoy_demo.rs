//! `KALEIDOCRAFT_DECOY_DEMO=idle|set|playing` (with `--screenshot`): a few real clips of the sample
//! portrait in a folder of their own, so that the Decoy tab can be photographed; with `set` one of
//! them is set as the Decoy, and with `playing` it is sent. The person's own clips are never touched.

use super::{App, stand_in};
use crate::decoy::store::{Clip, Store};
use crate::decoy::{FPS, SEGMENT, evened};
use crate::recorder::Recorder;
use eframe::egui;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// How long ago, in hours, each demo clip was recorded, and whether it has a star.
const CLIPS: [(f64, bool); 3] = [(30.0, true), (5.0, false), (0.2, false)];

/// A folder of its own for each demo, so that two at once do not meet.
fn demo_dir() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    std::env::temp_dir().join(format!("kaleidocraft-decoy-demo-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)))
}

/// A clip of the sample portrait whose brightness sways, recorded the way the app records.
fn record_demo(store: &mut Store, at: u64, starred: bool) -> Result<(), String> {
    let (width, height, portrait) = stand_in::large();
    let id = store.new_id(at);
    let recorder = Recorder::start_at(store.video(&id), *width, *height, FPS, false, Some(SEGMENT as u32))?;
    let mut taken = 0;
    for step in 0..45u8 {
        let sway = (step % 15).min(15 - step % 15);
        let moved: Vec<u8> = portrait.iter().map(|v| v.saturating_add(sway * 2)).collect();
        taken += u64::from(recorder.push(&moved, *width, *height));
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    let path = recorder.finish()?;
    let bytes = std::fs::metadata(&path).map(|m| m.len()).map_err(|e| e.to_string())?;
    let thumb = image::RgbImage::from_raw(*width as u32, *height as u32, portrait.clone());
    let clip = Clip { id, recorded_at: at, frames: taken, width: evened(*width), height: evened(*height), bytes, starred };
    store.add(clip, thumb, 10, None).map(drop)
}

/// How far the demo goes.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Demo {
    Idle,
    Set,
    Playing,
}

impl Demo {
    pub(super) fn named(word: &str) -> Option<Demo> {
        match word {
            "idle" => Some(Demo::Idle),
            "set" => Some(Demo::Set),
            "playing" => Some(Demo::Playing),
            _ => None,
        }
    }
}

impl App {
    /// Fill a store of its own with demo clips; then set the newest, or send it.
    pub(super) fn decoy_demo(&mut self, demo: Demo) {
        let dir = self.decoy.scratch.clone().unwrap_or_else(demo_dir);
        // A fresh start: an earlier run may have left clips.
        std::fs::remove_dir_all(&dir).ok();
        // The folder goes with the app, however the run ends (a failed assertion included).
        self.decoy.scratch = Some(dir.clone());
        self.decoy.store = Store::open(dir);
        let now = super::capture::unix_seconds();
        for (hours, starred) in CLIPS {
            if let Err(e) = record_demo(&mut self.decoy.store, now.saturating_sub((hours * 3600.0) as u64), starred) {
                return eprintln!("decoy demo: {e}");
            }
        }
        let Some(id) = self.decoy.store.clips().first().map(|c| c.id.clone()) else {
            return;
        };
        match demo {
            Demo::Idle => {}
            Demo::Set => self.decoy.set_armed(&id),
            Demo::Playing => self.start_playing(&egui::Context::default(), &id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Demo;
    use crate::recorder::ffmpeg_path;

    #[test]
    fn the_demo_fills_the_store_and_plays_the_newest() {
        if ffmpeg_path().is_none() {
            return;
        }
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.decoy_demo(Demo::Playing);
        let clips = app.decoy.store.clips();
        assert_eq!(clips.len(), 3);
        assert_eq!(clips.iter().filter(|c| c.starred).count(), 1);
        assert!(clips.iter().all(|c| c.frames >= 30 && c.bytes > 0));
        assert!(app.decoy_playing(), "the newest is sent");
    }
}

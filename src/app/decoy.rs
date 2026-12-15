//! Decoy in the window: recording a clip, sending one to the virtual camera in place of the live
//! picture, and the fade back to live. The tab that shows it all is in `decoy_tab`.

use super::capture::unix_seconds;
use super::delete::{Doomed, confirmed};
use super::toasts::{Action, Toast};
use super::{App, Tab};
use crate::camera::Frame;
use crate::decoy::player::{Info, Player, State};
use crate::decoy::segments::Video;
use crate::decoy::store::{self, Clip, Store};
use crate::decoy::{FPS, Pacer, PlayMode, SEGMENT, blend, evened};
use crate::recorder::{Recorder, ffmpeg_path};
use crate::vcam;
use eframe::egui;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// How long the live picture takes to fade back in when the clip ends or is stopped.
const FADE: Duration = Duration::from_millis(500);

/// A finished recording, or why there is none.
type Saved = Result<(Clip, Option<image::RgbImage>), String>;

struct Recording {
    recorder: Recorder,
    pacer: Pacer,
    began: Instant,
    /// When it began, as the clip's date.
    at: u64,
    id: String,
    width: usize,
    height: usize,
    /// How many pictures the writer took.
    taken: u64,
    thumb: Option<image::RgbImage>,
}

struct Playing {
    id: String,
    player: Player,
}

struct Fade {
    from: Frame,
    began: Instant,
}

pub(super) struct Decoy {
    pub(super) store: Store,
    recording: Option<Recording>,
    playing: Option<Playing>,
    fade: Option<Fade>,
    /// The picture of the clip sent last, which the fade starts from.
    last_sent: Option<Frame>,
    /// The clip played last, for the start in one stroke.
    last_played: Option<String>,
    saved: (Sender<Saved>, Receiver<Saved>),
    /// The small pictures on the cards, by clip.
    pub(super) textures: HashMap<String, Option<egui::TextureHandle>>,
    /// What the menu-bar item was last told.
    menu_told: Option<bool>,
    /// The virtual camera was opened again once while a clip played.
    reconnected: bool,
}

impl Decoy {
    pub(super) fn open() -> Self {
        Decoy {
            store: Store::open(store::default_dir()),
            recording: None,
            playing: None,
            fade: None,
            last_sent: None,
            last_played: None,
            saved: channel(),
            textures: HashMap::new(),
            menu_told: None,
            reconnected: false,
        }
    }

    pub(super) fn playing_id(&self) -> Option<&str> {
        self.playing.as_ref().map(|p| p.id.as_str())
    }

    /// Whole seconds a recording has run, if one runs.
    pub(super) fn recording_seconds(&self) -> Option<u64> {
        self.recording.as_ref().map(|r| r.began.elapsed().as_secs())
    }

    /// The clip a start in one stroke plays: the one played last, else the newest with a star,
    /// else the newest.
    pub(super) fn default_clip(&self) -> Option<&Clip> {
        let clips = self.store.clips();
        self.last_played
            .as_deref()
            .and_then(|id| self.store.clip(id))
            .or_else(|| clips.iter().find(|c| c.starred))
            .or(clips.first())
    }

    /// The live picture is gone, so a fade back to it has nothing to fade to.
    pub(super) fn cancel_fade(&mut self) {
        self.fade = None;
    }

    /// What the virtual camera is sent for the live picture `live`: nothing while a clip plays (the
    /// clip's own pictures are sent as they come), and the fade from the clip to live after it.
    pub(super) fn picture_to_send<'a>(&mut self, live: &'a Frame) -> Option<Cow<'a, [u8]>> {
        if self.playing.is_some() {
            return None;
        }
        let Some(fade) = &self.fade else {
            return Some(Cow::Borrowed(&live.rgb));
        };
        let progress = fade.began.elapsed().as_secs_f32() / FADE.as_secs_f32();
        if progress >= 1.0 {
            self.fade = None;
            return Some(Cow::Borrowed(&live.rgb));
        }
        Some(Cow::Owned(blend(&fade.from.rgb, &live.rgb, progress)))
    }
}

impl App {
    pub(super) fn decoy_playing(&self) -> bool {
        self.decoy.playing.is_some()
    }

    /// A camera picture for the clip being recorded, as many times as real time asks for.
    pub(super) fn feed_decoy_recording(&mut self, frame: &Frame) {
        let Some(rec) = &mut self.decoy.recording else {
            return;
        };
        let copies = rec.pacer.due(rec.began.elapsed());
        rec.taken += (0..copies)
            .map(|_| u64::from(rec.recorder.push(&frame.rgb, frame.width, frame.height)))
            .sum::<u64>();
    }

    pub(super) fn toggle_decoy_recording(&mut self) {
        if self.decoy.recording.is_some() {
            self.finish_decoy_recording();
            self.say("Saving the Decoy clip...");
            return;
        }
        let Some(frame) = self.full.as_ref() else {
            self.say("Start the camera first");
            return;
        };
        if ffmpeg_path().is_none() {
            self.show(
                Toast::error("Recording a Decoy clip needs ffmpeg, which was not found.")
                    .with(Action::Copy("brew install ffmpeg")),
            );
            return;
        }
        let (width, height) = (frame.width, frame.height);
        let thumb = image::RgbImage::from_raw(width as u32, height as u32, frame.rgb.clone());
        let id = self.decoy.store.new_id(unix_seconds());
        // Not mirrored: the clip is what the others see, and they do not see a mirror.
        match Recorder::start_at(
            self.decoy.store.video(&id),
            width,
            height,
            FPS,
            false,
            Some(SEGMENT as u32),
        ) {
            Ok(recorder) => {
                let (width, height) = (evened(width), evened(height));
                self.decoy.recording = Some(Recording {
                    recorder,
                    pacer: Pacer::new(),
                    began: Instant::now(),
                    at: unix_seconds(),
                    id,
                    width,
                    height,
                    taken: 0,
                    thumb,
                });
                self.say("Recording a Decoy clip...");
            }
            Err(e) => self.say_error(e),
        }
    }

    /// Close the clip's file (ffmpeg needs a moment, so that happens off the window thread).
    pub(super) fn finish_decoy_recording(&mut self) {
        let Some(rec) = self.decoy.recording.take() else {
            return;
        };
        let tx = self.decoy.saved.0.clone();
        std::thread::spawn(move || {
            let Recording {
                recorder,
                at,
                id,
                width,
                height,
                taken,
                thumb,
                ..
            } = rec;
            let saved = recorder.finish().and_then(|path| {
                if taken < u64::from(FPS) {
                    std::fs::remove_file(&path).map_err(|e| e.to_string())?;
                    return Err(
                        "That clip was shorter than a second, so it was not kept.".to_string()
                    );
                }
                let bytes = std::fs::metadata(&path)
                    .map(|m| m.len())
                    .map_err(|e| e.to_string())?;
                Ok((
                    Clip {
                        id,
                        recorded_at: at,
                        frames: taken,
                        width,
                        height,
                        bytes,
                        starred: false,
                    },
                    thumb,
                ))
            });
            if tx.send(saved).is_err() {
                eprintln!("decoy clip finished after the window closed");
            }
        });
    }

    fn keep_saved_clip(&mut self, saved: Saved) {
        let (clip, thumb) = match saved {
            Ok(done) => done,
            Err(why) => return self.say_error(why),
        };
        let playing = self.decoy.playing_id().map(str::to_string);
        match self
            .decoy
            .store
            .add(clip, thumb, self.settings.decoy_keep, playing.as_deref())
        {
            Ok(gone) => {
                gone.iter()
                    .for_each(|id| drop(self.decoy.textures.remove(id)));
                self.say("Decoy clip saved");
            }
            Err(e) => self.say_error(e),
        }
    }

    /// Each pass of the window: take in clips that were finished, send the pictures of the clip
    /// that plays, and answer how it is going.
    pub(super) fn pump_decoy(&mut self) {
        while let Ok(saved) = self.decoy.saved.1.try_recv() {
            self.keep_saved_clip(saved);
        }
        let Some(playing) = &self.decoy.playing else {
            return;
        };
        // The state first: the last picture may arrive in between, and is then sent next time.
        let (state, picture) = (playing.player.state(), playing.player.take());
        if let Some(frame) = picture {
            if let Some(v) = &self.vcam {
                v.push(&frame.rgb, frame.width, frame.height);
            }
            self.decoy.last_sent = Some(frame);
        }
        if !self.keep_virtual_camera() {
            return;
        }
        match state {
            State::Playing => {}
            State::Ended => self.stop_decoy(),
            State::Failed(why) => {
                self.stop_decoy();
                self.say_error(format!("Decoy stopped: {why}"));
            }
        }
    }

    /// Whether the virtual camera still takes pictures. One that was lost is opened again once; when
    /// that does not help the decoy stops, because the badge must not say "sending" to nobody.
    fn keep_virtual_camera(&mut self) -> bool {
        let lost = self.vcam.as_ref().is_none_or(|v| v.state().is_closed());
        if !lost {
            return true;
        }
        match std::mem::replace(&mut self.decoy.reconnected, true) {
            false => {
                self.connect_virtual_camera(&egui::Context::default());
                true
            }
            true => {
                self.stop_decoy();
                self.say_error("Decoy stopped: the virtual camera is gone. Is OBS still installed?");
                false
            }
        }
    }

    /// Send the clip `id` to the virtual camera, in place of the camera.
    pub(super) fn play_decoy(&mut self, ctx: &egui::Context, id: &str) {
        let Some(clip) = self.decoy.store.clip(id).cloned().filter(|c| c.frames > 0) else {
            return;
        };
        let state = self.vcam.as_ref().map(vcam::VirtualCamera::state);
        if state == Some(vcam::State::Missing) {
            self.say("Decoy needs the virtual camera: install OBS Studio first.");
            return;
        }
        // Not only the camera's first picture may open it: a clip plays with the camera stopped too.
        if state.as_ref().is_none_or(vcam::State::is_closed) {
            self.connect_virtual_camera(ctx);
        }
        let source = Arc::new(Video {
            path: self.decoy.store.video(id),
            width: clip.width,
            height: clip.height,
            frames: clip.frames as usize,
        });
        let info = Info {
            width: clip.width,
            height: clip.height,
            frames: clip.frames as usize,
            fps: FPS,
        };
        let wake = ctx.clone();
        let player = Player::start(source, info, self.settings.decoy_mode, move || {
            wake.request_repaint()
        });
        // The earlier clip's thread may be busy with ffmpeg: it is let go of off the window thread.
        if let Some(old) = self.decoy.playing.take() {
            std::thread::spawn(move || drop(old));
        }
        self.decoy.reconnected = false;
        self.decoy.playing = Some(Playing {
            id: id.to_string(),
            player,
        });
        self.decoy.fade = None;
        self.decoy.last_sent = None;
        self.decoy.last_played = Some(id.to_string());
        self.say("Decoy is on: the others see the clip until you stop it");
    }

    /// Back to the live picture, which fades in; with no camera running the picture goes black.
    pub(super) fn stop_decoy(&mut self) {
        let Some(playing) = self.decoy.playing.take() else {
            return;
        };
        // Stopping it may wait for ffmpeg: not on the window thread.
        std::thread::spawn(move || drop(playing));
        match self.decoy.last_sent.take() {
            Some(from) if self.cam.is_some() && self.full.is_some() => {
                self.decoy.fade = Some(Fade {
                    from,
                    began: Instant::now(),
                })
            }
            _ => {
                if let Some(v) = &self.vcam {
                    v.blank();
                }
            }
        }
    }

    /// Start the clip played last (or the best one), or stop the one that plays.
    pub(super) fn toggle_decoy(&mut self, ctx: &egui::Context) {
        if self.decoy_playing() {
            self.stop_decoy();
            return;
        }
        let Some(id) = self.decoy.default_clip().map(|c| c.id.clone()) else {
            self.page = super::Page::Main;
            self.tab = Tab::Decoy;
            self.say("Record a Decoy clip first");
            return;
        };
        self.play_decoy(ctx, &id);
    }

    pub(super) fn set_decoy_mode(&mut self, mode: PlayMode) {
        self.settings.decoy_mode = mode;
        if let Some(playing) = &self.decoy.playing {
            playing.player.set_mode(mode);
        }
        self.unsaved = true;
    }

    pub(super) fn star_clip(&mut self, id: &str) {
        if let Err(e) = self.decoy.store.toggle_star(id) {
            self.say_error(e);
        }
    }

    /// The cross on a clip's card: the first click asks, the second deletes it (and stops it first,
    /// if it is the one that plays).
    pub(super) fn delete_clip(&mut self, id: &str) {
        if !confirmed(&mut self.delete_asked, Doomed::Clip(id.to_string())) {
            self.delete_asked_at = Instant::now();
            return;
        }
        if self.decoy.playing_id() == Some(id) {
            self.stop_decoy();
        }
        self.decoy.textures.remove(id);
        if let Err(e) = self.decoy.store.delete(id) {
            self.say_error(e);
        }
    }

    /// Tell the menu-bar item whether a clip plays, when that has changed.
    pub(super) fn tell_menu_bar(&mut self) {
        let playing = self.decoy_playing();
        if self.decoy.menu_told.replace(playing) != Some(playing) {
            crate::menu_bar::decoy_playing(playing);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::CameraHandle;
    use crate::vcam::{Picture, VirtualCamera};
    use std::sync::Mutex;

    fn picture(width: usize, height: usize, level: u8) -> Frame {
        Frame { width, height, rgb: vec![level; width * height * 3] }
    }

    /// A window whose clips are in a folder of its own, so that tests do not share them.
    fn app_in(name: &str) -> App {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        let dir = std::env::temp_dir().join(format!("kaleido-decoy-app-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        app.decoy.store = Store::open(dir);
        app
    }

    /// Put a clip in the store whose video is only a stand-in file.
    fn stock(app: &mut App, id: &str, at: u64, starred: bool) -> Result<(), String> {
        std::fs::create_dir_all(app.decoy.store.video(id).parent().unwrap_or(std::path::Path::new("."))).map_err(|e| e.to_string())?;
        std::fs::write(app.decoy.store.video(id), b"video").map_err(|e| e.to_string())?;
        let clip = Clip { id: id.into(), recorded_at: at, frames: 90, width: 2, height: 2, bytes: 5, starred };
        app.decoy.store.add(clip, None, 100, None).map(drop)
    }

    /// Remove the folder the clips of `app` are in.
    fn forget_folder(app: &App) {
        std::fs::remove_dir_all(app.decoy.store.video("x").parent().unwrap_or(std::path::Path::new("."))).ok();
    }

    fn said(app: &App, words: &str) -> bool {
        app.messages.texts().iter().any(|t| t.contains(words))
    }

    /// A virtual camera device that notes the size of every picture it is given.
    struct Noting(Arc<Mutex<Vec<(usize, usize)>>>);

    impl crate::vcam::Sink for Noting {
        fn send(&mut self, picture: &Picture) -> Result<bool, String> {
            self.0.lock().map_err(|e| e.to_string())?.push((picture.width, picture.height));
            Ok(true)
        }
    }

    fn live_vcam(sent: &Arc<Mutex<Vec<(usize, usize)>>>) -> VirtualCamera {
        let sink = Noting(sent.clone());
        let camera = VirtualCamera::start_with(|| {}, move || Ok(Some(sink)));
        let start = Instant::now();
        while camera.state() != vcam::State::Live && start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(5));
        }
        camera
    }

    fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(10), "waited for {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_lost_virtual_camera_is_opened_once_more_and_then_the_decoy_stops_saying_why() {
        if ffmpeg_path().is_none() {
            return;
        }
        let mut app = app_in("lost");
        app.decoy_demo(true);
        assert!(app.decoy_playing());
        // Whatever the connection is, make it a closed one, as when OBS quits.
        let closed = || VirtualCamera::start_with(|| {}, || -> Result<Option<Noting>, String> { Ok(None) });
        app.vcam = Some(closed());
        wait_for("the closed state", || app.vcam.as_ref().is_some_and(|v| v.state().is_closed()));
        app.pump_decoy();
        assert!(app.decoy_playing(), "the first loss is answered with a new connection");
        app.vcam = Some(closed());
        wait_for("the closed state again", || app.vcam.as_ref().is_some_and(|v| v.state().is_closed()));
        app.pump_decoy();
        assert!(!app.decoy_playing() && said(&app, "virtual camera is gone"), "{:?}", app.messages.texts());
        forget_folder(&app);
    }

    #[test]
    fn playing_another_clip_replaces_the_one_that_plays() {
        if ffmpeg_path().is_none() {
            return;
        }
        let mut app = app_in("switch");
        app.decoy_demo(false);
        let ids: Vec<String> = app.decoy.store.clips().iter().map(|c| c.id.clone()).collect();
        let ctx = egui::Context::default();
        app.play_decoy(&ctx, &ids[0]);
        app.play_decoy(&ctx, &ids[1]);
        assert_eq!(app.decoy.playing_id(), Some(ids[1].as_str()));
        forget_folder(&app);
    }

    #[test]
    fn the_clip_a_stroke_starts_is_the_last_played_then_the_starred_then_the_newest() -> Result<(), String> {
        let mut app = app_in("default");
        assert!(app.decoy.default_clip().is_none());
        stock(&mut app, "old", 1, false)?;
        stock(&mut app, "star", 2, true)?;
        stock(&mut app, "new", 3, false)?;
        assert_eq!(app.decoy.default_clip().map(|c| c.id.as_str()), Some("star"));
        app.decoy.last_played = Some("new".into());
        assert_eq!(app.decoy.default_clip().map(|c| c.id.as_str()), Some("new"));
        app.decoy.last_played = Some("gone".into());
        assert_eq!(app.decoy.default_clip().map(|c| c.id.as_str()), Some("star"), "a clip that is gone is not played");
        app.star_clip("star");
        assert_eq!(app.decoy.default_clip().map(|c| c.id.as_str()), Some("new"), "with no star, the newest");
        Ok(())
    }

    #[test]
    fn with_no_clip_the_stroke_leads_to_the_tab_and_says_why() {
        let mut app = app_in("none");
        app.toggle_decoy(&egui::Context::default());
        assert_eq!(app.tab, Tab::Decoy);
        assert!(said(&app, "Record a Decoy clip first"), "{:?}", app.messages.texts());
        assert!(!app.decoy_playing());
    }

    #[test]
    fn a_clip_that_cannot_be_sent_without_the_virtual_camera_says_so() -> Result<(), String> {
        let mut app = app_in("missing");
        stock(&mut app, "a", 1, false)?;
        app.vcam = Some(VirtualCamera::start_with(|| {}, || -> Result<Option<Noting>, String> { Ok(None) }));
        wait_for("the missing device to be noticed", || app.vcam.as_ref().is_some_and(|v| v.state() == vcam::State::Missing));
        app.play_decoy(&egui::Context::default(), "a");
        assert!(said(&app, "install OBS"), "{:?}", app.messages.texts());
        assert!(!app.decoy_playing());
        Ok(())
    }

    #[test]
    fn the_fade_goes_from_the_clip_to_live_and_then_ends() {
        let mut app = app_in("fade");
        let live = picture(2, 2, 200);
        assert!(matches!(app.decoy.picture_to_send(&live), Some(Cow::Borrowed(_))), "no clip, no fade: live as it is");
        app.decoy.fade = Some(Fade { from: picture(2, 2, 0), began: Instant::now() });
        match app.decoy.picture_to_send(&live) {
            Some(Cow::Owned(mixed)) => assert!(mixed.iter().all(|v| *v < 200), "still mostly the clip at first"),
            other => panic!("a fade mixes the pictures: {other:?}"),
        }
        app.decoy.fade = Some(Fade { from: picture(2, 2, 0), began: Instant::now() - FADE * 2 });
        assert!(matches!(app.decoy.picture_to_send(&live), Some(Cow::Borrowed(_))));
        assert!(app.decoy.fade.is_none(), "a finished fade is forgotten");
        app.decoy.playing = None;
    }

    #[test]
    fn a_star_and_the_two_click_delete_work_on_the_cards_files() -> Result<(), String> {
        let mut app = app_in("delete");
        stock(&mut app, "a", 1, false)?;
        app.star_clip("a");
        assert!(app.decoy.store.clip("a").is_some_and(|c| c.starred));
        app.delete_clip("a");
        assert!(app.decoy.store.clip("a").is_some(), "the first click only asks");
        assert_eq!(app.delete_asked, Some(Doomed::Clip("a".into())));
        app.delete_clip("a");
        assert!(app.decoy.store.clip("a").is_none() && !app.decoy.store.video("a").exists());
        Ok(())
    }

    #[test]
    fn the_mode_is_kept_for_the_next_start() {
        let mut app = app_in("mode");
        app.set_decoy_mode(PlayMode::Once);
        assert_eq!(app.settings.decoy_mode, PlayMode::Once);
        assert!(app.unsaved, "and it is written with the other settings");
    }

    #[test]
    fn recording_needs_a_picture_and_a_clip_under_a_second_is_not_kept() {
        let mut app = app_in("short");
        app.toggle_decoy_recording();
        assert!(said(&app, "Start the camera first"));
        if ffmpeg_path().is_none() {
            app.full = Some(picture(8, 8, 1));
            app.toggle_decoy_recording();
            assert!(said(&app, "ffmpeg"), "{:?}", app.messages.texts());
            return;
        }
        app.full = Some(picture(320, 240, 1));
        app.toggle_decoy_recording();
        assert!(app.decoy.recording_seconds().is_some());
        app.feed_decoy_recording(&picture(320, 240, 1));
        app.toggle_decoy_recording();
        wait_for("the short clip to be turned down", || {
            app.pump_decoy();
            said(&app, "shorter than a second")
        });
        assert!(app.decoy.store.clips().is_empty());
    }

    /// The whole way: record, keep, send to the virtual camera, stop, and the fade back to live.
    #[test]
    fn a_clip_is_recorded_kept_sent_to_the_virtual_camera_and_faded_back_to_live() {
        if ffmpeg_path().is_none() {
            return;
        }
        let ctx = egui::Context::default();
        let mut app = app_in("whole");
        app.full = Some(picture(320, 240, 100));
        app.toggle_decoy_recording();
        for step in 0..45u8 {
            app.feed_decoy_recording(&picture(320, 240, step.wrapping_mul(4)));
            std::thread::sleep(Duration::from_millis(35));
        }
        app.toggle_decoy_recording();
        wait_for("the clip to be kept", || {
            app.pump_decoy();
            !app.decoy.store.clips().is_empty()
        });
        let clip = app.decoy.store.clips()[0].clone();
        assert!(clip.frames >= 30 && clip.bytes > 0 && (clip.width, clip.height) == (320, 240), "{clip:?}");
        assert!(app.decoy.store.thumb(&clip.id).exists() && said(&app, "Decoy clip saved"));

        let sent = Arc::new(Mutex::new(vec![]));
        app.vcam = Some(live_vcam(&sent));
        app.cam = Some(CameraHandle::pretend());
        app.play_decoy(&ctx, &clip.id);
        assert_eq!(app.decoy.playing_id(), Some(clip.id.as_str()));
        wait_for("pictures of the clip to reach the virtual camera", || {
            app.pump_decoy();
            sent.lock().map(|s| s.iter().filter(|p| **p == (320, 240)).count() >= 5).unwrap_or(false)
        });
        // The camera stopping must not black out a clip that is playing.
        app.stop_camera();
        app.pump_decoy();
        std::thread::sleep(Duration::from_millis(100));
        assert!(sent.lock().map(|s| !s.contains(&(1, 1))).unwrap_or(false), "no black picture while the clip plays");

        app.cam = Some(CameraHandle::pretend());
        app.full = Some(picture(320, 240, 200));
        app.stop_decoy();
        assert!(!app.decoy_playing() && app.decoy.fade.is_some(), "stopping fades the live picture in");
        assert!(matches!(app.decoy.picture_to_send(&picture(320, 240, 200)), Some(Cow::Owned(_))));
    }

    #[test]
    fn stopping_a_clip_with_no_camera_blacks_the_picture_out_instead_of_freezing_it() {
        if ffmpeg_path().is_none() {
            return;
        }
        let mut app = app_in("black");
        let sent = Arc::new(Mutex::new(vec![]));
        app.vcam = Some(live_vcam(&sent));
        app.decoy_demo(true);
        assert!(app.decoy_playing());
        wait_for("a picture of the clip", || {
            app.pump_decoy();
            sent.lock().map(|s| s.iter().any(|p| p.0 > 1)).unwrap_or(false)
        });
        app.stop_decoy();
        wait_for("the black picture", || sent.lock().map(|s| s.contains(&(1, 1))).unwrap_or(false));
        assert!(app.decoy.fade.is_none());
        forget_folder(&app);
    }

    #[test]
    fn a_clip_that_stops_by_itself_says_why_and_deleting_the_playing_clip_stops_it() {
        if ffmpeg_path().is_none() {
            return;
        }
        let mut app = app_in("playing-delete");
        app.decoy_demo(false);
        let id = app.decoy.store.clips()[0].id.clone();
        let ctx = egui::Context::default();
        app.play_decoy(&ctx, &id);
        assert!(app.decoy_playing());
        app.delete_clip(&id);
        app.delete_clip(&id);
        assert!(!app.decoy_playing() && app.decoy.store.clip(&id).is_none());
        // A clip whose video vanished stops with the reason, not in silence.
        let other = app.decoy.store.clips()[0].id.clone();
        std::fs::remove_file(app.decoy.store.video(&other)).ok();
        app.play_decoy(&ctx, &other);
        wait_for("the failure to be said", || {
            app.pump_decoy();
            !app.decoy_playing()
        });
        assert!(said(&app, "Decoy stopped"), "{:?}", app.messages.texts());
        forget_folder(&app);
    }
}

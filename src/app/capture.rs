//! What happens to camera pictures: effects, filter, then recording, virtual camera and preview.

use super::fx::Stream;
use super::{Action, App, Toast, stand_in};
use crate::effects::Background;
use crate::{camera, filters, recorder, vcam};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub(super) fn unix_seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// `folder/stem.ext`, or `stem-2.ext` and so on while that name is taken: a second photo in the
/// same second must not replace the first.
fn unused_path(folder: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = folder.join(format!("{stem}.{ext}"));
    std::iter::once(first.clone()).chain((2..1000).map(|n| folder.join(format!("{stem}-{n}.{ext}")))).find(|path| !path.exists()).unwrap_or(first)
}

/// How often the sample portrait is redrawn while no camera runs.
const STAND_IN_EVERY: Duration = Duration::from_millis(100);

impl App {
    pub(super) fn start_camera(&mut self, ctx: &egui::Context) {
        self.stop_camera();
        self.cam_error = None;
        self.cam_denied = false;
        self.stand_in = None;
        self.cam = Some(camera::start(self.settings.camera_index, self.cam_tx.clone(), self.cam_shared.clone(), ctx.clone()));
        // A connection to the virtual camera that did not work out is made again.
        if self.vcam.as_ref().is_some_and(|v| v.state().is_closed()) {
            self.vcam = None;
        }
    }

    pub(super) fn stop_camera(&mut self) {
        self.finish_recording();
        self.finish_decoy_recording();
        self.cam = None;
        // The old camera thread may still be opening, or waiting for its last picture: the next one
        // gets its own channel and slot, so that nothing the old one sends is taken for its own.
        (self.cam_tx, self.cam_rx) = channel();
        self.cam_shared = Arc::new(camera::Shared::new());
        self.cam_tex = None;
        self.full = None;
        self.captionless = None;
        self.fx.clean = None;
        // A clip that plays is still what is sent.
        if !self.decoy_playing() {
            self.fx.sent_clean = None;
        }
        self.card_source = Default::default();
        self.thumbs.clear();
        self.studio = Default::default();
        self.preview_dirty = false;
        // A clip that plays goes on without the camera; only the live picture ends here.
        self.decoy.cancel_fade();
        self.decoy.keep_mixed(None);
        // A clip that plays is still on the others' screen, so it stays the picture to hold.
        if !self.decoy_playing() {
            self.blank_held();
            if let Some(v) = &self.vcam {
                v.blank();
            }
        }
        self.cam_status = "Camera not started".into();
    }

    /// Close the video file (ffmpeg needs a moment, so that happens off the window thread).
    fn finish_recording(&mut self) {
        let Some(rec) = self.recorder.take() else { return };
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let message = match rec.finish() {
                Ok(path) => Toast::info("Video saved").with(Action::Show(path)),
                Err(e) => Toast::error(e),
            };
            if tx.send(message).is_err() {
                eprintln!("recording finished after the window closed");
            }
        });
    }

    pub(super) fn pump(&mut self) {
        self.pump_decoy();
        self.pump_captions();
        while let Ok(t) = self.rx.try_recv() {
            self.show(t);
        }
        while let Ok(m) = self.cam_rx.try_recv() {
            match m {
                camera::CamMsg::Status(s) => {
                    self.cam_denied = false;
                    self.cam_trouble = false;
                    self.cam_status = s;
                }
                camera::CamMsg::Trouble(s) => {
                    self.cam_trouble = true;
                    self.cam_status = s;
                }
                camera::CamMsg::Denied => {
                    self.cam = None;
                    self.cam_denied = true;
                    self.cam_status = "Camera permission not allowed".into();
                }
                camera::CamMsg::Failed(why) => {
                    self.cam = None;
                    self.cam_status = "Camera not started".into();
                    self.cam_error = Some(why);
                }
            }
        }
        // Take only the newest camera picture, however many the camera made meanwhile.
        let newest = self.cam_shared.raw.lock().ok().and_then(|mut s| s.take());
        match newest {
            Some(raw) => self.process_frame(raw),
            None if !self.camera_on() => self.process_stand_in(),
            None => self.clear_stale_captions(),
        }
    }

    /// Face touch-ups and background. When a replaced or blurred background cannot be drawn the
    /// picture goes black, so the room is never shown by mistake.
    fn apply_effects(&mut self, frame: &mut camera::Frame) {
        let fx = &self.settings.effects;
        let result = match self.gpu.as_mut() {
            Some(gpu) => self.studio.apply(gpu, &mut frame.rgb, frame.width, frame.height, fx),
            None if fx.is_off() => Ok(()),
            None => Err("the graphics card is not available".to_string()),
        };
        let failure = result.err();
        if failure.is_some() && fx.background != Background::Keep {
            frame.rgb.fill(0);
        }
        if failure != self.effects_error {
            self.effects_error = failure;
            if let Some(e) = self.effects_error.clone() {
                self.say_error(format!("Effects stopped: {e}"));
            }
        }
    }

    /// The chosen filter, over the whole picture.
    fn apply_filter(&mut self, frame: &mut camera::Frame) {
        let filter = self.filters.get(self.filter_idx).cloned().unwrap_or_else(|| Arc::new(filters::Filter::none()));
        if let (true, Some(gpu)) = (filter.can_run(), self.gpu.as_mut()) {
            let t = self.started.elapsed().as_secs_f32();
            if let Err(e) = filter.apply(gpu, &mut frame.rgb, frame.width, frame.height, t) {
                self.filter_idx = 0;
                self.say_error(format!("Filter \"{}\" stopped: {e}", filter.name));
            }
        }
    }

    /// Effects and filter on the graphics card, then feed the recorder, the virtual camera, the
    /// preview and the photo slot.
    pub(super) fn process_frame(&mut self, mut frame: camera::Frame) {
        self.apply_effects(&mut frame);
        // Pictures that hold still are drawn once more when the camera's own picture arrives, and
        // again when the face or the background is changed or has been found.
        // The face and the person are looked for in the background, so the first pictures lack them,
        // and so does one drawn while the search or the drawing had failed.
        let ready = self.settings.effects.is_off() || (self.effects_error.is_none() && matches!(self.studio.status(), Some(Ok(_))));
        let changed = self.card_source.offer(&frame, &self.settings.effects, ready);
        let (source, filters, all_still) = (&self.card_source, &self.filters, self.settings.reduce_motion);
        self.thumbs.retain(|i, (_, _, full)| !source.outdates(changed, *full) || !(all_still || filters.get(*i).is_some_and(|f| f.flashes())));
        self.apply_filter(&mut frame);
        // A Decoy recording is taken before the FX, or every replay would show them.
        self.feed_decoy_recording(&frame);
        let (live, mut mixed) = match self.decoy.picture_to_send(&frame) {
            None => (false, None),
            Some(std::borrow::Cow::Borrowed(_)) => (true, None),
            Some(std::borrow::Cow::Owned(rgb)) => (false, Some(rgb)),
        };
        let (width, height) = (frame.width, frame.height);
        self.fx.clean = self.fx.running.map(|_| camera::Frame { width, height, rgb: frame.rgb.clone() });
        self.burst_over(&mut frame.rgb, width, height, if live { Stream::Sent } else { Stream::Kept });
        let spoken = Instant::now();
        let plain = self.captions.showing(spoken).then(|| camera::Frame { width, height, rgb: frame.rgb.clone() });
        let sent_live = self.caption_frame(&mut frame.rgb, width, height, live, spoken);
        if let Some(mirror) = self.recorder.as_ref().map(|rec| rec.mirror) {
            let copy = self.video_copy(plain.as_ref(), mirror, spoken);
            if let Some(rec) = &self.recorder {
                rec.push(copy.as_deref().unwrap_or(&frame.rgb), width, height);
            }
        }
        let mut mixed_plain = None;
        if let Some(rgb) = mixed.as_mut() {
            self.burst_over(rgb, width, height, Stream::Sent);
            mixed_plain = self.captions.showing(spoken).then(|| camera::Frame { width, height, rgb: rgb.clone() });
            self.captions.over(rgb, width, height, spoken, false);
        }
        if let (Some(rgb), Some(v)) = (mixed.as_ref().or(live.then(|| sent_live.as_ref().unwrap_or(&frame.rgb))), &self.vcam) {
            v.push(rgb, width, height);
        }
        // The fade from a clip is what the others see, so it is what the preview shows.
        self.decoy.keep_mixed(mixed.map(|rgb| camera::Frame { width, height, rgb }));
        self.decoy.keep_mixed_plain(mixed_plain);
        self.captionless = plain;
        self.full = Some(frame);
        self.preview_dirty = true;
    }

    #[cfg(test)]
    pub(super) fn process_stand_in_for_test(&mut self) {
        self.process_stand_in();
    }

    /// Without a camera the sample portrait stands in. It goes to the preview and nowhere else:
    /// never into a photo, a video or the virtual camera.
    fn process_stand_in(&mut self) {
        if self.fx.running.is_none() && self.stand_in_at.is_some_and(|at| at.elapsed() < STAND_IN_EVERY) {
            return;
        }
        self.stand_in_at = Some(Instant::now());
        let (width, height, rgb) = stand_in::large().clone();
        let mut frame = camera::Frame { width, height, rgb };
        self.apply_effects(&mut frame);
        self.apply_filter(&mut frame);
        self.burst_over(&mut frame.rgb, width, height, Stream::Kept);
        self.stand_in = Some(frame);
        self.preview_dirty = true;
    }

    /// Put the newest picture on the screen (only needed while the window is drawn).
    pub(super) fn update_preview(&mut self, ctx: &egui::Context) {
        if self.cam.is_none() && self.shot.is_none() {
            ctx.request_repaint_after(STAND_IN_EVERY);
        }
        if !std::mem::take(&mut self.preview_dirty) {
            return;
        }
        // While a clip is sent (or fades back to live) the preview shows what the others see.
        let on_air = self.decoy.on_air().map(|sent| self.fx.over.as_ref().unwrap_or(sent));
        let Some(frame) = on_air.or(self.full.as_ref()).or(self.stand_in.as_ref()) else { return };
        let img = camera::make_preview(frame);
        match &mut self.cam_tex {
            Some(t) => t.set(img, egui::TextureOptions::LINEAR),
            None => self.cam_tex = Some(ctx.load_texture("camera", img, egui::TextureOptions::LINEAR)),
        }
    }

    /// The virtual camera has no switch: the first picture of the camera opens it. Not before:
    /// a camera that is refused would leave meeting apps with no picture at all, and closing a
    /// connection also stops what OBS itself sends.
    pub(super) fn open_virtual_camera(&mut self, ctx: &egui::Context) {
        if self.vcam.is_none() && self.shot.is_none() && self.cam.is_some() && self.full.is_some() {
            self.connect_virtual_camera(ctx);
        }
    }

    /// Open the virtual camera, in place of a connection that did not work out.
    pub(super) fn connect_virtual_camera(&mut self, ctx: &egui::Context) {
        self.vcam = None;
        let ctx = ctx.clone();
        self.vcam = Some(vcam::VirtualCamera::start(move || ctx.request_repaint()));
    }

    pub(super) fn toggle_recording(&mut self) {
        if self.recorder.is_some() {
            self.finish_recording();
            self.say("Finishing the video...");
            return;
        }
        let Some((w, h)) = self.full.as_ref().map(|f| (f.width, f.height)) else {
            self.say("Start the camera first");
            return;
        };
        if recorder::ffmpeg_path().is_none() {
            self.show(Toast::error("Recording video needs ffmpeg, which was not found.").with(Action::Copy("brew install ffmpeg")));
            return;
        }
        let path = unused_path(&recorder::video_dir(), &format!("kaleidocraft-{}", unix_seconds()), "mp4");
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match recorder::Recorder::start(w, h, 30, self.settings.mirror_preview, &name) {
            Ok(rec) => {
                self.recorder = Some(rec);
                self.say("Recording...");
            }
            Err(e) => self.say_error(e),
        }
    }

    pub(super) fn take_photo(&mut self) {
        let shot = self.full.as_ref().map(|f| (f.width, f.height, f.rgb.clone()));
        let Some((w, h, rgb)) = shot else {
            self.say("Start the camera first");
            return;
        };
        let Some(mut img) = image::RgbImage::from_raw(w as u32, h as u32, rgb) else { return };
        if self.settings.mirror_preview {
            img = image::imageops::flip_horizontal(&img);
        }
        let dir = super::pages::photo_dir();
        let path = unused_path(&dir, &format!("photo_{}", unix_seconds()), "jpg");
        match std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|()| img.save(&path).map_err(|e| e.to_string())) {
            Ok(()) => {
                self.flash_at = Some(Instant::now());
                self.show(Toast::info("Photo saved").with(Action::Show(path)));
            }
            Err(e) => self.say_error(format!("Can't save photo: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_name_gets_a_number_instead_of_being_replaced() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("kaleido-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        assert_eq!(unused_path(&dir, "photo_1", "jpg"), dir.join("photo_1.jpg"));
        std::fs::write(dir.join("photo_1.jpg"), b"x")?;
        assert_eq!(unused_path(&dir, "photo_1", "jpg"), dir.join("photo_1-2.jpg"));
        std::fs::write(dir.join("photo_1-2.jpg"), b"x")?;
        assert_eq!(unused_path(&dir, "photo_1", "jpg"), dir.join("photo_1-3.jpg"));
        std::fs::remove_dir_all(&dir)
    }
    use crate::effects::Effects;

    #[test]
    fn stopping_the_camera_clears_everything_it_built() {
        let mut app = test_app();
        app.cam = Some(camera::CameraHandle::pretend());
        offer(&mut app, frame(4, 4));
        app.pump();
        app.full = Some(frame(4, 4));
        app.preview_dirty = true;
        let before = app.cam_shared.clone();
        app.stop_camera();
        assert!(app.cam.is_none() && app.full.is_none() && !app.preview_dirty, "the pieces are put down");
        assert!(!std::sync::Arc::ptr_eq(&before, &app.cam_shared), "a fresh slot, so the old thread writes into the void");
        assert_eq!(app.cam_status, "Camera not started");
    }

    #[test]
    fn starting_the_camera_forgets_a_virtual_camera_that_died() {
        let mut app = test_app();
        // A virtual camera that never connects: the device answers failure at once.
        app.vcam = Some(crate::vcam::VirtualCamera::start_with(|| {}, || -> Result<Option<DummySink>, String> { Err("no such device".into()) }));
        let start = std::time::Instant::now();
        while !app.vcam.as_ref().is_some_and(|v| v.state().is_closed()) {
            assert!(start.elapsed() < std::time::Duration::from_secs(2), "the failure arrives");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.start_camera(&egui::Context::default());
        assert!(app.vcam.is_none(), "a closed connection is made again, not kept");
        assert!(app.cam.is_some(), "and the camera itself is started");
    }

    #[test]
    fn a_recording_is_started_pushed_and_finished() {
        if recorder::ffmpeg_path().is_none() {
            return; // no ffmpeg on this machine: nothing to record with
        }
        let mut app = test_app();
        app.full = Some(frame(64, 64));
        app.toggle_recording();
        assert!(app.recorder.is_some(), "recording starts");
        assert!(app.messages.texts().iter().any(|t| t.contains("Recording")));
        offer(&mut app, frame(64, 64));
        app.pump();
        app.toggle_recording();
        assert!(app.recorder.is_none(), "the recorder is handed to the finishing thread");
        assert!(app.messages.texts().iter().any(|t| t.contains("Finishing")));
        // The finishing thread needs a moment with ffmpeg; the answer arrives as a toast.
        let start = std::time::Instant::now();
        loop {
            app.pump();
            if app.messages.texts().iter().any(|t| t.contains("Video saved")) {
                break;
            }
            assert!(start.elapsed() < std::time::Duration::from_secs(10), "ffmpeg finishes the file");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    #[test]
    fn a_broken_filter_falls_back_to_none_and_says_so() {
        let Some(gpu) = crate::gpu::testgl::gpu() else { return };
        let mut app = test_app();
        app.gpu = Some(gpu);
        let broken = std::sync::Arc::new(crate::filters::Filter {
            id: "broken".into(),
            name: "Broken".into(),
            description: "".into(),
            category: "".into(),
            shader: Some("this is not glsl at all".into()),
            unsupported: None,
        });
        // Behind the "none" entry, so the fallback has somewhere real to land: inserting at 0
        // would make the broken filter its own fallback and the test could not tell.
        app.filters.insert(1, broken);
        app.filter_idx = 1;
        let mut f = frame(4, 4);
        app.apply_filter(&mut f);
        assert_eq!(app.filter_idx, 0, "the selection falls back");
        assert_eq!(app.filters[app.filter_idx].id, "none", "to the empty filter");
        assert!(app.messages.texts().iter().any(|t| t.contains("Broken") && t.contains("stopped")), "the failure is said");
    }

    #[test]
    fn the_virtual_camera_is_pushed_the_finished_picture() {
        let mut app = test_app();
        let (taken, open) = dummy_sink();
        app.vcam = Some(crate::vcam::VirtualCamera::start_with(|| {}, open));
        let start = std::time::Instant::now();
        while !matches!(app.vcam.as_ref().map(|v| v.state()), Some(crate::vcam::State::Live)) {
            assert!(start.elapsed() < std::time::Duration::from_secs(2), "the connection opens");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        offer(&mut app, frame(8, 8));
        app.pump();
        assert!(app.full.is_some(), "the frame is processed, and the push to the camera does not tear the loop");
        // The push is handed to the sending thread, so the picture lands a moment later.
        let expected = 8 * 8 * 3 * 128u64;
        let start = std::time::Instant::now();
        loop {
            let arrived = taken.lock().unwrap_or_else(|e| e.into_inner());
            if arrived.iter().any(|&(w, h, sum)| (w, h) == (8, 8) && sum == expected) {
                break;
            }
            drop(arrived);
            assert!(start.elapsed() < std::time::Duration::from_secs(2), "the frame reaches the device");
            app.pump();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn a_photo_that_cannot_be_written_says_so() {
        let mut app = test_app();
        let dir = crate::app::pages::isolated_photo_dir();
        std::fs::create_dir_all(&dir).expect("the test folder is made");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).expect("read-only");
        }
        app.full = Some(frame(8, 8));
        app.take_photo();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).expect("writable again");
        }
        assert!(app.messages.texts().iter().any(|t| t.contains("Can't save photo")), "the failure reaches the person");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A device that only remembers what it was given: the size and the pixel sum, which a
    /// mirror or a copy never changes.
    struct DummySink {
        taken: std::sync::Arc<std::sync::Mutex<Vec<(usize, usize, u64)>>>,
    }
    impl crate::vcam::Sink for DummySink {
        fn send(&mut self, picture: &crate::vcam::Picture) -> Result<bool, String> {
            let sum = picture.rgb.iter().map(|v| *v as u64).sum();
            self.taken.lock().unwrap_or_else(|e| e.into_inner()).push((picture.width, picture.height, sum));
            Ok(true)
        }
    }

    fn dummy_sink() -> (std::sync::Arc<std::sync::Mutex<Vec<(usize, usize, u64)>>>, impl FnMut() -> Result<Option<DummySink>, String>) {
        let taken = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let recording = taken.clone();
        (taken, move || Ok(Some(DummySink { taken: recording.clone() })))
    }

    fn test_app() -> crate::app::App {
        crate::app::test_window(|_, _| {}).into_state()
    }

    fn frame(w: usize, h: usize) -> camera::Frame {
        camera::Frame { width: w, height: h, rgb: vec![128u8; w * h * 3] }
    }

    fn offer(app: &mut crate::app::App, f: camera::Frame) {
        *app.cam_shared.raw.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    #[test]
    fn camera_messages_are_acted_on() {
        let mut app = test_app();
        let send = |app: &mut crate::app::App, m: camera::CamMsg| {
            app.cam_tx.send(m).ok();
            app.pump();
        };
        send(&mut app, camera::CamMsg::Status("running".into()));
        assert_eq!(app.cam_status, "running");
        assert!(!app.cam_trouble);
        send(&mut app, camera::CamMsg::Trouble("silent".into()));
        assert!(app.cam_trouble && app.cam_status == "silent");
        send(&mut app, camera::CamMsg::Denied);
        assert!(app.cam_denied && app.cam.is_none());
        send(&mut app, camera::CamMsg::Failed("boom".into()));
        assert_eq!(app.cam_error.as_deref(), Some("boom"));
        assert_eq!(app.cam_status, "Camera not started");
    }

    #[test]
    fn a_frame_is_processed_into_the_photo_slot_and_the_preview() {
        let mut app = test_app();
        offer(&mut app, frame(8, 8));
        app.pump();
        assert!(app.full.is_some(), "the newest frame is kept for photos");
        assert!(app.preview_dirty);
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        app.update_preview(&ctx);
        assert!(app.cam_tex.is_some(), "the preview texture is made");
        assert!(!app.preview_dirty);
    }

    #[test]
    fn without_a_camera_the_sample_portrait_stands_in() {
        let mut app = test_app();
        app.pump();
        assert!(app.stand_in.is_some(), "the sample stands in");
        assert!(app.full.is_none(), "but it never reaches the photo slot");
    }

    #[test]
    fn effects_without_a_graphics_card_say_so_and_black_the_picture() {
        let mut app = test_app();
        app.settings.effects = Effects { background: Background::Blur, ..Default::default() };
        let mut f = frame(4, 4);
        app.apply_effects(&mut f);
        assert!(app.effects_error.is_some(), "the missing card is said");
        assert!(f.rgb.iter().all(|v| *v == 0), "the room is never shown by mistake");
        // A kept background stays visible, error or not.
        let mut app = test_app();
        app.settings.effects = Effects { smooth: 0.5, ..Default::default() };
        let mut f = frame(4, 4);
        app.apply_effects(&mut f);
        assert!(f.rgb.iter().any(|v| *v != 0), "no background to protect");
    }

    #[test]
    fn the_error_is_said_once_not_every_frame() {
        let mut app = test_app();
        app.settings.effects = Effects { smooth: 0.5, ..Default::default() };
        let mut f = frame(4, 4);
        app.apply_effects(&mut f);
        let said = app.messages.texts().len();
        app.apply_effects(&mut f);
        assert_eq!(app.messages.texts().len(), said, "same error, nothing new");
    }

    #[test]
    fn a_photo_is_saved_and_the_flash_is_set() {
        let mut app = test_app();
        let dir = crate::app::pages::isolated_photo_dir();
        app.full = Some(frame(8, 8));
        app.take_photo();
        let photos: Vec<_> = std::fs::read_dir(&dir).map(|d| d.filter_map(|e| e.ok()).collect()).unwrap_or_default();
        assert_eq!(photos.len(), 1, "one photo in the folder");
        assert!(app.flash_at.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_photo_without_a_picture_is_answered_in_words() {
        let mut app = test_app();
        app.take_photo();
        assert!(app.messages.texts().iter().any(|t| t.contains("Start the camera")));
    }

    #[test]
    fn the_photo_is_mirrored_when_the_preview_is() {
        let mut app = test_app();
        // Left half black, right half white: mirrored, the white starts on the left.
        let mut rgb = vec![0u8; 8 * 8 * 3];
        for y in 0..8 {
            for x in 4..8 {
                for c in 0..3 {
                    rgb[(y * 8 + x) * 3 + c] = 255;
                }
            }
        }
        app.full = Some(camera::Frame { width: 8, height: 8, rgb });
        app.settings.mirror_preview = true;
        let dir = crate::app::pages::isolated_photo_dir();
        app.take_photo();
        let entry = std::fs::read_dir(&dir).ok().and_then(|mut d| d.next()).and_then(|e| e.ok());
        let Some(entry) = entry else { panic!("no photo written") };
        let img = image::open(entry.path()).map(|i| i.to_rgb8());
        let Ok(img) = img else { panic!("not a picture") };
        let (w, h) = (img.width(), img.height());
        let mean = |xs: std::ops::Range<u32>| xs.map(|x| (0..h).map(|y| img.get_pixel(x, y).0[0] as u32).sum::<u32>()).sum::<u32>();
        assert!(mean(0..w / 4) > mean(w * 3 / 4..w), "mirrored: the white half moved to the left");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recording_without_a_picture_is_answered_in_words() {
        let mut app = test_app();
        app.toggle_recording();
        assert!(app.messages.texts().iter().any(|t| t.contains("Start the camera")));
    }

    #[test]
    fn stopping_the_camera_forgets_everything_it_made() {
        let mut app = test_app();
        offer(&mut app, frame(8, 8));
        app.pump();
        let ctx = egui::Context::default();
        app.update_preview(&ctx);
        app.stop_camera();
        assert!(app.full.is_none() && app.cam_tex.is_none() && app.thumbs.is_empty());
        assert_eq!(app.cam_status, "Camera not started");
    }

    #[test]
    fn the_virtual_camera_is_not_opened_without_a_running_camera() {
        let mut app = test_app();
        let ctx = egui::Context::default();
        app.open_virtual_camera(&ctx);
        assert!(app.vcam.is_none());
    }

    #[test]
    fn a_frame_is_filtered_on_the_graphics_card() {
        let Some(gpu) = crate::gpu::testgl::gpu() else { return };
        let mut app = test_app();
        app.gpu = Some(gpu);
        app.filter_idx = 1;
        let mut rgb = vec![0u8; 8 * 8 * 3];
        for y in 0..8 {
            for x in 4..8 {
                for c in 0..3 {
                    rgb[(y * 8 + x) * 3 + c] = 255;
                }
            }
        }
        offer(&mut app, camera::Frame { width: 8, height: 8, rgb });
        app.pump();
        assert!(app.full.is_some(), "the frame went through the pipeline");
        assert!(app.effects_error.is_none(), "no effects trouble: {:?}", app.effects_error);
    }

    #[test]
    fn effects_that_cannot_run_black_the_picture_when_the_background_is_replaced() {
        let mut app = test_app();
        // No graphics card: a replaced background must never show the room.
        app.settings.effects.background = crate::effects::Background::Blur;
        offer(&mut app, frame(8, 8));
        app.pump();
        let full = app.full.as_ref().expect("a frame");
        assert!(full.rgb.iter().all(|v| *v == 0), "the room stays hidden");
        assert!(app.effects_error.is_some(), "the failure is remembered");
    }

    #[test]
    fn the_preview_is_updated_from_the_newest_frame() {
        let mut app = test_app();
        offer(&mut app, frame(8, 8));
        app.pump();
        let ctx = egui::Context::default();
        app.update_preview(&ctx);
        assert!(!app.preview_dirty, "the preview took the frame");
    }

    #[test]
    fn recording_without_ffmpeg_or_a_frame_is_answered_in_words() {
        let mut app = test_app();
        // No picture yet: the answer is words, not a file.
        app.toggle_recording();
        assert!(app.recorder.is_none());
        assert!(app.messages.texts().iter().any(|t| t.contains("Start the camera first")), "{:?}", app.messages.texts());
    }

    #[test]
    fn a_recording_is_started_and_finished() {
        let mut app = test_app();
        app.full = Some(frame(8, 8));
        app.toggle_recording();
        if app.recorder.is_none() {
            // A machine without ffmpeg is told so in words; either way nothing breaks.
            assert!(app.messages.texts().iter().any(|t| t.contains("ffmpeg")), "{:?}", app.messages.texts());
            return;
        }
        assert!(app.messages.texts().iter().any(|t| t.contains("Recording")), "{:?}", app.messages.texts());
        offer(&mut app, frame(8, 8));
        app.pump();
        app.toggle_recording();
        assert!(app.recorder.is_none(), "finishing hands the file over");
        assert!(app.messages.texts().iter().any(|t| t.contains("Finishing")), "{:?}", app.messages.texts());
    }

    #[test]
    fn the_second_preview_reuses_its_texture() {
        let mut app = test_app();
        let ctx = egui::Context::default();
        offer(&mut app, frame(8, 8));
        app.pump();
        app.update_preview(&ctx);
        assert!(app.cam_tex.is_some());
        offer(&mut app, frame(8, 8));
        app.pump();
        app.update_preview(&ctx);
        assert!(app.cam_tex.is_some(), "the same texture is drawn into again");
    }

    #[test]
    fn the_virtual_camera_opens_once_the_camera_paints() {
        let mut app = test_app();
        app.cam = Some(camera::CameraHandle::pretend());
        app.full = Some(frame(8, 8));
        let ctx = egui::Context::default();
        app.open_virtual_camera(&ctx);
        assert!(app.vcam.is_some(), "the first picture opens the connection");
        let before = app.vcam.as_ref().map(|v| v as *const vcam::VirtualCamera);
        app.open_virtual_camera(&ctx);
        // The connection's state moves on its own thread, so compare identity, not state:
        // a second open must leave the same connection in place rather than make a new one.
        assert_eq!(app.vcam.as_ref().map(|v| v as *const vcam::VirtualCamera), before, "not opened twice");
    }
}

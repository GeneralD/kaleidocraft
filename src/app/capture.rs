//! What happens to camera pictures: effects, filter, then recording, virtual camera and preview.

use super::{Action, App, Toast, stand_in};
use crate::effects::Background;
use crate::{camera, filters, recorder, vcam};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn unix_seconds() -> u64 {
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
        self.cam = None;
        // The old camera thread may still be opening, or waiting for its last picture: the next one
        // gets its own channel and slot, so that nothing the old one sends is taken for its own.
        (self.cam_tx, self.cam_rx) = channel();
        self.cam_shared = Arc::new(camera::Shared::new());
        self.cam_tex = None;
        self.full = None;
        self.card_source = Default::default();
        self.thumbs.clear();
        self.studio = Default::default();
        self.preview_dirty = false;
        if let Some(v) = &self.vcam {
            v.blank();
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
            None => {}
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
    fn process_frame(&mut self, mut frame: camera::Frame) {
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
        if let Some(rec) = &self.recorder {
            rec.push(&frame.rgb, frame.width, frame.height);
        }
        if let Some(v) = &self.vcam {
            v.push(&frame.rgb, frame.width, frame.height);
        }
        self.full = Some(frame);
        self.preview_dirty = true;
    }

    /// Without a camera the sample portrait stands in. It goes to the preview and nowhere else:
    /// never into a photo, a video or the virtual camera.
    fn process_stand_in(&mut self) {
        if self.stand_in_at.is_some_and(|at| at.elapsed() < STAND_IN_EVERY) {
            return;
        }
        self.stand_in_at = Some(Instant::now());
        let (width, height, rgb) = stand_in::large().clone();
        let mut frame = camera::Frame { width, height, rgb };
        self.apply_effects(&mut frame);
        self.apply_filter(&mut frame);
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
        let Some(frame) = self.full.as_ref().or(self.stand_in.as_ref()) else { return };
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
}

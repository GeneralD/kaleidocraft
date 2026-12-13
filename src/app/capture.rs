//! What happens to camera pictures: effects, filter, then recording, virtual camera and preview.

use super::{App, stand_in};
use crate::effects::Background;
use crate::{camera, filters, recorder, vcam};
use eframe::egui;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn unix_seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// How often the sample portrait is redrawn while no camera runs.
const STAND_IN_EVERY: Duration = Duration::from_millis(100);

/// Every n-th pixel, about 192 wide, for the filter cards.
fn card_copy(frame: &camera::Frame) -> (usize, usize, Vec<u8>, Instant) {
    let step = (frame.width / 192).max(1);
    let (w, h) = (frame.width / step, frame.height / step);
    let small = (0..h).flat_map(|y| (0..w).flat_map(move |x| frame.rgb[(y * step * frame.width + x * step) * 3..][..3].iter().copied())).collect();
    (w, h, small, Instant::now())
}

impl App {
    pub(super) fn start_camera(&mut self, ctx: &egui::Context) {
        self.stop_camera();
        self.stand_in = None;
        self.cam = Some(camera::start(self.settings.camera_index, self.cam_tx.clone(), self.cam_shared.clone(), ctx.clone()));
    }

    pub(super) fn stop_camera(&mut self) {
        self.finish_recording();
        self.cam = None;
        self.cam_tex = None;
        self.full = None;
        self.card_source = None;
        self.thumbs.clear();
        self.studio = Default::default();
        self.preview_dirty = false;
        if let Some(v) = &self.vcam {
            v.blank();
        }
        if let Ok(mut s) = self.cam_shared.raw.lock() {
            *s = None;
        }
        self.cam_status = "Camera not started".into();
    }

    /// Close the video file (ffmpeg needs a moment, so that happens off the window thread).
    fn finish_recording(&mut self) {
        let Some(rec) = self.recorder.take() else { return };
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let message = match rec.finish() {
                Ok(p) => format!("Video saved: {}", p.display()),
                Err(e) => e,
            };
            if tx.send(message).is_err() {
                eprintln!("recording finished after the window closed");
            }
        });
    }

    pub(super) fn pump(&mut self) {
        while let Ok(t) = self.rx.try_recv() {
            self.say(t);
        }
        while let Ok(m) = self.cam_rx.try_recv() {
            match m {
                camera::CamMsg::Status(s) => {
                    self.cam_denied = false;
                    self.cam_status = s;
                }
                camera::CamMsg::Denied => {
                    self.cam = None;
                    self.cam_denied = true;
                    self.cam_status = "Camera permission not allowed".into();
                }
            }
        }
        // Take only the newest camera picture, however many the camera made meanwhile.
        let newest = self.cam_shared.raw.lock().ok().and_then(|mut s| s.take());
        match newest {
            Some(raw) => self.process_frame(raw),
            None if self.cam.is_none() && self.shot.is_none() => self.process_stand_in(),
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
                self.say(format!("Effects stopped: {e}"));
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
                self.say(format!("Filter \"{}\" stopped: {e}", filter.name));
            }
        }
    }

    /// Effects and filter on the graphics card, then feed the recorder, the virtual camera, the
    /// preview and the photo slot.
    fn process_frame(&mut self, mut frame: camera::Frame) {
        self.apply_effects(&mut frame);
        if self.card_source.as_ref().is_none_or(|c| c.3.elapsed().as_millis() > 250) {
            self.card_source = Some(card_copy(&frame));
        }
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

    pub(super) fn set_virtual_camera(&mut self, on: bool, ctx: &egui::Context) {
        self.vcam = None;
        if on {
            let ctx = ctx.clone();
            self.vcam = Some(vcam::VirtualCamera::start(move || ctx.request_repaint()));
        }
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
        let name = format!("kaleidocraft-{}.mp4", unix_seconds());
        match recorder::Recorder::start(w, h, 30, self.settings.mirror_preview, &name) {
            Ok(rec) => {
                self.recorder = Some(rec);
                self.say("Recording...");
            }
            Err(e) => self.say(e),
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
        let path = dir.join(format!("photo_{}.jpg", unix_seconds()));
        match std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|()| img.save(&path).map_err(|e| e.to_string())) {
            Ok(()) => self.say(format!("Photo was saved to {}", path.display())),
            Err(e) => self.say(format!("Can't save photo: {e}")),
        }
    }
}

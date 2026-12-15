use nokhwa::pixel_format::RgbFormat;
use nokhwa::utils::{CameraIndex, RequestedFormat, RequestedFormatType};
use nokhwa::Camera;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

pub enum CamMsg {
    Status(String),
    /// Pictures stopped coming; the thread keeps trying to get them back.
    Trouble(String),
    Denied,
    /// The camera could not be opened; the thread has ended.
    Failed(String),
}

/// What the camera thread hands to the window: only the newest raw picture is kept, so the
/// preview never falls behind the camera (an old queue of frames is what made it lag).
/// Filtering, recording and drawing happen on the window thread (the filter runs on the GPU).
pub struct Shared {
    pub raw: Mutex<Option<Frame>>,
}

impl Shared {
    pub fn new() -> Self {
        Shared { raw: Mutex::new(None) }
    }
}

const PREVIEW_MAX_WIDTH: usize = 1280;

/// Failed reads in a row (about 3 seconds) before the stream is opened again.
const MISSED_BEFORE_RECONNECT: u32 = 100;

/// Every n-th pixel, so a 4K picture is cheap to upload and draw.
pub fn make_preview(f: &Frame) -> egui::ColorImage {
    let step = f.width.div_ceil(PREVIEW_MAX_WIDTH).max(1);
    if step == 1 {
        return egui::ColorImage::from_rgb([f.width, f.height], &f.rgb);
    }
    let (w, h) = (f.width / step, f.height / step);
    let mut out = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        let row = y * step * f.width;
        for x in 0..w {
            let i = (row + x * step) * 3;
            out.extend_from_slice(&f.rgb[i..i + 3]);
        }
    }
    egui::ColorImage::from_rgb([w, h], &out)
}

pub struct CameraHandle {
    stop: Arc<AtomicBool>,
}

impl CameraHandle {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// A handle with no camera behind it, for the tests: `camera_on` answers true and nothing
    /// ever turns the machine's camera light on.
    #[cfg(test)]
    pub(crate) fn pretend() -> CameraHandle {
        CameraHandle { stop: Arc::new(AtomicBool::new(false)) }
    }
}

impl Drop for CameraHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Cameras the app can read. The virtual camera we send to is left out, or the picture would loop.
fn inputs() -> Vec<nokhwa::utils::CameraInfo> {
    nokhwa::query(nokhwa::utils::ApiBackend::Auto)
        .map(|v| v.into_iter().filter(|i| i.human_name() != crate::vcam::DEVICE_NAME).collect())
        .unwrap_or_default()
}

pub fn list_cameras() -> Vec<String> {
    inputs().into_iter().map(|i| i.human_name()).collect()
}

/// Opens the webcam on its own thread and sends frames until stopped.
pub fn start(index: usize, tx: Sender<CamMsg>, shared: Arc<Shared>, repaint: egui::Context) -> CameraHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::spawn(move || {
        let _ = tx.send(CamMsg::Status("Starting camera...".into()));
        #[cfg(target_os = "macos")]
        {
            use std::sync::atomic::AtomicU8;
            static ANSWER: AtomicU8 = AtomicU8::new(0); // 0 waiting, 1 allowed, 2 refused
            ANSWER.store(0, Ordering::Relaxed);
            nokhwa::nokhwa_initialize(|ok| ANSWER.store(if ok { 1 } else { 2 }, Ordering::Relaxed));
            let mut waited = 0;
            while ANSWER.load(Ordering::Relaxed) == 0 && !nokhwa::nokhwa_check() && waited < 600 && !flag.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(200));
                waited += 1;
            }
            if !nokhwa::nokhwa_check() {
                let _ = tx.send(CamMsg::Denied);
                repaint.request_repaint();
                return;
            }
        }
        let fmt = RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestFrameRate);
        let chosen = inputs().get(index).map(|i| i.index().clone()).unwrap_or(CameraIndex::Index(index as u32));
        let mut cam = match Camera::new(chosen, fmt) {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(CamMsg::Failed(e.to_string()));
                repaint.request_repaint();
                return;
            }
        };
        if let Err(e) = cam.open_stream() {
            let _ = tx.send(CamMsg::Failed(e.to_string()));
            repaint.request_repaint();
            return;
        }
        let _ = tx.send(CamMsg::Status("Camera started!".into()));
        let mut missed = 0;
        while !flag.load(Ordering::Relaxed) {
            match cam.frame().and_then(|f| f.decode_image::<RgbFormat>()) {
                Ok(img) => {
                    missed = 0;
                    let (w, h) = (img.width() as usize, img.height() as usize);
                    let frame = Frame { width: w, height: h, rgb: img.into_raw() };
                    if let Ok(mut slot) = shared.raw.lock() {
                        *slot = Some(frame);
                    }
                    repaint.request_repaint();
                }
                Err(e) => {
                    missed += 1;
                    std::thread::sleep(Duration::from_millis(30));
                    if missed == MISSED_BEFORE_RECONNECT {
                        let _ = tx.send(CamMsg::Trouble(format!("The camera stopped sending pictures ({e}). Reconnecting...")));
                        repaint.request_repaint();
                        let _ = cam.stop_stream();
                        let _ = tx.send(match cam.open_stream() {
                            Ok(()) => CamMsg::Status("Camera started!".to_string()),
                            Err(e) => CamMsg::Trouble(format!("Can't reach the camera ({e}). Trying again...")),
                        });
                        repaint.request_repaint();
                        missed = 0;
                    }
                }
            }
        }
        let _ = cam.stop_stream();
    });
    CameraHandle { stop }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: usize, h: usize) -> Frame {
        // Every pixel its own colour: x in red, y in green, so a wrong pick shows.
        let mut rgb = vec![0u8; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 3;
                rgb[i] = x as u8;
                rgb[i + 1] = y as u8;
            }
        }
        Frame { width: w, height: h, rgb }
    }

    #[test]
    fn a_small_picture_is_copied_as_it_is() {
        let f = frame(4, 4);
        let img = make_preview(&f);
        assert_eq!(img.resolution(), [4, 4]);
    }

    #[test]
    fn a_wide_picture_is_stepped_down() {
        let w = PREVIEW_MAX_WIDTH * 2;
        let f = frame(w, 8);
        let img = make_preview(&f);
        assert_eq!(img.resolution(), [w / 2, 4]);
        // Pixel (1, 1) of the preview is pixel (2, 2) of the original: red 2, green 2.
        assert_eq!(img[(1, 1)], egui::Color32::from_rgb(2, 2, 0), "sampled pixel");
    }

    #[test]
    fn a_handle_without_a_camera_stops_cleanly() {
        let h = CameraHandle::pretend();
        h.stop();
        drop(h);
    }
}


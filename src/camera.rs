mod nokhwa;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone)]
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

/// Cameras the app can read: everything the system reports but the virtual camera we feed —
/// reading that one back would loop the picture into itself. The decision is pure data in,
/// data out, so the tests exercise it with names alone.
pub(crate) fn usable<T>(cameras: impl IntoIterator<Item = T>, name: impl Fn(&T) -> String) -> Vec<T> {
    cameras.into_iter().filter(|c| name(c) != crate::vcam::DEVICE_NAME).collect()
}

/// What the settings pane can offer from a scan. A failed scan is an empty offer rather
/// than an error: the pane answers an empty offer with the same scan button, so the person
/// simply tries again — a scan failure is not a broken camera and has nothing to report.
pub(crate) fn offered(scan: Result<Vec<String>, String>) -> Vec<String> {
    scan.map(|names| usable(names, |n| n.clone())).unwrap_or_default()
}

/// The cameras the settings pane can offer, scanned through the wiring in `camera::nokhwa`.
pub fn list_cameras() -> Vec<String> {
    offered(nokhwa::query_inputs().map(|all| all.into_iter().map(|i| i.human_name()).collect()))
}

/// Which camera a position number means: the n-th usable one, or a plain no. Past the end is
/// a stale setting (the camera was unplugged) — never a license to open whatever sits at that
/// raw position in the system's own numbering, because that can be the very loop-back device
/// the filter hides: the picture would circle back into the app that sent it.
pub(crate) fn chosen<T>(cameras: &[T], index: usize) -> Result<&T, String> {
    cameras.get(index).ok_or_else(|| format!("Camera #{index} is not plugged in."))
}

/// What the pumping loop needs from a camera. nokhwa's camera in production — thin forwarding
/// in `camera::nokhwa` — and a script in the tests, so every decision the loop makes (when to
/// reconnect, what to say, when to stop) is covered without hardware.
pub(crate) trait Cam {
    fn open_stream(&mut self) -> Result<(), String>;
    fn frame(&mut self) -> Result<Frame, String>;
    fn stop_stream(&mut self) -> Result<(), String>;
}

/// Read frames into the shared slot until stopped, reopening the stream when the camera
/// stops sending. Apart from the hardware so the reconnect logic is testable; `miss_pause`
/// is the production pacing between failed reads and zero in the tests.
pub(crate) fn pump(cam: &mut impl Cam, tx: &Sender<CamMsg>, shared: &Shared, flag: &AtomicBool, repaint: &egui::Context, miss_pause: Duration) {
    if let Err(e) = cam.open_stream() {
        let _ = tx.send(CamMsg::Failed(e));
        repaint.request_repaint();
        return;
    }
    let _ = tx.send(CamMsg::Status("Camera started!".into()));
    let mut missed = 0;
    while !flag.load(Ordering::Relaxed) {
        match cam.frame() {
            Ok(frame) => {
                missed = 0;
                if let Ok(mut slot) = shared.raw.lock() {
                    *slot = Some(frame);
                }
                repaint.request_repaint();
            }
            Err(e) => {
                missed += 1;
                std::thread::sleep(miss_pause);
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

/// Opens the webcam on its own thread and sends frames until stopped. The composition is thin
/// on purpose — permission, connect, pump — because everything with a decision in it lives
/// behind the seams above.
pub fn start(index: usize, tx: Sender<CamMsg>, shared: Arc<Shared>, repaint: egui::Context) -> CameraHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::spawn(move || {
        let _ = tx.send(CamMsg::Status("Starting camera...".into()));
        let stopped = || flag.load(Ordering::Relaxed);
        if !nokhwa::permitted(&stopped) {
            let _ = tx.send(CamMsg::Denied);
            repaint.request_repaint();
            return;
        }
        match nokhwa::connect(index) {
            Err(e) => {
                let _ = tx.send(CamMsg::Failed(e));
                repaint.request_repaint();
            }
            Ok(mut cam) => pump(&mut cam, &tx, &shared, &flag, &repaint, Duration::from_millis(30)),
        }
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
    fn the_virtual_camera_is_never_an_input() {
        let names = vec!["FaceTime HD".to_string(), crate::vcam::DEVICE_NAME.to_string(), "Cam Link".to_string()];
        assert_eq!(usable(names, |n| n.clone()), vec!["FaceTime HD".to_string(), "Cam Link".to_string()], "only the loop-back camera is hidden");
    }

    #[test]
    fn a_camera_number_is_the_n_th_usable_one_or_a_plain_no() {
        let cams = ["a", "b", "c"];
        assert!(matches!(chosen(&cams, 0), Ok(c) if *c == "a"));
        assert!(matches!(chosen(&cams, 2), Ok(c) if *c == "c"));
        let err = chosen(&cams, 3).expect_err("past the end is a no");
        assert!(err.contains("not plugged in"), "{err}");
    }

    #[test]
    fn a_failed_scan_is_an_empty_offer_not_an_error() {
        assert!(offered(Err("the backend is gone".into())).is_empty(), "a failure offers nothing, so the scan button stays");
        let scan = Ok(vec!["FaceTime HD".to_string(), crate::vcam::DEVICE_NAME.to_string()]);
        assert_eq!(offered(scan), vec!["FaceTime HD".to_string()], "a good scan offers everything but the loop-back device");
    }

    #[test]
    fn a_number_with_no_usable_camera_never_opens_the_hidden_device() {
        // The exact trap: nothing but the virtual camera is plugged in, so raw position 0 IS
        // the loop-back device. The answer must be a no, not a fall back to raw numbering.
        let only_the_virtual = vec![crate::vcam::DEVICE_NAME.to_string()];
        let usable = usable(only_the_virtual, |n| n.clone());
        assert!(usable.is_empty());
        assert!(chosen(&usable, 0).is_err(), "opening raw 0 here would read the app's own output back");
    }

    #[test]
    fn a_handle_without_a_camera_stops_cleanly() {
        let h = CameraHandle::pretend();
        h.stop();
        drop(h);
    }

    /// A camera that plays back a script: answers in order, then sets the stop flag so the
    /// loop ends. Every `Cam` call is counted, so the test sees exactly what the loop asked for.
    struct ScriptedCam {
        frames: std::collections::VecDeque<Result<Frame, String>>,
        opens: std::collections::VecDeque<Result<(), String>>,
        stop_flag: Arc<AtomicBool>,
        stopped_streams: usize,
    }

    impl ScriptedCam {
        fn new(flag: &Arc<AtomicBool>) -> Self {
            ScriptedCam { frames: Default::default(), opens: [Ok(())].into(), stop_flag: flag.clone(), stopped_streams: 0 }
        }

        fn frames(&mut self, results: Vec<Result<Frame, String>>) -> &mut Self {
            self.frames = results.into();
            self
        }
    }

    impl Cam for ScriptedCam {
        fn open_stream(&mut self) -> Result<(), String> {
            self.opens.pop_front().unwrap_or(Ok(()))
        }

        fn frame(&mut self) -> Result<Frame, String> {
            let next = self.frames.pop_front().unwrap_or_else(|| {
                self.stop_flag.store(true, Ordering::Relaxed);
                Err("end of script".to_string())
            });
            if self.frames.is_empty() {
                self.stop_flag.store(true, Ordering::Relaxed);
            }
            next
        }

        fn stop_stream(&mut self) -> Result<(), String> {
            self.stopped_streams += 1;
            Ok(())
        }
    }

    struct Pump {
        shared: Shared,
        tx: std::sync::mpsc::Sender<CamMsg>,
        rx: std::sync::mpsc::Receiver<CamMsg>,
        flag: Arc<AtomicBool>,
    }

    fn rig() -> Pump {
        let (tx, rx) = std::sync::mpsc::channel();
        Pump { shared: Shared::new(), tx, rx, flag: Arc::new(AtomicBool::new(false)) }
    }

    fn messages(rx: &std::sync::mpsc::Receiver<CamMsg>) -> Vec<String> {
        rx.try_iter()
            .map(|m| match m {
                CamMsg::Status(s) | CamMsg::Trouble(s) | CamMsg::Failed(s) => s,
                CamMsg::Denied => "denied".to_string(),
            })
            .collect()
    }

    #[test]
    fn frames_reach_the_shared_slot_and_the_stream_closes_at_the_end() {
        let rig = rig();
        let mut cam = ScriptedCam::new(&rig.flag);
        cam.frames(vec![Ok(frame(2, 2)), Ok(frame(4, 4))]);
        pump(&mut cam, &rig.tx, &rig.shared, &rig.flag, &egui::Context::default(), Duration::ZERO);
        let last = rig.shared.raw.lock().ok().and_then(|slot| slot.as_ref().map(|f| (f.width, f.height)));
        assert_eq!(last, Some((4, 4)), "the newest picture wins");
        assert_eq!(cam.stopped_streams, 1, "the stream is closed once");
        assert!(messages(&rig.rx).contains(&"Camera started!".to_string()));
    }

    #[test]
    fn a_stream_that_never_opens_is_a_failure_not_a_loop() {
        let rig = rig();
        let mut cam = ScriptedCam::new(&rig.flag);
        cam.opens = [Err("no camera".to_string())].into();
        pump(&mut cam, &rig.tx, &rig.shared, &rig.flag, &egui::Context::default(), Duration::ZERO);
        assert_eq!(messages(&rig.rx), ["no camera".to_string()], "one Failed, nothing more");
        assert_eq!(cam.stopped_streams, 0);
    }

    #[test]
    fn a_hundred_misses_reconnects_and_says_so() {
        let rig = rig();
        let mut cam = ScriptedCam::new(&rig.flag);
        let mut script: Vec<Result<Frame, String>> = (0..MISSED_BEFORE_RECONNECT).map(|_| Err("frozen".to_string())).collect();
        script.push(Ok(frame(2, 2)));
        cam.frames(script);
        pump(&mut cam, &rig.tx, &rig.shared, &rig.flag, &egui::Context::default(), Duration::ZERO);
        let said = messages(&rig.rx);
        let trouble = said.iter().filter(|s| s.contains("Reconnecting")).count();
        let restarted = said.iter().filter(|s| *s == "Camera started!").count();
        assert_eq!(trouble, 1, "the person hears about the freeze once: {said:?}");
        assert_eq!(restarted, 2, "started, and started again after the reconnect: {said:?}");
        assert_eq!(cam.stopped_streams, 2, "reconnect stop + final stop");
    }

    #[test]
    fn a_reconnect_that_cannot_open_is_told_apart() {
        let rig = rig();
        let mut cam = ScriptedCam::new(&rig.flag);
        cam.opens = vec![Ok(()), Err("gone".to_string())].into();
        cam.frames((0..MISSED_BEFORE_RECONNECT).map(|_| Err("frozen".to_string())).collect());
        pump(&mut cam, &rig.tx, &rig.shared, &rig.flag, &egui::Context::default(), Duration::ZERO);
        let said = messages(&rig.rx);
        assert!(said.iter().any(|s| s.contains("Can't reach the camera")), "{said:?}");
    }

    #[test]
    fn fewer_misses_than_the_limit_never_reconnects() {
        let rig = rig();
        let mut cam = ScriptedCam::new(&rig.flag);
        let mut script: Vec<Result<Frame, String>> = (0..MISSED_BEFORE_RECONNECT - 1).map(|_| Err("hiccup".to_string())).collect();
        script.push(Ok(frame(2, 2)));
        script.extend((0..MISSED_BEFORE_RECONNECT - 1).map(|_| Err("hiccup".to_string())));
        cam.frames(script);
        pump(&mut cam, &rig.tx, &rig.shared, &rig.flag, &egui::Context::default(), Duration::ZERO);
        let said = messages(&rig.rx);
        assert!(!said.iter().any(|s| s.contains("Reconnecting")), "the counter resets on a good frame: {said:?}");
        assert_eq!(cam.stopped_streams, 1, "only the final close");
    }
}


//! Everything that touches nokhwa and the operating system's camera: querying what is plugged
//! in, the macOS permission dance, and the one object that reads the hardware. This is wiring —
//! the decisions about what to do with a camera (when to reconnect, what to say) live in the
//! parent module, which is tested with a scripted camera instead of a real one.

use super::{Cam, Frame};
use nokhwa::pixel_format::RgbFormat;
use nokhwa::utils::{CameraIndex, RequestedFormat, RequestedFormatType};
use nokhwa::Camera;
use std::time::Duration;

/// Everything plugged in, exactly as the system reports it. Which of them the app may use
/// is the parent module's decision — this is the hardware question and nothing more.
fn query_inputs() -> Vec<nokhwa::utils::CameraInfo> {
    nokhwa::query(nokhwa::utils::ApiBackend::Auto).unwrap_or_default()
}

pub fn list_cameras() -> Vec<String> {
    super::usable(query_inputs(), |i| i.human_name()).into_iter().map(|i| i.human_name()).collect()
}

/// True once the system lets this process use the camera. On a mac the first use asks the person,
/// and the answer takes a moment — wait for it, but not forever.
#[cfg(target_os = "macos")]
pub fn permitted(stopped: &dyn Fn() -> bool) -> bool {
    use std::sync::atomic::{AtomicU8, Ordering};
    static ANSWER: AtomicU8 = AtomicU8::new(0); // 0 waiting, 1 allowed, 2 refused
    ANSWER.store(0, Ordering::Relaxed);
    nokhwa::nokhwa_initialize(|ok| ANSWER.store(if ok { 1 } else { 2 }, Ordering::Relaxed));
    let mut waited = 0;
    while ANSWER.load(Ordering::Relaxed) == 0 && !nokhwa::nokhwa_check() && waited < 600 && !stopped() {
        std::thread::sleep(Duration::from_millis(200));
        waited += 1;
    }
    nokhwa::nokhwa_check()
}

#[cfg(not(target_os = "macos"))]
pub fn permitted(_stopped: &dyn Fn() -> bool) -> bool {
    true
}

/// The real camera behind the `Cam` seam: every call forwards to nokhwa, nothing more.
pub struct NokhwaCam(Camera);

pub fn connect(index: usize) -> Result<NokhwaCam, String> {
    let fmt = RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestFrameRate);
    let usable = super::usable(query_inputs(), |i| i.human_name());
    let index = match super::chosen(&usable, index) {
        super::Choice::Usable(info) => info.index().clone(),
        super::Choice::Raw(raw) => CameraIndex::Index(raw as u32),
    };
    Camera::new(index, fmt).map(NokhwaCam).map_err(|e| e.to_string())
}

impl Cam for NokhwaCam {
    fn open_stream(&mut self) -> Result<(), String> {
        self.0.open_stream().map_err(|e| e.to_string())
    }

    fn frame(&mut self) -> Result<Frame, String> {
        let img = self.0.frame().and_then(|f| f.decode_image::<RgbFormat>()).map_err(|e| e.to_string())?;
        Ok(Frame { width: img.width() as usize, height: img.height() as usize, rgb: img.into_raw() })
    }

    fn stop_stream(&mut self) -> Result<(), String> {
        self.0.stop_stream().map_err(|e| e.to_string())
    }
}

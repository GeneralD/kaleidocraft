//! Sends the finished picture to the "OBS Virtual Camera" that OBS installs on macOS, so
//! meeting apps can pick it like any webcam. OBS only has to be installed and its virtual
//! camera switched on once (that installs the system extension); it need not be running.
//!
//! The device is a CoreMediaIO camera extension with two streams: a source that meeting apps
//! read, and a sink that takes frames from a program like this one.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

/// Name meeting apps show. Also used to keep the device out of our own camera list.
pub const DEVICE_NAME: &str = "OBS Virtual Camera";

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Starting,
    Live,
    /// This Mac has no OBS virtual camera.
    Missing,
    Failed(String),
}

impl State {
    /// Nothing is open and nothing is on its way, so opening it again could help.
    pub fn is_closed(&self) -> bool {
        matches!(self, State::Missing | State::Failed(_))
    }
}

pub(crate) struct Picture {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) rgb: Vec<u8>,
}

/// Only the newest picture waits to be sent, so a slow moment never builds up a delay.
#[derive(Default)]
struct Slot {
    picture: Option<Picture>,
    /// The black picture that follows the one that waits, so that a last picture is sent before
    /// the others are shown black, not instead of it.
    then_black: bool,
    stop: bool,
}

struct Shared {
    slot: Mutex<Slot>,
    wake: Condvar,
    state: Mutex<State>,
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct VirtualCamera {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl VirtualCamera {
    /// Connect on a thread of its own; `changed` is called whenever `state()` changes.
    pub fn start(changed: impl Fn() + Send + 'static) -> Self {
        #[cfg(target_os = "macos")]
        return Self::start_with(changed, || mac::CmioSink::open());
        #[cfg(not(target_os = "macos"))]
        Self::start_with(changed, || -> Result<Option<Never>, String> { Err("The virtual camera is only available on macOS.".into()) })
    }

    /// `start` apart from the device: the tests hand in a scripted answer instead of the OBS
    /// camera extension, so pushes, blanks and the goodbye are covered end to end.
    pub(crate) fn start_with<S: Sink + 'static>(changed: impl Fn() + Send + 'static, open: impl FnOnce() -> Result<Option<S>, String> + Send + 'static) -> Self {
        let shared = Arc::new(Shared { slot: Mutex::default(), wake: Condvar::new(), state: Mutex::new(State::Starting) });
        let inner = shared.clone();
        let thread = std::thread::spawn(move || drive(&inner, &changed, open));
        VirtualCamera { shared, thread: Some(thread) }
    }

    pub fn state(&self) -> State {
        locked(&self.shared.state).clone()
    }

    pub fn push(&self, rgb: &[u8], width: usize, height: usize) {
        if width == 0 || height == 0 || rgb.len() != width * height * 3 || self.state() != State::Live {
            return;
        }
        let mut slot = locked(&self.shared.slot);
        slot.picture = Some(Picture { width, height, rgb: rgb.to_vec() });
        slot.then_black = false;
        drop(slot);
        self.shared.wake.notify_one();
    }

    /// A black picture, so the others in a meeting do not keep seeing the last one.
    pub fn blank(&self) {
        let mut slot = locked(&self.shared.slot);
        // A picture still waiting to be sent goes first.
        if slot.picture.as_ref().is_some_and(|p| (p.width, p.height) != (1, 1)) {
            slot.then_black = true;
            return;
        }
        drop(slot);
        self.push(&[0; 3], 1, 1);
    }
}

impl Drop for VirtualCamera {
    fn drop(&mut self) {
        locked(&self.shared.slot).stop = true;
        self.shared.wake.notify_one();
        if self.thread.take().is_some_and(|t| t.join().is_err()) {
            eprintln!("virtual camera: the sending thread stopped unexpectedly");
        }
    }
}

fn next_picture(shared: &Shared) -> Option<Picture> {
    let mut slot = shared
        .wake
        .wait_while(locked(&shared.slot), |s| s.picture.is_none() && !s.stop)
        .unwrap_or_else(PoisonError::into_inner);
    if slot.stop {
        return None;
    }
    let taken = slot.picture.take();
    if std::mem::take(&mut slot.then_black) {
        slot.picture = Some(Picture { width: 1, height: 1, rgb: vec![0; 3] });
    }
    taken
}

/// A skipped camera picture is replaced by the next one. Nothing follows the black one, so it goes
/// back to wait, unless a newer picture has arrived meanwhile.
fn wait_again(shared: &Shared, picture: Picture) {
    if (picture.width, picture.height) == (1, 1) {
        locked(&shared.slot).picture.get_or_insert(picture);
    }
}

/// What the sending loop needs from the device behind it: one picture in, and whether it was
/// taken or skipped. The CoreMediaIO device in production — thin forwarding in `vcam::mac` —
/// and a script in the tests, so every transition of the loop is covered without OBS.
pub(crate) trait Sink {
    fn send(&mut self, picture: &Picture) -> Result<bool, String>;
}

/// A sink that never sends a thing: it exists so the non-macOS fallback has a type to name —
/// the device query there always answers with the platform error before any sink exists.
#[cfg(not(target_os = "macos"))]
struct Never;

#[cfg(not(target_os = "macos"))]
impl Sink for Never {
    fn send(&mut self, _picture: &Picture) -> Result<bool, String> {
        Ok(false)
    }
}

/// The loop's whole life: open, report, send until stopped. Apart from the device so the
/// state transitions are testable; `open` is the production device query in `run` and a
/// scripted answer in the tests.
fn drive<S: Sink>(shared: &Shared, changed: &dyn Fn(), open: impl FnOnce() -> Result<Option<S>, String>) {
    let set = |state: State| {
        *locked(&shared.state) = state;
        changed();
    };
    match open() {
        Err(e) => set(State::Failed(e)),
        Ok(None) => set(State::Missing),
        Ok(Some(mut sink)) => {
            set(State::Live);
            while let Some(picture) = next_picture(shared) {
                match sink.send(&picture) {
                    Ok(true) => {}
                    Ok(false) => wait_again(shared, picture),
                    Err(e) => {
                        set(State::Failed(e));
                        return;
                    }
                }
            }
        }
    }
}

/// Fill a BGRA picture from an RGB one: scaled until it covers, then cut evenly on both sides.
fn fill_bgra(src: &Picture, dst: &mut [u8], width: usize, height: usize, stride: usize) {
    let scale = (width as f32 / src.width as f32).max(height as f32 / src.height as f32);
    // For one output position: the two source positions around it and the weight of the second.
    let axis = |d: usize, dlen: usize, slen: usize| {
        let s = ((d as f32 + 0.5 - dlen as f32 / 2.0) / scale + slen as f32 / 2.0 - 0.5).clamp(0.0, (slen - 1) as f32);
        let first = s as usize;
        (first, (first + 1).min(slen - 1), ((s - first as f32) * 256.0) as u32)
    };
    let columns: Vec<_> = (0..width).map(|x| axis(x, width, src.width)).collect();
    let line = src.width * 3;
    for (y, row) in dst.chunks_mut(stride).take(height).enumerate() {
        let (y0, y1, wy) = axis(y, height, src.height);
        let (top, bottom) = (&src.rgb[y0 * line..][..line], &src.rgb[y1 * line..][..line]);
        for (px, &(x0, x1, wx)) in row.chunks_exact_mut(4).take(width).zip(&columns) {
            let mix = |c: usize| {
                let across = |r: &[u8]| u32::from(r[x0 * 3 + c]) * (256 - wx) + u32::from(r[x1 * 3 + c]) * wx;
                ((across(top) * (256 - wy) + across(bottom) * wy) >> 16) as u8
            };
            px.copy_from_slice(&[mix(2), mix(1), mix(0), 255]);
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_never_replaces_a_picture_that_has_not_been_sent_yet() {
        let shared = Arc::new(Shared { slot: Mutex::default(), wake: Condvar::new(), state: Mutex::new(State::Live) });
        let cam = VirtualCamera { shared: shared.clone(), thread: None };
        cam.push(&[7; 12], 2, 2);
        cam.blank();
        let sizes: Vec<_> = (0..2).filter_map(|_| next_picture(&shared)).map(|p| (p.width, p.height)).collect();
        assert_eq!(sizes, [(2, 2), (1, 1)], "the last picture, then black");
        // A newer picture takes the black one's place.
        cam.push(&[7; 12], 2, 2);
        cam.blank();
        cam.push(&[9; 12], 2, 2);
        assert_eq!(next_picture(&shared).map(|p| p.rgb[0]), Some(9));
        assert!(locked(&shared.slot).picture.is_none(), "no stale black follows it");
    }

    #[test]
    fn only_a_connection_that_did_not_work_out_is_opened_again() {
        assert!(State::Missing.is_closed() && State::Failed("x".into()).is_closed());
        assert!(!State::Starting.is_closed() && !State::Live.is_closed());
    }

    #[test]
    fn a_skipped_black_picture_waits_to_be_sent() {
        let shared = Shared { slot: Mutex::default(), wake: Condvar::new(), state: Mutex::new(State::Live) };
        let width_waiting = || locked(&shared.slot).picture.as_ref().map(|p| p.width);
        wait_again(&shared, Picture { width: 2, height: 1, rgb: vec![0; 6] });
        assert_eq!(width_waiting(), None);
        wait_again(&shared, Picture { width: 1, height: 1, rgb: vec![0; 3] });
        assert_eq!(width_waiting(), Some(1));
    }

    /// A device that plays back a script: answers in order, feeding the next scripted picture
    /// into the slot with every answer — or ending the loop when the script is over. Because the
    /// feeding happens inside `send`, the whole loop runs synchronously in the test thread. What
    /// the device was given is read back through a ledger it shares with the test.
    struct Scripted {
        answers: std::collections::VecDeque<Result<bool, String>>,
        feed: std::collections::VecDeque<Picture>,
        shared: Arc<Shared>,
        taken: Arc<Mutex<Vec<(usize, usize)>>>,
    }

    impl Scripted {
        fn rig(feed: Vec<Picture>, answers: Vec<Result<bool, String>>) -> (Arc<Shared>, Self, Arc<Mutex<Vec<(usize, usize)>>>) {
            let shared = Arc::new(Shared { slot: Mutex::default(), wake: Condvar::new(), state:Mutex::new(State::Starting) });
            let mut feed: std::collections::VecDeque<Picture> = feed.into();
            locked(&shared.slot).picture = feed.pop_front();
            let taken = Arc::new(Mutex::new(vec![]));
            let sink = Scripted { answers: answers.into(), feed, shared: shared.clone(), taken: taken.clone() };
            (shared, sink, taken)
        }
    }

    impl Sink for Scripted {
        fn send(&mut self, picture: &Picture) -> Result<bool, String> {
            locked(&self.taken).push((picture.width, picture.height));
            let answer = self.answers.pop_front().unwrap_or(Ok(true));
            let mut slot = locked(&self.shared.slot);
            // The loop ends only when nothing was fed this round and nothing is left to say:
            // a picture still waiting in the slot must be sent first, and a retried black
            // picture must still get its second answer before the lights go out.
            match self.feed.pop_front() {
                Some(next) => slot.picture = Some(next),
                None if self.answers.is_empty() => slot.stop = true,
                None => {}
            }
            answer
        }
    }

    fn picture(width: usize, height: usize) -> Picture {
        Picture { width, height, rgb: vec![0; width * height * 3] }
    }

    /// A device that only remembers what it was given, for the end-to-end tests: the answer
    /// is always yes, the interest is in what arrives.
    struct Open {
        taken: Arc<Mutex<Vec<(usize, usize)>>>,
    }

    impl Sink for Open {
        fn send(&mut self, picture: &Picture) -> Result<bool, String> {
            locked(&self.taken).push((picture.width, picture.height));
            Ok(true)
        }
    }

    /// `cond` within two seconds, or the test fails rather than hanging.
    fn eventually(cond: impl Fn() -> bool) {
        let start = std::time::Instant::now();
        while !cond() {
            assert!(start.elapsed() < std::time::Duration::from_secs(2), "nothing happened in two seconds");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn started() -> (VirtualCamera, Arc<Mutex<Vec<(usize, usize)>>>) {
        let taken = Arc::new(Mutex::new(vec![]));
        let recording = taken.clone();
        let cam = VirtualCamera::start_with(|| {}, move || Ok(Some(Open { taken: recording })));
        eventually(|| cam.state() == State::Live);
        (cam, taken)
    }

    #[test]
    fn pushed_pictures_reach_the_device_end_to_end() {
        let (cam, taken) = started();
        cam.push(&[9; 12], 2, 2);
        eventually(|| !locked(&taken).is_empty());
        assert_eq!(locked(&taken).first().copied(), Some((2, 2)));
    }

    #[test]
    fn a_picture_of_the_wrong_shape_never_leaves() {
        let (cam, taken) = started();
        cam.push(&[9; 11], 2, 2);
        cam.push(&[9; 12], 2, 2);
        eventually(|| !locked(&taken).is_empty());
        assert_eq!(locked(&taken).len(), 1, "only the well-formed picture went");
    }

    #[test]
    fn the_blank_goodbye_reaches_the_device() {
        let (cam, taken) = started();
        cam.blank();
        eventually(|| locked(&taken).contains(&(1, 1)));
    }

    #[test]
    fn nothing_goes_before_the_device_is_live() {
        // The device holds its answer until the test opens the gate, so the push below is
        // provably made against a camera that is still starting.
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let waiting = gate.clone();
        let taken = Arc::new(Mutex::new(vec![]));
        let recording = taken.clone();
        let cam = VirtualCamera::start_with(|| {}, move || {
            let (lock, wake) = &*waiting;
            let mut open = lock.lock().unwrap_or_else(PoisonError::into_inner);
            while !*open {
                open = wake.wait(open).unwrap_or_else(PoisonError::into_inner);
            }
            Ok(Some(Open { taken: recording }))
        });
        assert_eq!(cam.state(), State::Starting);
        cam.push(&[9; 12], 2, 2);
        assert!(locked(&cam.shared.slot).picture.is_none(), "the slot stays empty while the device is not live");
        let (lock, wake) = &*gate;
        *lock.lock().unwrap_or_else(PoisonError::into_inner) = true;
        wake.notify_one();
        eventually(|| cam.state() == State::Live);
        cam.push(&[9; 12], 2, 2);
        eventually(|| !locked(&taken).is_empty());
    }

    #[test]
    fn a_missing_device_is_reported() {
        let shared = Shared { slot: Mutex::default(), wake: Condvar::new(), state: Mutex::new(State::Starting) };
        drive::<Scripted>(&shared, &|| {}, || Ok(None));
        assert_eq!(locked(&shared.state).clone(), State::Missing);
    }

    #[test]
    fn a_broken_device_is_a_failure_not_a_loop() {
        let shared = Shared { slot: Mutex::default(), wake: Condvar::new(), state: Mutex::new(State::Starting) };
        drive::<Scripted>(&shared, &|| {}, || Err("the extension is off".to_string()));
        assert_eq!(locked(&shared.state).clone(), State::Failed("the extension is off".to_string()));
    }

    #[test]
    fn pictures_reach_the_device_in_order_and_the_loop_goes_live() {
        let (shared, sink, taken) = Scripted::rig(vec![picture(4, 4), picture(8, 8), picture(2, 2)], vec![]);
        let states = Mutex::new(vec![]);
        drive(&shared, &|| locked(&states).push(locked(&shared.state).clone()), || Ok(Some(sink)));
        assert_eq!(locked(&taken).clone(), vec![(4, 4), (8, 8), (2, 2)], "every picture exactly once, in order");
        assert!(locked(&states).contains(&State::Live), "the device went live");
    }

    #[test]
    fn a_skipped_black_picture_is_offered_again() {
        let (shared, sink, taken) = Scripted::rig(vec![picture(1, 1)], vec![Ok(false), Ok(true)]);
        drive(&shared, &|| {}, || Ok(Some(sink)));
        assert_eq!(locked(&taken).clone(), vec![(1, 1), (1, 1)], "skipped once, taken on the retry");
    }

    #[test]
    fn a_skipped_camera_picture_is_dropped_for_the_next_one() {
        let (shared, sink, taken) = Scripted::rig(vec![picture(4, 4)], vec![Ok(false)]);
        drive(&shared, &|| {}, || Ok(Some(sink)));
        assert_eq!(locked(&taken).clone(), vec![(4, 4)], "only the black picture waits to be sent again");
    }

    #[test]
    fn a_device_that_dies_mid_stream_ends_the_loop_as_a_failure() {
        let (shared, sink, taken) = Scripted::rig(vec![picture(4, 4), picture(8, 8)], vec![Err("the camera extension crashed".to_string())]);
        drive(&shared, &|| {}, || Ok(Some(sink)));
        assert_eq!(locked(&taken).clone(), vec![(4, 4)], "nothing after the failure");
        assert_eq!(locked(&shared.state).clone(), State::Failed("the camera extension crashed".to_string()));
    }

    /// A wide output cuts the top and bottom of a tall picture and swaps red and blue.
    #[test]
    fn fills_and_crops() {
        // 2 x 4: the outer rows are green (to be cut away), the middle rows red.
        let rows: [[u8; 3]; 4] = [[0, 255, 0], [255, 0, 0], [255, 0, 0], [0, 255, 0]];
        let src = Picture { width: 2, height: 4, rgb: rows.iter().flat_map(|c| c.repeat(2)).collect() };
        let mut out = vec![0; 4 * 2 * 4];
        fill_bgra(&src, &mut out, 4, 2, 16);
        assert!(out.chunks(4).all(|p| p[2] > 180 && p[3] == 255), "{out:?}");
    }
}

#[cfg(target_os = "macos")]
mod mac;

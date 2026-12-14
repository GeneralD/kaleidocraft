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

struct Picture {
    width: usize,
    height: usize,
    rgb: Vec<u8>,
}

/// Only the newest picture waits to be sent, so a slow moment never builds up a delay.
#[derive(Default)]
struct Slot {
    picture: Option<Picture>,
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
        let shared = Arc::new(Shared { slot: Mutex::default(), wake: Condvar::new(), state: Mutex::new(State::Starting) });
        let inner = shared.clone();
        let thread = std::thread::spawn(move || run(&inner, &changed));
        VirtualCamera { shared, thread: Some(thread) }
    }

    pub fn state(&self) -> State {
        locked(&self.shared.state).clone()
    }

    pub fn push(&self, rgb: &[u8], width: usize, height: usize) {
        if width == 0 || height == 0 || rgb.len() != width * height * 3 || self.state() != State::Live {
            return;
        }
        locked(&self.shared.slot).picture = Some(Picture { width, height, rgb: rgb.to_vec() });
        self.shared.wake.notify_one();
    }

    /// A black picture, so the others in a meeting do not keep seeing the last one.
    pub fn blank(&self) {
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

#[cfg(target_os = "macos")]
fn next_picture(shared: &Shared) -> Option<Picture> {
    let mut slot = shared
        .wake
        .wait_while(locked(&shared.slot), |s| s.picture.is_none() && !s.stop)
        .unwrap_or_else(PoisonError::into_inner);
    if slot.stop {
        return None;
    }
    slot.picture.take()
}

/// A skipped camera picture is replaced by the next one. Nothing follows the black one, so it goes
/// back to wait, unless a newer picture has arrived meanwhile.
fn wait_again(shared: &Shared, picture: Picture) {
    if (picture.width, picture.height) == (1, 1) {
        locked(&shared.slot).picture.get_or_insert(picture);
    }
}

fn run(shared: &Shared, changed: &dyn Fn()) {
    let set = |state: State| {
        *locked(&shared.state) = state;
        changed();
    };
    #[cfg(target_os = "macos")]
    match mac::Sink::open() {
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
    #[cfg(not(target_os = "macos"))]
    set(State::Failed("The virtual camera is only available on macOS.".into()));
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

#[cfg(target_os = "macos")]
mod mac {
    //! The few CoreMediaIO / CoreMedia / CoreVideo calls needed to hand frames to a sink stream.

    use super::{DEVICE_NAME, Picture, fill_bgra};
    use std::ffi::{CStr, c_char, c_void};
    use std::ptr::{null, null_mut};
    use std::time::Duration;

    /// Device id OBS builds its camera extension with (public in the OBS build presets).
    const OBS_DEVICE_UID: &str = "7626645E-4425-469E-9D8B-97E0FA59AC75";
    /// Size the extension declares for its streams.
    const WIDTH: usize = 1920;
    const HEIGHT: usize = 1080;

    const fn four(code: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*code)
    }
    const SYSTEM_OBJECT: u32 = 1;
    const DEVICES: u32 = four(b"dev#");
    const DEVICE_UID: u32 = four(b"uid ");
    const STREAMS: u32 = four(b"stm#");
    const GLOBAL: u32 = four(b"glob");
    const BGRA: i32 = four(b"BGRA") as i32;
    const UTF8: u32 = 0x0800_0100;
    const SINT32: isize = 3;

    type Ref = *const c_void;
    type Status = i32;

    #[repr(C)]
    struct Address {
        selector: u32,
        scope: u32,
        element: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Time {
        value: i64,
        timescale: i32,
        flags: u32,
        epoch: i64,
    }
    const NO_TIME: Time = Time { value: 0, timescale: 0, flags: 0, epoch: 0 };

    #[repr(C)]
    struct Timing {
        duration: Time,
        presentation: Time,
        decode: Time,
    }

    #[repr(C)]
    struct Opaque {
        _private: [u8; 0],
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFTypeDictionaryKeyCallBacks: Opaque;
        static kCFTypeDictionaryValueCallBacks: Opaque;
        fn CFRelease(object: Ref);
        fn CFStringGetCString(string: Ref, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
        fn CFNumberCreate(allocator: Ref, kind: isize, value: *const c_void) -> Ref;
        fn CFDictionaryCreate(allocator: Ref, keys: *const Ref, values: *const Ref, count: isize, key_calls: *const Opaque, value_calls: *const Opaque) -> Ref;
    }

    #[link(name = "CoreMediaIO", kind = "framework")]
    unsafe extern "C" {
        fn CMIOObjectGetPropertyDataSize(object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: *mut u32) -> Status;
        fn CMIOObjectGetPropertyData(object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: u32, used: *mut u32, data: *mut c_void) -> Status;
        fn CMIOStreamCopyBufferQueue(stream: u32, altered: extern "C" fn(u32, *mut c_void, *mut c_void), context: *mut c_void, queue: *mut Ref) -> Status;
        fn CMIODeviceStartStream(device: u32, stream: u32) -> Status;
        fn CMIODeviceStopStream(device: u32, stream: u32) -> Status;
    }

    #[link(name = "CoreVideo", kind = "framework")]
    unsafe extern "C" {
        static kCVPixelBufferPixelFormatTypeKey: Ref;
        static kCVPixelBufferWidthKey: Ref;
        static kCVPixelBufferHeightKey: Ref;
        static kCVPixelBufferIOSurfacePropertiesKey: Ref;
        fn CVPixelBufferPoolCreate(allocator: Ref, pool_attributes: Ref, buffer_attributes: Ref, pool: *mut Ref) -> Status;
        fn CVPixelBufferPoolCreatePixelBuffer(allocator: Ref, pool: Ref, buffer: *mut Ref) -> Status;
        fn CVPixelBufferLockBaseAddress(buffer: Ref, flags: u64) -> Status;
        fn CVPixelBufferUnlockBaseAddress(buffer: Ref, flags: u64) -> Status;
        fn CVPixelBufferGetBaseAddress(buffer: Ref) -> *mut u8;
        fn CVPixelBufferGetBytesPerRow(buffer: Ref) -> usize;
    }

    #[link(name = "CoreMedia", kind = "framework")]
    unsafe extern "C" {
        fn CMClockGetHostTimeClock() -> Ref;
        fn CMClockGetTime(clock: Ref) -> Time;
        fn CMVideoFormatDescriptionCreateForImageBuffer(allocator: Ref, image: Ref, format: *mut Ref) -> Status;
        fn CMSampleBufferCreateForImageBuffer(allocator: Ref, image: Ref, ready: u8, make_ready: Ref, context: Ref, format: Ref, timing: *const Timing, sample: *mut Ref) -> Status;
        fn CMSimpleQueueEnqueue(queue: Ref, element: Ref) -> Status;
        fn CMSimpleQueueGetCount(queue: Ref) -> i32;
        fn CMSimpleQueueGetCapacity(queue: Ref) -> i32;
    }

    /// A CoreFoundation object we own; released when dropped.
    struct Owned(Ref);

    impl Owned {
        fn new(object: Ref, what: &str) -> Result<Owned, String> {
            if object.is_null() {
                return Err(format!("macOS could not create the {what}."));
            }
            Ok(Owned(object))
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: `self.0` is a non-null object whose ownership was handed to us.
            unsafe { CFRelease(self.0) }
        }
    }

    fn checked(status: Status, what: &str) -> Result<(), String> {
        if status != 0 {
            return Err(format!("macOS refused to {what} (error {status})."));
        }
        Ok(())
    }

    /// An array property (devices of the system, streams of a device).
    fn object_list(object: u32, selector: u32) -> Vec<u32> {
        let address = Address { selector, scope: GLOBAL, element: 0 };
        let mut size = 0;
        // SAFETY: the address and the out pointers are valid for the whole call.
        if unsafe { CMIOObjectGetPropertyDataSize(object, &address, 0, null(), &mut size) } != 0 {
            return vec![];
        }
        let mut ids = vec![0u32; size as usize / size_of::<u32>()];
        let mut used = 0;
        // SAFETY: `ids` has room for exactly `size` bytes.
        if unsafe { CMIOObjectGetPropertyData(object, &address, 0, null(), size, &mut used, ids.as_mut_ptr().cast()) } != 0 {
            return vec![];
        }
        ids.truncate(used as usize / size_of::<u32>());
        ids
    }

    fn uid_of(device: u32) -> Option<String> {
        let address = Address { selector: DEVICE_UID, scope: GLOBAL, element: 0 };
        let mut string: Ref = null();
        let mut used = 0;
        let size = size_of::<Ref>() as u32;
        // SAFETY: the property is one CFString pointer and `string` has room for it.
        let status = unsafe { CMIOObjectGetPropertyData(device, &address, 0, null(), size, &mut used, (&raw mut string).cast()) };
        if status != 0 || string.is_null() {
            return None;
        }
        let string = Owned(string);
        let mut text = [0 as c_char; 256];
        // SAFETY: `text` is as long as the size passed, and the result is NUL terminated on success.
        if unsafe { CFStringGetCString(string.0, text.as_mut_ptr(), text.len() as isize, UTF8) } == 0 {
            return None;
        }
        // SAFETY: see above.
        Some(unsafe { CStr::from_ptr(text.as_ptr()) }.to_string_lossy().into_owned())
    }

    fn device_with_uid(uid: &str) -> Option<u32> {
        object_list(SYSTEM_OBJECT, DEVICES).into_iter().find(|d| uid_of(*d).is_some_and(|u| u.eq_ignore_ascii_case(uid)))
    }

    fn number(value: i32) -> Result<Owned, String> {
        // SAFETY: a SInt32 number is read from a valid i32.
        Owned::new(unsafe { CFNumberCreate(null(), SINT32, (&raw const value).cast()) }, "number")
    }

    fn dictionary(keys: &[Ref], values: &[Ref]) -> Result<Owned, String> {
        debug_assert_eq!(keys.len(), values.len());
        // SAFETY: both arrays hold `count` CF objects; the dictionary retains them.
        let made = unsafe {
            CFDictionaryCreate(null(), keys.as_ptr(), values.as_ptr(), keys.len() as isize, &raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks)
        };
        Owned::new(made, "settings list")
    }

    fn buffer_pool() -> Result<Owned, String> {
        let (format, width, height, surface) = (number(BGRA)?, number(WIDTH as i32)?, number(HEIGHT as i32)?, dictionary(&[], &[])?);
        // SAFETY: the keys are constants exported by CoreVideo.
        let keys = unsafe { [kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferWidthKey, kCVPixelBufferHeightKey, kCVPixelBufferIOSurfacePropertiesKey] };
        let attributes = dictionary(&keys, &[format.0, width.0, height.0, surface.0])?;
        let mut pool = null();
        // SAFETY: `pool` is a valid out pointer.
        checked(unsafe { CVPixelBufferPoolCreate(null(), null(), attributes.0, &mut pool) }, "prepare frame memory")?;
        Owned::new(pool, "frame memory")
    }

    /// One frame, ready for the queue.
    fn sample(pool: &Owned, picture: &Picture) -> Result<Owned, String> {
        let mut buffer = null();
        // SAFETY: `pool` is a live pixel buffer pool.
        checked(unsafe { CVPixelBufferPoolCreatePixelBuffer(null(), pool.0, &mut buffer) }, "make a frame")?;
        let buffer = Owned::new(buffer, "frame")?;
        // SAFETY: the buffer is locked while its memory is written, and `stride * HEIGHT`
        // is the size of the one plane a BGRA buffer of this height has.
        unsafe {
            checked(CVPixelBufferLockBaseAddress(buffer.0, 0), "open the frame")?;
            let (base, stride) = (CVPixelBufferGetBaseAddress(buffer.0), CVPixelBufferGetBytesPerRow(buffer.0));
            if !base.is_null() {
                fill_bgra(picture, std::slice::from_raw_parts_mut(base, stride * HEIGHT), WIDTH, HEIGHT, stride);
            }
            CVPixelBufferUnlockBaseAddress(buffer.0, 0);
        }
        let mut format = null();
        // SAFETY: `buffer` is live and `format` is a valid out pointer.
        checked(unsafe { CMVideoFormatDescriptionCreateForImageBuffer(null(), buffer.0, &mut format) }, "describe the frame")?;
        let format = Owned::new(format, "frame description")?;
        // SAFETY: the host clock is a constant object owned by the system.
        let now = unsafe { CMClockGetTime(CMClockGetHostTimeClock()) };
        let timing = Timing { duration: NO_TIME, presentation: now, decode: NO_TIME };
        let mut made = null();
        // SAFETY: every input is live; the sample buffer retains the buffer and the format.
        checked(unsafe { CMSampleBufferCreateForImageBuffer(null(), buffer.0, 1, null(), null(), format.0, &timing, &mut made) }, "wrap the frame")?;
        Owned::new(made, "sample")
    }

    /// Put a sample on the queue. The camera extension releases what it takes.
    fn enqueue(queue: &Owned, sample: Owned) -> Result<(), String> {
        // SAFETY: both objects are live.
        checked(unsafe { CMSimpleQueueEnqueue(queue.0, sample.0) }, "queue a frame")?;
        std::mem::forget(sample);
        Ok(())
    }

    extern "C" fn queue_altered(_: u32, _: *mut c_void, _: *mut c_void) {}

    pub struct Sink {
        device: u32,
        stream: u32,
        queue: Owned,
        pool: Owned,
    }

    impl Sink {
        /// The sink stream of OBS's virtual camera; `None` when this Mac has no such camera.
        pub fn open() -> Result<Option<Sink>, String> {
            Sink::open_device(OBS_DEVICE_UID)
        }

        fn open_device(uid: &str) -> Result<Option<Sink>, String> {
            let Some(device) = device_with_uid(uid) else { return Ok(None) };
            // The extension adds its source stream first and its sink stream second.
            let stream = *object_list(device, STREAMS).get(1).ok_or_else(|| format!("{DEVICE_NAME} has no input stream."))?;
            let pool = buffer_pool()?;
            let mut queue = null();
            // SAFETY: the callback is a plain function and needs no context.
            checked(unsafe { CMIOStreamCopyBufferQueue(stream, queue_altered, null_mut(), &mut queue) }, "open the camera's queue")?;
            let queue = Owned::new(queue, "camera queue")?;
            // SAFETY: ids come from the lists above.
            checked(unsafe { CMIODeviceStartStream(device, stream) }, "start the virtual camera")?;
            Ok(Some(Sink { device, stream, queue, pool }))
        }

        /// Whether the picture was taken; `false` when the queue stayed full.
        pub(super) fn send(&mut self, picture: &Picture) -> Result<bool, String> {
            // The queue is tiny; give the camera a moment to take the previous frame, else skip this one.
            for _ in 0..20 {
                // SAFETY: the queue is live.
                if unsafe { CMSimpleQueueGetCount(self.queue.0) < CMSimpleQueueGetCapacity(self.queue.0) } {
                    return enqueue(&self.queue, sample(&self.pool, picture)?).map(|()| true);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(false)
        }
    }

    impl Drop for Sink {
        fn drop(&mut self) {
            // SAFETY: the stream was started by `open`.
            unsafe { CMIODeviceStopStream(self.device, self.stream) };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[link(name = "CoreMedia", kind = "framework")]
        unsafe extern "C" {
            fn CMSimpleQueueCreate(allocator: Ref, capacity: i32, queue: *mut Ref) -> Status;
            fn CMSimpleQueueDequeue(queue: Ref) -> Ref;
            fn CMSampleBufferGetImageBuffer(sample: Ref) -> Ref;
        }

        /// The whole path up to the camera, with an ordinary queue standing in for OBS.
        #[test]
        fn a_frame_reaches_the_queue() -> Result<(), String> {
            let red = Picture { width: 4, height: 3, rgb: [200, 10, 20].repeat(12) };
            let pool = buffer_pool()?;
            let mut queue = null();
            // SAFETY: valid out pointer.
            checked(unsafe { CMSimpleQueueCreate(null(), 1, &mut queue) }, "make a queue")?;
            let queue = Owned::new(queue, "queue")?;
            enqueue(&queue, sample(&pool, &red)?)?;
            // SAFETY: we take back the sample we put in and own it again.
            let taken = Owned::new(unsafe { CMSimpleQueueDequeue(queue.0) }, "queued sample")?;
            // SAFETY: the image buffer lives as long as the sample; it is locked while read.
            unsafe {
                let image = CMSampleBufferGetImageBuffer(taken.0);
                checked(CVPixelBufferLockBaseAddress(image, 1), "open the frame")?;
                let base = CVPixelBufferGetBaseAddress(image);
                let stride = CVPixelBufferGetBytesPerRow(image);
                let last = std::slice::from_raw_parts(base.add(stride * (HEIGHT - 1) + (WIDTH - 1) * 4), 4).to_vec();
                CVPixelBufferUnlockBaseAddress(image, 1);
                assert_eq!(last, [20, 10, 200, 255]);
            }
            Ok(())
        }

        #[test]
        fn an_unknown_device_is_not_found() {
            assert_eq!(device_with_uid("00000000-0000-0000-0000-000000000000"), None);
        }

        #[test]
        fn a_mac_without_the_camera_is_not_a_failure() {
            assert!(matches!(Sink::open_device("00000000-0000-0000-0000-000000000000"), Ok(None)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

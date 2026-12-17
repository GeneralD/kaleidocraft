//! The Swift side of live captions (`Captions.swift`), called through C functions.
//! Wiring only — what the captions say and when is decided in the parent module.

use super::{Bitmap, Heard, Hearing, Painter};
use std::ffi::{CStr, CString, c_char};

unsafe extern "C" {
    fn kc_captions_available() -> bool;
    fn kc_captions_start(locale: *const c_char);
    fn kc_captions_stop();
    fn kc_captions_poll(buffer: *mut c_char, capacity: i32, done: *mut bool) -> i32;
    fn kc_captions_status(buffer: *mut c_char, capacity: i32) -> i32;
    fn kc_captions_raster(
        text: *const c_char,
        max_width: i32,
        font_px: i32,
        width: *mut i32,
        height: *mut i32,
    ) -> *mut u8;
    fn kc_captions_free(pixels: *mut u8);
}

const CAPACITY: usize = 4096;

pub struct Speech;

impl Hearing for Speech {
    fn available(&self) -> bool {
        // SAFETY: a plain query with no arguments.
        unsafe { kc_captions_available() }
    }

    fn start(&mut self, locale: &str) -> Result<(), String> {
        let locale = CString::new(locale).map_err(|_| "The language in the settings is not valid. Pick one again.".to_string())?;
        // SAFETY: the string outlives the call, and Swift copies what it keeps.
        unsafe { kc_captions_start(locale.as_ptr()) };
        Ok(())
    }

    fn stop(&mut self) {
        // SAFETY: a plain call with no arguments.
        unsafe { kc_captions_stop() }
    }

    fn poll(&mut self) -> Vec<Heard> {
        std::iter::from_fn(|| {
            let mut buffer = vec![0 as c_char; CAPACITY];
            let mut done = false;
            // SAFETY: the buffer holds CAPACITY bytes and Swift writes at most that many, ending with a zero.
            let length =
                unsafe { kc_captions_poll(buffer.as_mut_ptr(), CAPACITY as i32, &mut done) };
            (length >= 0).then(|| Heard {
                text: text_of(&buffer),
                done,
            })
        })
        .collect()
    }

    fn status(&mut self) -> String {
        let mut buffer = vec![0 as c_char; CAPACITY];
        // SAFETY: as in `poll`.
        unsafe { kc_captions_status(buffer.as_mut_ptr(), CAPACITY as i32) };
        text_of(&buffer)
    }
}

fn text_of(buffer: &[c_char]) -> String {
    // SAFETY: Swift ended the text with a zero inside the buffer.
    unsafe { CStr::from_ptr(buffer.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

pub struct SystemFont;

impl Painter for SystemFont {
    fn paint(&self, text: &str, max_width: usize, font_px: usize) -> Option<Bitmap> {
        let text = CString::new(text).ok()?;
        let (mut width, mut height) = (0, 0);
        // SAFETY: the text lives through the call; the out-values are written before the pointer is returned.
        let pixels = unsafe {
            kc_captions_raster(
                text.as_ptr(),
                i32::try_from(max_width).ok()?,
                i32::try_from(font_px).ok()?,
                &mut width,
                &mut height,
            )
        };
        if pixels.is_null() {
            return None;
        }
        let (width, height) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
        // SAFETY: Swift allocated width × height RGBA pixels, which are copied out and then released.
        let rgba = unsafe { std::slice::from_raw_parts(pixels, width * height * 4) }.to_vec();
        // SAFETY: `pixels` came from `kc_captions_raster` and is not used again.
        unsafe { kc_captions_free(pixels) };
        Some(Bitmap {
            width,
            height,
            rgba,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_font_draws_japanese_on_a_band() -> Result<(), Box<dyn std::error::Error>> {
        let bitmap = SystemFont.paint("こんにちは。今日はいい天気ですね。会議を始めましょう。", 640, 32).ok_or("nothing drawn")?;
        assert!(bitmap.width <= 640 && bitmap.height >= 32);
        assert_eq!(bitmap.rgba.len(), bitmap.width * bitmap.height * 4);
        // The band is dark and clear-ish, the letters are white.
        assert!(bitmap.rgba.chunks(4).any(|p| p[3] > 0 && p[3] < 255));
        assert!(bitmap.rgba.chunks(4).any(|p| p[0] > 200 && p[3] > 200));
        if let Ok(dir) = std::env::var("KC_CAPTIONS_DUMP") {
            image::RgbaImage::from_raw(bitmap.width as u32, bitmap.height as u32, bitmap.rgba).ok_or("bad size")?.save(format!("{dir}/telop.png"))?;
        }
        Ok(())
    }

    #[test]
    fn an_empty_width_draws_nothing() {
        assert!(SystemFont.paint("x", 10, 32).is_none());
    }

    #[test]
    fn a_language_name_with_a_nul_is_refused_not_started() {
        let refused = Speech.start("ja\0JP").expect_err("a NUL cannot be passed on");
        assert!(refused.contains("not valid"));
    }

    #[test]
    fn availability_is_a_plain_answer() {
        let _ = Speech.available();
    }

    /// By hand: `cargo test captions::mac::tests::listens -- --ignored --nocapture`, then speak.
    #[test]
    #[ignore = "needs the microphone and a person speaking"]
    fn listens() {
        let mut speech = Speech;
        assert!(speech.start(&std::env::var("KC_CAPTIONS_LOCALE").unwrap_or_default()).is_ok());
        let seen = (0..40)
            .flat_map(|_| {
                std::thread::sleep(std::time::Duration::from_millis(500));
                println!("status: {}", speech.status());
                speech.poll()
            })
            .inspect(|h| println!("heard: {h:?}"))
            .count();
        speech.stop();
        println!("{seen} pieces heard");
    }
}

//! Live captions: what the person says, shown as a telop over the picture that is sent.
//!
//! Recognition runs on this Mac only (Apple's SpeechAnalyzer, macOS 26 and later), so nothing
//! of the voice leaves the computer. The operating system is reached through two seams,
//! [`Hearing`] and [`Painter`], which `captions/mac.rs` fills in; everything decided here —
//! what the telop says, how long it stays, where it is put on the picture — is tested with
//! scripted stand-ins.

#[cfg(target_os = "macos")]
mod mac;
pub mod styles;

use styles::{Style, style_of};

use std::time::{Duration, Instant};

/// How long the last words stay up once nothing new is heard.
pub const HOLD: Duration = Duration::from_secs(4);
/// The telop shows at most this many characters: the end of what was said.
const MAX_CHARS: usize = 56;

/// One piece of recognized speech. `done` marks a settled sentence; until then it may be reworded.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub text: String,
    pub done: bool,
}

/// What the listener is doing, as the settings show it.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Off,
    /// Getting ready: asking for the microphone, fetching the language model.
    Preparing(String),
    Listening,
    Failed(String),
}

/// The speech recognizer behind the captions.
pub trait Hearing {
    /// Whether this computer can recognize speech on its own (macOS 26 or later).
    fn available(&self) -> bool;
    /// Begin listening in `locale` ("ja-JP"); empty is the language the computer is set to.
    fn start(&mut self, locale: &str) -> Result<(), String>;
    fn stop(&mut self);
    /// Everything recognized since the last call, oldest first.
    fn poll(&mut self) -> Vec<Heard>;
    /// How the listener is doing, as the status line the recognizer reports.
    fn status(&mut self) -> String;
}

/// A line of text as a picture: RGBA with premultiplied alpha, top row first.
#[derive(Clone, Debug, PartialEq)]
pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Draws the telop's text with the system font.
pub trait Painter {
    /// `text` in the look of `style`, wrapped to `max_width` pixels at a font size of `font_px`;
    /// `None` when it cannot be drawn.
    fn paint(&self, text: &str, max_width: usize, font_px: usize, style: &Style) -> Option<Bitmap>;
}

/// The recognizer's status line as a [`State`]: "listening", "preparing:<what>" or "error:<why>".
pub fn parsed_status(line: &str) -> State {
    match line.split_once(':') {
        Some(("preparing", what)) => State::Preparing(what.to_string()),
        Some(("error", why)) => State::Failed(why.to_string()),
        _ if line == "listening" => State::Listening,
        // "idle" right after a start is the moment before the listener reports in.
        _ => State::Preparing("Starting".into()),
    }
}

/// The last `MAX_CHARS` characters, starting at a sentence when one begins inside them.
fn tail(text: &str) -> &str {
    let text = text.trim();
    let count = text.chars().count();
    if count <= MAX_CHARS {
        return text;
    }
    let start = text.char_indices().nth(count - MAX_CHARS).map_or(0, |(i, _)| i);
    // A sentence that begins inside the kept part reads better than one cut in the middle.
    // The text before the cut is looked at too: a point right after a digit at the cut is a decimal point.
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let ends = |c: char| matches!(c, '。' | '！' | '？' | '.' | '!' | '?');
    let closes = |c: char| matches!(c, '」' | '』' | '）' | '】' | ')' | '"' | '\'' | '”' | '’');
    let digit = |n: Option<usize>| n.and_then(|n| chars.get(n)).is_some_and(|&(_, c)| c.is_ascii_digit());
    chars
        .iter()
        .enumerate()
        .filter(|&(n, &(i, c))| i >= start && ends(c) && !(c == '.' && digit(n.checked_sub(1)) && digit(Some(n + 1))))
        // The sentence starts after the whole run of end marks and closing brackets.
        .filter_map(|(n, _)| chars[n..].iter().take_while(|&&(_, c)| ends(c) || closes(c)).last().map(|&(i, c)| i + c.len_utf8()))
        .find(|&i| i < text.len())
        .map_or(&text[start..], |i| text[i..].trim_start())
}

/// Where the telop's words and timing live.
#[derive(Default)]
struct Telop {
    text: String,
    at: Option<Instant>,
}

impl Telop {
    fn hear(&mut self, heard: Heard, now: Instant) {
        self.text = heard.text;
        self.at = Some(now);
    }

    /// The words on screen at `now`, or `None` once they have been up long enough.
    fn shown(&self, now: Instant) -> Option<&str> {
        let text = tail(&self.text);
        let fresh = self.at.is_some_and(|at| now.saturating_duration_since(at) < HOLD);
        (fresh && !text.is_empty()).then_some(text)
    }
}

/// The drawn telop for some text at some picture width and font size, kept until one changes.
struct Drawn {
    text: String,
    style: &'static str,
    width: usize,
    font: usize,
    bitmap: Option<Bitmap>,
}

pub struct Captions {
    hearing: Box<dyn Hearing>,
    painter: Box<dyn Painter>,
    on: bool,
    locale: String,
    style: &'static Style,
    /// Why listening could not begin, until the next start.
    refused: Option<String>,
    telop: Telop,
    drawn: Option<Drawn>,
}

impl Captions {
    pub fn new(hearing: Box<dyn Hearing>, painter: Box<dyn Painter>) -> Self {
        Self { hearing, painter, on: false, locale: String::new(), style: style_of(""), refused: None, telop: Telop::default(), drawn: None }
    }

    /// This computer's own recognizer and the system font.
    pub fn system() -> Self {
        #[cfg(target_os = "macos")]
        return Self::new(Box::new(mac::Speech), Box::new(mac::SystemFont));
        #[cfg(not(target_os = "macos"))]
        Self::new(Box::new(Unavailable), Box::new(Unavailable))
    }

    /// Captions can be switched on here at all.
    pub fn available(&self) -> bool {
        self.hearing.available()
    }

    #[cfg(test)]
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// The language to recognize ("ja-JP"; empty for the computer's own). A language
    /// chosen while listening takes effect at once.
    pub fn set_locale(&mut self, locale: &str) {
        if locale == self.locale {
            return;
        }
        self.locale = locale.to_string();
        if self.on {
            self.hearing.stop();
            self.begin();
        }
    }

    /// Start or stop listening. Starting twice, or stopping when off, changes nothing.
    pub fn set_on(&mut self, on: bool) {
        if on == self.on {
            return;
        }
        self.on = on && self.hearing.available();
        match self.on {
            true => self.begin(),
            false => {
                self.hearing.stop();
                self.refused = None;
                self.telop = Telop::default();
                self.drawn = None;
            }
        }
    }

    fn begin(&mut self) {
        self.refused = self.hearing.start(&self.locale).err();
    }

    pub fn state(&mut self) -> State {
        match (self.on, &self.refused) {
            (false, _) => State::Off,
            (true, Some(why)) => State::Failed(why.clone()),
            (true, None) => parsed_status(&self.hearing.status()),
        }
    }

    /// Take in what was recognized since the last call. Whether anything was.
    pub fn pump(&mut self, now: Instant) -> bool {
        if !self.on {
            return false;
        }
        let heard = self.hearing.poll();
        let any = !heard.is_empty();
        heard.into_iter().for_each(|h| self.telop.hear(h, now));
        any
    }

    /// Choose the look of the telop by its id.
    pub fn set_style(&mut self, id: &str) {
        self.style = style_of(id);
    }

    /// A picture with `text` on it in the look of `style`, as the telop would be: for the cards that show the looks.
    pub fn sample(&self, style: &Style, text: &str, mut rgb: Vec<u8>, width: usize, height: usize) -> Vec<u8> {
        let font = (height / 9).clamp(12, 64);
        if let Some(bitmap) = self.painter.paint(text, width * 9 / 10, font, style) {
            blend(&mut rgb, width, height, &bitmap, false);
        }
        rgb
    }

    /// Whether there are words on screen at `now`.
    pub fn showing(&self, now: Instant) -> bool {
        self.on && self.telop.shown(now).is_some()
    }

    /// Put the telop on the bottom of `rgb` (a `width` × `height` picture) while it is due.
    /// `mirrored` draws the letters reversed, for a picture that will be shown in a mirror:
    /// the mirror then turns them the right way round.
    pub fn over(&mut self, rgb: &mut [u8], width: usize, height: usize, now: Instant, mirrored: bool) {
        let Some(text) = self.telop.shown(now).map(str::to_owned) else { return };
        let font = (height / 18).clamp(16, 64);
        let style = self.style;
        let stale = self.drawn.as_ref().is_none_or(|d| d.text != text || d.width != width || d.font != font || d.style != style.id);
        if stale {
            let bitmap = self.painter.paint(&text, width * 9 / 10, font, style);
            self.drawn = Some(Drawn { text, style: style.id, width, font, bitmap });
        }
        if let Some(Drawn { bitmap: Some(bitmap), .. }) = &self.drawn {
            blend(rgb, width, height, bitmap, mirrored);
        }
    }
}

/// `rgb` with `bitmap` laid on it at the bottom centre, a little above the edge, left to right
/// reversed when `mirrored`.
fn blend(rgb: &mut [u8], width: usize, height: usize, bitmap: &Bitmap, mirrored: bool) {
    if bitmap.width == 0 || bitmap.height == 0 || rgb.len() != width * height * 3 || bitmap.rgba.len() != bitmap.width * bitmap.height * 4 {
        return;
    }
    let (w, h) = (bitmap.width.min(width), bitmap.height.min(height));
    let (x0, from_x) = ((width - w) / 2, (bitmap.width - w) / 2);
    let y0 = height.saturating_sub(h + height / 20);
    (0..h).for_each(|row| {
        (0..w).for_each(|col| {
            let across = col + from_x;
            let s = (row * bitmap.width + if mirrored { bitmap.width - 1 - across } else { across }) * 4;
            let d = ((y0 + row) * width + x0 + col) * 3;
            let behind = 255 - u32::from(bitmap.rgba[s + 3]);
            (0..3).for_each(|c| rgb[d + c] = (u32::from(bitmap.rgba[s + c]) + u32::from(rgb[d + c]) * behind / 255).min(255) as u8);
        });
    });
}

/// Where there is no recognizer, nothing is offered.
#[cfg(not(target_os = "macos"))]
struct Unavailable;

#[cfg(not(target_os = "macos"))]
impl Hearing for Unavailable {
    fn available(&self) -> bool {
        false
    }
    fn start(&mut self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn stop(&mut self) {}
    fn poll(&mut self) -> Vec<Heard> {
        vec![]
    }
    fn status(&mut self) -> String {
        "idle".into()
    }
}

#[cfg(not(target_os = "macos"))]
impl Painter for Unavailable {
    fn paint(&self, _: &str, _: usize, _: usize, _: &Style) -> Option<Bitmap> {
        None
    }
}

#[cfg(test)]
pub(crate) mod tests;

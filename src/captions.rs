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

use serde::{Deserialize, Serialize};
use styles::{Style, style_of};

use std::time::{Duration, Instant};

/// How long the last words stay up once nothing new is heard.
pub const HOLD: Duration = Duration::from_secs(4);
/// The telop shows at most this many characters: the end of what was said.
const MAX_CHARS: usize = 56;

/// How the words reach the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Fixed at the bottom, the last words for a few seconds.
    #[default]
    Subtitle,
    /// Niconico style: every settled sentence crosses the picture from right to left, in its own row.
    Scroll,
}

/// Where in the picture's width the telop sits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

/// What the captions listen to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// The microphone: what the person says.
    #[default]
    Mic,
    /// The sound this computer plays: the other people on a call.
    Others,
    /// Both, each recognized on its own.
    Both,
}

/// The least and the most of the picture's width the telop may use, in percent.
pub const WIDTH_RANGE: std::ops::RangeInclusive<u8> = 20..=100;
/// What the telop used before the width was a setting.
pub const DEFAULT_WIDTH: u8 = 90;

/// How the telop is laid out on the picture: the mode, and the range of the width it keeps to
/// (for a video call that shows only a part of the picture).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub mode: Mode,
    /// Percent of the picture's width; kept within [`WIDTH_RANGE`].
    pub width_pct: u8,
    pub align: Align,
}

impl Default for Layout {
    fn default() -> Self {
        Self { mode: Mode::Subtitle, width_pct: DEFAULT_WIDTH, align: Align::Center }
    }
}

impl Layout {
    /// The part of a `width`-pixel picture the telop keeps to: where it starts and how wide it is.
    fn region(&self, width: usize) -> (usize, usize) {
        let pct = self.width_pct.clamp(*WIDTH_RANGE.start(), *WIDTH_RANGE.end()) as usize;
        let wide = (width * pct / 100).max(1).min(width.max(1));
        let start = match self.align {
            Align::Left => 0,
            Align::Center => (width.saturating_sub(wide)) / 2,
            Align::Right => width.saturating_sub(wide),
        };
        (start, wide)
    }
}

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
    /// Begin listening to `source` in `locale` ("ja-JP"); empty is the language the computer is set to.
    fn start(&mut self, locale: &str, source: Source) -> Result<(), String>;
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

/// How long a comment takes to cross the width of the telop's range.
const SCROLL: Duration = Duration::from_secs(6);
/// A comment that has not been drawn yet is counted as on screen this long.
const UNSEEN: Duration = Duration::from_secs(12);
/// Comments older than this are forgotten whatever happens.
const KEEP: Duration = Duration::from_secs(40);
/// At most this many comments wait to be drawn.
const MAX_COMMENTS: usize = 40;

/// One settled sentence on its way across the picture (Niconico style).
struct Comment {
    text: String,
    born: Instant,
    /// The row it travels in, chosen when it is first drawn.
    lane: Option<usize>,
    /// How long it is on screen, known once it has been drawn.
    span: Option<Duration>,
    drawn: Option<Rendered>,
}

/// A comment as a picture, for one range width, font size and look.
struct Rendered {
    wrap: usize,
    font: usize,
    style: &'static str,
    bitmap: Option<Bitmap>,
}

impl Comment {
    fn alive(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.born) < self.span.unwrap_or(UNSEEN)
    }

    /// How far across it is, from 0 (about to enter) to 1 (gone).
    fn progress(&self, now: Instant) -> f32 {
        self.span.map_or(0.0, |span| now.saturating_duration_since(self.born).as_secs_f32() / span.as_secs_f32())
    }
}

/// Where the telop's words and timing live.
#[derive(Default)]
struct Telop {
    text: String,
    at: Option<Instant>,
    comments: Vec<Comment>,
}

impl Telop {
    fn hear(&mut self, heard: Heard, now: Instant) {
        if heard.done && !heard.text.trim().is_empty() {
            self.comments.retain(|c| now.saturating_duration_since(c.born) < KEEP);
            if self.comments.len() >= MAX_COMMENTS {
                self.comments.remove(0);
            }
            self.comments.push(Comment { text: heard.text.trim().to_string(), born: now, lane: None, span: None, drawn: None });
        }
        self.text = heard.text;
        self.at = Some(now);
    }

    fn scrolling(&self, now: Instant) -> bool {
        self.comments.iter().any(|c| c.alive(now))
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
    /// The width the text was wrapped to.
    wrap: usize,
    font: usize,
    bitmap: Option<Bitmap>,
}

pub struct Captions {
    hearing: Box<dyn Hearing>,
    painter: Box<dyn Painter>,
    on: bool,
    locale: String,
    source: Source,
    style: &'static Style,
    layout: Layout,
    /// Why listening could not begin, until the next start.
    refused: Option<String>,
    telop: Telop,
    drawn: Option<Drawn>,
}

impl Captions {
    pub fn new(hearing: Box<dyn Hearing>, painter: Box<dyn Painter>) -> Self {
        Self { hearing, painter, on: false, locale: String::new(), source: Source::default(), style: style_of(""), layout: Layout::default(), refused: None, telop: Telop::default(), drawn: None }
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

    /// What to listen to. A change made while listening takes effect at once.
    pub fn set_source(&mut self, source: Source) {
        if source == self.source {
            return;
        }
        self.source = source;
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
        self.refused = self.hearing.start(&self.locale, self.source).err();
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

    /// Choose the mode and the range of width the telop keeps to.
    pub fn set_layout(&mut self, layout: Layout) {
        self.layout = layout;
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
        self.on
            && match self.layout.mode {
                Mode::Subtitle => self.telop.shown(now).is_some(),
                Mode::Scroll => self.telop.scrolling(now),
            }
    }

    /// Put the telop on `rgb` (a `width` × `height` picture) while it is due: the last words at the
    /// bottom, or the comments crossing it.
    /// `mirrored` draws the letters reversed, for a picture that will be shown in a mirror:
    /// the mirror then turns them the right way round.
    pub fn over(&mut self, rgb: &mut [u8], width: usize, height: usize, now: Instant, mirrored: bool) {
        match self.layout.mode {
            Mode::Subtitle => self.subtitle(rgb, width, height, now, mirrored),
            Mode::Scroll => self.scroll(rgb, width, height, now, mirrored),
        }
    }

    fn subtitle(&mut self, rgb: &mut [u8], width: usize, height: usize, now: Instant, mirrored: bool) {
        let Some(text) = self.telop.shown(now).map(str::to_owned) else { return };
        let font = (height / 18).clamp(16, 64);
        let style = self.style;
        let (start, wide) = self.layout.region(width);
        // The default range is what the telop always used: nine tenths of the width, in the middle.
        let wrap = wide;
        let stale = self.drawn.as_ref().is_none_or(|d| d.text != text || d.wrap != wrap || d.font != font || d.style != style.id);
        if stale {
            let bitmap = self.painter.paint(&text, wrap, font, style);
            self.drawn = Some(Drawn { text, style: style.id, wrap, font, bitmap });
        }
        if let Some(Drawn { bitmap: Some(bitmap), .. }) = &self.drawn {
            let slack = wide as i64 - bitmap.width as i64;
            let x = start as i64
                + match self.layout.align {
                    Align::Left => 0,
                    Align::Center => slack / 2,
                    Align::Right => slack,
                };
            let h = bitmap.height.min(height);
            let y = height.saturating_sub(h + height / 20) as i64;
            put(rgb, width, height, bitmap, (x, y), (start as i64, (start + wide) as i64), mirrored);
        }
    }

    fn scroll(&mut self, rgb: &mut [u8], width: usize, height: usize, now: Instant, mirrored: bool) {
        let font = (height / 16).clamp(14, 56);
        let style = self.style;
        let (start, wide) = self.layout.region(width);
        let (left, right) = (start as i64, (start + wide) as i64);
        // A comment is one line however long: the painter only wraps beyond this.
        let wrap = width.max(1) * 8;
        let painter = &self.painter;
        let comments = &mut self.telop.comments;
        comments.iter_mut().for_each(|c| {
            let stale = c.drawn.as_ref().is_none_or(|d| d.wrap != wrap || d.font != font || d.style != style.id);
            if stale {
                c.drawn = Some(Rendered { wrap, font, style: style.id, bitmap: painter.paint(&c.text, wrap, font, style) });
            }
            // How long it takes depends on its length, so that every comment moves at the same speed.
            if c.span.is_none() {
                c.span = c.drawn.as_ref().and_then(|d| d.bitmap.as_ref()).map(|b| SCROLL.mul_f32((wide + b.width) as f32 / wide as f32));
            }
        });
        // What cannot be drawn, and what has crossed over, goes.
        comments.retain(|c| c.drawn.as_ref().is_some_and(|d| d.bitmap.is_some()) && c.alive(now));
        let lane_height = |c: &Comment| c.drawn.as_ref().and_then(|d| d.bitmap.as_ref()).map_or(font, |b| b.height.max(font * 5 / 4));
        let lanes = (height * 17 / 20 / comments.first().map_or(font * 5 / 4, lane_height).max(1)).max(1);
        // The tail of a comment, as far left as it has got.
        let tail = |c: &Comment| -> i64 {
            let bw = c.drawn.as_ref().and_then(|d| d.bitmap.as_ref()).map_or(0, |b| b.width) as i64;
            right - (c.progress(now) * (wide as i64 + bw) as f32) as i64 + bw
        };
        let order: Vec<usize> = (0..comments.len()).filter(|&n| comments[n].lane.is_none()).collect();
        order.into_iter().for_each(|n| {
            // The row whose last comment has left the most room at the right edge.
            let lane = (0..lanes).min_by_key(|&l| comments.iter().filter(|c| c.lane == Some(l)).map(&tail).max().unwrap_or(i64::MIN)).unwrap_or(0);
            comments[n].lane = Some(lane);
        });
        let top = (height / 20) as i64;
        comments.iter().for_each(|c| {
            let (Some(lane), Some(Rendered { bitmap: Some(bitmap), .. })) = (c.lane, &c.drawn) else { return };
            let x = right - (c.progress(now) * (wide + bitmap.width) as f32) as i64;
            let y = top + (lane % lanes * lane_height(c)) as i64;
            if y + bitmap.height as i64 <= height as i64 {
                put(rgb, width, height, bitmap, (x, y), (left, right), mirrored);
            }
        });
    }
}

/// `rgb` with `bitmap` laid on it at the bottom centre, a little above the edge, left to right
/// reversed when `mirrored`.
fn blend(rgb: &mut [u8], width: usize, height: usize, bitmap: &Bitmap, mirrored: bool) {
    let h = bitmap.height.min(height);
    let x = (width as i64 - bitmap.width as i64) / 2;
    let y = height.saturating_sub(h + height / 20) as i64;
    put(rgb, width, height, bitmap, (x, y), (0, width as i64), mirrored);
}

/// `bitmap` laid on `rgb` with its top left corner at `at` (x, y) as the viewer sees the picture,
/// only where the column lies in `columns` (from, up to) and in the picture. When `mirrored`, the
/// viewer sees the picture in a mirror: every column is then put at the place the mirror turns into
/// the viewer's one, which draws the letters reversed in the picture itself.
fn put(rgb: &mut [u8], width: usize, height: usize, bitmap: &Bitmap, at: (i64, i64), columns: (i64, i64), mirrored: bool) {
    if bitmap.width == 0 || bitmap.height == 0 || rgb.len() != width * height * 3 || bitmap.rgba.len() != bitmap.width * bitmap.height * 4 {
        return;
    }
    let (x, y) = at;
    let first = columns.0.max(0).max(x);
    let last = columns.1.min(width as i64).min(x + bitmap.width as i64);
    (0..bitmap.height as i64).filter(|row| (0..height as i64).contains(&(y + row))).for_each(|row| {
        (first..last).for_each(|seen| {
            let col = (seen - x) as usize;
            let s = (row as usize * bitmap.width + col) * 4;
            let at = if mirrored { width as i64 - 1 - seen } else { seen } as usize;
            let d = ((y + row) as usize * width + at) * 3;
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
    fn start(&mut self, _: &str, _: Source) -> Result<(), String> {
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

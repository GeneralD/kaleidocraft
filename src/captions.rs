//! Live captions: what the person and the others on a call say, shown as telops over the
//! picture that is sent, each speaker in a look of its own.
//!
//! Recognition runs on this Mac only (Apple's SpeechAnalyzer, macOS 26 and later), so nothing
//! of the voice leaves the computer. The operating system is reached through two seams,
//! [`Hearing`] and [`Painter`], which `captions/mac.rs` fills in; everything decided here —
//! what the telop says, how long it stays, where it is put on the picture — is tested with
//! scripted stand-ins.

mod echo;
mod language;
#[cfg(target_os = "macos")]
mod mac;
mod recited;
mod speakers;
pub mod styles;

use language::Mac;
pub use speakers::{Arrange, Speaker};
use serde::{Deserialize, Serialize};
use speakers::{Dice, Line};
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
    /// Fixed at the bottom, the last words of each speaker for a few seconds; two speakers are
    /// stacked as [`Arrange`] says.
    #[default]
    Subtitle,
    /// Niconico style: every settled sentence crosses the picture from right to left, in a free
    /// row picked at random.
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

/// How the telop is laid out on the picture: the mode, the range of the width it keeps to
/// (for a video call that shows only a part of the picture), and how the subtitles of two
/// speakers are stacked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub mode: Mode,
    /// Percent of the picture's width; kept within [`WIDTH_RANGE`].
    pub width_pct: u8,
    pub align: Align,
    pub arrange: Arrange,
}

impl Default for Layout {
    fn default() -> Self {
        Self { mode: Mode::Subtitle, width_pct: DEFAULT_WIDTH, align: Align::Center, arrange: Arrange::default() }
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

impl Layout {
    /// Where the subtitle goes: the corner of the bitmap, and the columns it may cover. Along the
    /// bottom, a little above the edge, in the range and on its side.
    fn subtitle_place(&self, bitmap: &Bitmap, width: usize, height: usize) -> ((i64, i64), (i64, i64)) {
        let (start, wide) = self.region(width);
        let slack = wide as i64 - bitmap.width as i64;
        let x = start as i64
            + match self.align {
                Align::Left => 0,
                Align::Center => slack / 2,
                Align::Right => slack,
            };
        let h = bitmap.height.min(height);
        let y = height.saturating_sub(h + height / 20) as i64;
        ((x, y), (start as i64, (start + wide) as i64))
    }
}

/// One piece of recognized speech. `done` marks a settled sentence; until then it may be reworded.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub text: String,
    pub done: bool,
    /// Who said it: the person through the microphone, the others through the sound of this Mac.
    pub speaker: Speaker,
}

/// What the listener is doing, as the settings show it.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Off,
    /// Getting ready: asking for the microphone, fetching the language model.
    Preparing(String),
    Listening,
    /// Listening, but one of two sources has failed (the other keeps going).
    Partial(String),
    Failed(String),
}

/// The speech recognizer behind the captions.
pub trait Hearing {
    /// Whether this computer can recognize speech on its own (macOS 26 or later).
    fn available(&self) -> bool;
    /// Begin listening to `source` in `locale` ("ja-JP"); empty is the language the computer is set to.
    fn start(&mut self, locale: &str, source: Source) -> Result<(), String>;
    fn stop(&mut self);
    /// Everything recognized since the last call, oldest first, each with who said it: only
    /// the speakers of the source listened to.
    fn poll(&mut self) -> Vec<Heard>;
    /// How the listener is doing, as the status line the recognizer reports.
    fn status(&mut self) -> String;
    /// What this computer says of its languages, for "Same as this Mac". Nothing by default.
    fn languages(&self) -> Mac {
        Mac::default()
    }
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

/// The recognizer's status line as a [`State`]: "listening", "preparing:<what>", "partial:<why>" or "error:<why>".
pub fn parsed_status(line: &str) -> State {
    match line.split_once(':') {
        Some(("preparing", what)) => State::Preparing(what.to_string()),
        Some(("error", why)) => State::Failed(why.to_string()),
        Some(("partial", why)) => State::Partial(why.to_string()),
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
/// A comment that has not got a row yet is kept waiting for one this long.
const UNSEEN: Duration = Duration::from_secs(12);
/// A comment is one line however long: the painter only wraps beyond this width.
const SINGLE_LINE: usize = 1 << 20;
/// Comments older than this are forgotten whatever happens.
const KEEP: Duration = Duration::from_secs(40);
/// A comment kept back by the others' partial comes back once that partial is corrected, but only
/// within this long of its words being heard: a partial never finalized cannot bring an old sentence back late.
const RETURN_WITHIN: Duration = Duration::from_secs(30);
/// At most this many comments wait to be drawn.
const MAX_COMMENTS: usize = 40;

/// One settled sentence on its way across the picture (Niconico style).
struct Comment {
    text: String,
    /// Who said it: it is drawn in that speaker's look.
    speaker: Speaker,
    born: Instant,
    /// When its words were heard. It stays, while `born` moves on when the comment starts to cross.
    heard: Instant,
    /// Whether it has been kept back. It then stays so for as long as the others' last words copy it,
    /// however late they come, and their settled copy removes it.
    held: bool,
    /// The row it travels in; none while it waits for a row to be free, or while it is kept back. It
    /// starts to move, and `born` is set again, when it gets one.
    lane: Option<usize>,
    /// How long it is on screen from `born`, as of the last time it was drawn.
    ends: Option<Duration>,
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
    /// Whether it is still waiting for a row or crossing the picture. One decision for the caller that
    /// asks whether anything is on screen and for the drawing alike.
    fn alive(&self, now: Instant) -> bool {
        let age = now.saturating_duration_since(self.born);
        match (self.lane, self.ends) {
            (Some(_), Some(ends)) => age < ends,
            _ => age < UNSEEN,
        }
    }

    /// How many widths of the telop's range it has gone since it started: every comment moves
    /// at the same speed, whatever the range or the picture is.
    fn travelled(&self, now: Instant) -> f32 {
        now.saturating_duration_since(self.born).as_secs_f32() / SCROLL.as_secs_f32()
    }
}

/// Where the telop's words and timing live: the last words of each speaker, and the comments
/// of both on their way across.
#[derive(Default)]
struct Telop {
    lines: [Line; 2],
    comments: Vec<Comment>,
    /// How many pieces of words were heard, over both speakers. A line begins with the number of
    /// its piece, so who began first follows the order of hearing, also among pieces that were
    /// handed over at once and share one moment.
    pieces: u64,
    /// The settled sentences of each speaker: what the other side may be copying.
    settled: [echo::Settled; 2],
}

impl Telop {
    fn hear(&mut self, heard: Heard, now: Instant) {
        let sentence = Some(heard.text.trim().to_string()).filter(|t| heard.done && !t.is_empty());
        self.pieces += 1;
        self.lines[heard.speaker.index()].hear(heard.text, heard.done, now, self.pieces);
        // After the line, so that the others' sentence is not judged by their earlier partial.
        if let Some(sentence) = sentence {
            self.settle(heard.speaker, &sentence, now);
        }
    }

    /// A sentence of `speaker` settled at `now`. The microphone may have taken it up from the
    /// others, so the person's copy is not shown; the others' sentence takes back the person's
    /// comments that copy it, whichever came first. Only their settled sentences remove a comment:
    /// a partial may still be corrected, so it only hides one (`hidden`).
    fn settle(&mut self, speaker: Speaker, text: &str, now: Instant) {
        self.settled[speaker.index()].settle(text, now);
        if speaker == Speaker::Others {
            self.drop_copies(text);
        }
        if speaker == Speaker::Me && self.copied_settled(text, now) {
            return;
        }
        self.comments
            .retain(|c| now.saturating_duration_since(c.born) < KEEP);
        if self.comments.len() >= MAX_COMMENTS {
            self.comments.remove(0);
        }
        self.comments.push(Comment {
            text: text.to_string(),
            speaker,
            born: now,
            heard: now,
            held: false,
            lane: None,
            ends: None,
            drawn: None,
        });
    }

    /// The person's comments that copy what the others said about the time they were heard go.
    /// `said` is the sentence they just settled: it takes a comment kept back whenever it was heard.
    fn drop_copies(&mut self, said: &str) {
        let comments = std::mem::take(&mut self.comments);
        self.comments = comments
            .into_iter()
            .filter(|c| {
                c.speaker != Speaker::Me
                    || !(self.copied_settled(&c.text, c.heard) || c.held && echo::copies(&c.text, said))
            })
            .collect();
    }

    /// Whether `text`, the person's words heard at `at`, copy what the others said about then: their
    /// settled sentences and their last words, heard within the window.
    fn copied(&self, text: &str, at: Instant) -> bool {
        let theirs = &self.lines[Speaker::Others.index()];
        echo::copied_from(
            text,
            at,
            &self.settled[Speaker::Others.index()],
            theirs.heard_at().map(|heard| (heard, theirs.text())),
        )
    }

    /// Whether `text`, heard at `at`, copies a sentence the others have settled.
    fn copied_settled(&self, text: &str, at: Instant) -> bool {
        echo::copied_from(text, at, &self.settled[Speaker::Others.index()], None)
    }

    /// Whether the comment is kept back: the person's, copying what the others say as of now.
    fn hidden(&self, comment: &Comment) -> bool {
        let theirs = &self.lines[Speaker::Others.index()];
        comment.speaker == Speaker::Me
            && (self.copied(&comment.text, comment.heard)
                || comment.held && echo::copies(&comment.text, theirs.text()))
    }

    /// Withdraws the comments kept back as of `now`, once the words are heard: each gives up its row
    /// and waits from `now`, so that it starts over at the right edge when it comes back. A comment
    /// without a row whose words were heard `RETURN_WITHIN` ago or more is let go.
    fn withdraw(&mut self, now: Instant) {
        let kept_back: Vec<bool> = self.comments.iter().map(|c| self.hidden(c)).collect();
        let comments = std::mem::take(&mut self.comments);
        self.comments = comments
            .into_iter()
            .zip(kept_back)
            .map(|(c, kept)| match kept {
                true => Comment { held: true, lane: None, born: now, ..c },
                false => c,
            })
            .filter(|c| c.lane.is_some() || now.saturating_duration_since(c.heard) < RETURN_WITHIN)
            .collect();
    }

    /// Whether the words the person said last are a copy of the others' words.
    fn mic_copies(&self) -> bool {
        let mine = &self.lines[Speaker::Me.index()];
        mine.heard_at()
            .is_some_and(|at| self.copied(mine.text(), at))
    }

    fn scrolling(&self, now: Instant) -> bool {
        self.comments.iter().any(|c| c.alive(now) && !self.hidden(c))
    }

    /// The speakers with words on screen at `now` and their words, top first as `arrange` stacks them.
    fn stacked(&self, now: Instant, arrange: Arrange) -> Vec<(Speaker, &str)> {
        let copying = self.mic_copies();
        let on: Vec<(Speaker, u64)> = Speaker::BOTH
            .into_iter()
            .filter(|&s| s != Speaker::Me || !copying)
            .filter_map(|s| {
                let line = &self.lines[s.index()];
                line.shown(now).and(line.began()).map(|began| (s, began))
            })
            .collect();
        arrange.stacked(&on).into_iter().filter_map(|s| self.lines[s.index()].shown(now).map(|text| (s, text))).collect()
    }

    /// Everything `speaker` said goes: it is no longer listened to.
    fn forget(&mut self, speaker: Speaker) {
        self.lines[speaker.index()] = Line::default();
        self.settled[speaker.index()] = echo::Settled::default();
        self.comments.retain(|c| c.speaker != speaker);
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
    /// The look of each speaker.
    styles: [&'static Style; 2],
    layout: Layout,
    /// Why listening could not begin, until the next start.
    refused: Option<String>,
    telop: Telop,
    /// The drawn subtitle of each speaker.
    drawn: [Option<Drawn>; 2],
    dice: Dice,
}

impl Captions {
    pub fn new(hearing: Box<dyn Hearing>, painter: Box<dyn Painter>) -> Self {
        Self { hearing, painter, on: false, locale: String::new(), source: Source::default(), styles: [style_of(""); 2], layout: Layout::default(), refused: None, telop: Telop::default(), drawn: [None, None], dice: Dice::seeded() }
    }

    /// The rows comments come in at follow `seed`, the same every time.
    #[cfg(test)]
    pub(crate) fn reseed(&mut self, seed: u64) {
        self.dice = Dice::from_seed(seed);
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

    /// What to listen to. A change made while listening takes effect at once. Returns whether
    /// someone is no longer listened to: their words go from the telop, so a picture that already
    /// has them needs drawing again.
    pub fn set_source(&mut self, source: Source) -> bool {
        if source == self.source {
            return false;
        }
        // What a speaker no longer listened to said must not stay on the picture; the words of
        // one who is still listened to stay.
        let gone: Vec<Speaker> = self.source.speakers().iter().copied().filter(|s| !source.speakers().contains(s)).collect();
        self.source = source;
        let someone_gone = !gone.is_empty();
        gone.into_iter().for_each(|s| {
            self.telop.forget(s);
            self.drawn[s.index()] = None;
        });
        if self.on {
            self.hearing.stop();
            self.begin();
        }
        someone_gone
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
                self.drawn = [None, None];
            }
        }
    }

    fn begin(&mut self) {
        let locale = language::resolved(&self.locale, &self.hearing.languages());
        self.refused = self.hearing.start(&locale, self.source).err();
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
        // Every pump, not only where words came in: the wait of a comment kept back is measured from here.
        self.telop.withdraw(now);
        any
    }

    /// Choose the look of what `speaker` says by its id.
    pub fn set_style(&mut self, speaker: Speaker, id: &str) {
        self.styles[speaker.index()] = style_of(id);
    }

    /// Choose the mode and the range of width the telop keeps to.
    pub fn set_layout(&mut self, layout: Layout) {
        self.layout = layout;
    }

    /// A picture with `text` on it in the look of `style`, in the range and on the side that are set, as the telop would be: for the cards that show the looks.
    pub fn sample(&self, style: &Style, text: &str, mut rgb: Vec<u8>, width: usize, height: usize) -> Vec<u8> {
        let font = (height / 9).clamp(12, 64);
        let (_, wide) = self.layout.region(width);
        if let Some(bitmap) = self.painter.paint(text, wide, font, style) {
            let (at, columns) = self.layout.subtitle_place(&bitmap, width, height);
            put(&mut rgb, width, height, &bitmap, at, columns, false);
        }
        rgb
    }

    /// Whether there are words on screen at `now`.
    pub fn showing(&self, now: Instant) -> bool {
        self.on
            && match self.layout.mode {
                Mode::Subtitle => !self.telop.stacked(now, self.layout.arrange).is_empty(),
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
        let font = (height / 18).clamp(16, 64);
        // The default range is what the telop always used: nine tenths of the width, in the middle.
        let (_, wrap) = self.layout.region(width);
        let order: Vec<(Speaker, String)> = self.telop.stacked(now, self.layout.arrange).into_iter().map(|(s, text)| (s, text.to_owned())).collect();
        order.iter().for_each(|(speaker, text)| self.draw(*speaker, text, wrap, font));
        // The lowest one sits where a single subtitle does; each one above it a little higher.
        // One that would run off the top of the picture is left out, with all above it.
        let gap = (font / 4) as i64;
        order.iter().rev().filter_map(|(s, _)| self.drawn[s.index()].as_ref().and_then(|d| d.bitmap.as_ref())).try_fold(0, |lifted, bitmap| {
            let ((x, y), columns) = self.layout.subtitle_place(bitmap, width, height);
            let top = y - lifted;
            if lifted > 0 && top < 0 {
                return None;
            }
            put(rgb, width, height, bitmap, (x, top), columns, mirrored);
            Some(lifted + bitmap.height as i64 + gap)
        });
    }

    /// What `speaker` says, drawn in its look, kept until the words, the width, the font size or the look change.
    fn draw(&mut self, speaker: Speaker, text: &str, wrap: usize, font: usize) {
        let style = self.styles[speaker.index()];
        let slot = &mut self.drawn[speaker.index()];
        let stale = slot.as_ref().is_none_or(|d| d.text != text || d.wrap != wrap || d.font != font || d.style != style.id);
        if stale {
            *slot = Some(Drawn { text: text.to_owned(), style: style.id, wrap, font, bitmap: self.painter.paint(text, wrap, font, style) });
        }
    }

    fn scroll(&mut self, rgb: &mut [u8], width: usize, height: usize, now: Instant, mirrored: bool) {
        let font = (height / 16).clamp(14, 56);
        let styles = self.styles;
        let (start, wide) = self.layout.region(width);
        let (left, right) = (start as i64, (start + wide) as i64);
        let painter = &self.painter;
        let comments = &mut self.telop.comments;
        // What has crossed over, or waited too long for a row, goes before anything is drawn.
        comments.retain(|c| c.alive(now));
        comments.iter_mut().for_each(|c| {
            // Every comment in the look of the one who said it.
            let style = styles[c.speaker.index()];
            let stale = c.drawn.as_ref().is_none_or(|d| d.wrap != SINGLE_LINE || d.font != font || d.style != style.id);
            if stale {
                c.drawn = Some(Rendered { wrap: SINGLE_LINE, font, style: style.id, bitmap: painter.paint(&c.text, SINGLE_LINE, font, style) });
            }
            // A longer comment takes longer to cross, so that every comment moves at the same speed.
            c.ends = c.drawn.as_ref().and_then(|d| d.bitmap.as_ref()).map(|b| SCROLL.mul_f32((wide + b.width) as f32 / wide as f32));
        });
        comments.retain(|c| c.ends.is_some());
        // A comment that is kept back takes no row and is in no other comment's way.
        let hidden: Vec<bool> = self.telop.comments.iter().map(|c| self.telop.hidden(c)).collect();
        let comments = &mut self.telop.comments;
        // Every row is as high as one line is, so that a row never reaches into the next.
        let stride = font * 2;
        let lanes = (height * 17 / 20 / stride).max(1);
        // Where the tail of a comment has got to.
        let tail = |c: &Comment| -> i64 {
            let bw = c.drawn.as_ref().and_then(|d| d.bitmap.as_ref()).map_or(0, |b| b.width) as i64;
            right - (c.travelled(now) * wide as f32) as i64 + bw
        };
        // A comment waits until a row has room at the right edge, and starts there and then: in
        // one of the rows with room, picked at random, so that the comments come in at all heights.
        let dice = &mut self.dice;
        let waiting: Vec<usize> = (0..comments.len()).filter(|&n| !hidden[n] && comments[n].lane.is_none()).collect();
        waiting.into_iter().for_each(|n| {
            let last = |l: usize| comments.iter().zip(&hidden).filter(|(c, kept_back)| !**kept_back && c.lane == Some(l)).map(|(c, _)| tail(c)).max().unwrap_or(i64::MIN);
            let free: Vec<usize> = (0..lanes).filter(|&l| last(l).saturating_add(font as i64) < right).collect();
            if let Some(&lane) = free.get(dice.below(free.len())) {
                comments[n].lane = Some(lane);
                comments[n].born = now;
            }
        });
        let top = (height / 20) as i64;
        let telop = &self.telop;
        telop.comments.iter().filter(|c| !telop.hidden(c)).for_each(|c| {
            let (Some(lane), Some(Rendered { bitmap: Some(bitmap), .. })) = (c.lane, &c.drawn) else { return };
            let x = right - (c.travelled(now) * wide as f32) as i64;
            let y = top + (lane % lanes * stride) as i64;
            if y + bitmap.height as i64 <= height as i64 {
                put(rgb, width, height, bitmap, (x, y), (left, right), mirrored);
            }
        });
    }
}

/// `rgb` with `bitmap` laid on it at the bottom centre, a little above the edge, left to right
/// reversed when `mirrored`.
#[cfg(test)]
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

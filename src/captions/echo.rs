//! Echo: the microphone takes up what the others say from the sound this Mac plays, and the
//! recognizer then writes it down again as the person's own words. Judged by the text and the
//! time only, so it does not depend on the device or on what the system did about the echo.

use std::collections::HashSet;
use std::time::{Duration, Instant};

/// Words of the others count as the source of the person's words only when heard this close in
/// time. A copy follows its original by a few seconds; a repeat said later is the person's own.
const WINDOW: Duration = Duration::from_secs(8);
/// How many settled sentences of each speaker are kept to be copied from; a few cover the window.
pub(super) const KEPT: usize = 8;
/// The fewest characters (spaces and punctuation left out) of the person's words that are judged.
/// A recognizer's partial of a copy ("料金曜日ま") is often this short, so it is judged too.
const MIN_CHARS: usize = 5;
/// The share, in percent, of the person's character pairs that the others said as well. A
/// recognizer that writes a few words differently or drops punctuation still leaves most pairs in
/// common; words of the person's own, about something else, do not come near it.
const SHARE_PCT: usize = 70;
/// Words that only answer the others ("うん", "ええ、そうですね"), in the folded form. Words made of
/// nothing else are never taken for an echo, however much of them the others said.
const BACKCHANNELS: [&str; 15] = [
    "いいですね",
    "いいですか",
    "そうですね",
    "そうですか",
    "そうです",
    "いいえ",
    "いいね",
    "ですね",
    "ですか",
    "そう",
    "うん",
    "ええ",
    "はい",
    "ああ",
    "へえ",
];

/// The settled sentences of one speaker, each with the time it settled: what the other side may copy.
#[derive(Default)]
pub(super) struct Settled(Vec<(String, Instant)>);

impl Settled {
    pub(super) fn settle(&mut self, text: &str, now: Instant) {
        self.0.push((text.to_string(), now));
        let excess = self.0.len().saturating_sub(KEPT);
        self.0.drain(..excess);
    }

    /// The sentences that settled about the time `at`.
    pub(super) fn about(&self, at: Instant) -> impl Iterator<Item = &str> {
        self.0
            .iter()
            .filter(move |&&(_, when)| same_time(when, at))
            .map(|(said, _)| said.as_str())
    }
}

/// Whether `a` and `b` were heard about the same time.
pub(super) fn same_time(a: Instant, b: Instant) -> bool {
    a.max(b).saturating_duration_since(a.min(b)) <= WINDOW
}

/// Whether `words` (the person's) were copied from what the others said about the time `at`: their
/// settled sentences and their last words (`last`, heard at its own time), read as one text, so a
/// copy that spans two of their sentences is found too.
pub(super) fn copied_from(
    words: &str,
    at: Instant,
    settled: &Settled,
    last: Option<(Instant, &str)>,
) -> bool {
    let said: String = settled
        .about(at)
        .chain(
            last.filter(|&(heard, _)| same_time(heard, at))
                .map(|(_, text)| text),
        )
        .collect();
    copies(words, &said)
}

/// Whether `words` (the person's) are, for the most part, what `said` (the others') holds: once the
/// words are long enough to judge and are not only backchannels, `said` must contain at least
/// `SHARE_PCT` of their character pairs.
pub(super) fn copies(words: &str, said: &str) -> bool {
    let mine = folded(words);
    let pairs = pairs_of(&mine);
    let shared = pairs.intersection(&pairs_of(&folded(said))).count();
    mine.len() >= MIN_CHARS && !backchannel(&mine) && shared * 100 >= pairs.len() * SHARE_PCT
}

/// Whether the folded `chars` are nothing but backchannels: they can be cut, start to end, into
/// words of `BACKCHANNELS`.
fn backchannel(chars: &[char]) -> bool {
    // `cut[n]`: whether the first n characters can be cut so.
    let cut = (1..=chars.len()).fold(vec![true], |mut cut, end| {
        let reached = BACKCHANNELS.iter().any(|word| {
            end.checked_sub(word.chars().count()).is_some_and(|start| {
                cut[start] && chars[start..end].iter().copied().eq(word.chars())
            })
        });
        cut.push(reached);
        cut
    });
    cut.last() == Some(&true)
}

/// The characters that carry the words: letters and digits, lower case, katakana as hiragana.
/// Spacing and punctuation differ between recognizers, so they are left out.
fn folded(text: &str) -> Vec<char> {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .map(hiragana)
        .collect()
}

/// Katakana folded to hiragana: recognizers write the same word in either script.
fn hiragana(c: char) -> char {
    match c {
        'ァ'..='ヶ' => char::from_u32(u32::from(c) - 0x60).unwrap_or(c),
        _ => c,
    }
}

/// The distinct neighbouring pairs of characters: the unit a copy is measured in, since Japanese has
/// no spaces to split words by.
fn pairs_of(chars: &[char]) -> HashSet<(char, char)> {
    chars
        .windows(2)
        .filter_map(|pair| match pair {
            [a, b] => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

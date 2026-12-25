//! Two speakers on one picture: the person at this Mac and the others on the call. Who said
//! what, the order their subtitles are stacked in, and the rows their comments cross in.

use super::{HOLD, Source, tail};
use serde::{Deserialize, Serialize};
use std::time::Instant;

/// Who said something: the person at this Mac (heard through the microphone), or the others
/// (heard in the sound this Mac plays). However many others there are, they are one speaker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Speaker {
    #[default]
    Me,
    Others,
}

impl Speaker {
    pub const BOTH: [Speaker; 2] = [Speaker::Me, Speaker::Others];

    /// Who said what the recognizer hands over with a number (`kc_captions_poll` in
    /// `captions/Captions.swift`): 1 is the sound of this Mac, anything else the microphone.
    pub(super) fn from_code(code: i32) -> Self {
        match code {
            1 => Speaker::Others,
            _ => Speaker::Me,
        }
    }

    /// Its place in a pair kept for both speakers.
    pub(super) fn index(self) -> usize {
        match self {
            Speaker::Me => 0,
            Speaker::Others => 1,
        }
    }
}

impl Source {
    /// Who is heard while listening to this source.
    pub fn speakers(self) -> &'static [Speaker] {
        match self {
            Source::Mic => &[Speaker::Me],
            Source::Others => &[Speaker::Others],
            Source::Both => &Speaker::BOTH,
        }
    }
}

/// How the subtitles of the two speakers are stacked while both are on screen. One that is
/// alone on screen sits where a single subtitle does, whatever is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arrange {
    /// The one who began speaking first above, the one who began later below.
    #[default]
    Order,
    /// The others always above, the person always below.
    OthersAbove,
    /// The person always above, the others always below.
    MeAbove,
    /// Only the one who began speaking last: the words of the other go.
    Latest,
}

impl Arrange {
    pub const ALL: [Arrange; 4] = [
        Arrange::Order,
        Arrange::OthersAbove,
        Arrange::MeAbove,
        Arrange::Latest,
    ];

    /// The speakers on screen, top first. `on` holds each one with the piece of words its words
    /// on screen began with, counted over both speakers: the lower number began first.
    pub(super) fn stacked(self, on: &[(Speaker, u64)]) -> Vec<Speaker> {
        let fixed = |order: [Speaker; 2]| {
            order
                .into_iter()
                .filter(|s| on.iter().any(|(o, _)| o == s))
                .collect()
        };
        let mut by_start = on.to_vec();
        by_start.sort_by_key(|&(_, began)| began);
        match self {
            Arrange::Order => by_start.into_iter().map(|(s, _)| s).collect(),
            Arrange::OthersAbove => fixed([Speaker::Others, Speaker::Me]),
            Arrange::MeAbove => fixed([Speaker::Me, Speaker::Others]),
            Arrange::Latest => by_start.last().map(|&(s, _)| s).into_iter().collect(),
        }
    }
}

/// What one speaker said last, and when.
#[derive(Default)]
pub(super) struct Line {
    text: String,
    /// When the last words were heard.
    at: Option<Instant>,
    /// The piece of words the words on screen began with, counted over both speakers: new words
    /// after a settled sentence, or after the old ones went, begin again.
    began: Option<u64>,
    /// The last words were a settled sentence.
    settled: bool,
}

impl Line {
    /// Take in words heard at `now` as the piece numbered `piece`.
    pub(super) fn hear(&mut self, text: String, done: bool, now: Instant, piece: u64) {
        let anew = self.settled || self.shown(now).is_none();
        self.began = anew.then_some(piece).or(self.began);
        self.text = text;
        self.at = Some(now);
        self.settled = done;
    }

    /// The words on screen at `now`, or `None` once they have been up long enough.
    pub(super) fn shown(&self, now: Instant) -> Option<&str> {
        let text = tail(&self.text);
        let fresh = self
            .at
            .is_some_and(|at| now.saturating_duration_since(at) < HOLD);
        (fresh && !text.is_empty()).then_some(text)
    }

    pub(super) fn began(&self) -> Option<u64> {
        self.began
    }

    /// The last words heard, whether or not they are still on screen.
    pub(super) fn text(&self) -> &str {
        &self.text
    }

    /// When the last words were heard.
    pub(super) fn heard_at(&self) -> Option<Instant> {
        self.at
    }
}

/// Picks the rows comments cross in, so that they come in at random heights: a small
/// xorshift generator, seeded differently in every run.
pub(super) struct Dice(u64);

impl Dice {
    pub(super) fn seeded() -> Self {
        use std::hash::BuildHasher;
        Self::from_seed(std::collections::hash_map::RandomState::new().hash_one(0u8))
    }

    /// The same rolls for the same seed.
    pub(super) fn from_seed(seed: u64) -> Self {
        // Seeds that differ in a few low bits give xorshift states that roll alike for a while,
        // so the seed is spread out first (splitmix64). Xorshift never leaves zero, so zero is
        // never a state.
        let z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        Self((z ^ (z >> 31)).max(1))
    }

    /// One of `0..n`; `n` is at least one.
    pub(super) fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

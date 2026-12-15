//! Decoy: a short clip of yourself, recorded beforehand, that the virtual camera sends in place of
//! the live picture while you are away. The pieces here are plain and tested apart from the
//! camera: where in a clip a moment falls, how a recording is paced, how two pictures are mixed.

pub mod player;
pub mod segments;
pub mod store;

use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Every clip is recorded and played at this speed, whatever the camera delivers.
pub const FPS: u32 = 30;

/// A clip is cut into pieces of this many pictures. Each piece starts at a key picture of the
/// video, so it can be decoded alone: playing backwards holds one piece in memory, not the clip.
pub const SEGMENT: usize = 15;

/// How a clip is played.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum PlayMode {
    /// Forwards, then backwards, again and again: there is no seam to give it away.
    #[default]
    PingPong,
    /// From the start again and again. The picture jumps where the clip ends.
    Loop,
    /// Once; then the live picture fades back in.
    Once,
}

impl PlayMode {
    pub const ALL: [PlayMode; 3] = [PlayMode::PingPong, PlayMode::Loop, PlayMode::Once];

    pub fn label(self) -> &'static str {
        match self {
            PlayMode::PingPong => "Ping-pong",
            PlayMode::Loop => "Loop",
            PlayMode::Once => "Once",
        }
    }

    /// What the mode does and what to watch for, shown under the chips.
    pub fn hint(self) -> &'static str {
        match self {
            PlayMode::PingPong => "Plays forwards, then backwards, over and over. No seam shows: the hardest to notice.",
            PlayMode::Loop => "Starts again from the first picture. Where the clip ends the picture jumps, unless you ended it as you began.",
            PlayMode::Once => "Plays once, then the live picture fades back in. The change can be noticed: use it when you are back.",
        }
    }
}

/// The picture of a clip of `frames` pictures that is on screen at `tick` (counted from the start
/// of playing); `None` once a clip that plays once is over.
pub fn frame_index(mode: PlayMode, frames: usize, tick: u64) -> Option<usize> {
    let frames = frames as u64;
    match mode {
        _ if frames == 0 => None,
        PlayMode::Loop => Some((tick % frames) as usize),
        PlayMode::Once => (tick < frames).then_some(tick as usize),
        // The end pictures are shown once, not twice, where it turns.
        PlayMode::PingPong => {
            let period = (2 * frames).saturating_sub(2).max(1);
            let at = tick % period;
            Some(if at < frames { at } else { period - at } as usize)
        }
    }
}

/// Tells how many pictures to write at each camera picture, so that a recording runs at [`FPS`]
/// in real time: a slow camera has its pictures repeated, a fast one has some left out.
pub struct Pacer {
    written: u64,
}

impl Pacer {
    pub fn new() -> Self {
        Pacer { written: 0 }
    }

    /// How many copies of the picture that arrived `elapsed` after the start belong in the file.
    pub fn due(&mut self, elapsed: Duration) -> u64 {
        let wanted = (elapsed.as_secs_f64() * f64::from(FPS)) as u64 + 1;
        let now = wanted.saturating_sub(self.written);
        self.written += now;
        now
    }

    /// Copies that `due` counted but the writer did not take stay owed: they are asked for again
    /// with the next picture, so the clip keeps the real time it was recorded in.
    pub fn give_back(&mut self, copies: u64) {
        self.written = self.written.saturating_sub(copies);
    }

    #[cfg(test)]
    pub fn written(&self) -> u64 {
        self.written
    }
}

/// `from` turning into `to` as `progress` goes from 0 to 1. Pictures of different sizes are not
/// mixed: `to` is answered.
pub fn blend(from: &[u8], to: &[u8], progress: f32) -> Vec<u8> {
    if from.len() != to.len() {
        return to.to_vec();
    }
    let at = progress.clamp(0.0, 1.0);
    from.iter().zip(to).map(|(a, b)| (f32::from(*a) + (f32::from(*b) - f32::from(*a)) * at).round() as u8).collect()
}

/// A video encoder takes even sizes only; the recorder cuts an odd edge by one.
pub fn evened(edge: usize) -> usize {
    edge / 2 * 2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(mode: PlayMode, frames: usize, ticks: u64) -> Vec<Option<usize>> {
        (0..ticks).map(|t| frame_index(mode, frames, t)).collect()
    }

    #[test]
    fn copies_the_writer_did_not_take_stay_owed() {
        let mut pacer = Pacer::new();
        assert_eq!(pacer.due(Duration::from_secs(1)), 31, "a one second stall owes a second of pictures");
        pacer.give_back(27);
        assert_eq!(pacer.written(), 4);
        assert_eq!(pacer.due(Duration::from_secs(1)), 27, "the rest is asked for again");
    }

    #[test]
    fn ping_pong_turns_without_repeating_the_end_pictures() {
        let seen: Vec<_> = run(PlayMode::PingPong, 4, 14).into_iter().flatten().collect();
        assert_eq!(seen, [0, 1, 2, 3, 2, 1, 0, 1, 2, 3, 2, 1, 0, 1]);
    }

    #[test]
    fn loop_starts_again_and_once_ends() {
        assert_eq!(run(PlayMode::Loop, 3, 7), [0, 1, 2, 0, 1, 2, 0].map(Some));
        assert_eq!(run(PlayMode::Once, 3, 5), [Some(0), Some(1), Some(2), None, None]);
    }

    #[test]
    fn tiny_clips_do_not_break_the_modes() {
        assert_eq!(run(PlayMode::PingPong, 1, 3), [Some(0); 3]);
        assert_eq!(run(PlayMode::PingPong, 2, 5), [0, 1, 0, 1, 0].map(Some));
        assert!(run(PlayMode::Loop, 0, 3).iter().all(Option::is_none));
    }

    #[test]
    fn a_slow_camera_has_pictures_repeated_and_a_fast_one_has_some_left_out() {
        let mut slow = Pacer::new();
        // 10 pictures a second: about three copies each.
        let slow_total: u64 = (0..10).map(|i| slow.due(Duration::from_millis(i * 100))).sum();
        assert_eq!(slow_total, slow.written());
        assert!(slow.written() >= 28 && slow.written() <= 30, "{}", slow.written());
        let mut fast = Pacer::new();
        // 120 pictures a second: one in four is kept.
        let kept = (0..120).filter(|i| fast.due(Duration::from_micros(i * 8_333)) > 0).count();
        assert!((29..=31).contains(&kept), "{kept}");
        assert_eq!(Pacer::new().due(Duration::ZERO), 1, "the first picture is always written");
    }

    #[test]
    fn mixing_goes_from_one_picture_to_the_other() {
        assert_eq!(blend(&[0, 100, 200], &[100, 100, 0], 0.0), [0, 100, 200]);
        assert_eq!(blend(&[0, 100, 200], &[100, 100, 0], 0.5), [50, 100, 100]);
        assert_eq!(blend(&[0, 100, 200], &[100, 100, 0], 1.0), [100, 100, 0]);
        assert_eq!(blend(&[0, 100], &[9, 9, 9], 0.5), [9, 9, 9], "different sizes are not mixed");
    }

    #[test]
    fn every_mode_says_what_it_does() {
        assert!(PlayMode::ALL.iter().all(|m| !m.label().is_empty() && !m.hint().is_empty()));
        assert!(PlayMode::Once.hint().contains("noticed"));
        assert_eq!(evened(1281), 1280);
    }
}

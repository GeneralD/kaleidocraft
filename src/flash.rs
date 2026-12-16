//! A limit on flashing around the effects, whatever makes it there: an effect over a striped
//! room, or one effect fired after another. A picture that would swing the brightness more than
//! three times back and forth within a second is not let out; the one before it stays instead
//! (WCAG 2.3.1). Without an effect nothing is held back.

use std::collections::VecDeque;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// The whole picture and its ninths, judged by their average brightness.
const AVERAGES: usize = 10;
/// Small cells, judged together: an inversion can leave every average as it was.
const COLUMNS: usize = 16;
const ROWS: usize = 12;
const PARTS: usize = AVERAGES + COLUMNS * ROWS;
/// This many cells turning at once are too many.
const AREA: usize = COLUMNS * ROWS / 4;
/// A change of this much relative luminance counts.
const SWING: f32 = 0.1;
/// Turns of the brightness within [`SPAN`]: a flash is a pair of opposing changes.
const MOST: usize = 6;
const SPAN: Duration = Duration::from_secs(1);
/// About this many pixels of a cell are looked at: fewer, and fine noise would look like a change.
const SAMPLES: usize = 256;

static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| std::array::from_fn(|v| (v as f32 / 255.0).powf(2.2)));

/// Two pictures this much opposed, light for dark, are one turn, whatever their averages say.
const OPPOSED: f32 = -0.5;

/// The relative luminance of the pixels looked at, and of the parts of the picture they make up:
/// the averages first, then the cells.
fn lights(rgb: &[u8], width: usize, height: usize) -> (Vec<f32>, [f32; PARTS]) {
    let (w, h) = (width.max(1), height.max(1));
    // Odd, so that stripes are not stepped over.
    let stride = (w * h / (COLUMNS * ROWS * SAMPLES)) | 1;
    let mut sums = [(0.0f32, 0u32); PARTS];
    let mut pixels = Vec::with_capacity(w * h / stride + 1);
    for (i, p) in rgb.as_chunks::<3>().0.iter().enumerate().step_by(stride) {
        let light = 0.2126 * LINEAR[usize::from(p[0])] + 0.7152 * LINEAR[usize::from(p[1])] + 0.0722 * LINEAR[usize::from(p[2])];
        pixels.push(light);
        let (x, y) = (i % w, i / w);
        let ninth = (y * 3 / h).min(2) * 3 + (x * 3 / w).min(2);
        let cell = AVERAGES + (y * ROWS / h).min(ROWS - 1) * COLUMNS + (x * COLUMNS / w).min(COLUMNS - 1);
        for at in [ninth, AVERAGES - 1, cell] {
            sums[at] = (sums[at].0 + light, sums[at].1 + 1);
        }
    }
    (pixels, sums.map(|(sum, n)| sum / n.max(1) as f32))
}

/// Whether `after` has the light where `before` had the dark, over a picture with enough of both.
/// Noise and ordinary motion do not do this; bands or patterns swapping places do, and so does a
/// regular stripe pattern sliding fast, which is flashing all the same and held like it.
fn opposed(before: &[f32], after: &[f32]) -> bool {
    if before.len() != after.len() || before.is_empty() {
        return false;
    }
    let n = before.len() as f32;
    let (mean_before, mean_after) = (before.iter().sum::<f32>() / n, after.iter().sum::<f32>() / n);
    let (both, spread_before, spread_after) = before.iter().zip(after).fold((0.0, 0.0, 0.0), |(both, a, b), (x, y)| {
        let (x, y) = (x - mean_before, y - mean_after);
        (both + x * y, a + x * x, b + y * y)
    });
    spread_before.min(spread_after) / n >= (SWING / 2.0) * (SWING / 2.0) && both / (spread_before * spread_after).sqrt() < OPPOSED
}

#[derive(Default)]
struct Part {
    /// The brightness the next change is measured from.
    from: f32,
    /// Which way the last counted change went.
    way: f32,
    turns: VecDeque<Instant>,
}

impl Part {
    fn turns_at(&self, light: f32) -> bool {
        (light - self.from).abs() >= SWING && (light - self.from).signum() != self.way
    }

    fn take(&mut self, light: f32, now: Instant) {
        if self.turns_at(light) {
            self.way = (light - self.from).signum();
            self.turns.push_back(now);
            self.from = light;
        } else if (light - self.from).signum() == self.way {
            self.from = light;
        }
    }
}

impl Default for Guard {
    fn default() -> Self {
        Self { parts: std::array::from_fn(|_| Part::default()), pixels: Vec::new(), swaps: VecDeque::new(), held: None, seen: None }
    }
}

/// The limit for one stream of pictures.
pub struct Guard {
    parts: [Part; PARTS],
    /// The pixels looked at in the last picture let out, and when light and dark swapped places.
    pixels: Vec<f32>,
    swaps: VecDeque<Instant>,
    /// The last picture let out, with its size.
    held: Option<(usize, usize, Vec<u8>)>,
    /// When a picture was last seen: after a pause the measuring starts again.
    seen: Option<Instant>,
}

impl Guard {
    /// Forget the last picture let out: what is sent comes from somewhere else now, and the old
    /// picture must not stand in for it. The turns counted so far stay.
    pub fn forget_picture(&mut self) {
        self.held = None;
        self.pixels.clear();
    }

    /// Count the picture `rgb`, which goes out at `now`. With `limit`, a picture that would flash
    /// too often is replaced by the one before.
    pub fn pass(&mut self, rgb: &mut Vec<u8>, width: usize, height: usize, now: Instant, limit: bool) {
        let (pixels, lights) = lights(rgb, width, height);
        let fresh = self.seen.is_none_or(|at| now.duration_since(at) >= SPAN);
        self.seen = Some(now);
        if fresh {
            self.pixels.clear();
            self.swaps.clear();
        }
        while self.swaps.front().is_some_and(|at| now.duration_since(*at) >= SPAN) {
            self.swaps.pop_front();
        }
        let swapped = opposed(&self.pixels, &pixels);
        for (part, light) in self.parts.iter_mut().zip(lights) {
            if fresh {
                part.from = light;
                part.way = 0.0;
            }
            while part.turns.front().is_some_and(|at| now.duration_since(*at) >= SPAN) {
                part.turns.pop_front();
            }
        }
        let over: [bool; PARTS] = std::array::from_fn(|i| self.parts[i].turns.len() >= MOST && self.parts[i].turns_at(lights[i]));
        let (averages, cells) = over.split_at(AVERAGES);
        let too_many = averages.contains(&true) || cells.iter().filter(|c| **c).count() >= AREA || (swapped && self.swaps.len() >= MOST);
        if limit
            && too_many
            && let Some((_, _, before)) = self.held.as_ref().filter(|(w, h, _)| (*w, *h) == (width, height))
        {
            rgb.clone_from(before);
            return;
        }
        for (part, light) in self.parts.iter_mut().zip(lights) {
            part.take(light, now);
        }
        if swapped {
            self.swaps.push_back(now);
        }
        self.pixels = pixels;
        let held = self.held.get_or_insert_default();
        (held.0, held.1) = (width, height);
        held.2.clone_from(rgb);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, picture: u32) -> Instant {
        start + Duration::from_millis(u64::from(picture) * 33)
    }

    fn flat(value: u8) -> Vec<u8> {
        vec![value; 30 * 30 * 3]
    }

    /// Black and white bands of equal area: swapping them keeps the brightness of the whole.
    fn bands(shift: u32) -> Vec<u8> {
        (0..64 * 48 * 3).map(|i| if (i / (64 * 3) / 8 + shift).is_multiple_of(2) { 0 } else { 255 }).collect()
    }

    #[test]
    fn bands_that_swap_are_held_though_the_picture_stays_as_bright() {
        let (mut guard, start) = (Guard::default(), Instant::now());
        let out: Vec<Vec<u8>> = (0..10)
            .map(|n| {
                let mut rgb = bands(n % 2);
                guard.pass(&mut rgb, 64, 48, at(start, n), true);
                rgb
            })
            .collect();
        assert_eq!(out[7], out[6], "held");
        // Bands finer than a cell cancel out in every average.
        let (mut guard, fine) = (Guard::default(), |shift: u32| -> Vec<u8> {
            (0..1280 * 720 * 3).map(|i| if (i / (1280 * 3) / 8 + shift as usize).is_multiple_of(2) { 0 } else { 255 }).collect()
        });
        let out: Vec<Vec<u8>> = (0..10)
            .map(|n| {
                let mut rgb = fine(n % 2);
                guard.pass(&mut rgb, 1280, 720, at(start, n), true);
                rgb
            })
            .collect();
        assert!(out[7] == out[6], "fine bands are held");
        guard.forget_picture();
        let mut other = bands(1);
        guard.pass(&mut other, 64, 48, at(start, 10), true);
        assert_eq!(other, bands(1), "nothing to hold after the source changed");
    }

    #[test]
    fn three_flashes_in_a_second_pass_and_the_fourth_is_held() {
        let (mut guard, start) = (Guard::default(), Instant::now());
        let out: Vec<u8> = (0..12)
            .map(|n| {
                let mut rgb = flat(if n % 2 == 0 { 0 } else { 255 });
                guard.pass(&mut rgb, 30, 30, at(start, n), true);
                rgb[0]
            })
            .collect();
        assert_eq!(out[..7], [0, 255, 0, 255, 0, 255, 0]);
        assert_eq!(out[7..], [0, 0, 0, 0, 0], "held");
        let mut later = flat(255);
        guard.pass(&mut later, 30, 30, start + Duration::from_secs(3), true);
        assert_eq!(later[0], 255, "a second later it may change again");
    }

    #[test]
    fn without_the_limit_every_picture_passes_and_is_counted() {
        let (mut guard, start) = (Guard::default(), Instant::now());
        for n in 0..10 {
            let mut rgb = flat(if n % 2 == 0 { 0 } else { 255 });
            guard.pass(&mut rgb, 30, 30, at(start, n), false);
            assert_eq!(rgb[0], if n % 2 == 0 { 0 } else { 255 });
        }
        let mut next = flat(255);
        guard.pass(&mut next, 30, 30, at(start, 10), true);
        assert_eq!(next[0], 255, "the same as the last one: no turn");
        let mut turn = flat(0);
        guard.pass(&mut turn, 30, 30, at(start, 11), true);
        assert_eq!(turn[0], 255, "the turns seen without the limit still count");
    }

    #[test]
    fn a_picture_of_another_size_is_never_replaced() {
        let (mut guard, start) = (Guard::default(), Instant::now());
        for n in 0..8 {
            guard.pass(&mut flat(if n % 2 == 0 { 0 } else { 255 }), 30, 30, at(start, n), true);
        }
        let mut other = vec![255; 10 * 10 * 3];
        guard.pass(&mut other, 10, 10, at(start, 8), true);
        assert_eq!(other, vec![255; 10 * 10 * 3]);
    }
}

//! A limit on flashing around the effects, whatever makes it there: an effect over a striped
//! room, or one effect fired after another. A picture that would swing the brightness more than
//! three times back and forth within a second is not let out; the one before it stays instead
//! (WCAG 2.3.1). Without an effect nothing is held back.
//!
//! This is a safety net, not a proof. It does not see: fine patterns that slide a fraction of
//! their period with each picture (no cell changes its average, and no picture is the opposite of
//! the one before); flashes over less than a quarter of the picture; turns of saturated red at
//! one brightness; and fine patterns that come out differently when a held picture is scaled to
//! another size. The effects themselves stay within three flashes a second, which a test holds.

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

/// A cell this much opposed to what it was, light for dark, has turned, whatever its average says.
const OPPOSED: f64 = -0.5;

/// What is looked at in one picture.
struct Seen {
    /// The relative luminance of every pixel looked at, and the cell each is in.
    pixels: Vec<f32>,
    cells: Vec<u8>,
    /// The average of each part: the ninths, the whole picture, then the cells.
    parts: [f32; PARTS],
}

fn light_of(p: &[u8]) -> f32 {
    0.2126 * LINEAR[usize::from(p[0])] + 0.7152 * LINEAR[usize::from(p[1])] + 0.0722 * LINEAR[usize::from(p[2])]
}

fn lights(rgb: &[u8], width: usize, height: usize) -> Seen {
    let (w, h) = (width.max(1), height.max(1));
    // Odd, so that stripes are not stepped over.
    let stride = (w * h / (COLUMNS * ROWS * SAMPLES)) | 1;
    let mut sums = [(0.0f32, 0u32); PARTS];
    let (mut pixels, mut cells) = (Vec::with_capacity(w * h / stride + 1), Vec::with_capacity(w * h / stride + 1));
    for (i, p) in rgb.as_chunks::<3>().0.iter().enumerate().step_by(stride) {
        let light = light_of(p);
        let (x, y) = (i % w, i / w);
        let ninth = (y * 3 / h).min(2) * 3 + (x * 3 / w).min(2);
        let cell = (y * ROWS / h).min(ROWS - 1) * COLUMNS + (x * COLUMNS / w).min(COLUMNS - 1);
        pixels.push(light);
        cells.push(cell as u8);
        for at in [ninth, AVERAGES - 1, AVERAGES + cell] {
            sums[at] = (sums[at].0 + light, sums[at].1 + 1);
        }
    }
    Seen { pixels, cells, parts: sums.map(|(sum, n)| sum / n.max(1) as f32) }
}

/// The cells that have the light where `before` had the dark, with enough of both.
/// Noise and ordinary motion do not do this to many at once; bands or patterns swapping places
/// do, and so does a regular stripe pattern sliding fast, which is flashing all the same.
fn opposed(before: &[f32], after: &Seen) -> [bool; COLUMNS * ROWS] {
    if before.len() != after.pixels.len() {
        return [false; COLUMNS * ROWS];
    }
    // Per cell: the count, and the sums of x, y, xx, yy and xy.
    let mut sums = [[0.0f64; 6]; COLUMNS * ROWS];
    for ((x, y), cell) in before.iter().zip(&after.pixels).zip(&after.cells) {
        let (x, y) = (f64::from(*x), f64::from(*y));
        for (sum, value) in sums[usize::from(*cell)].iter_mut().zip([1.0, x, y, x * x, y * y, x * y]) {
            *sum += value;
        }
    }
    let least = f64::from(SWING / 2.0).powi(2);
    sums.map(|[n, x, y, xx, yy, xy]| {
            let n = n.max(1.0);
            let (spread_x, spread_y, both) = (xx / n - (x / n).powi(2), yy / n - (y / n).powi(2), xy / n - (x / n) * (y / n));
            spread_x.min(spread_y) >= least && both / (spread_x * spread_y).sqrt() < OPPOSED
    })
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
        Self { parts: std::array::from_fn(|_| Part::default()), pixels: Vec::new(), held: None, seen: None }
    }
}

/// The limit for one stream of pictures.
pub struct Guard {
    parts: [Part; PARTS],
    /// The pixels looked at in the last picture let out.
    pixels: Vec<f32>,
    /// The last picture let out, with its size.
    held: Option<(usize, usize, Vec<u8>)>,
    /// When a picture was last seen: after a pause the measuring starts again.
    seen: Option<Instant>,
}

impl Guard {
    /// The others were just sent black: that is the picture they see now, so the one before must
    /// not come back, and the change to black counts like any other.
    pub fn blanked(&mut self, now: Instant) {
        let Some((width, height, _)) = self.held else { return };
        self.pass(&mut vec![0; width * height * 3], width, height, now, false);
    }

    /// Put the picture let out last in place of `rgb`, at the size of `rgb`: false when there is
    /// none. The others have seen it, whatever it is sent from now.
    fn hold(&self, rgb: &mut Vec<u8>, width: usize, height: usize) -> bool {
        let Some((w, h, before)) = &self.held else { return false };
        if (*w, *h) == (width, height) {
            rgb.clone_from(before);
            return true;
        }
        rgb.as_chunks_mut::<3>().0.iter_mut().enumerate().for_each(|(i, pixel)| {
            let (x, y) = (i % width * w / width, i / width * h / height);
            pixel.copy_from_slice(&before[(y * w + x) * 3..][..3]);
        });
        true
    }

    /// Whether each part turns with this picture: its brightness, or, for a cell, light and dark
    /// swapping places in it. Either way it is one turn of that part's one budget.
    fn turning(&self, seen: &Seen) -> [bool; PARTS] {
        let swapped = opposed(&self.pixels, seen);
        std::array::from_fn(|i| self.parts[i].turns_at(seen.parts[i]) || i.checked_sub(AVERAGES).is_some_and(|cell| swapped[cell]))
    }

    /// Count the picture `rgb`, which goes out at `now`. With `limit`, a picture that would flash
    /// too often is replaced by the one before.
    pub fn pass(&mut self, rgb: &mut Vec<u8>, width: usize, height: usize, now: Instant, limit: bool) {
        let mut seen = lights(rgb, width, height);
        let fresh = self.seen.is_none_or(|at| now.duration_since(at) >= SPAN);
        self.seen = Some(now);
        if fresh {
            self.pixels.clear();
        }
        for (part, light) in self.parts.iter_mut().zip(seen.parts) {
            if fresh {
                part.from = light;
                part.way = 0.0;
            }
            while part.turns.front().is_some_and(|at| now.duration_since(*at) >= SPAN) {
                part.turns.pop_front();
            }
        }
        let turning = self.turning(&seen);
        let over: [bool; PARTS] = std::array::from_fn(|i| self.parts[i].turns.len() >= MOST && turning[i]);
        let (averages, cells) = over.split_at(AVERAGES);
        let too_many = averages.contains(&true) || cells.iter().filter(|c| **c).count() >= AREA;
        // What is counted is what goes out, whichever picture that turns out to be.
        if limit && too_many && self.hold(rgb, width, height) {
            seen = lights(rgb, width, height);
        }
        let turning = self.turning(&seen);
        for ((part, light), turns) in self.parts.iter_mut().zip(seen.parts).zip(turning) {
            let before = part.turns.len();
            part.take(light, now);
            if turns && part.turns.len() == before {
                part.turns.push_back(now);
            }
        }
        self.pixels = seen.pixels;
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
        // Once the others have been sent black, black is what is held, not the picture before.
        guard.blanked(at(start, 10));
        let mut other = bands(1);
        guard.pass(&mut other, 64, 48, at(start, 11), true);
        assert!(other.iter().all(|v| *v == 0), "the budget is still spent");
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
    fn a_picture_of_another_size_is_replaced_by_the_one_before_at_that_size() {
        let (mut guard, start) = (Guard::default(), Instant::now());
        for n in 0..8 {
            guard.pass(&mut flat(if n % 2 == 0 { 0 } else { 255 }), 30, 30, at(start, n), true);
        }
        let mut other = vec![255; 10 * 10 * 3];
        guard.pass(&mut other, 10, 10, at(start, 8), true);
        assert_eq!(other, vec![0; 10 * 10 * 3], "the eighth would be a seventh turn");
    }

    /// Black and white bands 8 pixels high over the top `rows` of a picture of 1280 by 720.
    fn stripes(shift: usize, rows: usize) -> Vec<u8> {
        (0..1280 * 720 * 3).map(|i| {
            let y = i / (1280 * 3);
            if y >= rows { 128 } else if (y / 8 + shift).is_multiple_of(2) { 0 } else { 255 }
        }).collect()
    }

    /// The number of the pictures that were let out as they came.
    fn let_out(pictures: impl Iterator<Item = Vec<u8>>) -> usize {
        let (mut guard, start) = (Guard::default(), Instant::now());
        pictures
            .enumerate()
            .filter(|(n, picture)| {
                let mut rgb = picture.clone();
                guard.pass(&mut rgb, 1280, 720, at(start, *n as u32), true);
                rgb == *picture
            })
            .count()
    }

    #[test]
    fn bands_over_a_part_of_the_picture_are_held_too() {
        assert!(let_out((0..12).map(|n| stripes(n % 2, 200))) < 12);
    }

    #[test]
    fn bands_and_plain_pictures_share_one_budget() {
        let flat = |n: usize| vec![if n.is_multiple_of(2) { 0 } else { 255 }; 1280 * 720 * 3];
        let swaps_first = (0..7).map(|n| stripes(n % 2, 720)).chain((0..6).map(flat));
        assert!(let_out(swaps_first) <= 8, "the plain ones after six swaps are held");
    }

    /// Turns of a region by any means count together: fine bands swapping over the upper half,
    /// then its two quarters trading black and white, the whole staying as bright.
    #[test]
    fn a_region_has_one_budget_for_bands_and_plain_colours() {
        let picture = |upper: &dyn Fn(usize, usize) -> u8| -> Vec<u8> {
            (0..1280 * 720 * 3).map(|i| {
                let (x, y) = (i / 3 % 1280, i / (1280 * 3));
                if y < 360 { upper(x, y) } else { 128 }
            }).collect()
        };
        let bands = (0..7).map(|n| picture(&|_, y| if (y / 4 + n) % 2 == 0 { 0 } else { 255 }));
        let quarters = (0..6).map(|n| picture(&|x, _| if (usize::from(x < 640) + n) % 2 == 0 { 0 } else { 255 }));
        assert!(let_out(bands.chain(quarters)) <= 8);
    }
}

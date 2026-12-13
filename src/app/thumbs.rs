//! Card pictures, drawn only for the cards that are on screen.

use super::{App, stand_in};
use crate::camera;
use crate::effects::Effects;
use eframe::egui;
use std::time::Instant;

/// New cards drawn per frame (each needs its shader compiled once).
const NEW_PER_FRAME: usize = 12;
/// Live cards redrawn per frame.
const REDRAWN_PER_FRAME: usize = 8;
pub(super) const REDRAW_AFTER_MS: u128 = 400;
/// How long a copy of the camera's picture is drawn from before a newer one is taken.
const SOURCE_KEPT_MS: u128 = 250;

pub(super) enum Thumb {
    Ready(egui::TextureHandle),
    Failed(String),
}

/// The camera's picture before the filter, small, which the filter cards are drawn from.
#[derive(Default)]
pub(super) struct CardSource {
    /// Width, height, pixels, and when they were copied.
    picture: Option<(usize, usize, Vec<u8>, Instant)>,
    /// The face and background settings the copy was taken under.
    effects: Effects,
    /// Whether a copy taken under these settings has shown them in full.
    ready: bool,
}

impl CardSource {
    /// Copy `frame` when the copy held is old, shows other effects, or this one is the first to
    /// show them in full (`ready`). True when pictures that hold still are to be drawn again.
    pub(super) fn offer(&mut self, frame: &camera::Frame, effects: &Effects, ready: bool) -> bool {
        let changed = self.picture.is_none() || self.effects != *effects;
        let first_in_full = ready && !self.ready;
        let old = self.picture.as_ref().is_some_and(|p| p.3.elapsed().as_millis() > SOURCE_KEPT_MS);
        if !changed && !first_in_full && !old {
            return false;
        }
        // Once per settings, so that a failure that comes and goes does not draw them over and over.
        self.ready = ready || (self.ready && !changed);
        self.picture = Some(small_copy(frame));
        self.effects = effects.clone();
        changed || first_in_full
    }
}

/// Every n-th pixel, about 192 wide.
fn small_copy(frame: &camera::Frame) -> (usize, usize, Vec<u8>, Instant) {
    let step = (frame.width / 192).max(1);
    let (w, h) = (frame.width / step, frame.height / step);
    let small = (0..h).flat_map(|y| (0..w).flat_map(move |x| frame.rgb[(y * step * frame.width + x * step) * 3..][..3].iter().copied())).collect();
    (w, h, small, Instant::now())
}

impl App {
    pub(super) fn draw_thumbs(&mut self, ctx: &egui::Context) {
        let (mut wanted, mut moving) = (std::mem::take(&mut self.wanted), std::mem::take(&mut self.moving));
        // A favorite has a card in two places.
        [&mut wanted, &mut moving].into_iter().for_each(|cards| {
            cards.sort_unstable();
            cards.dedup();
        });
        let missing: Vec<usize> = wanted.iter().copied().filter(|i| !self.thumbs.contains_key(i)).collect();
        // Without a camera the sample picture never changes, and under Reduce motion the pictures hold still.
        let mut stale: Vec<(Instant, usize)> = moving
            .iter()
            .filter(|_| self.cam.is_some() && !self.settings.reduce_motion)
            .filter_map(|i| self.thumbs.get(i).map(|(_, at)| (*at, *i)))
            .filter(|(at, _)| at.elapsed().as_millis() > REDRAW_AFTER_MS)
            .collect();
        stale.sort();
        if missing.len() > NEW_PER_FRAME {
            ctx.request_repaint();
        }
        let due: Vec<usize> = missing.into_iter().take(NEW_PER_FRAME).chain(stale.into_iter().take(REDRAWN_PER_FRAME).map(|(_, i)| i)).collect();
        if due.is_empty() {
            return;
        }
        let Some(mut gpu) = self.gpu.take() else { return };
        let (w, h, rgb) = match &self.card_source.picture {
            Some((w, h, rgb, _)) => (*w, *h, rgb.clone()),
            None => stand_in::small().clone(),
        };
        let time = self.started.elapsed().as_secs_f32();
        for i in due {
            let Some(f) = self.filters.get(i).cloned() else { continue };
            let mut picture = rgb.clone();
            let drawn = match &f.unsupported {
                Some(why) => Err(why.clone()),
                None => f.apply(&mut gpu, &mut picture, w, h, time).map(|()| egui::ColorImage::from_rgb([w, h], &picture)),
            };
            let thumb = match (drawn, self.thumbs.remove(&i)) {
                (Ok(img), Some((Thumb::Ready(mut texture), _))) => {
                    texture.set(img, egui::TextureOptions::LINEAR);
                    Thumb::Ready(texture)
                }
                (Ok(img), _) => Thumb::Ready(ctx.load_texture(format!("filter-{i}"), img, egui::TextureOptions::LINEAR)),
                (Err(e), _) => Thumb::Failed(e),
            };
            self.thumbs.insert(i, (thumb, Instant::now()));
        }
        self.gpu = Some(gpu);
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::Background;
    use std::time::Duration;

    #[test]
    fn the_card_source_is_retaken_when_the_effects_change_or_it_grows_old() -> Result<(), Box<dyn std::error::Error>> {
        let frame = camera::Frame { width: 4, height: 4, rgb: vec![0; 48] };
        let mut source = CardSource::default();
        let plain = Effects::default();
        assert!(source.offer(&frame, &plain, true));
        assert!(!source.offer(&frame, &plain, true));
        let blurred = Effects { background: Background::Blur, ..plain.clone() };
        assert!(source.offer(&frame, &blurred, true));
        assert!(!source.offer(&frame, &blurred, true));
        // A moment later the same effects still get a newer picture, with nothing to draw anew.
        let taken = source.picture.as_mut().ok_or("a picture")?;
        taken.3 = taken.3.checked_sub(Duration::from_millis(300)).ok_or("a clock old enough")?;
        let newer = camera::Frame { width: 4, height: 4, rgb: vec![200; 48] };
        assert!(!source.offer(&newer, &blurred, true));
        assert_eq!(source.picture.as_ref().and_then(|p| p.2.first()), Some(&200));
        Ok(())
    }

    #[test]
    fn the_card_source_is_retaken_once_the_person_has_been_looked_for() -> Result<(), Box<dyn std::error::Error>> {
        let frame = camera::Frame { width: 4, height: 4, rgb: vec![0; 48] };
        let mut source = CardSource::default();
        let blurred = Effects { background: Background::Blur, ..Effects::default() };
        assert!(source.offer(&frame, &blurred, false));
        assert!(!source.offer(&frame, &blurred, false));
        assert!(source.offer(&frame, &blurred, true));
        assert!(!source.offer(&frame, &blurred, true));
        // A failure that passes does not have the pictures drawn once more.
        let taken = source.picture.as_mut().ok_or("a picture")?;
        taken.3 = taken.3.checked_sub(Duration::from_millis(300)).ok_or("a clock old enough")?;
        assert!(!source.offer(&frame, &blurred, false));
        assert!(!source.offer(&frame, &blurred, true));
        Ok(())
    }
}

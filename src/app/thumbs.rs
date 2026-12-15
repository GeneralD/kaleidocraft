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
    /// Whether the copy held shows them in full.
    full: bool,
}

impl CardSource {
    /// Copy `frame` when the copy held is old, shows other effects, or lacks what this one shows
    /// in full (`full`). True when the effects have changed.
    pub(super) fn offer(&mut self, frame: &camera::Frame, effects: &Effects, full: bool) -> bool {
        let changed = self.picture.is_none() || self.effects != *effects;
        let regained = full && !self.full;
        let old = self.picture.as_ref().is_some_and(|p| p.3.elapsed().as_millis() > SOURCE_KEPT_MS);
        if !changed && !regained && !old {
            return false;
        }
        self.picture = Some(small_copy(frame));
        self.effects = effects.clone();
        self.full = full;
        changed
    }

    /// Whether a card picture that holds still is to be drawn again: the effects have `changed`,
    /// or it was drawn without the face or person (`drawn_full` is false) and they now show.
    pub(super) fn outdates(&self, changed: bool, drawn_full: bool) -> bool {
        changed || (self.full && !drawn_full)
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
            .filter_map(|i| self.thumbs.get(i).map(|(_, at, _)| (*at, *i)))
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
                (Ok(img), Some((Thumb::Ready(mut texture), ..))) => {
                    texture.set(img, egui::TextureOptions::LINEAR);
                    Thumb::Ready(texture)
                }
                (Ok(img), _) => Thumb::Ready(ctx.load_texture(format!("filter-{i}"), img, egui::TextureOptions::LINEAR)),
                (Err(e), _) => Thumb::Failed(e),
            };
            self.thumbs.insert(i, (thumb, Instant::now(), self.card_source.full));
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
    fn a_picture_drawn_without_the_person_is_drawn_again_once_they_show() -> Result<(), Box<dyn std::error::Error>> {
        let frame = camera::Frame { width: 4, height: 4, rgb: vec![0; 48] };
        let mut source = CardSource::default();
        let blurred = Effects { background: Background::Blur, ..Effects::default() };
        // New settings, before the person has been looked for.
        assert!(source.offer(&frame, &blurred, false));
        assert!(!source.outdates(false, false));
        // Found: what was drawn without them is outdated at once, without waiting for the copy to age.
        assert!(!source.offer(&frame, &blurred, true));
        assert!(source.outdates(false, false) && !source.outdates(false, true));
        // A failure reaches the copy when it grows old, and a card drawn then is drawn again after.
        let taken = source.picture.as_mut().ok_or("a picture")?;
        taken.3 = taken.3.checked_sub(Duration::from_millis(300)).ok_or("a clock old enough")?;
        assert!(!source.offer(&frame, &blurred, false));
        assert!(!source.full && !source.outdates(false, false));
        assert!(!source.offer(&frame, &blurred, true));
        assert!(source.outdates(false, false) && !source.outdates(false, true));
        Ok(())
    }

    #[test]
    fn the_small_copy_steps_down_wide_pictures() {
        let frame = camera::Frame { width: 768, height: 4, rgb: vec![7u8; 768 * 4 * 3] };
        let (w, h, rgb, _) = small_copy(&frame);
        assert_eq!((w, h), (192, 1));
        assert_eq!(rgb.len(), w * h * 3);
    }

    #[test]
    fn due_cards_are_drawn_on_the_graphics_card() {
        let Some(gl) = crate::gpu::testgl::context() else { return };
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.gpu = crate::gpu::Gpu::new(gl).ok();
        app.wanted = vec![1, 2];
        let ctx = egui::Context::default();
        app.draw_thumbs(&ctx);
        assert!(app.thumbs.contains_key(&1) && app.thumbs.contains_key(&2), "both cards drawn");
        assert!(matches!(app.thumbs.get(&1), Some((Thumb::Ready(_), _, _))), "a working filter paints");
        assert!(app.wanted.is_empty(), "the wish list is taken over");
        // Once drawn nothing is due, so the graphics card is left alone.
        app.thumbs.clear();
    }

    #[test]
    fn a_card_for_a_filter_that_cannot_run_is_marked_not_drawn() {
        let Some(gl) = crate::gpu::testgl::context() else { return };
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.gpu = crate::gpu::Gpu::new(gl).ok();
        if let Some(f) = app.filters.get_mut(1) {
            std::sync::Arc::get_mut(f).map(|f| f.unsupported = Some("test".to_string()));
        }
        let supported = app.filters.get(1).is_some_and(|f| f.unsupported.is_none());
        app.wanted = vec![1];
        app.draw_thumbs(&egui::Context::default());
        if supported {
            // Nothing unsupported to check on this machine: the card still must be there.
            assert!(app.thumbs.contains_key(&1));
        } else {
            assert!(matches!(app.thumbs.get(&1), Some((Thumb::Failed(_), _, _))));
        }
    }
}

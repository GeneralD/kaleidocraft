//! Card pictures, drawn only for the cards that are on screen.

use super::{App, stand_in};
use eframe::egui;
use std::time::Instant;

/// New cards drawn per frame (each needs its shader compiled once).
const NEW_PER_FRAME: usize = 12;
/// Live cards redrawn per frame.
const REDRAWN_PER_FRAME: usize = 8;
pub(super) const REDRAW_AFTER_MS: u128 = 400;

pub(super) enum Thumb {
    Ready(egui::TextureHandle),
    Failed(String),
}

impl App {
    pub(super) fn draw_thumbs(&mut self, ctx: &egui::Context) {
        let mut wanted = std::mem::take(&mut self.wanted);
        // A favorite has a card in two places.
        wanted.sort_unstable();
        wanted.dedup();
        let missing: Vec<usize> = wanted.iter().copied().filter(|i| !self.thumbs.contains_key(i)).collect();
        // Without a camera the sample picture never changes, and under Reduce motion the pictures hold still.
        let mut stale: Vec<(Instant, usize)> = wanted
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
        let (w, h, rgb) = match &self.card_source {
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

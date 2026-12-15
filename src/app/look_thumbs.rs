//! The pictures on the look cards: the sample portrait's face wearing each look.

use super::{App, stand_in};
use crate::effects::{Background, Effects, Studio};
use eframe::egui;
use std::collections::HashMap;

/// The proportions of the face picture on a card; the texture has enough pixels for the widest one.
pub(super) const PICTURE: [f32; 2] = [104.0, 102.0];
const PIXELS: [usize; 2] = [312, 306];
/// Looks drawn per frame.
const NEW_PER_FRAME: usize = 3;

#[derive(Default)]
pub(super) struct LookThumbs {
    /// Its own studio, so that the camera's face is never mixed up with the portrait's.
    studio: Studio,
    drawn: HashMap<String, egui::TextureHandle>,
    wanted: Vec<Effects>,
    /// The part of the portrait that holds the face: left, top, width, height in pixels.
    crop: Option<[usize; 4]>,
    /// No face could be found in the portrait, so the cards stay without pictures.
    failed: bool,
}

fn key(face: &Effects) -> String {
    format!("{:?}{:?}{:?}{:?}", face.strengths(), face.lip_colour, face.blush_colour, face.shadow_colour)
}

/// The card's shape around the face (given as left, top, right, bottom parts of the picture),
/// with some forehead above the brows, kept inside the picture.
fn crop_around([left, top, right, bottom]: [f32; 4], w: usize, h: usize) -> [usize; 4] {
    let (fw, fh) = ((right - left) * w as f32, (bottom - top) * h as f32);
    let shape = PIXELS[0] as f32 / PIXELS[1] as f32;
    let height = (fh * 1.35).max(fw * 1.15 / shape).min(h as f32).min(w as f32 / shape);
    let width = height * shape;
    let (cx, cy) = ((left + right) / 2.0 * w as f32, (top + bottom) / 2.0 * h as f32 - fh * 0.1);
    let x = (cx - width / 2.0).clamp(0.0, (w as f32 - width).max(0.0));
    let y = (cy - height / 2.0).clamp(0.0, (h as f32 - height).max(0.0));
    [x as usize, y as usize, (width as usize).max(1), (height as usize).max(1)]
}

fn cut(rgb: &[u8], w: usize, [x, y, cw, ch]: [usize; 4]) -> Option<egui::ColorImage> {
    let rows: Vec<u8> = (y..y + ch).flat_map(|row| rgb.get((row * w + x) * 3..(row * w + x + cw) * 3).into_iter().flatten().copied()).collect();
    let part = image::RgbImage::from_raw(cw as u32, ch as u32, rows)?;
    let small = image::imageops::resize(&part, PIXELS[0] as u32, PIXELS[1] as u32, image::imageops::FilterType::Triangle);
    Some(egui::ColorImage::from_rgb(PIXELS, small.as_raw()))
}

impl LookThumbs {
    /// The picture for this face look; it is drawn over the next frames when not there yet.
    pub(super) fn get(&mut self, face: &Effects) -> Option<egui::TextureHandle> {
        let found = self.drawn.get(&key(face)).cloned();
        if found.is_none() {
            self.wanted.push(face.clone());
        }
        found
    }
}

impl App {
    pub(super) fn draw_look_thumbs(&mut self, ctx: &egui::Context) {
        let mut missing = std::mem::take(&mut self.look_thumbs.wanted);
        // A favorite has a card in two places.
        let mut seen = std::collections::HashSet::new();
        missing.retain(|face| seen.insert(key(face)));
        if missing.is_empty() || self.look_thumbs.failed {
            return;
        }
        let Some(gpu) = self.gpu.as_mut() else { return };
        let (w, h, portrait) = stand_in::large();
        let (w, h) = (*w, *h);
        let thumbs = &mut self.look_thumbs;
        // The camera's maps may be on the graphics card.
        thumbs.studio.forget_maps();
        for face in missing.into_iter().take(NEW_PER_FRAME) {
            // The bare look needs no drawing, but it does need to know where the face is.
            let worn = if face.touches_face() { face.clone() } else { Effects { smooth: 0.01, ..Effects::default() } };
            // The face only: a chosen background would cover the whole card until the person's
            // outline is known.
            let worn = Effects { background: Background::Keep, ..worn };
            let mut picture = portrait.clone();
            if let Err(e) = thumbs.studio.apply(gpu, &mut picture, w, h, &worn) {
                eprintln!("look picture: {e}");
                thumbs.failed = true;
                break;
            }
            // Asking again every frame would never end.
            if matches!(thumbs.studio.status(), Some(Err(_) | Ok((0, _)))) {
                eprintln!("look picture: no face found in the sample portrait");
                thumbs.failed = true;
                break;
            }
            let crop = thumbs.crop.or_else(|| thumbs.studio.face_box().map(|face| crop_around(face, w, h)));
            let Some(crop) = crop else { break };
            thumbs.crop = Some(crop);
            let shown = if face.touches_face() { &picture } else { portrait };
            if let Some(image) = cut(shown, w, crop) {
                let name = key(&face);
                let texture = ctx.load_texture(&name, image, egui::TextureOptions::LINEAR);
                thumbs.drawn.insert(name, texture);
            }
        }
        // And the camera must draw its own maps again.
        self.studio.forget_maps();
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_crop_holds_the_face_and_stays_inside_the_picture() {
        let [x, y, w, h] = crop_around([0.4, 0.3, 0.6, 0.75], 1280, 720);
        assert!(x <= 512 && x + w >= 768 && y <= 216 && y + h >= 540, "{x} {y} {w} {h}");
        let [x, y, w, h] = crop_around([0.0, 0.0, 1.0, 1.0], 1280, 720);
        assert!(x + w <= 1280 && y + h <= 720);
    }

    #[test]
    fn the_crop_keeps_the_face_inside_the_picture() {
        // A face in the middle: the crop is around it, in the card's shape.
        let [x, y, w, h] = crop_around([0.4, 0.3, 0.6, 0.6], 100, 100);
        assert!(x + w <= 100 && y + h <= 100, "inside");
        assert!(w > 0 && h > 0);
        // A face at the edge: the crop does not leave the picture.
        let [x, y, w, h] = crop_around([0.0, 0.0, 0.1, 0.1], 100, 100);
        assert!(x == 0 && y == 0, "clamped to the corner");
        assert!(x + w <= 100 && y + h <= 100);
    }

    #[test]
    fn the_cut_is_the_card_size_or_nothing_when_it_does_not_fit() {
        let rgb = vec![128u8; 100 * 100 * 3];
        let img = cut(&rgb, 100, [10, 10, 40, 40]).expect("a fitting crop cuts");
        assert_eq!(img.resolution(), PIXELS);
        assert!(cut(&rgb, 100, [90, 90, 40, 40]).is_none(), "what sticks out is nothing");
    }

    #[test]
    fn a_wanted_look_is_queued_once_and_then_found() {
        let mut thumbs = LookThumbs::default();
        let face = Effects { smooth: 0.5, ..Default::default() };
        assert!(thumbs.get(&face).is_none(), "not drawn yet");
        assert_eq!(thumbs.wanted.len(), 1);
    }

    #[test]
    fn the_portrait_cards_are_drawn_once_the_face_is_found() {
        let Some(gl) = crate::gpu::testgl::context() else { return };
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.gpu = crate::gpu::Gpu::new(gl).ok();
        let face = Effects { smooth: 0.5, ..Default::default() };
        let bare = Effects::default();
        let ctx = egui::Context::default();
        // The cards are asked for every frame, like the gallery does, until the face search answers.
        let mut drawn = false;
        for _ in 0..500 {
            let _ = app.look_thumbs.get(&face);
            let _ = app.look_thumbs.get(&bare);
            app.draw_look_thumbs(&ctx);
            if app.look_thumbs.failed {
                break;
            }
            if app.look_thumbs.drawn.contains_key(&key(&face)) {
                drawn = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(drawn, "the card is drawn once the face is found (failed: {})", app.look_thumbs.failed);
        assert!(app.look_thumbs.crop.is_some(), "where the face is is kept");
        // And the second time the picture is there at once, nothing queued.
        assert!(app.look_thumbs.get(&face).is_some());
        assert!(app.look_thumbs.wanted.is_empty());
    }
}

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
}

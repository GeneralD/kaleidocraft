//! The small cards used for face looks, backgrounds and filters: sheets of instant-photo paper
//! with a handwritten name.

use crate::theme::{self, pal};
use eframe::egui::{self, Color32, FontId, RichText, Stroke, Vec2};

pub(super) const HEART: Color32 = Color32::from_rgb(0xFF, 0x4D, 0x7D);
/// The paper of an instant photo and the ink written on it; the paper stays light in both themes.
pub(super) const PAPER: Color32 = Color32::from_rgb(0xFB, 0xF9, 0xF3);
const PAPER_HOVER: Color32 = Color32::from_rgb(0xF1, 0xEE, 0xE6);
pub(super) const INK: Color32 = Color32::from_rgb(0x2E, 0x2A, 0x27);
pub(super) const FAINT: Color32 = Color32::from_rgb(0x6E, 0x68, 0x60);
/// The error colour on paper (the theme's own is too light there).
pub(super) const BAD_ON_PAPER: Color32 = Color32::from_rgb(0xB9, 0x1C, 0x1C);

/// What a click on a card asked for.
pub(super) enum Picked {
    Use,
    Heart,
    Delete,
}

#[derive(Default)]
pub(super) struct Card<'a> {
    pub name: &'a str,
    pub on: bool,
    /// `None`: this card cannot be a favorite.
    pub favorite: Option<bool>,
    /// A card with a picture area; `Err` shows that word instead of a picture.
    pub picture: Option<Result<&'a egui::TextureHandle, &'a str>>,
    /// The size of the picture area; `None` is the wide one for scenes.
    pub picture_size: Option<[f32; 2]>,
    /// `Some(true)` once delete was clicked and waits for a second click.
    pub delete: Option<bool>,
}

fn corner_text(ui: &egui::Ui, area: egui::Rect, text: &str, size: f32, colour: Color32) {
    ui.painter().text(area.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(size), colour);
}

/// The gap between cards on a wrapped row: a little more air between the paper sheets.
pub(super) fn gap(ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing = Vec2::new(18.0, 16.0);
}

/// The text cut down with "…" until it fits in `width` points, so it never runs past its card.
pub(super) fn fitted(ui: &egui::Ui, text: &str, font: &FontId, width: f32) -> String {
    let too_wide = |s: &str| ui.painter().layout_no_wrap(s.to_string(), font.clone(), INK).size().x > width;
    if !too_wide(text) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    (0..chars.len()).rev().map(|n| format!("{}…", chars[..n].iter().collect::<String>())).find(|s| !too_wide(s)).unwrap_or_default()
}

/// The handwritten font for names written on the paper.
pub(super) fn written(size: f32) -> FontId {
    FontId::new(size, theme::hand())
}

/// The name and the size it is written at: as large as fits, cut with "…" at the smallest.
fn name_on_card(ui: &egui::Ui, name: &str, width: f32) -> (String, FontId) {
    let fits = |font: &FontId| ui.painter().layout_no_wrap(name.to_string(), font.clone(), INK).size().x <= width;
    match [17.0, 15.0, 14.0].map(written).into_iter().find(fits) {
        Some(font) => (name.to_string(), font),
        None => (fitted(ui, name, &written(14.0), width), written(14.0)),
    }
}

/// The part of a picture (as uv coordinates) that fills `area` without stretching: a centred crop.
pub(super) fn cover(picture: Vec2, area: Vec2) -> egui::Rect {
    let (picture_aspect, area_aspect) = (picture.x / picture.y.max(1.0), area.x / area.y.max(1.0));
    let (x, y) = if picture_aspect > area_aspect {
        ((1.0 - area_aspect / picture_aspect) / 2.0, 0.0)
    } else {
        (0.0, (1.0 - picture_aspect / area_aspect) / 2.0)
    };
    egui::Rect::from_min_max(egui::pos2(x, y), egui::pos2(1.0 - x, 1.0 - y))
}

/// The paper of an instant photo with a soft shadow under it; `on` marks the card in use.
pub(super) fn paper(ui: &egui::Ui, rect: egui::Rect, hovered: bool, on: bool) {
    let shadow = Color32::from_black_alpha(if pal().dark { 110 } else { 50 });
    ui.painter().rect_filled(rect.translate(Vec2::new(1.0, 3.0)), 3.0, shadow);
    ui.painter().rect_filled(rect, 3.0, if hovered { PAPER_HOVER } else { PAPER });
    if on {
        ui.painter().rect_stroke(rect, 3.0, Stroke::new(3.0, pal().accent), egui::StrokeKind::Outside);
    }
}

/// The tick in the corner of the card in use, so that the ring's colour is not the only sign.
/// Painted after the card's picture.
pub(super) fn tick(ui: &egui::Ui, rect: egui::Rect) {
    let at = rect.min + Vec2::splat(11.0);
    ui.painter().circle_filled(at, 9.0, pal().accent);
    let ink = Stroke::new(2.0, pal().on_accent);
    ui.painter().line(vec![at + Vec2::new(-4.0, 0.0), at + Vec2::new(-1.0, 3.0), at + Vec2::new(4.0, -3.0)], ink);
}

pub(super) fn card(ui: &mut egui::Ui, c: Card) -> Option<Picked> {
    let shown = c.picture_size.map_or(Vec2::new(138.0, 76.0), Vec2::from);
    // Instant-photo margins: a thin white border, and a wide strip at the bottom for the name.
    let size = if c.picture.is_some() { shown + Vec2::new(14.0, 47.0) } else { Vec2::new(122.0, 54.0) };
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    paper(ui, rect, resp.hovered(), c.on);
    let name_at = match c.picture {
        None => rect.left_top() + Vec2::new(14.0, 8.0),
        Some(picture) => {
            let area = egui::Rect::from_min_size(rect.min + Vec2::splat(7.0), shown);
            match picture {
                Ok(texture) => {
                    // Painted, not added: adding would move the next card down.
                    let uv = cover(texture.resolution_vec2(), area.size());
                    egui::Image::new(egui::load::SizedTexture::new(texture.id(), area.size())).uv(uv).corner_radius(2.0).paint_at(ui, area);
                }
                Err(word) => {
                    ui.painter().rect_filled(area, 2.0, pal().preview_bg);
                    corner_text(ui, area, word, 13.0, Color32::from_gray(170));
                }
            }
            rect.left_bottom() + Vec2::new(14.0, -31.0)
        }
    };
    // A long name is written smaller, and only then cut at the card's edge; the full name is
    // in the tooltip.
    let (name, font) = name_on_card(ui, c.name, rect.width() - 24.0);
    ui.painter_at(rect).text(name_at, egui::Align2::LEFT_TOP, name, font, INK);
    if c.on {
        tick(ui, rect);
    }
    // On a picture the heart sits on the photo's corner, so the name strip keeps its full width.
    let heart_at = match c.picture {
        None => rect.right_bottom() - Vec2::new(16.0, 14.0),
        Some(_) => rect.min + Vec2::splat(7.0) + shown - Vec2::splat(14.0),
    };
    let heart = egui::Rect::from_center_size(heart_at, Vec2::splat(24.0));
    if let Some(liked) = c.favorite {
        if c.picture.is_some() {
            ui.painter().circle_filled(heart.center(), 11.0, PAPER);
        }
        corner_text(ui, heart, if liked { "♥" } else { "♡" }, 16.0, if liked { HEART } else { FAINT });
    }
    let cross = egui::Rect::from_center_size(rect.right_top() + Vec2::new(-14.0, 14.0), Vec2::splat(22.0));
    if let Some(sure) = c.delete {
        // A backing, so that the cross shows on a picture too.
        if c.picture.is_some() {
            ui.painter().circle_filled(cross.center(), 9.0, PAPER);
        }
        corner_text(ui, cross, "×", 17.0, if sure { BAD_ON_PAPER } else { FAINT });
    }
    let at = resp.interact_pointer_pos();
    let picked = resp.clicked().then(|| match at {
        Some(at) if c.favorite.is_some() && heart.contains(at) => Picked::Heart,
        Some(at) if c.delete.is_some() && cross.contains(at) => Picked::Delete,
        _ => Picked::Use,
    });
    match (c.delete, c.favorite) {
        (Some(true), _) => {
            resp.on_hover_text(RichText::new("Click × again to delete").color(pal().bad));
        }
        (_, Some(_)) => {
            resp.on_hover_text(format!("{}\nClick to use, ♡ to keep in Favorites", c.name));
        }
        _ => {
            resp.on_hover_text(c.name);
        }
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws one card at the top left, clicks at `at` and returns what the card answered.
    fn click(favorite: Option<bool>, delete: Option<bool>, at: egui::Pos2) -> Option<Picked> {
        let ctx = egui::Context::default();
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let mut answer = None;
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
            let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 300.0)));
            let input = egui::RawInput { events, screen_rect, ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                if let Some(picked) = card(ui, Card { name: "x", favorite, delete, ..Card::default() }) {
                    answer = Some(picked);
                }
            });
            // Nothing is on screen here, so the font textures are thrown away.
            output.textures_delta.clear();
        }
        answer
    }

    #[test]
    fn the_heart_the_cross_and_the_rest_of_a_card_answer_differently() {
        let (heart, cross, body) = (egui::pos2(106.0, 40.0), egui::pos2(108.0, 14.0), egui::pos2(40.0, 27.0));
        assert!(matches!(click(Some(false), Some(false), heart), Some(Picked::Heart)));
        assert!(matches!(click(Some(false), Some(false), cross), Some(Picked::Delete)));
        assert!(matches!(click(Some(false), Some(false), body), Some(Picked::Use)));
        // A card without a heart or a cross uses those corners like the rest.
        assert!(matches!(click(None, None, heart), Some(Picked::Use)));
        assert!(matches!(click(None, None, cross), Some(Picked::Use)));
        assert!(click(None, None, egui::pos2(300.0, 200.0)).is_none());
    }
}

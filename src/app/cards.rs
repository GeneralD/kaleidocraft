//! The small cards used for face looks, backgrounds and filters: sheets of instant-photo paper
//! with a handwritten name.

use super::controls::{ICON_BUTTON, focus_ring};
use super::culling::{follow, heart_pressed};
use super::gallery::CARD_GAP;
use crate::icons;
use crate::theme::{self, pal};
use eframe::egui::{self, Color32, FontId, Stroke, Vec2};

/// The amber of "a clip is being sent": white text on it is easy to read.
pub(super) const ON_AIR: Color32 = Color32::from_rgb(0xB4, 0x53, 0x09);
pub(super) const HEART: Color32 = Color32::from_rgb(0xFF, 0x4D, 0x7D);
const STAR: Color32 = Color32::from_rgb(0xE8, 0xA3, 0x00);
/// The paper of an instant photo and the ink written on it; the paper stays light in both themes.
pub(super) const PAPER: Color32 = Color32::from_rgb(0xFB, 0xF9, 0xF3);
const PAPER_HOVER: Color32 = Color32::from_rgb(0xF1, 0xEE, 0xE6);
pub(super) const INK: Color32 = Color32::from_rgb(0x2E, 0x2A, 0x27);
pub(super) const FAINT: Color32 = Color32::from_rgb(0x6E, 0x68, 0x60);
/// The error colour on paper (the theme's own is too light there).
pub(super) const BAD_ON_PAPER: Color32 = Color32::from_rgb(0xB9, 0x1C, 0x1C);

/// Cards are at least this wide, and narrower on a low window, so that a second row shows.
const CELL: f32 = 154.0;
const CELL_LOW: f32 = 125.0;
const CELL_MOST: f32 = 220.0;
const LOW_WINDOW: f32 = 640.0;
/// The proportions of a scene's picture.
pub(super) const SCENE_SHAPE: [f32; 2] = [138.0, 76.0];

/// Corner of a sheet of paper and of the photo on it.
pub(super) const CORNER: f32 = 4.0;

/// What a click on a card asked for.
pub(super) enum Picked {
    Use,
    Heart,
    Delete,
}

#[derive(Default)]
pub(super) struct Card<'a> {
    pub name: &'a str,
    /// More about the card, in its tooltip below the name.
    pub detail: &'a str,
    pub on: bool,
    /// `None`: this card cannot be a favorite.
    pub favorite: Option<bool>,
    /// A card with a picture area; `Err` shows that word instead of a picture.
    pub picture: Option<Result<&'a egui::TextureHandle, &'a str>>,
    /// The size of the picture area; `None` is the wide one for scenes.
    pub picture_size: Option<[f32; 2]>,
    /// `Some(true)` once delete was clicked and waits for a second click.
    pub delete: Option<bool>,
    /// What the mark that keeps the card looks like and says.
    pub keeper: Keeper,
    /// What the card shows is being sent right now.
    pub live: bool,
    /// The key that fires the card, shown in the corner of its picture.
    pub badge: Option<char>,
}

/// What the button that keeps a card looks like.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Keeper {
    #[default]
    Heart,
    Star,
    /// A star that gives the card a number key.
    Key,
}

/// Whether the window is too low for cards of the usual size.
pub(super) fn low_window(ctx: &egui::Context) -> bool {
    ctx.content_rect().height() < LOW_WINDOW
}

/// How many cards go side by side in `width` points when each is `least` or wider, and how wide
/// each is then.
fn cells(width: f32, least: f32) -> (usize, f32) {
    let columns = ((width + CARD_GAP) / (least + CARD_GAP)).floor().max(1.0);
    // Two points to spare, so that rounding never pushes the last card to the next row.
    let each = ((width - (columns - 1.0) * CARD_GAP) / columns - 2.0).floor().min(CELL_MOST);
    (columns as usize, each)
}

/// The cards of every tab, sized alike: the columns and card width for the room left in `ui`.
/// Ask before starting a wrapped row, which hands its width out card by card.
pub(super) fn grid(ui: &egui::Ui) -> (usize, f32) {
    cells(ui.available_width(), if low_window(ui.ctx()) { CELL_LOW } else { CELL })
}

/// The picture area of a card `cell` points wide, in the proportions of `shape`.
pub(super) fn picture_area(cell: f32, shape: [f32; 2]) -> [f32; 2] {
    let wide = cell - 14.0;
    [wide, (wide * shape[1] / shape[0]).round()]
}

fn corner_text(ui: &egui::Ui, area: egui::Rect, text: &str, font: FontId, colour: Color32) {
    ui.painter().text(area.center(), egui::Align2::CENTER_CENTER, text, font, colour);
}

/// The gap between cards on a wrapped row: a little more air between the paper sheets.
pub(super) fn gap(ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing = Vec2::splat(CARD_GAP);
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
pub(super) fn name_on_card(ui: &egui::Ui, name: &str, width: f32) -> (String, FontId) {
    let fits = |font: &FontId| ui.painter().layout_no_wrap(name.to_string(), font.clone(), INK).size().x <= width;
    match [17.0, 15.0, 14.0].map(written).into_iter().find(fits) {
        Some(font) => (name.to_string(), font),
        None => (fitted(ui, name, &written(14.0), width), written(14.0)),
    }
}

/// The id of the heart on the card `card`.
pub(super) fn heart_id(card: egui::Id) -> egui::Id {
    card.with("heart")
}

/// The favorite heart on a card: its own button, reached with Tab after the card.
pub(super) fn heart_button(ui: &egui::Ui, id: egui::Id, at: egui::Pos2, liked: bool, on_picture: bool, name: &str) -> egui::Response {
    keeper_button(ui, id, at, liked, on_picture, name, Keeper::Heart)
}

/// The heart or the star on a card, which keeps it: its own button, reached with Tab after the card.
pub(super) fn keeper_button(ui: &egui::Ui, id: egui::Id, at: egui::Pos2, kept: bool, on_picture: bool, name: &str, keeper: Keeper) -> egui::Response {
    let area = egui::Rect::from_center_size(at, Vec2::splat(ICON_BUTTON));
    let response = ui.interact(area, heart_id(id), egui::Sense::click());
    let lively = response.hovered() || response.has_focus();
    if on_picture || lively {
        ui.painter().circle_filled(at, if lively { 13.0 } else { 11.0 }, PAPER);
    }
    let family = if kept { icons::filled_family() } else { icons::family() };
    let (icon, colour, word) = match keeper {
        Keeper::Heart => (icons::HEART, HEART, "Favorites"),
        Keeper::Star | Keeper::Key => (icons::STAR, STAR, "starred"),
    };
    corner_text(ui, area, icon, FontId::new(if lively { 18.0 } else { 16.0 }, family), if kept || lively { colour } else { FAINT });
    let said = match (keeper, kept) {
        (Keeper::Heart, true) => format!("Remove {name} from {word}"),
        (Keeper::Heart, false) => format!("Add {name} to {word}"),
        (Keeper::Star, true) => format!("Take the star off {name}"),
        (Keeper::Star, false) => format!("Star {name}, so it is kept"),
        (Keeper::Key, true) => format!("Free the number key of {name}"),
        (Keeper::Key, false) => format!("Assign a number key to {name}"),
    };
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, kept, &said));
    focus_ring(ui, &response, ICON_BUTTON / 2.0);
    response.on_hover_text(said)
}

/// The delete cross on a saved card; once clicked it asks with a red "Delete?" pill.
fn delete_button(ui: &egui::Ui, id: egui::Id, corner: egui::Pos2, asking: bool, name: &str) -> egui::Response {
    let area = if asking {
        egui::Rect::from_min_max(corner + Vec2::new(-68.0, 1.0), corner + Vec2::new(-3.0, 1.0 + ICON_BUTTON))
    } else {
        egui::Rect::from_center_size(corner + Vec2::new(-14.0, 14.0), Vec2::splat(ICON_BUTTON))
    };
    let response = ui.interact(area, id.with("delete"), egui::Sense::click());
    let lively = response.hovered() || response.has_focus();
    if asking {
        // The pill is painted thinner than what takes the click.
        ui.painter().rect_filled(area.shrink2(Vec2::new(0.0, 2.0)), 12.0, BAD_ON_PAPER);
        corner_text(ui, area, "Delete?", FontId::proportional(12.0), Color32::WHITE);
    } else {
        ui.painter().circle_filled(area.center(), if lively { 12.0 } else { 10.0 }, PAPER);
        corner_text(ui, area, icons::X, FontId::new(14.0, icons::family()), if lively { BAD_ON_PAPER } else { FAINT });
    }
    let said = if asking { format!("Confirm deleting {name}") } else { format!("Delete {name}") };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
    focus_ring(ui, &response, 12.0);
    response.on_hover_text(if asking { "Click again to delete".to_string() } else { said })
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
    ui.painter().add(theme::shadow().as_shape(rect, CORNER));
    ui.painter().rect_filled(rect, CORNER, if hovered { PAPER_HOVER } else { PAPER });
    if on {
        ui.painter().rect_stroke(rect, CORNER, Stroke::new(3.0, pal().accent), egui::StrokeKind::Outside);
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

/// `id` names the card whatever is listed above it, so the keyboard focus stays on it when a
/// favorites section appears.
pub(super) fn card(ui: &mut egui::Ui, id: egui::Id, c: Card) -> Option<Picked> {
    let shown = Vec2::from(c.picture_size.unwrap_or(SCENE_SHAPE));
    // Instant-photo margins: a thin white border, and a wide strip at the bottom for the name.
    let size = if c.picture.is_some() { shown + Vec2::new(14.0, 47.0) } else { Vec2::new(122.0, 54.0) };
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    follow(ui, rect, id);
    let resp = ui.interact(rect, id, egui::Sense::click());
    paper(ui, rect, resp.hovered(), c.on);
    let name_at = match c.picture {
        None => rect.left_top() + Vec2::new(14.0, 8.0),
        Some(picture) => {
            let area = egui::Rect::from_min_size(rect.min + Vec2::splat(7.0), shown);
            match picture {
                Ok(texture) => {
                    // Painted, not added: adding would move the next card down.
                    let uv = cover(texture.resolution_vec2(), area.size());
                    egui::Image::new(egui::load::SizedTexture::new(texture.id(), area.size())).uv(uv).corner_radius(CORNER).paint_at(ui, area);
                    if c.live {
                        let pill = egui::Rect::from_min_size(area.left_bottom() + Vec2::new(6.0, -24.0), Vec2::new(58.0, 18.0));
                        ui.painter().rect_filled(pill, 9.0, ON_AIR);
                        corner_text(ui, pill, "ON AIR", FontId::proportional(11.0), Color32::WHITE);
                    }
                }
                Err(word) => {
                    ui.painter().rect_filled(area, CORNER, pal().preview_bg);
                    // The "add" card shows a plus sign, which lives in the icon font.
                    let font = if word == icons::PLUS { FontId::new(28.0, icons::family()) } else { FontId::proportional(12.0) };
                    corner_text(ui, area, word, font, Color32::from_gray(170));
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
    if let Some(key) = c.badge {
        // The other top corner from the tick of a card in use.
        let at = rect.right_top() + Vec2::new(-19.0, 19.0);
        ui.painter().circle_filled(at, 10.0, INK);
        ui.painter().text(at, egui::Align2::CENTER_CENTER, key, FontId::proportional(13.0), PAPER);
    }
    let (on, name) = (c.on, c.name);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
    focus_ring(ui, &resp, 4.0);
    // On a picture the heart sits on the photo's corner, so the name strip keeps its full width.
    let heart_at = match c.picture {
        None => rect.right_bottom() - Vec2::new(16.0, 14.0),
        Some(_) => rect.min + Vec2::splat(7.0) + shown - Vec2::splat(14.0),
    };
    let mut picked = resp.clicked().then_some(Picked::Use);
    let tip = [name, c.detail, if c.favorite.is_some() { "Click to use" } else { "" }].iter().filter(|line| !line.is_empty()).copied().collect::<Vec<_>>().join("\n");
    resp.on_hover_text(tip);
    if let Some(liked) = c.favorite
        && heart_pressed(ui, id, &keeper_button(ui, id, heart_at, liked, c.picture.is_some(), name, c.keeper))
    {
        picked = Some(Picked::Heart);
    }
    if let Some(asking) = c.delete
        && delete_button(ui, id, rect.right_top(), asking, name).clicked()
    {
        picked = Some(Picked::Delete);
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws one card at the top left, clicks at `at` and returns what the card answered.
    fn click(favorite: Option<bool>, delete: Option<bool>, at: egui::Pos2) -> Option<Picked> {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let mut answer = None;
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
            let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 300.0)));
            let input = egui::RawInput { events, screen_rect, ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                if let Some(picked) = card(ui, egui::Id::unique("x"), Card { name: "x", favorite, delete, ..Card::default() }) {
                    answer = Some(picked);
                }
            });
            // Nothing is on screen here, so the font textures are thrown away.
            output.textures_delta.clear();
        }
        answer
    }

    /// Presses Tab `tabs` times on one card, then Enter, and returns what the card answered.
    fn keys(tabs: usize) -> Option<Picked> {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let press = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        let release = |key| egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() };
        let mut frames = vec![vec![]];
        frames.extend((0..tabs).flat_map(|_| [vec![press(egui::Key::Tab)], vec![release(egui::Key::Tab)]]));
        frames.extend([vec![press(egui::Key::Enter)], vec![release(egui::Key::Enter)]]);
        let mut answer = None;
        for events in frames {
            let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 300.0)));
            let input = egui::RawInput { events, screen_rect, ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                if let Some(picked) = card(ui, egui::Id::unique("x"), Card { name: "x", favorite: Some(false), delete: Some(false), ..Card::default() }) {
                    answer = Some(picked);
                }
            });
            output.textures_delta.clear();
        }
        answer
    }

    /// One frame of a window 400 by 300 points with `events` in it, `second` seconds in.
    fn frame(ctx: &egui::Context, second: f64, events: Vec<egui::Event>, draw: impl FnMut(&mut egui::Ui)) {
        let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 300.0)));
        let mut output = ctx.run_ui(egui::RawInput { events, screen_rect, time: Some(second), ..Default::default() }, draw);
        output.textures_delta.clear();
    }

    fn tab(pressed: bool) -> egui::Event {
        egui::Event::Key { key: egui::Key::Tab, physical_key: None, pressed, repeat: false, modifiers: Default::default() }
    }

    fn named(ui: &mut egui::Ui, name: &str) -> egui::Rect {
        ui.scope(|ui| card(ui, egui::Id::unique(name), Card { name, favorite: Some(false), ..Card::default() })).response.rect
    }

    #[test]
    fn the_focus_stays_on_a_card_when_another_appears_above_it() -> Result<(), Box<dyn std::error::Error>> {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        [(0.0, vec![]), (0.1, vec![tab(true)]), (0.2, vec![tab(false)])].into_iter().for_each(|(second, events)| {
            frame(&ctx, second, events, |ui| {
                named(ui, "b");
            })
        });
        // A card appears above, then Enter: the card that answers is the one Tab went to.
        let enter = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
        let mut answered = Vec::new();
        [(0.3, vec![]), (0.4, vec![enter(true)]), (0.5, vec![enter(false)])].into_iter().for_each(|(second, events)| {
            frame(&ctx, second, events, |ui| {
                answered.extend(
                    ["favorite above", "b"].into_iter().filter(|name| ui.scope(|ui| card(ui, egui::Id::unique(*name), Card { name, favorite: Some(false), ..Card::default() })).inner.is_some()),
                );
            })
        });
        assert_eq!(answered, ["b"]);
        Ok(())
    }

    #[test]
    fn tab_scrolls_to_a_card_that_is_out_of_view() -> Result<(), Box<dyn std::error::Error>> {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut scrolled = 0.0;
        let mut list = |ui: &mut egui::Ui| {
            let out = egui::ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                (0..10).for_each(|n| {
                    named(ui, &n.to_string());
                });
            });
            scrolled = out.state.clamped_offset().y;
        };
        // Twelve stops: six cards with their hearts, well below the first hundred points. The
        // frames after that let the scrolling finish.
        let presses = (0..12).flat_map(|_| [vec![tab(true)], vec![tab(false)]]);
        std::iter::once(vec![]).chain(presses).chain(std::iter::repeat_n(vec![], 40)).enumerate().for_each(|(n, events)| frame(&ctx, n as f64 / 20.0, events, &mut list));
        assert!(scrolled > 100.0, "{scrolled}");
        Ok(())
    }

    #[test]
    fn the_heart_and_the_cross_take_a_click_as_wide_as_a_macos_control() -> Result<(), Box<dyn std::error::Error>> {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut sizes = Vec::new();
        frame(&ctx, 0.0, vec![], |ui| {
            let id = egui::Id::unique("x");
            let at = egui::pos2(100.0, 100.0);
            sizes = vec![heart_button(ui, id, at, false, true, "x").rect.size(), delete_button(ui, id, at, false, "x").rect.size(), delete_button(ui, id.with("asked"), at, true, "x").rect.size()];
        });
        // 28 points: the default size of a control on macOS, whatever ours is called.
        assert!(sizes.iter().all(|s| s.x >= 28.0 && s.y >= 28.0), "{sizes:?}");
        Ok(())
    }

    #[test]
    fn cards_fill_the_row_and_shrink_before_leaving_it_empty() {
        for (width, least) in [(694.0, CELL), (428.0, CELL_LOW), (900.0, CELL)] {
            let (columns, each) = cells(width, least);
            let used = columns as f32 * each + (columns as f32 - 1.0) * CARD_GAP;
            assert!(used <= width && width - used < 3.0 * columns as f32, "{width}: {columns} x {each}");
        }
        assert_eq!(cells(428.0, CELL_LOW).0, 3);
        assert_eq!(cells(428.0, CELL).0, 2);
        assert_eq!(cells(300.0, CELL), (1, CELL_MOST));
    }

    #[test]
    fn the_heart_and_the_cross_are_reached_with_the_keyboard() {
        assert!(matches!(keys(1), Some(Picked::Use)));
        assert!(matches!(keys(2), Some(Picked::Heart)));
        assert!(matches!(keys(3), Some(Picked::Delete)));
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

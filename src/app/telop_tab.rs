//! The Telop tab: favorites first, then every look. A card picks the look and switches the
//! telop on; the one in use, clicked again, takes it off, and so does the Off card or the cross
//! on the side panel's Telop row.

use super::cards::{Card, Keeper, Picked, SCENE_SHAPE, card, gap, grid, picture_area};
use super::gallery::{heading, list};
use super::{App, Tab, stand_in};
use crate::camera::{self, Frame};
use crate::captions::{Align, Mode, State, WIDTH_RANGE};
use crate::captions::styles::{STYLES, style_of};
use crate::icons;
use crate::theme::pal;
use eframe::egui::{self, Color32, RichText};

/// What the cards show on the picture: both scripts, so that a look can be judged for either.
const SAMPLE: &str = "こんにちは Hello";

/// The red of an error line, as elsewhere in the preferences.
const TROUBLE: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);

/// The sample portrait at twice the size of the other cards' pictures, so that the letters stay sharp.
fn sample_picture() -> &'static (usize, usize, Vec<u8>) {
    static PICTURE: std::sync::OnceLock<(usize, usize, Vec<u8>)> = std::sync::OnceLock::new();
    PICTURE.get_or_init(|| {
        let (w, h, rgb) = stand_in::large();
        let width = 384;
        image::RgbImage::from_raw(*w as u32, *h as u32, rgb.clone()).map_or_else(
            || (*w, *h, rgb.clone()),
            |full| {
                let small = image::imageops::resize(&full, width, (width as usize * *h / *w).max(1) as u32, image::imageops::FilterType::Triangle);
                (small.width() as usize, small.height() as usize, small.into_raw())
            },
        )
    })
}

/// How many card pictures are drawn in one frame: drawing letters can wait for a font, so the
/// tab opens at once and its cards fill in.
const THUMBS_PER_FRAME: usize = 2;

impl App {
    /// The pictures of the cards, a few each frame until all are there: the plain sample portrait
    /// for "off" (key 0), and the portrait with a line of sample text in each look (key 1 and up).
    fn telop_thumbs(&mut self, ctx: &egui::Context) {
        // The cards show the telop in the range and on the side that are set: a change draws them again,
        // a few each frame, while the old pictures stay until the new ones are there.
        let layout = (self.settings.captions_width, self.settings.captions_align);
        if self.telop_thumbs_layout != Some(layout) {
            self.telop_thumbs_layout = Some(layout);
            self.telop_redo = (1..=STYLES.len()).collect();
        }
        self.captions.set_layout(crate::captions::Layout { mode: self.settings.captions_mode, width_pct: layout.0, align: layout.1, ..Default::default() });
        let missing: Vec<usize> = (0..=STYLES.len()).filter(|key| !self.telop_thumbs.contains_key(key) || self.telop_redo.contains(key)).take(THUMBS_PER_FRAME).collect();
        if missing.is_empty() {
            return;
        }
        self.telop_redo.retain(|key| !missing.contains(key));
        let (w, h, plain) = sample_picture();
        let frame = |rgb: Vec<u8>| camera::make_preview(&Frame { width: *w, height: *h, rgb });
        missing.into_iter().for_each(|key| {
            let image = match key.checked_sub(1).map(|at| &STYLES[at]) {
                None => frame(plain.clone()),
                Some(style) => frame(self.captions.sample(style, SAMPLE, plain.clone(), *w, *h)),
            };
            let name = key.checked_sub(1).map_or("off", |at| STYLES[at].id);
            self.telop_thumbs.insert(key, ctx.load_texture(format!("telop-{name}"), image, egui::TextureOptions::LINEAR));
        });
        ctx.request_repaint();
    }

    /// The look in use, or `None` while the telop is off.
    pub(super) fn telop_look(&self) -> Option<usize> {
        let id = style_of(&self.settings.captions_style).id;
        self.settings.captions.then(|| STYLES.iter().position(|s| s.id == id)).flatten()
    }

    /// What the side panel says about the telop.
    pub(super) fn telop_name(&self) -> String {
        self.telop_look().map_or_else(|| "None".to_string(), |at| STYLES[at].name.to_string())
    }

    /// Put a look on, which also switches the telop on; `None` switches it off.
    pub(super) fn choose_telop(&mut self, look: Option<usize>) {
        match look {
            Some(at) => {
                self.settings.captions_style = STYLES[at].id.to_string();
                self.settings.captions = true;
            }
            None => self.settings.captions = false,
        }
        self.save_settings();
    }

    /// A click on a card: the look already in use is taken off again, like a background.
    fn use_telop(&mut self, look: Option<usize>) {
        let in_use = look.is_some() && look == self.telop_look();
        self.choose_telop(if in_use { None } else { look });
    }

    pub(super) fn is_telop_favorite(&self, id: &str) -> bool {
        self.settings.favorite_telops.iter().any(|f| f == id)
    }

    pub(super) fn toggle_telop_favorite(&mut self, id: &str) {
        let list = &mut self.settings.favorite_telops;
        match list.iter().position(|f| f == id) {
            Some(at) => {
                list.remove(at);
            }
            None => list.push(id.to_string()),
        }
        self.save_settings();
    }

    /// The favorite looks, in the order they were kept; ids of looks that are gone are skipped.
    fn favorite_looks_of_telop(&self) -> Vec<usize> {
        self.settings.favorite_telops.iter().filter_map(|id| STYLES.iter().position(|s| s.id == *id)).collect()
    }

    /// How the telop is laid out: subtitle or Niconico style, how much of the width it may use, and where.
    fn telop_layout(&mut self, ui: &mut egui::Ui) {
        let before = (self.settings.captions_mode, self.settings.captions_width, self.settings.captions_align);
        ui.horizontal(|ui| {
            ui.label("Display");
            [(Mode::Subtitle, "Subtitle"), (Mode::Scroll, "Niconico")].into_iter().for_each(|(mode, label)| {
                if ui.selectable_label(self.settings.captions_mode == mode, label).clicked() {
                    self.settings.captions_mode = mode;
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label("Width");
            ui.add(egui::Slider::new(&mut self.settings.captions_width, WIDTH_RANGE).suffix("%"));
            [(Align::Left, "Left"), (Align::Center, "Centre"), (Align::Right, "Right")].into_iter().for_each(|(align, label)| {
                if ui.selectable_label(self.settings.captions_align == align, label).clicked() {
                    self.settings.captions_align = align;
                }
            });
        });
        ui.add(egui::Label::new(RichText::new("Keep the telop inside the part of the picture that a video call shows").size(12.0).color(pal().muted)).wrap());
        if before != (self.settings.captions_mode, self.settings.captions_width, self.settings.captions_align) {
            // Written once the pointer is up, not for every step of the slider.
            self.unsaved = true;
        }
    }

    /// A grid of cards for these looks (`None` is the Off card); what was clicked, if anything.
    fn telop_cards(&mut self, ui: &mut egui::Ui, section: &str, looks: &[Option<usize>]) -> Option<(Option<usize>, Picked)> {
        let (columns, cell) = grid(ui);
        gap(ui);
        let in_use = self.telop_look();
        let mut picked = None;
        for row in looks.chunks(columns) {
            ui.horizontal(|ui| {
                for &look in row {
                    let (name, detail) = look.map_or(("Off", "No telop on the picture"), |at| (STYLES[at].name, STYLES[at].detail));
                    // Off is "in use" while the telop is off; it has no heart.
                    let on = if look.is_none() { in_use.is_none() } else { look == in_use };
                    let favorite = look.map(|at| self.is_telop_favorite(STYLES[at].id));
                    let key = look.map_or(0, |at| at + 1);
                    let c = Card { name, detail, on, favorite, keeper: Keeper::Heart, picture: Some(self.telop_thumbs.get(&key).ok_or("Drawing…")), picture_size: Some(picture_area(cell, SCENE_SHAPE)), ..Default::default() };
                    if let Some(what) = card(ui, egui::Id::unique(("telop", section, key)), c) {
                        picked = Some((look, what));
                    }
                }
            });
        }
        picked
    }

    pub(super) fn telop_tab(&mut self, ui: &mut egui::Ui) {
        self.telop_thumbs(ui.ctx());
        ui.add(egui::Label::new(RichText::new("Pick a look to show what you say as a telop on the picture · click it again, or pick Off, to stop").size(12.0).color(pal().muted)).wrap());
        match self.captions.state() {
            State::Off => {}
            State::Preparing(what) => {
                ui.label(RichText::new(format!("Getting ready: {what}…")).size(12.0).color(pal().muted));
                // The recognizer reports in on its own; look again soon.
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
            }
            State::Listening => {
                ui.label(RichText::new("Listening").size(12.0).color(pal().muted));
            }
            State::Partial(why) => {
                ui.label(RichText::new("Listening").size(12.0).color(pal().muted));
                ui.add(egui::Label::new(RichText::new(why).size(12.0).color(TROUBLE)).wrap());
            }
            State::Failed(why) => {
                ui.add(egui::Label::new(RichText::new(why).size(12.0).color(TROUBLE)).wrap());
            }
        }
        ui.add_space(8.0);
        self.telop_layout(ui);
        ui.add_space(8.0);
        let mut picked = None;
        list(Tab::Telop, &mut self.to_top).show(ui, |ui| {
            let favorites: Vec<Option<usize>> = self.favorite_looks_of_telop().into_iter().map(Some).collect();
            if !favorites.is_empty() {
                heading(ui, Some(icons::filled(icons::HEART)), "FAVORITES", Some(favorites.len()));
                picked = self.telop_cards(ui, "favorites", &favorites).or_else(|| picked.take());
                ui.add_space(12.0);
            }
            heading(ui, None, "ALL TELOPS", Some(STYLES.len()));
            let all: Vec<Option<usize>> = std::iter::once(None).chain((0..STYLES.len()).map(Some)).collect();
            picked = self.telop_cards(ui, "all", &all).or_else(|| picked.take());
            ui.add_space(12.0);
        });
        match picked {
            Some((look, Picked::Use)) => self.use_telop(look),
            Some((Some(at), Picked::Heart)) => self.toggle_telop_favorite(STYLES[at].id),
            Some((_, Picked::Heart | Picked::Delete)) | None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::captions::styles::STYLES;

    fn test_app() -> crate::app::App {
        crate::app::test_window(|_, _| {}).into_state()
    }

    #[test]
    fn choosing_a_look_switches_the_telop_on_and_off_switches_it_off() {
        let mut app = test_app();
        assert!(!app.settings.captions);
        assert_eq!(app.telop_look(), None);
        app.choose_telop(Some(2));
        assert_eq!(app.telop_look(), Some(2));
        assert_eq!(app.settings.captions_style, STYLES[2].id);
        app.choose_telop(None);
        assert_eq!(app.telop_look(), None);
        assert_eq!(app.settings.captions_style, STYLES[2].id, "the look is kept for the next time");
    }

    #[test]
    fn a_click_on_the_look_in_use_takes_it_off_and_another_look_replaces_it() {
        let mut app = test_app();
        app.use_telop(Some(1));
        assert_eq!(app.telop_look(), Some(1));
        app.use_telop(Some(3));
        assert_eq!(app.telop_look(), Some(3));
        app.use_telop(Some(3));
        assert_eq!(app.telop_look(), None);
        app.use_telop(Some(3));
        app.use_telop(None);
        assert_eq!(app.telop_look(), None, "the Off card");
    }

    #[test]
    fn the_side_panel_says_none_or_the_name_of_the_look() {
        let mut app = test_app();
        assert_eq!(app.telop_name(), "None");
        app.choose_telop(Some(0));
        assert_eq!(app.telop_name(), STYLES[0].name);
    }

    #[test]
    fn favorites_are_kept_in_order_toggled_and_skip_looks_that_are_gone() {
        let mut app = test_app();
        app.toggle_telop_favorite(STYLES[4].id);
        app.toggle_telop_favorite(STYLES[1].id);
        assert!(app.is_telop_favorite(STYLES[4].id));
        assert_eq!(app.favorite_looks_of_telop(), [4, 1]);
        app.settings.favorite_telops.push("no-such-look".into());
        assert_eq!(app.favorite_looks_of_telop(), [4, 1]);
        app.toggle_telop_favorite(STYLES[4].id);
        assert!(!app.is_telop_favorite(STYLES[4].id));
        assert_eq!(app.favorite_looks_of_telop(), [1]);
    }

    /// A window of the Telop tab over recognition that is there, with every card drawn.
    fn telop_window() -> egui_kittest::Harness<'static, crate::app::App> {
        let mut window = crate::app::test_window(|ui, app| app.telop_tab(ui));
        let (captions, _) = crate::captions::tests::scripted(true);
        window.state_mut().captions = captions;
        (0..2 + STYLES.len()).for_each(|_| window.step());
        window
    }

    #[test]
    fn a_click_on_a_card_picks_that_look_and_a_second_click_takes_it_off() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = telop_window();
        window.get_all_by_label(STYLES[2].name).next().ok_or("a card")?.click();
        window.step();
        assert_eq!(window.state().telop_look(), Some(2));
        window.get_all_by_label(STYLES[2].name).next().ok_or("a card")?.click();
        window.step();
        assert_eq!(window.state().telop_look(), None);
        Ok(())
    }

    #[test]
    fn the_off_card_takes_the_telop_off() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = telop_window();
        window.state_mut().choose_telop(Some(1));
        window.step();
        window.get_by_label("Off").click();
        window.step();
        assert_eq!(window.state().telop_look(), None);
        Ok(())
    }

    #[test]
    fn the_heart_keeps_a_look_and_a_favorites_section_shows_it() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = telop_window();
        let name = STYLES[3].name;
        window.get_by_label(format!("Add {name} to Favorites").as_str()).click();
        window.step();
        assert_eq!(window.state().settings.favorite_telops, [STYLES[3].id]);
        (0..2 + STYLES.len()).for_each(|_| window.step());
        window.get_all_by_label(format!("Remove {name} from Favorites").as_str()).next().ok_or("a heart")?.click();
        window.step();
        assert!(window.state().settings.favorite_telops.is_empty());
        Ok(())
    }

    #[test]
    fn each_state_of_the_recognizer_is_said_on_the_tab() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = crate::app::test_window(|ui, app| app.telop_tab(ui));
        let (captions, script) = crate::captions::tests::scripted(true);
        window.state_mut().captions = captions;
        window.step();
        script.borrow_mut().status = "listening".into();
        window.state_mut().settings.captions = true;
        window.state_mut().pump_captions();
        window.step();
        window.get_by_label("Listening");
        script.borrow_mut().refusing = Some("microphone denied".into());
        window.state_mut().settings.captions = false;
        window.state_mut().pump_captions();
        window.state_mut().settings.captions = true;
        window.state_mut().pump_captions();
        window.step();
        window.get_by_label("microphone denied");
        Ok(())
    }

    #[test]
    fn the_cards_get_a_picture_each() {
        let mut app = test_app();
        let ctx = eframe::egui::Context::default();
        app.telop_thumbs(&ctx);
        assert!(app.telop_thumbs.len() < 1 + STYLES.len(), "the tab opens before every picture is drawn");
        (0..1 + STYLES.len()).for_each(|_| app.telop_thumbs(&ctx));
        assert_eq!(app.telop_thumbs.len(), 1 + STYLES.len());
    }
}

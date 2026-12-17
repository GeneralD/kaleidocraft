//! Live captions in the app: the Telop tab (off, or one of the looks), the language in the
//! preferences, and taking in what was heard.

use super::cards::{Card, Picked, SCENE_SHAPE, card, gap, grid, picture_area};
use super::gallery::{heading, list};
use super::{App, Tab, stand_in};
use crate::camera::{self, Frame};
use crate::captions::State;
use crate::captions::styles::{STYLES, style_of};
use crate::theme::pal;
use eframe::egui::{self, Color32, RichText};
use std::time::Instant;

/// What the cards show on the picture: both scripts, so that a look can be judged for either.
const SAMPLE: &str = "こんにちは Hello";

/// The red of an error line, as elsewhere in the preferences.
const TROUBLE: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);

/// The languages offered: what is shown, and the locale it stands for.
const LANGUAGES: [(&str, &str); 3] = [("Same as this Mac", ""), ("Japanese", "ja-JP"), ("English", "en-US")];

/// The sample portrait at twice the size of the other cards' pictures, so that the letters stay sharp.
fn sample_picture() -> (usize, usize, Vec<u8>) {
    let (w, h, rgb) = stand_in::large();
    let width = 384;
    image::RgbImage::from_raw(*w as u32, *h as u32, rgb.clone()).map_or_else(
        || (*w, *h, rgb.clone()),
        |full| {
            let small = image::imageops::resize(&full, width, (width as usize * *h / *w).max(1) as u32, image::imageops::FilterType::Triangle);
            (small.width() as usize, small.height() as usize, small.into_raw())
        },
    )
}

impl App {
    /// Follow the setting, and take in what was heard since the last call.
    pub(super) fn pump_captions(&mut self) {
        self.captions.set_locale(&self.settings.captions_language);
        self.captions.set_style(&self.settings.captions_style);
        self.captions.set_on(self.settings.captions);
        self.captions.pump(Instant::now());
    }

    /// Put the telop on the pictures of this frame. The camera picture is turned in the mirror
    /// afterwards when it is shown, photographed or recorded, so the letters go on reversed
    /// then; what is sent is never mirrored, so for `live` that picture gets its own copy.
    pub(super) fn caption_frame(&mut self, rgb: &mut [u8], width: usize, height: usize, live: bool, now: Instant) -> Option<Vec<u8>> {
        let mirrored = self.settings.mirror_preview;
        let sent = (live && mirrored && self.captions.showing(now)).then(|| {
            let mut copy = rgb.to_vec();
            self.captions.over(&mut copy, width, height, now, false);
            copy
        });
        self.captions.over(rgb, width, height, now, mirrored);
        sent
    }

    /// The menu-bar item asked to switch the captions. Where they cannot run, nothing changes.
    pub(super) fn toggle_captions(&mut self) {
        if !self.captions.available() {
            return;
        }
        self.settings.captions = !self.settings.captions;
        self.save_settings();
    }

    /// Tell the menu-bar item whether captions exist here and whether they are on, when that has changed.
    pub(super) fn tell_menu_bar_captions(&mut self) {
        let state = (self.captions.available(), self.settings.captions);
        if self.captions_told.replace(state) != Some(state) {
            crate::menu_bar::captions(state.0, state.1);
        }
    }

    /// The part of the preferences that is about captions: the language. Switching the telop on
    /// and choosing its look is in the Telop tab. Where speech cannot be recognized (before
    /// macOS 26), there is nothing to show.
    pub(super) fn captions_settings(&mut self, ui: &mut egui::Ui) {
        if !self.captions.available() {
            return;
        }
        heading(ui, None, "TELOP", None);
        ui.horizontal(|ui| {
            ui.label("Language spoken");
            LANGUAGES.iter().for_each(|(label, locale)| {
                if ui.selectable_label(self.settings.captions_language == *locale, *label).clicked() {
                    self.settings.captions_language = (*locale).to_string();
                    self.save_settings();
                }
            });
        });
        ui.add(egui::Label::new(RichText::new("Recognized on this Mac with the microphone; the voice never leaves it. Switch the telop on in the Telop tab or from the menu bar.").size(12.0).color(pal().muted)).wrap());
        ui.add_space(16.0);
    }

    /// The pictures of the Telop tab's cards, made once: the plain sample portrait for "off", and
    /// the portrait with a line of sample text in each look.
    fn telop_thumbs(&mut self, ctx: &egui::Context) {
        if !self.telop_thumbs.is_empty() {
            return;
        }
        let (w, h, plain) = sample_picture();
        let frame = |rgb: Vec<u8>| camera::make_preview(&Frame { width: w, height: h, rgb });
        self.telop_thumbs.insert(0, ctx.load_texture("telop-off", frame(plain.clone()), egui::TextureOptions::LINEAR));
        STYLES.iter().enumerate().for_each(|(at, style)| {
            let rgb = self.captions.sample(style, SAMPLE, plain.clone(), w, h);
            self.telop_thumbs.insert(at + 1, ctx.load_texture(format!("telop-{}", style.id), frame(rgb), egui::TextureOptions::LINEAR));
        });
    }

    /// Choose a look, which also switches the telop on; `None` switches it off.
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

    /// What is on the cards, in order: "off", then every look.
    fn telop_cards(&self) -> Vec<Option<usize>> {
        std::iter::once(None).chain((0..STYLES.len()).map(Some)).collect()
    }

    pub(super) fn telop_tab(&mut self, ui: &mut egui::Ui) {
        self.telop_thumbs(ui.ctx());
        ui.add(egui::Label::new(RichText::new("Pick a look to show what you say as a telop on the picture · pick Off to stop").size(12.0).color(pal().muted)).wrap());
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
            State::Failed(why) => {
                ui.add(egui::Label::new(RichText::new(why).size(12.0).color(TROUBLE)).wrap());
            }
        }
        ui.add_space(8.0);
        let mut picked = None;
        let (cards, chosen) = (self.telop_cards(), style_of(&self.settings.captions_style).id);
        list(Tab::Telop, &mut self.to_top).show(ui, |ui| {
            let (columns, cell) = grid(ui);
            gap(ui);
            for row in cards.chunks(columns) {
                ui.horizontal(|ui| {
                    for &look in row {
                        let (name, detail, on) = match look {
                            None => ("Off", "No telop on the picture", !self.settings.captions),
                            Some(at) => (STYLES[at].name, STYLES[at].detail, self.settings.captions && STYLES[at].id == chosen),
                        };
                        let key = look.map_or(0, |at| at + 1);
                        let c = Card { name, detail, on, picture: Some(self.telop_thumbs.get(&key).ok_or("No preview")), picture_size: Some(picture_area(cell, SCENE_SHAPE)), ..Default::default() };
                        if let Some(Picked::Use) = card(ui, egui::Id::unique(("telop", key)), c) {
                            picked = Some(look);
                        }
                    }
                });
            }
        });
        if let Some(look) = picked {
            self.choose_telop(look);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::captions::Heard;
    use crate::captions::tests::scripted;

    fn test_app() -> crate::app::App {
        crate::app::test_window(|_, _| {}).into_state()
    }

    #[test]
    fn the_setting_starts_and_stops_listening() {
        let mut app = test_app();
        let (captions, script) = scripted(true);
        app.captions = captions;
        app.pump_captions();
        assert_eq!(script.borrow().started, 0);
        app.settings.captions = true;
        app.pump_captions();
        app.pump_captions();
        assert_eq!(script.borrow().started, 1);
        app.settings.captions = false;
        app.pump_captions();
        assert_eq!(script.borrow().stopped, 1);
    }

    #[test]
    fn the_chosen_language_reaches_the_recognizer() {
        let mut app = test_app();
        let (captions, script) = scripted(true);
        app.captions = captions;
        app.settings.captions = true;
        app.settings.captions_language = "ja-JP".into();
        app.pump_captions();
        assert_eq!(script.borrow().locales, ["ja-JP"]);
    }

    #[test]
    fn what_is_said_goes_onto_the_pictures_that_are_sent() {
        let mut app = test_app();
        let (captions, script) = scripted(true);
        app.captions = captions;
        app.settings.captions = true;
        script.borrow_mut().queued.push(Heard { text: "hello".into(), done: false });
        app.pump_captions();
        let mut rgb = vec![0u8; 64 * 48 * 3];
        app.captions.over(&mut rgb, 64, 48, std::time::Instant::now(), false);
        assert!(rgb.iter().any(|&v| v != 0));
    }

    #[test]
    fn where_nothing_can_be_recognized_the_setting_does_nothing() {
        let mut app = test_app();
        let (captions, script) = scripted(false);
        app.captions = captions;
        app.settings.captions = true;
        app.pump_captions();
        assert_eq!(script.borrow().started, 0);
        assert!(!app.captions.is_on());
    }

    #[test]
    fn the_mirror_gets_reversed_letters_and_the_virtual_camera_gets_plain_ones() {
        let mut app = test_app();
        let (captions, script) = scripted(true);
        app.captions = captions;
        app.settings.captions = true;
        script.borrow_mut().queued.push(Heard { text: "hello".into(), done: false });
        app.pump_captions();
        // The scripted band is solid, so tell the two apart by a picture that is not: the band stays
        // centred, and what changes is which way the letters face (checked in `captions::tests`).
        // Here: a mirrored camera picture sends a separate copy, an unmirrored one does not.
        let now = std::time::Instant::now();
        app.settings.mirror_preview = true;
        let mut shown = vec![0u8; 64 * 48 * 3];
        let sent = app.caption_frame(&mut shown, 64, 48, true, now);
        assert!(sent.is_some_and(|s| s.iter().any(|&v| v != 0)));
        assert!(shown.iter().any(|&v| v != 0));
        app.settings.mirror_preview = false;
        let mut shown = vec![0u8; 64 * 48 * 3];
        assert!(app.caption_frame(&mut shown, 64, 48, true, now).is_none(), "the same picture is sent");
        assert!(shown.iter().any(|&v| v != 0));
        app.settings.mirror_preview = true;
        let mut shown = vec![0u8; 64 * 48 * 3];
        assert!(app.caption_frame(&mut shown, 64, 48, false, now).is_none(), "nothing live is sent");
    }

    #[test]
    fn the_menu_bar_item_switches_the_captions_where_they_exist() {
        let mut app = test_app();
        let (captions, _) = scripted(true);
        app.captions = captions;
        app.toggle_captions();
        assert!(app.settings.captions);
        app.toggle_captions();
        assert!(!app.settings.captions);
        let (none, _) = scripted(false);
        app.captions = none;
        app.toggle_captions();
        assert!(!app.settings.captions, "there is nothing to switch");
    }

    #[test]
    fn the_menu_bar_is_told_only_when_something_changed() {
        let mut app = test_app();
        let (captions, _) = scripted(true);
        app.captions = captions;
        app.tell_menu_bar_captions();
        assert_eq!(app.captions_told, Some((true, false)));
        app.settings.captions = true;
        app.tell_menu_bar_captions();
        assert_eq!(app.captions_told, Some((true, true)));
    }

    #[test]
    fn choosing_a_look_switches_the_telop_on_and_off_switches_it_off() {
        let mut app = test_app();
        assert!(!app.settings.captions);
        app.choose_telop(Some(2));
        assert!(app.settings.captions);
        assert_eq!(app.settings.captions_style, crate::captions::styles::STYLES[2].id);
        app.choose_telop(None);
        assert!(!app.settings.captions);
        assert_eq!(app.settings.captions_style, crate::captions::styles::STYLES[2].id, "the look is kept for the next time");
    }

    #[test]
    fn the_chosen_look_reaches_the_painter() {
        let mut app = test_app();
        let (captions, script) = scripted(true);
        app.captions = captions;
        app.settings.captions_style = "news".into();
        app.settings.captions = true;
        script.borrow_mut().queued.push(Heard { text: "hello".into(), done: false });
        app.pump_captions();
        let mut rgb = vec![0u8; 64 * 48 * 3];
        app.captions.over(&mut rgb, 64, 48, std::time::Instant::now(), false);
        assert!(rgb.iter().any(|&v| v != 0));
    }

    #[test]
    fn the_tab_has_an_off_card_then_every_look() {
        let app = test_app();
        let cards = app.telop_cards();
        assert_eq!(cards.first(), Some(&None));
        assert_eq!(cards.len(), 1 + crate::captions::styles::STYLES.len());
    }

    #[test]
    fn the_cards_get_a_picture_each() {
        let mut app = test_app();
        let ctx = eframe::egui::Context::default();
        app.telop_thumbs(&ctx);
        assert_eq!(app.telop_thumbs.len(), 1 + crate::captions::styles::STYLES.len());
    }
}

//! Live captions in the app: following the settings, putting what was heard on the pictures,
//! the language in the preferences and the menu-bar item. The Telop tab is in `telop_tab`.

use super::App;
use super::gallery::heading;
use crate::theme::pal;
use eframe::egui::{self, RichText};
use std::time::Instant;

/// The languages offered: what is shown, and the locale it stands for.
const LANGUAGES: [(&str, &str); 3] = [("Same as this Mac", ""), ("Japanese", "ja-JP"), ("English", "en-US")];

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

}

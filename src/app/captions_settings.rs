//! Live captions in the app: the switch in the preferences, and taking in what was heard.

use super::App;
use super::gallery::heading;
use crate::captions::State;
use crate::theme::{field, pal};
use eframe::egui::{self, Color32, RichText};
use std::time::Instant;

/// The red of an error line, as elsewhere in the preferences.
const TROUBLE: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);

/// The languages offered: what is shown, and the locale it stands for.
const LANGUAGES: [(&str, &str); 3] = [("Same as this Mac", ""), ("Japanese", "ja-JP"), ("English", "en-US")];

impl App {
    /// Follow the setting, and take in what was heard since the last call.
    pub(super) fn pump_captions(&mut self) {
        self.captions.set_locale(&self.settings.captions_language);
        self.captions.set_on(self.settings.captions);
        self.captions.pump(Instant::now());
    }

    /// The part of the preferences that is about captions. Where speech cannot be recognized
    /// (before macOS 26), there is nothing to show.
    pub(super) fn captions_settings(&mut self, ui: &mut egui::Ui) {
        if !self.captions.available() {
            return;
        }
        heading(ui, None, "CAPTIONS", None);
        if field(ui, |ui| ui.checkbox(&mut self.settings.captions, "Show what I say as captions on the picture")).changed() {
            self.save_settings();
        }
        ui.horizontal(|ui| {
            ui.label("Language spoken");
            LANGUAGES.iter().for_each(|(label, locale)| {
                if ui.selectable_label(self.settings.captions_language == *locale, *label).clicked() {
                    self.settings.captions_language = (*locale).to_string();
                    self.save_settings();
                }
            });
        });
        ui.add(egui::Label::new(RichText::new("Recognized on this Mac with the microphone; the voice never leaves it. The captions are on the picture others see, and in photos and videos.").size(12.0).color(pal().muted)).wrap());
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
        app.captions.over(&mut rgb, 64, 48, std::time::Instant::now());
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
}

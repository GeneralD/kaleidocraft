//! Live captions in the app: following the settings, putting what was heard on the pictures,
//! the language in the preferences and the menu-bar item. The Telop tab is in `telop_tab`.

use super::App;
use crate::captions::{Source, State};
use super::gallery::heading;
use crate::theme::pal;
use eframe::egui::{self, RichText};
use std::time::Instant;

/// The languages offered: what is shown, and the locale it stands for.
const LANGUAGES: [(&str, &str); 3] = [("Same as this Mac", ""), ("Japanese", "ja-JP"), ("English", "en-US")];

const SOURCES: [(&str, Source); 3] = [("My microphone", Source::Mic), ("Other people", Source::Others), ("Both", Source::Both)];

impl App {
    /// Follow the setting, and take in what was heard since the last call.
    pub(super) fn pump_captions(&mut self) {
        let someone_gone = self.captions.set_source(self.settings.captions_source);
        self.captions.set_locale(&self.settings.captions_language);
        crate::captions::Speaker::BOTH.into_iter().for_each(|speaker| self.captions.set_style(speaker, self.settings.telop_style(speaker)));
        self.captions.set_layout(self.caption_layout());
        self.captions.set_on(self.settings.captions);
        // The words of someone no longer listened to go at once from a picture that is held too.
        if someone_gone {
            self.redraw_held_captions();
        }
        self.captions.pump(Instant::now());
        // A failure is said once wherever the person is, not only on the Telop tab (the menu bar can switch the captions on).
        let failure = match self.captions.state() {
            State::Failed(why) => Some(format!("Captions stopped: {why}")),
            State::Partial(why) => Some(format!("Part of the captions stopped: {why}")),
            _ => None,
        };
        if failure != self.captions_failure {
            if let Some(said) = &failure {
                self.say_error(said.clone());
            }
            self.captions_failure = failure;
        }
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

    /// `plain` with the words that are due on it, as the preview shows it (reversed for the
    /// mirror). The plain picture is kept to go back to.
    pub(super) fn with_words(&mut self, plain: crate::camera::Frame, now: Instant) -> crate::camera::Frame {
        self.captionless = self.captions.showing(now).then(|| plain.clone());
        let mut shown = plain;
        self.captions.over(&mut shown.rgb, shown.width, shown.height, now, self.settings.mirror_preview);
        shown
    }

    /// What a video gets of this frame when its mirror is not the one of the preview now: the plain
    /// picture with the letters turned for the video's own mirror (fixed when it began). `None`
    /// where the shown picture is right for it.
    pub(super) fn video_copy(&mut self, plain: Option<&crate::camera::Frame>, video_mirror: bool, now: Instant) -> Option<Vec<u8>> {
        let plain = plain.filter(|_| video_mirror != self.settings.mirror_preview)?;
        let mut copy = plain.rgb.clone();
        self.captions.over(&mut copy, plain.width, plain.height, now, video_mirror);
        Some(copy)
    }

    /// A camera that stopped sending pictures leaves its last one on the screen. Once its words
    /// are due to go (or were switched off) it is put back without them, on the preview and, where
    /// the camera is what is sent, to the virtual camera.
    pub(super) fn clear_stale_captions(&mut self) {
        if self.captions.showing(Instant::now()) {
            return;
        }
        self.redraw_held_captions();
    }

    /// Draw the pictures that are held again from their plain copies, with only the words due now:
    /// the last picture of a camera that stopped sending (on the preview and, where the camera is
    /// what is sent, to the virtual camera) and a fade back from a Decoy that is kept. With no
    /// words due they are put back plain, with nothing kept to go back to.
    pub(super) fn redraw_held_captions(&mut self) {
        let now = Instant::now();
        // A fade back from a Decoy that is kept goes out with the same words.
        if let Some(plain) = self.decoy.take_mixed_plain() {
            let mut mix = plain.clone();
            self.captions.over(&mut mix.rgb, mix.width, mix.height, now, false);
            if let Some(v) = &self.vcam {
                v.push(&mix.rgb, mix.width, mix.height);
            }
            self.decoy.replace_mix(mix, self.captions.showing(now).then_some(plain));
            self.preview_dirty = true;
        }
        let Some(plain) = self.captionless.take().filter(|_| self.full.is_some()) else { return };
        if let (None, Some(v)) = (self.decoy.on_air(), &self.vcam) {
            // What is sent is never mirrored.
            let mut sent = plain.rgb.clone();
            self.captions.over(&mut sent, plain.width, plain.height, now, false);
            v.push(&sent, plain.width, plain.height);
        }
        self.full = Some(self.with_words(plain, now));
        self.preview_dirty = true;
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
        ui.horizontal(|ui| {
            ui.label("Listen to");
            SOURCES.iter().for_each(|(label, source)| {
                if ui.selectable_label(self.settings.captions_source == *source, *label).clicked() {
                    self.settings.captions_source = *source;
                    self.save_settings();
                }
            });
        });
        ui.add(egui::Label::new(RichText::new("\"Other people\" is the sound this Mac plays, such as the others in a Meet call (it asks for Screen & System Audio Recording access). Recognized on this Mac; the voice never leaves it. Switch the telop on in the Telop tab or from the menu bar.").size(12.0).color(pal().muted)).wrap());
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
        script.borrow_mut().queued.push(Heard { text: "hello".into(), done: false, speaker: crate::captions::Speaker::Me });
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
        script.borrow_mut().queued.push(Heard { text: "hello".into(), done: false, speaker: crate::captions::Speaker::Me });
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

    fn with_words() -> crate::app::App {
        let mut app = test_app();
        let (captions, script) = scripted(true);
        app.captions = captions;
        app.settings.captions = true;
        script.borrow_mut().queued.push(Heard { text: "hello".into(), done: false, speaker: crate::captions::Speaker::Me });
        app.pump_captions();
        app
    }

    fn blank(width: usize, height: usize) -> crate::camera::Frame {
        crate::camera::Frame { width, height, rgb: vec![0u8; width * height * 3] }
    }

    #[test]
    fn a_picture_with_words_keeps_a_plain_copy_to_go_back_to() {
        let mut app = with_words();
        app.process_frame(blank(64, 48));
        assert!(app.full.as_ref().is_some_and(|f| f.rgb.iter().any(|&v| v != 0)), "the words are on the shown picture");
        assert!(app.captionless.as_ref().is_some_and(|f| f.rgb.iter().all(|&v| v == 0)), "and not on the plain one");
        app.settings.captions = false;
        app.pump_captions();
        app.process_frame(blank(64, 48));
        assert!(app.captionless.is_none(), "with no words there is nothing to go back from");
    }

    #[test]
    fn a_camera_that_stalled_loses_the_words_when_they_are_switched_off() {
        let mut app = with_words();
        app.process_frame(blank(64, 48));
        app.clear_stale_captions();
        assert!(app.full.as_ref().is_some_and(|f| f.rgb.iter().any(|&v| v != 0)), "while due, they stay");
        app.settings.captions = false;
        app.pump_captions();
        app.preview_dirty = false;
        app.clear_stale_captions();
        assert!(app.full.as_ref().is_some_and(|f| f.rgb.iter().all(|&v| v == 0)), "the plain picture is back");
        assert!(app.captionless.is_none() && app.preview_dirty);
        app.clear_stale_captions();
    }

    #[test]
    fn a_kept_fade_loses_its_words_too_when_the_camera_stalled() {
        let mut app = with_words();
        app.full = Some(blank(64, 48));
        let mut shown = blank(64, 48);
        shown.rgb.fill(200);
        app.decoy.keep_mixed(Some(shown));
        app.decoy.keep_mixed_plain(Some(blank(64, 48)));
        app.settings.captions = false;
        app.pump_captions();
        app.clear_stale_captions();
        assert!(app.decoy.on_air().is_some_and(|f| f.rgb.iter().all(|&v| v == 0)), "the plain mix is back");
        app.clear_stale_captions();
        assert!(app.decoy.take_mixed_plain().is_none());
    }

    #[test]
    fn a_camera_that_stalled_loses_at_once_the_words_of_who_is_no_longer_listened_to() {
        let mut app = test_app();
        let (captions, script) = scripted(true);
        app.captions = captions;
        app.settings.captions = true;
        app.settings.captions_source = crate::captions::Source::Both;
        crate::captions::Speaker::BOTH.into_iter().for_each(|speaker| script.borrow_mut().queued.push(Heard { text: if speaker == crate::captions::Speaker::Me { "good morning" } else { "hello there" }.into(), done: false, speaker }));
        app.pump_captions();
        app.process_frame(blank(64, 48));
        let mut fade = blank(64, 48);
        fade.rgb.fill(200);
        app.decoy.keep_mixed(Some(fade));
        app.decoy.keep_mixed_plain(Some(blank(64, 48)));
        let lit = |f: Option<&crate::camera::Frame>| f.map_or(0, |f| f.rgb.iter().filter(|&&v| v != 0).count());
        let both = lit(app.full.as_ref());
        app.settings.captions_source = crate::captions::Source::Mic;
        app.pump_captions();
        let mine = lit(app.full.as_ref());
        assert!(0 < mine && mine < both, "only the words of the person stay: {mine} of {both}");
        assert_eq!(lit(app.decoy.on_air()), mine, "on a kept fade as well");
        assert!(app.captionless.is_some(), "and the plain picture is still kept to go back to");
    }

    #[test]
    fn a_failure_is_said_once_wherever_the_person_is_and_again_after_a_new_try() {
        let mut app = test_app();
        let (captions, script) = scripted(true);
        app.captions = captions;
        script.borrow_mut().refusing = Some("microphone denied".into());
        app.settings.captions = true;
        app.pump_captions();
        app.pump_captions();
        assert_eq!(app.captions_failure.as_deref(), Some("Captions stopped: microphone denied"));
        assert_eq!(app.messages.texts().len(), 1, "said once");
        app.settings.captions = false;
        app.pump_captions();
        assert!(app.captions_failure.is_none());
        script.borrow_mut().refusing = Some("the language model is missing".into());
        app.settings.captions = true;
        app.pump_captions();
        assert_eq!(app.messages.texts().len(), 2, "a new try that fails is said again");
    }

    #[test]
    fn restored_pictures_get_the_words_that_are_still_due() {
        let mut app = with_words();
        let shown = app.with_words(blank(64, 48), std::time::Instant::now());
        assert!(shown.rgb.iter().any(|&v| v != 0));
        assert!(app.captionless.as_ref().is_some_and(|f| f.rgb.iter().all(|&v| v == 0)));
        app.settings.captions = false;
        app.pump_captions();
        let shown = app.with_words(blank(64, 48), std::time::Instant::now());
        assert!(shown.rgb.iter().all(|&v| v == 0) && app.captionless.is_none());
    }

    #[test]
    fn a_video_gets_its_own_copy_only_when_its_mirror_differs_from_the_setting() {
        let mut app = with_words();
        let now = std::time::Instant::now();
        let plain = blank(64, 48);
        app.settings.mirror_preview = true;
        assert!(app.video_copy(Some(&plain), false, now).is_some_and(|c| c.iter().any(|&v| v != 0)), "began unmirrored, setting turned on");
        assert!(app.video_copy(Some(&plain), true, now).is_none(), "the same: the shown picture is right");
        app.settings.mirror_preview = false;
        assert!(app.video_copy(Some(&plain), true, now).is_some(), "began mirrored, setting turned off");
        assert!(app.video_copy(None, true, now).is_none(), "no words, nothing to turn");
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
        script.borrow_mut().queued.push(Heard { text: "hello".into(), done: false, speaker: crate::captions::Speaker::Me });
        app.pump_captions();
        let mut rgb = vec![0u8; 64 * 48 * 3];
        app.captions.over(&mut rgb, 64, 48, std::time::Instant::now(), false);
        assert!(rgb.iter().any(|&v| v != 0));
    }

}

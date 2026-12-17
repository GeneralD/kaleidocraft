//! The part of Settings that chooses the global shortcut of the menu-bar item.

use super::App;
#[cfg(target_os = "macos")]
use super::controls::named;
use crate::menu_bar::shortcut::shown;
#[cfg(target_os = "macos")]
use crate::menu_bar::shortcut::typed;
#[cfg(target_os = "macos")]
use crate::theme::pal;
#[cfg(target_os = "macos")]
use eframe::egui::RichText;
use eframe::egui;

impl App {
    /// Global shortcuts are a macOS feature here.
    #[cfg(not(target_os = "macos"))]
    pub(super) fn shortcut_row(&mut self, _ui: &mut egui::Ui) {}

    #[cfg(target_os = "macos")]
    pub(super) fn shortcut_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Open the menu-bar menu from any app with");
            if self.recording_shortcut {
                ui.label(RichText::new("Press the keys (Esc cancels)").color(pal().accent));
                self.take_shortcut(ui.ctx());
                return;
            }
            ui.label(RichText::new(shown(&self.settings.menu_shortcut)).strong());
            if named(ui.button("Change"), "Change the menu shortcut").clicked() {
                self.recording_shortcut = true;
                // Free it meanwhile, so that pressing the same keys again reaches this page.
                self.register("");
            }
            if !self.settings.menu_shortcut.is_empty() && named(ui.button("Clear"), "Clear the menu shortcut").clicked() {
                self.use_shortcut(String::new(), ui.ctx());
            }
        });
        ui.add(egui::Label::new(RichText::new("Then press a number for a favorite effect, or D for the Decoy.").size(12.0).color(pal().muted)).wrap());
    }

    /// Stop waiting for keys, and take the shortcut there was before.
    pub(super) fn cancel_shortcut_recording(&mut self, ctx: &egui::Context) {
        if self.recording_shortcut {
            self.use_shortcut(self.settings.menu_shortcut.clone(), ctx);
        }
    }

    /// Wait for the keys of the new shortcut.
    #[cfg(target_os = "macos")]
    fn take_shortcut(&mut self, ctx: &egui::Context) {
        let pressed = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                // The key by its place on the board, which is what gets registered: under Dvorak or
                // AZERTY the letter typed sits elsewhere.
                egui::Event::Key { key, physical_key, pressed: true, repeat: false, modifiers } => Some((physical_key.unwrap_or(*key), *modifiers)),
                _ => None,
            })
        });
        match pressed {
            Some((egui::Key::Escape, _)) => self.use_shortcut(self.settings.menu_shortcut.clone(), ctx),
            Some((key, modifiers)) => {
                if let Some(shortcut) = typed(key, modifiers) {
                    self.use_shortcut(shortcut, ctx);
                }
            }
            None => {}
        }
    }

    /// Register `shortcut` (none, when empty); false, with the reason said, when it cannot be.
    fn register(&mut self, shortcut: &str) -> bool {
        let registered = crate::menu_bar::set_shortcut(shortcut);
        let said = registered.as_ref().err().map(|e| format!("Can't use {}: {e}", shown(shortcut)));
        said.into_iter().for_each(|text| self.say_error(text));
        registered.is_ok()
    }

    /// Take the new shortcut; the one before stays when it cannot be registered.
    fn use_shortcut(&mut self, shortcut: String, ctx: &egui::Context) {
        self.recording_shortcut = false;
        if self.register(&shortcut) {
            self.settings.menu_shortcut = shortcut;
            self.save_settings();
        }
        self.apply_menu_bar_mode(ctx);
    }
}

#[cfg(test)]
mod tests {
    use crate::app::test_window;
    use egui::{Key, Modifiers};
    use egui_kittest::kittest::Queryable;
    use eframe::egui;

    #[test]
    fn giving_up_when_nothing_is_typed_changes_nothing() {
        let mut app = test_window(|_, _| {}).into_state();
        app.settings.menu_shortcut = "control+alt+KeyJ".into();
        app.cancel_shortcut_recording(&egui::Context::default());
        assert_eq!(app.settings.menu_shortcut, "control+alt+KeyJ");
        assert!(app.messages.texts().is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_shortcut_that_cannot_be_registered_is_said_and_the_old_one_stays() {
        let mut app = test_window(|_, _| {}).into_state();
        app.settings.menu_shortcut = "control+alt+KeyJ".into();
        app.recording_shortcut = true;
        app.use_shortcut("KeyK".into(), &egui::Context::default());
        assert!(!app.recording_shortcut);
        assert_eq!(app.settings.menu_shortcut, "control+alt+KeyJ");
        assert!(app.messages.texts().iter().any(|t| t.starts_with("Can't use K")), "{:?}", app.messages.texts());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_shortcut_is_typed_cancelled_and_cleared() {        let mut window = test_window(|ui, app| app.shortcut_row(ui));
        window.step();
        window.get_by_label("Change the menu shortcut").click();
        window.step();
        window.step();
        assert!(window.state().recording_shortcut);
        window.key_press(Key::J);
        window.step();
        assert!(window.state().recording_shortcut, "a bare key is not a shortcut");
        window.key_press_modifiers(Modifiers { ctrl: true, alt: true, ..Modifiers::NONE }, Key::J);
        window.step();
        window.step();
        assert_eq!(window.state().settings.menu_shortcut, "control+alt+KeyJ");
        // Dvorak's K sits where V is on a US board.
        window.get_by_label("Change the menu shortcut").click();
        window.step();
        window.step();
        let modifiers = Modifiers { ctrl: true, alt: true, ..Modifiers::NONE };
        window.event(egui::Event::Key { key: Key::K, physical_key: Some(Key::V), pressed: true, repeat: false, modifiers });
        window.step();
        window.step();
        assert_eq!(window.state().settings.menu_shortcut, "control+alt+KeyV");
        window.get_by_label("Change the menu shortcut").click();
        window.step();
        window.step();
        window.key_press(Key::Escape);
        window.step();
        window.step();
        assert_eq!(window.state().settings.menu_shortcut, "control+alt+KeyV");
        window.get_by_label("Clear the menu shortcut").click();
        window.step();
        window.step();
        assert_eq!(window.state().settings.menu_shortcut, "");
    }
}

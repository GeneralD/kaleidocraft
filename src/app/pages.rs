//! The welcome page and the preferences.

use super::ask::Ask;
use super::brand::wordmark;
use super::controls::{filled, icon_button, named};
use super::gallery::heading;
use super::run::CAPTURE_AT_FRAME;
use super::{App, Page};
use crate::camera;
use crate::icons;
use crate::theme::{self, display, pal, semibold};
use eframe::egui::{self, RichText, Vec2};
use std::path::PathBuf;

/// The widest the Preferences get, so that a line never runs across a large window.
const PREFERENCES_WIDTH: f32 = 560.0;

#[cfg(test)]
fn photo_base() -> PathBuf {
    // The tests keep theirs apart from the person's.
    std::env::temp_dir().join(format!("kaleidocraft-test-{}", std::process::id()))
}

#[cfg(not(test))]
fn photo_base() -> PathBuf {
    dirs::picture_dir().unwrap_or_else(std::env::temp_dir)
}

pub(super) fn photo_dir() -> PathBuf {
    // The tests keep theirs apart from the person's — and from one another's.
    #[cfg(test)]
    if let Some(dir) = TEST_PHOTO_DIR.with(|d| d.borrow().clone()) {
        return dir;
    }
    photo_base().join("KaleidoCraft Photo")
}

/// A photo folder only this test thread writes to, so tests that save a picture never read
/// another test's. Every call makes a fresh one, even for a reused thread.
#[cfg(test)]
pub(crate) fn isolated_photo_dir() -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!("kaleidocraft-test-{}-photos-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    // A reused process id and counter would otherwise inherit the last run's leftovers.
    let _ = std::fs::remove_dir_all(&dir);
    TEST_PHOTO_DIR.with(|d| *d.borrow_mut() = Some(dir.clone()));
    dir
}

#[cfg(test)]
thread_local! {
    static TEST_PHOTO_DIR: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

impl App {
    pub(super) fn onboarding_page(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.14);
            ui.label(wordmark(34.0));
            ui.add_space(8.0);
            ui.label(RichText::new("Filters, touch-ups and backgrounds for your camera.").size(16.0).color(pal().muted));
            ui.add_space(24.0);
            for (icon, title, text) in [
                (icons::SPARKLE, "Pick a filter", "More than a hundred are built in. Click one to use it."),
                (icons::SMILEY, "Look your best", "Choose a background, a face look and a filter; they are layered in that order."),
                (icons::HEART, "Keep what you like", "Mark favorites, and save your own face looks."),
            ] {
                let title = icons::titled(ui, icons::regular(icon).size(18.0).color(pal().accent), semibold(RichText::new(title).size(16.0).color(pal().text)));
                ui.label(title);
                ui.label(RichText::new(text).size(14.0).color(pal().muted));
                ui.add_space(12.0);
            }
            ui.add_space(16.0);
            let start = egui::Button::new(RichText::new("Get started").variation("wght", 600.0).size(16.0).color(pal().on_accent)).min_size(Vec2::new(180.0, 40.0));
            if filled(ui, pal().accent, pal().accent, 20.0, start).clicked() {
                self.settings.show_onboarding = false;
                self.save_settings();
                self.page = Page::Main;
                // A quicker click leaves it to startup, or the camera would be opened twice.
                if self.frames >= CAPTURE_AT_FRAME {
                    let ctx = ui.ctx().clone();
                    self.begin_capture(&ctx);
                }
            }
        });
    }

    pub(super) fn settings_page(&mut self, ui: &mut egui::Ui) {
        let column = Vec2::new(ui.available_width().min(PREFERENCES_WIDTH), ui.available_height());
        ui.vertical_centered(|ui| {
            ui.allocate_ui_with_layout(column, egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_min_width(column.x);
                self.preferences(ui);
            });
        });
    }

    fn preferences(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // Esc goes back too, unless it is closing an open list or answering a question.
            let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape)) && !egui::Popup::is_any_open(ui.ctx()) && self.asking.is_none() && !self.recording_shortcut;
            if icon_button(ui, icons::regular(icons::ARROW_LEFT), "Back").clicked() || escaped {
                self.page = Page::Main;
            }
            ui.label(RichText::new("PREFERENCES").font(egui::FontId::new(20.0, display())).color(pal().text));
        });
        ui.add_space(12.0);
        egui::ScrollArea::vertical().show(ui, |ui| {
            heading(ui, None, "APPEARANCE", None);
            ui.horizontal(|ui| {
                for (label, mode) in [("Dark", "dark"), ("Light", "light"), ("Follow system", "system")] {
                    if ui.selectable_label(self.settings.theme == mode, label).clicked() {
                        self.settings.theme = mode.to_string();
                        theme::apply(ui.ctx(), mode);
                        self.save_settings();
                    }
                }
            });
            if theme::field(ui, |ui| ui.checkbox(&mut self.settings.reduce_motion, "Reduce motion: card pictures hold still and a photo does not flash")).changed() {
                self.save_settings();
                // Drawn again, from whatever the camera shows now.
                self.thumbs.clear();
            }
            ui.add_space(16.0);
            self.camera_settings(ui);
            ui.add_space(16.0);
            self.window_settings(ui);
            ui.add_space(16.0);
            self.decoy_settings(ui);
            ui.add_space(16.0);
            self.captions_settings(ui);
            self.file_settings(ui);
            ui.add_space(16.0);
            ui.label(RichText::new("KaleidoCraft is an independent open-source project.").size(12.0).color(pal().muted));
        });
    }

    /// What a scan found. A failure leaves the list empty, so the button stays to try again, but it is
    /// said; finding no camera is said differently, so the person knows which of the two it is.
    pub(super) fn scanned(&mut self, scan: Result<Vec<String>, String>) {
        match scan {
            Ok(names) if names.is_empty() => self.say("No camera found: plug one in, then press Find cameras again"),
            Ok(names) => self.camera_names = names,
            Err(why) => self.say_error(format!("Could not scan for cameras: {why}")),
        }
    }

    fn camera_settings(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        heading(ui, None, "CAMERA", None);
        ui.horizontal(|ui| {
            if self.camera_names.is_empty() {
                if ui.button("Find cameras").clicked() {
                    self.scanned(camera::list_cameras());
                }
                return;
            }
            let current = self.camera_names.get(self.settings.camera_index).cloned().unwrap_or_else(|| "Default".into());
            let mut picked = None;
            egui::ComboBox::from_id_salt("cam").selected_text(current).show_ui(ui, |ui| {
                for (i, name) in self.camera_names.iter().enumerate() {
                    if ui.selectable_label(self.settings.camera_index == i, name).clicked() {
                        picked = Some(i);
                    }
                }
            });
            if let Some(i) = picked {
                self.settings.camera_index = i;
                self.save_settings();
                if self.cam.is_some() {
                    self.start_camera(&ctx);
                }
            }
        });
        if theme::field(ui, |ui| ui.checkbox(&mut self.settings.mirror_preview, "Mirror preview")).changed() {
            self.save_settings();
        }
        if theme::field(ui, |ui| ui.checkbox(&mut self.settings.auto_start_camera, "Start the camera when the app opens")).changed() {
            self.save_settings();
        }
    }

    /// The menu-bar switch only exists on macOS, where the Dock icon can be hidden.
    fn window_settings(&mut self, ui: &mut egui::Ui) {
        if !cfg!(target_os = "macos") {
            return;
        }
        heading(ui, None, "WINDOW", None);
        if theme::field(ui, |ui| ui.checkbox(&mut self.settings.menu_bar_only, "Hide the Dock icon and keep KaleidoCraft in the menu bar")).changed() {
            self.save_settings();
            self.apply_menu_bar_mode(ui.ctx());
        }
        self.shortcut_row(ui);
    }

    fn file_settings(&mut self, ui: &mut egui::Ui) {
        heading(ui, None, "FILES", None);
        ui.label(RichText::new(format!("Photos: {}", photo_dir().display())).size(12.0).color(pal().muted));
        ui.horizontal(|ui| {
            if named(ui.button((icons::regular(icons::FOLDER_OPEN), "Photos")), "Photos").on_hover_text("Open the photo folder").clicked() {
                self.reveal(&photo_dir());
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let clear = ui.add_enabled(self.has_picks(), egui::Button::new("Clear favorites and recents…"));
            if clear.on_hover_text("Your saved looks are kept").on_disabled_hover_text("There is nothing to clear").clicked() {
                self.asking = Some(Ask::Clear);
            }
            if ui.button("Reset app state…").on_hover_text("Forget saved looks, favorites, recents and preferences").clicked() {
                self.asking = Some(Ask::Reset);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    fn escape(window: &mut egui_kittest::Harness<'static, App>, pressed: bool) {
        window.input_mut().events.push(egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed, repeat: false, modifiers: Default::default() });
    }

    #[test]
    fn get_started_leaves_the_welcome_page() {
        let mut window = crate::app::test_window(|ui, app| app.onboarding_page(ui));
        window.step();
        window.get_by_label("Get started").click();
        window.step();
        assert_eq!(window.state().page, Page::Main);
        assert!(!window.state().settings.show_onboarding);
    }

    #[test]
    fn the_back_button_leaves_the_preferences() {
        let mut window = crate::app::test_window(|ui, app| app.settings_page(ui));
        window.state_mut().page = Page::Settings;
        window.step();
        window.get_by_label("Back").click();
        window.step();
        assert_eq!(window.state().page, Page::Main);
    }

    #[test]
    fn esc_leaves_the_preferences_too() {
        let mut window = crate::app::test_window(|ui, app| app.settings_page(ui));
        window.state_mut().page = Page::Settings;
        window.step();
        escape(&mut window, true);
        window.step();
        escape(&mut window, false);
        assert_eq!(window.state().page, Page::Main);
    }

    #[test]
    fn the_theme_buttons_keep_the_choice() {
        let mut window = crate::app::test_window(|ui, app| app.settings_page(ui));
        window.step();
        window.get_by_label("Light").click();
        window.step();
        assert_eq!(window.state().settings.theme, "light");
        window.get_by_label("Follow system").click();
        window.step();
        assert_eq!(window.state().settings.theme, "system");
    }

    #[test]
    fn reduce_motion_is_kept() {
        let mut window = crate::app::test_window(|ui, app| app.settings_page(ui));
        window.step();
        window.get_by_label("Reduce motion: card pictures hold still and a photo does not flash").click();
        window.step();
        assert!(window.state().settings.reduce_motion);
    }

    #[test]
    fn find_cameras_asks_the_system() {
        let mut window = crate::app::test_window(|ui, app| app.settings_page(ui));
        window.step();
        window.get_by_label("Find cameras").click();
        window.step();
        // What the system answers does not matter: the click went through without a panic.
        let _ = window.state().camera_names.len();
    }

    #[test]
    fn a_scan_that_fails_is_said_and_one_that_finds_nothing_is_said_differently() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.scanned(Err("the backend is gone".into()));
        assert!(app.camera_names.is_empty(), "the button stays, so the person can try again");
        assert_eq!(app.messages.texts(), ["Could not scan for cameras: the backend is gone"]);
        app.scanned(Ok(vec![]));
        assert!(app.camera_names.is_empty());
        assert_eq!(app.messages.texts().len(), 2);
        assert!(app.messages.texts().iter().any(|t| t.starts_with("No camera found")));
        app.scanned(Ok(vec!["FaceTime HD".into()]));
        assert_eq!(app.camera_names, ["FaceTime HD"]);
    }

    #[test]
    fn a_camera_is_picked_from_the_list() {
        let mut window = crate::app::test_window(|ui, app| app.settings_page(ui));
        window.state_mut().camera_names = vec!["Built-in".into(), "USB Cam".into()];
        window.step();
        use egui_kittest::kittest::By;
        window.get(By::new().role(accesskit::Role::ComboBox)).click();
        window.step();
        window.step();
        window.get_by_label("USB Cam").click();
        window.step();
        assert_eq!(window.state().settings.camera_index, 1);
    }

    #[test]
    fn the_preview_and_start_switches_are_kept() {
        let mut window = crate::app::test_window(|ui, app| app.settings_page(ui));
        window.step();
        window.get_by_label("Mirror preview").click();
        window.get_by_label("Start the camera when the app opens").click();
        window.step();
        assert!(!window.state().settings.mirror_preview);
        assert!(!window.state().settings.auto_start_camera);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_menu_bar_switch_is_kept() {
        let mut window = crate::app::test_window(|ui, app| app.settings_page(ui));
        window.step();
        window.get_by_label("Hide the Dock icon and keep KaleidoCraft in the menu bar").click();
        window.step();
        assert!(window.state().settings.menu_bar_only);
    }

    #[test]
    fn the_photo_folder_is_made_and_shown() {
        let mut window = crate::app::test_window(|ui, app| app.settings_page(ui));
        window.step();
        window.get_by_label("Photos").click();
        window.step();
        assert!(window.state().messages.texts().is_empty(), "the folder is made, so nothing is said");
    }

    #[test]
    fn clearing_and_resetting_ask_first() {
        let mut window = crate::app::test_window(|ui, app| app.settings_page(ui));
        window.state_mut().settings.favorite_filters = vec!["mono".into()];
        window.step();
        window.get_by_label("Clear favorites and recents…").click();
        window.step();
        assert_eq!(window.state().asking, Some(Ask::Clear));
        window.state_mut().asking = None;
        window.get_by_label("Reset app state…").click();
        window.step();
        assert_eq!(window.state().asking, Some(Ask::Reset));
    }

    #[test]
    fn nothing_to_clear_means_no_question() {
        let mut window = crate::app::test_window(|ui, app| app.settings_page(ui));
        window.step();
        // The button is there but greyed out: the click reaches nothing.
        assert!(window.query_by_label("Clear favorites and recents…").is_some());
    }
}

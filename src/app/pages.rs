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

pub(super) fn photo_dir() -> PathBuf {
    dirs::picture_dir().unwrap_or_else(std::env::temp_dir).join("KaleidoCraft Photo")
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
            let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape)) && !egui::Popup::is_any_open(ui.ctx()) && self.asking.is_none();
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
            self.file_settings(ui);
            ui.add_space(16.0);
            ui.label(RichText::new("KaleidoCraft is an independent open-source project.").size(12.0).color(pal().muted));
        });
    }

    fn camera_settings(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        heading(ui, None, "CAMERA", None);
        ui.horizontal(|ui| {
            if self.camera_names.is_empty() {
                if ui.button("Find cameras").clicked() {
                    self.camera_names = camera::list_cameras();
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

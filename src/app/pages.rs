//! The welcome page and the preferences.

use super::brand::wordmark;
use super::controls::{filled, icon_button, named};
use super::gallery::heading;
use super::{App, Page};
use crate::icons;
use crate::theme::{self, display, pal};
use crate::camera;
use eframe::egui::{self, RichText, Vec2};
use std::path::PathBuf;

pub(super) fn photo_dir() -> PathBuf {
    dirs::picture_dir().unwrap_or_else(std::env::temp_dir).join("KaleidoCraft Photo")
}

impl App {
    pub(super) fn onboarding_page(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.14);
            ui.label(wordmark(34.0));
            ui.add_space(6.0);
            ui.label(RichText::new("Filters, touch-ups and backgrounds for your camera.").size(18.0).color(pal().muted));
            ui.add_space(24.0);
            for (icon, title, text) in [
                (icons::SPARKLE, "Pick a filter", "More than a hundred are built in. Click one to use it."),
                (icons::SMILEY, "Look your best", "Choose a background, a face look and a filter; they are layered in that order."),
                (icons::HEART, "Keep what you like", "Mark favorites, and save your own face looks."),
            ] {
                let title = icons::titled(ui, icons::regular(icon).size(17.0).color(pal().accent), RichText::new(title).size(15.0).strong().color(pal().text));
                ui.label(title);
                ui.label(RichText::new(text).size(13.0).color(pal().muted));
                ui.add_space(10.0);
            }
            ui.add_space(14.0);
            let start = egui::Button::new(RichText::new("Get started").strong().size(16.0).color(pal().on_accent)).min_size(Vec2::new(180.0, 40.0));
            if filled(ui, pal().accent, pal().accent, 20.0, start).clicked() {
                self.settings.show_onboarding = false;
                self.save_settings();
                self.page = Page::Main;
                let ctx = ui.ctx().clone();
                self.begin_capture(&ctx);
            }
        });
    }

    pub(super) fn settings_page(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // Esc goes back too, unless it is closing an open list.
            let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape)) && !egui::Popup::is_any_open(ui.ctx());
            if icon_button(ui, icons::regular(icons::ARROW_LEFT), "Back").clicked() || escaped {
                self.reset_asked = false;
                self.page = Page::Main;
            }
            ui.label(RichText::new("PREFERENCES").font(egui::FontId::new(20.0, display())).color(pal().text));
        });
        ui.add_space(12.0);
        egui::ScrollArea::vertical().show(ui, |ui| {
            heading(ui, None, "APPEARANCE");
            ui.horizontal(|ui| {
                for (label, mode) in [("Dark", "dark"), ("Light", "light"), ("Follow system", "system")] {
                    if ui.selectable_label(self.settings.theme == mode, label).clicked() {
                        self.settings.theme = mode.to_string();
                        theme::apply(ui.ctx(), mode);
                        self.save_settings();
                    }
                }
            });
            ui.add_space(14.0);
            ui.separator();
            self.camera_settings(ui);
            ui.add_space(14.0);
            ui.separator();
            self.window_settings(ui);
            ui.add_space(14.0);
            ui.separator();
            self.file_settings(ui);
            ui.add_space(14.0);
            ui.label(RichText::new("KaleidoCraft is an independent open-source project.").size(11.0).color(pal().muted));
        });
    }

    fn camera_settings(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        heading(ui, None, "CAMERA");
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
        heading(ui, None, "WINDOW");
        if theme::field(ui, |ui| ui.checkbox(&mut self.settings.menu_bar_only, "Hide the Dock icon and keep KaleidoCraft in the menu bar")).changed() {
            self.save_settings();
            self.apply_menu_bar_mode(ui.ctx());
        }
    }

    fn file_settings(&mut self, ui: &mut egui::Ui) {
        heading(ui, None, "FILES");
        ui.label(RichText::new(format!("Photos: {}", photo_dir().display())).size(12.0).color(pal().muted));
        ui.horizontal(|ui| {
            if named(ui.button((icons::regular(icons::FOLDER_OPEN), "Photos")), "Photos").on_hover_text("Open the photo folder").clicked() {
                self.reveal(&photo_dir());
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Clear favorites and recents").on_hover_text("Your saved looks are kept").clicked() {
                self.settings.favorite_looks.clear();
                self.settings.favorite_backgrounds.clear();
                self.settings.saved_looks.iter_mut().for_each(|l| l.favorite = false);
                self.settings.favorite_filters.clear();
                self.settings.recent_filters.clear();
                self.settings.hotkeys.clear();
                self.save_settings();
                self.say("Favorites and recents cleared");
            }
            let label = if self.reset_asked { RichText::new("Really reset? Saved looks are deleted").color(pal().bad) } else { RichText::new("Reset app state") };
            if ui.button(label).on_hover_text("Forget saved looks, favorites, recents and preferences").clicked() {
                // A second click confirms, because saved looks cannot be brought back.
                if std::mem::replace(&mut self.reset_asked, true) {
                    self.reset_asked = false;
                    self.reset();
                }
            }
        });
    }
}

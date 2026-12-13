//! The right-hand panel: the live picture and what to do with it.

use super::background_tab::background_name;
use super::controls::{filled, icon_button};
use super::{App, Tab};
use crate::effects::Background;
use crate::effects::looks::face_name;
use crate::effects::Effects;
use crate::theme::pal;
use crate::vcam;
use eframe::egui::{self, Color32, RichText, Stroke, Vec2};
use std::time::Duration;

impl App {
    fn preview(&self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        let h = w * 0.75;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 16.0, pal().preview_bg);
        painter.rect_stroke(rect, 16.0, Stroke::new(1.5, pal().accent.gamma_multiply(0.55)), egui::StrokeKind::Inside);
        let Some(tex) = &self.cam_tex else {
            painter.text(rect.center() - Vec2::new(0.0, 10.0), egui::Align2::CENTER_CENTER, "📷", egui::FontId::proportional(40.0), Color32::from_gray(150));
            painter.text(rect.center() + Vec2::new(0.0, 28.0), egui::Align2::CENTER_CENTER, &self.cam_status, egui::FontId::proportional(13.0), Color32::from_gray(190));
            return;
        };
        let (u0, u1) = if self.settings.mirror_preview { (1.0, 0.0) } else { (0.0, 1.0) };
        let ratio = tex.resolution_vec2().x / tex.resolution_vec2().y;
        let (iw, ih) = if ratio > w / h { (w, w / ratio) } else { (h * ratio, h) };
        let r = egui::Rect::from_center_size(rect.center(), Vec2::new(iw, ih));
        painter.image(tex.id(), r, egui::Rect::from_min_max(egui::pos2(u0, 0.0), egui::pos2(u1, 1.0)), Color32::WHITE);
        // So that nobody takes the sample portrait for their camera.
        if self.full.is_none() {
            let badge = egui::Rect::from_min_size(r.min + Vec2::splat(8.0), Vec2::new(64.0, 20.0));
            painter.rect_filled(badge, 10.0, Color32::from_black_alpha(160));
            painter.text(badge.center(), egui::Align2::CENTER_CENTER, "SAMPLE", egui::FontId::proportional(11.0), Color32::WHITE);
        }
    }

    fn camera_row(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            if self.cam.is_some() {
                if icon_button(ui, "■", "Stop camera").clicked() {
                    self.stop_camera();
                }
            } else if icon_button(ui, "▶ 📷", "Start camera").clicked() {
                self.start_camera(&ctx);
            }
            ui.label(RichText::new(&self.cam_status).size(11.0).color(pal().muted));
        });
        if !self.cam_denied {
            return;
        }
        ui.label(RichText::new("Allow this app in System Settings → Privacy & Security → Camera, then press Start camera again.").size(11.0).color(pal().bad));
        if ui.small_button("Open camera settings").clicked() {
            let page = if cfg!(target_os = "macos") { "x-apple.systempreferences:com.apple.preference.security?Privacy_Camera" } else { "ms-settings:privacy-webcam" };
            if let Err(e) = open::that(page) {
                self.say(format!("Can't open the camera settings: {e}"));
            }
        }
    }

    /// One layer of the picture: what is chosen, a way to change it and to take it off.
    fn layer_row(&mut self, ui: &mut egui::Ui, icon: &str, label: &str, chosen: &str, on: bool, tab: Tab) -> bool {
        let mut clear = false;
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(26.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(26.0);
                ui.label(RichText::new(icon).size(16.0).color(pal().muted)).on_hover_text(label);
            });
            let name = RichText::new(chosen).strong().color(if on { pal().accent } else { pal().muted });
            if ui.add(egui::Label::new(name).sense(egui::Sense::click())).on_hover_text("Change").clicked() {
                self.tab = tab;
            }
            clear = on && icon_button(ui, "×", &format!("Take off the {}", label.to_lowercase())).clicked();
        });
        clear
    }

    /// The face's name: a ready-made look, else the saved look it equals, else "Custom".
    fn face_label(&self, fx: &Effects) -> String {
        match face_name(fx) {
            "Custom" => self.settings.saved_looks.iter().find(|look| fx.same_face(&look.effects)).map_or("Custom".to_string(), |look| look.name.clone()),
            name => name.to_string(),
        }
    }

    /// The three layers, in the order they are applied: background and face first, then the
    /// filter over the whole picture.
    fn chosen_rows(&mut self, ui: &mut egui::Ui) {
        let Some(f) = self.filters.get(self.filter_idx).cloned() else { return };
        let fx = self.settings.effects.clone();
        if self.layer_row(ui, "🎛️", "Filter", &f.name, self.filter_idx != 0, Tab::Filters) {
            self.filter_idx = 0;
        }
        if self.filter_idx != 0 {
            self.filter_extras(ui, &f.id);
        }
        if self.layer_row(ui, "🏝️", "Background", &background_name(&fx.background), fx.background != Background::Keep, Tab::Background) {
            self.settings.effects.background = Background::Keep;
            self.unsaved = true;
        }
        if self.layer_row(ui, "💄", "Face", &self.face_label(&fx), fx.touches_face(), Tab::Face) {
            self.settings.effects = Effects { background: self.settings.effects.background.clone(), ..Effects::default() };
            self.unsaved = true;
        }
    }

    /// The favorite heart and the hotkey of the filter in use, under its row.
    fn filter_extras(&mut self, ui: &mut egui::Ui, id: &str) {
        ui.horizontal(|ui| {
            let favorite = self.is_favorite(id);
            if icon_button(ui, if favorite { "♥" } else { "♡" }, "Favorite filter").clicked() {
                self.toggle_favorite(id);
            }
            if !favorite {
                return;
            }
            let current = self.hotkey_of(id);
            let mut pick = current;
            egui::ComboBox::from_id_salt("hotkey")
                .selected_text(current.map_or_else(|| "No hotkey".to_string(), |k| format!("Cmd/Ctrl + {k}")))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut pick, None, "No hotkey");
                    for k in 1..=9u8 {
                        ui.selectable_value(&mut pick, Some(k), format!("Cmd/Ctrl + {k}"));
                    }
                });
            if pick != current {
                self.set_hotkey(id, pick);
            }
        });
    }

    fn capture_buttons(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let photo = egui::Button::new(RichText::new("📷 Photo").size(14.0).color(pal().on_accent)).min_size(Vec2::new(104.0, 34.0));
            if filled(ui, pal().accent, pal().accent, 16.0, photo).on_hover_text("Take photo").clicked() {
                self.take_photo();
            }
            let recording = self.recorder.as_ref().map(|r| r.started.elapsed().as_secs());
            let (label, fill, ink) = match recording {
                Some(sec) => (format!("■ Stop {:02}:{:02}", sec / 60, sec % 60), Color32::from_rgb(0xB9, 0x1C, 0x1C), Color32::WHITE),
                None => ("🎥 Video".to_string(), pal().card, pal().text),
            };
            let video = egui::Button::new(RichText::new(label).size(14.0).color(ink)).min_size(Vec2::new(122.0, 34.0));
            if filled(ui, fill, pal().line, 16.0, video).on_hover_text("Take video: record to an .mp4 (needs ffmpeg, no sound)").clicked() {
                self.toggle_recording();
            }
            if recording.is_some() {
                ui.ctx().request_repaint_after(Duration::from_millis(500));
            }
        });
    }

    /// The virtual camera switch and what it is doing.
    fn virtual_camera_row(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut on = self.vcam.is_some();
        let hint = "Send the picture (not mirrored) to “OBS Virtual Camera”, which meeting apps can pick. OBS does not need to be open.";
        if crate::theme::field(ui, |ui| ui.checkbox(&mut on, "🎥 Virtual camera")).on_hover_text(hint).changed() {
            self.settings.virtual_camera = on;
            self.save_settings();
            self.set_virtual_camera(on, &ctx);
        }
        let (text, colour) = match self.vcam.as_ref().map(|v| v.state()) {
            None => return,
            Some(vcam::State::Starting) => ("Connecting...".to_string(), pal().muted),
            Some(vcam::State::Live) if self.cam.is_some() => (format!("● Live — choose “{}” in your meeting app", vcam::DEVICE_NAME), pal().good),
            Some(vcam::State::Live) => ("Connected. Start the camera to send a picture.".to_string(), pal().muted),
            Some(vcam::State::Failed(why)) => (why, pal().bad),
        };
        ui.label(RichText::new(text).size(11.0).color(colour));
        if colour == pal().bad && ui.small_button("Try again").clicked() {
            self.set_virtual_camera(true, &ctx);
        }
    }

    pub(super) fn side_panel(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("side").auto_shrink([false, false]).show(ui, |ui| self.side_contents(ui));
    }

    fn side_contents(&mut self, ui: &mut egui::Ui) {
        ui.add_space(12.0);
        self.preview(ui);
        ui.add_space(6.0);
        self.camera_row(ui);
        ui.add_space(6.0);
        self.chosen_rows(ui);
        ui.add_space(8.0);
        self.capture_buttons(ui);
        ui.add_space(4.0);
        self.virtual_camera_row(ui);
        ui.add_space(12.0);
    }
}

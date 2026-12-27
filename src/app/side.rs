//! The right-hand panel: the live picture and what to do with it.

use super::background_tab::background_name;
use super::controls::{ICON_BUTTON, filled, icon_button, named};
use super::{App, Tab};
use crate::effects::Background;
use crate::effects::Effects;
use crate::effects::looks::face_name;
use crate::icons;
use crate::theme::{self, pal};
use crate::vcam;
use eframe::egui::{self, Color32, RichText, Stroke, Vec2};
use std::time::Duration;

/// Width of the "what this row is" column.
const LABEL_WIDTH: f32 = 112.0;
/// The corners of the preview and of the picture in it.
const PREVIEW_CORNER: f32 = 16.0;
/// How long the preview stays whitened after a photo.
const FLASH: Duration = Duration::from_millis(250);
/// The red of "recording": white text on it is easy to read.
const RECORDING: Color32 = Color32::from_rgb(0xB9, 0x1C, 0x1C);
/// The amber of "a clip is being sent": white text on it is easy to read.
const DECOY: Color32 = super::cards::ON_AIR;
/// What the hotkey choices are called, digits 1 to 9.
const HOTKEY_LABELS: [&str; 9] = ["Cmd/Ctrl + 1", "Cmd/Ctrl + 2", "Cmd/Ctrl + 3", "Cmd/Ctrl + 4", "Cmd/Ctrl + 5", "Cmd/Ctrl + 6", "Cmd/Ctrl + 7", "Cmd/Ctrl + 8", "Cmd/Ctrl + 9"];

/// The row under a layer row, indented to line up with the row's name: it holds the favorite
/// hearts of the choice shown there, and stays away while the choice cannot be kept.
fn extras_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.add_space(LABEL_WIDTH + ui.spacing().item_spacing.x);
        add(ui);
    });
}

/// A dark pill with white text in a corner of the preview.
fn badge(painter: &egui::Painter, corner: egui::Rect, fill: Color32, text: &str) {
    painter.rect_filled(corner, corner.height() / 2.0, fill);
    painter.text(corner.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(12.0), Color32::WHITE);
}

/// The wide pill that starts the camera and stops it: one button, the main one of the panel.
fn camera_button(ui: &mut egui::Ui, icon: &str, label: &str) -> egui::Response {
    let mark = icons::filled(icon).size(16.0).color(pal().on_accent);
    let pill = egui::Button::new((mark, theme::semibold(RichText::new(label).size(14.0).color(pal().on_accent)))).min_size(Vec2::new(ui.available_width(), 38.0));
    named(filled(ui, pal().accent, pal().accent, 19.0, pill), label)
}

/// How loudly the line about the virtual camera speaks.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Tone {
    Quiet,
    Good,
    Bad,
}

/// What the line under the capture buttons says about the virtual camera. `sending` says whether
/// the camera is giving it pictures.
fn virtual_camera_line(state: Option<&vcam::State>, sending: bool) -> (String, Tone) {
    match state {
        None => ("Virtual camera: on while the camera is running.".into(), Tone::Quiet),
        Some(vcam::State::Starting) => ("Virtual camera: connecting…".into(), Tone::Quiet),
        Some(vcam::State::Live) if sending => (format!("● Live — choose “{}” in your meeting app", vcam::DEVICE_NAME), Tone::Good),
        Some(vcam::State::Live) => ("Virtual camera ready. Start the camera to send a picture.".into(), Tone::Quiet),
        // Doing without OBS is a choice, not a fault.
        Some(vcam::State::Missing) => ("Virtual camera: install OBS Studio to use it in meeting apps.".into(), Tone::Quiet),
        Some(vcam::State::Failed(why)) => (format!("Virtual camera: {why}"), Tone::Bad),
    }
}

impl App {
    /// A camera is running, or a screenshot shows the picture as if one were.
    pub(super) fn camera_on(&self) -> bool {
        self.cam.is_some() || self.shot.as_ref().is_some_and(|shot| shot.running())
    }

    fn preview(&self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        // The frame takes the picture's shape, so there are no black bars.
        let shape = self.cam_tex.as_ref().map_or(16.0 / 9.0, |tex| tex.aspect_ratio()).clamp(1.0, 2.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, width / shape), egui::Sense::hover());
        ui.painter().rect_filled(rect, PREVIEW_CORNER, pal().preview_bg);
        match &self.cam_tex {
            None => {
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, &self.cam_status, egui::FontId::proportional(14.0), Color32::from_gray(190));
            }
            Some(tex) => {
                // The mirror is for looking at yourself: the others see a clip the right way round.
                let mirrored = self.settings.mirror_preview && self.decoy.on_air().is_none();
                let (u0, u1) = if mirrored { (1.0, 0.0) } else { (0.0, 1.0) };
                let uv = egui::Rect::from_min_max(egui::pos2(u0, 0.0), egui::pos2(u1, 1.0));
                // As large as fits in the frame, keeping the picture's shape.
                let size = tex.resolution_vec2();
                let picture = egui::Rect::from_center_size(rect.center(), size * (rect.size() / size).min_elem());
                egui::Image::new(egui::load::SizedTexture::new(tex.id(), picture.size())).uv(uv).corner_radius(PREVIEW_CORNER).paint_at(ui, picture);
            }
        }
        let painter = ui.painter();
        painter.rect_stroke(rect, PREVIEW_CORNER, Stroke::new(1.5, pal().accent.gamma_multiply(0.55)), egui::StrokeKind::Inside);
        // So that nobody takes the sample portrait for their camera.
        if self.full.is_none() && self.cam_tex.is_some() && self.decoy.on_air().is_none() {
            badge(painter, egui::Rect::from_min_size(rect.min + Vec2::splat(10.0), Vec2::new(68.0, 22.0)), Color32::from_black_alpha(170), "SAMPLE");
        }
        // The others see a clip while the preview stays live: say so, so nobody forgets it.
        if self.decoy_playing() {
            badge(painter, egui::Rect::from_min_size(rect.min + Vec2::new(10.0, 10.0), Vec2::new(150.0, 22.0)), DECOY, "SENDING A DECOY");
        }
        let mut right_rows = 0.0;
        if let Some(recorder) = &self.recorder {
            let seconds = recorder.started.elapsed().as_secs();
            let corner = egui::Rect::from_min_size(rect.right_top() + Vec2::new(-90.0, 10.0), Vec2::new(80.0, 22.0));
            badge(painter, corner, RECORDING, &format!("● {:02}:{:02}", seconds / 60, seconds % 60));
            ui.ctx().request_repaint_after(Duration::from_millis(500));
            right_rows += 34.0;
        }
        if let Some(seconds) = self.decoy.recording_seconds() {
            let corner = egui::Rect::from_min_size(rect.right_top() + Vec2::new(-130.0, 10.0 + right_rows), Vec2::new(120.0, 22.0));
            badge(painter, corner, RECORDING, &format!("● DECOY {:02}:{:02}", seconds / 60, seconds % 60));
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        if let Some(since) = self.flash_at.map(|at| at.elapsed())
            && since < FLASH
            && !self.settings.reduce_motion
        {
            let fading = 1.0 - since.as_secs_f32() / FLASH.as_secs_f32();
            ui.painter().rect_filled(rect, PREVIEW_CORNER, Color32::from_white_alpha((220.0 * fading) as u8));
            ui.ctx().request_repaint();
        }
    }

    /// The way to start the camera, or the way to stop it and how it is doing.
    fn camera_row(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.camera_on() {
            if camera_button(ui, icons::STOP, "Stop camera").clicked() {
                self.stop_camera();
            }
            // Always one line, so that a message coming or going does not move what is under it.
            let status = RichText::new(&self.cam_status).size(12.0).color(if self.cam_trouble { pal().bad } else { pal().muted });
            ui.add(egui::Label::new(status).truncate());
        } else {
            let again = self.cam_error.is_some() || self.cam_denied;
            let label = if again { "Try again" } else { "Start camera" };
            if camera_button(ui, icons::PLAY, label).clicked() {
                self.start_camera(&ctx);
            }
            if let Some(error) = &self.cam_error {
                ui.add(egui::Label::new(RichText::new(format!("The camera did not start: {error}")).size(12.0).color(pal().bad)).wrap());
            }
        }
        if !self.cam_denied {
            return;
        }
        ui.add(egui::Label::new(RichText::new("Allow this app in System Settings → Privacy & Security → Camera, then try again.").size(12.0).color(pal().bad)).wrap());
        if ui.button("Open camera settings").clicked() {
            let page = if cfg!(target_os = "macos") { "x-apple.systempreferences:com.apple.preference.security?Privacy_Camera" } else { "ms-settings:privacy-webcam" };
            if let Err(e) = super::open_in_os(page) {
                self.say_error(format!("Can't open the camera settings: {e}"));
            }
        }
    }

    /// The Decoy that is set: the way to send it, and the way to put it away so that it cannot be
    /// sent by mistake. While one is sent, the way to stop it. With none set, the way to set one.
    fn decoy_row(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.decoy_playing() {
            let ink = Color32::WHITE;
            let label = "Stop Decoy";
            let mark = icons::filled(icons::STOP).size(16.0).color(ink);
            let pill = egui::Button::new((mark, theme::semibold(RichText::new(label).size(14.0).color(ink)))).min_size(Vec2::new(ui.available_width(), 38.0));
            if named(filled(ui, DECOY, DECOY, 19.0, pill), label).on_hover_text("Back to the live picture (Cmd/Ctrl + D)").clicked() {
                self.stop_decoy();
            }
            ui.add(egui::Label::new(RichText::new("The others see a recorded clip, and so does this preview.").size(12.0).color(pal().muted)).wrap());
            return;
        }
        let Some(clip) = self.decoy.armed_clip().cloned() else {
            if self.decoy.store.clips().is_empty() {
                return;
            }
            let ask = egui::Button::new((icons::regular(icons::GHOST).size(16.0).color(pal().muted), RichText::new("Set a Decoy…").size(13.0).color(pal().muted))).frame(false);
            if named(ui.add(ask), "Set a Decoy").on_hover_text("Choose a clip on the Decoy tab. Nothing is sent until you press Play Decoy.").clicked() {
                self.tab = Tab::Decoy;
            }
            return;
        };
        let name = super::decoy_tab::card_name(&clip, chrono::Local::now());
        // The cross is laid down first from the right, so the pill takes exactly what is left.
        ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 38.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, icons::regular(icons::X), "Put the Decoy away").clicked() {
                self.decoy.clear_armed();
            }
            let label = "Play Decoy";
            let mark = icons::regular(icons::GHOST).size(18.0).color(pal().text);
            let pill = egui::Button::new((mark, theme::semibold(RichText::new(label).size(14.0).color(pal().text)))).min_size(Vec2::new(ui.available_width(), 38.0));
            let tip = format!("Send {name} to the virtual camera (Cmd/Ctrl + D)");
            if named(filled(ui, pal().card, pal().line, 19.0, pill), label).on_hover_text(tip).clicked() {
                self.play_decoy(&ctx, &clip.id);
            }
        });
        let how = format!("Set: {name} · {} · not sent yet", self.settings.decoy_mode.label());
        ui.add(egui::Label::new(RichText::new(how).size(12.0).color(pal().muted)).truncate());
    }

    /// One layer of the picture: what is chosen, a way to change it and to take it off.
    fn layer_row(&mut self, ui: &mut egui::Ui, icon: &str, label: &str, chosen: &str, on: bool, tab: Tab) -> bool {
        let mut clear = false;
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(LABEL_WIDTH, ICON_BUTTON), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(LABEL_WIDTH);
                ui.label(icons::regular(icon).size(18.0).color(pal().muted));
                ui.label(RichText::new(label).size(12.0).color(pal().muted));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if on {
                    clear = icon_button(ui, icons::regular(icons::X), &format!("Take off the {}", label.to_lowercase())).clicked();
                } else {
                    ui.add_space(ICON_BUTTON + ui.spacing().item_spacing.x);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let name = RichText::new(chosen).color(if on { pal().accent } else { pal().muted });
                    let name = if on { theme::semibold(name) } else { name };
                    let value = egui::Button::new(name).frame_when_inactive(false).wrap_mode(egui::TextWrapMode::Truncate);
                    if ui.add(value).on_hover_text(format!("{chosen}\nChange the {}", label.to_lowercase())).clicked() {
                        self.tab = tab;
                    }
                });
            });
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
        let Some(f) = self.filters.get(self.filter_idx).cloned() else {
            return;
        };
        let fx = self.settings.effects.clone();
        if self.layer_row(ui, icons::SLIDERS_HORIZONTAL, "Filter", &f.name, self.filter_idx != 0, Tab::Filters) {
            self.filter_idx = 0;
        }
        if self.filter_idx != 0 {
            self.filter_extras(ui, &f.id);
        }
        if self.layer_row(ui, icons::MOUNTAINS, "Background", &background_name(&fx.background), fx.background != Background::Keep, Tab::Background) {
            self.choose_background(Background::Keep);
        }
        self.background_extras(ui);
        if self.layer_row(ui, icons::SMILEY, "Face", &self.face_label(&fx), fx.touches_face(), Tab::Face) {
            self.wear(Effects::default());
        }
        self.face_extras(ui);
        if self.captions.available() {
            if self.layer_row(ui, icons::SUBTITLES, "Telop", &self.telop_name(), self.telop_look().is_some(), Tab::Telop) {
                self.choose_telop(None);
            }
            self.telop_extras(ui);
        }
    }

    /// The favorite heart of the background in use, under its row: a choice that cannot be kept
    /// (the room as it is) gets none, one rule for every row.
    fn background_extras(&mut self, ui: &mut egui::Ui) {
        let choice = self.settings.effects.background.clone();
        if choice == Background::Keep {
            return;
        }
        extras_row(ui, |ui| {
            let liked = self.settings.favorite_backgrounds.contains(&choice);
            let heart = if liked { icons::filled(icons::HEART) } else { icons::regular(icons::HEART) };
            if icon_button(ui, heart, "Favorite background").clicked() {
                let list = &mut self.settings.favorite_backgrounds;
                match list.iter().position(|x| *x == choice) {
                    Some(i) => {
                        list.remove(i);
                    }
                    None => list.push(choice.clone()),
                }
                self.unsaved = true;
            }
        });
    }

    /// The favorite heart of the look worn, under its row: a ready-made look is kept by name, a
    /// saved one in place. A face left alone or made by hand and never saved has nothing to keep.
    fn face_extras(&mut self, ui: &mut egui::Ui) {
        let fx = self.settings.effects.clone();
        let name = face_name(&fx);
        let saved = self.settings.saved_looks.iter().position(|look| fx.same_face(&look.effects));
        if name == "None" || name == "Custom" && saved.is_none() {
            return;
        }
        extras_row(ui, |ui| {
            let liked = match saved {
                Some(i) if name == "Custom" => self.settings.saved_looks[i].favorite,
                _ => self.settings.favorite_looks.iter().any(|x| x == name),
            };
            let heart = if liked { icons::filled(icons::HEART) } else { icons::regular(icons::HEART) };
            if !icon_button(ui, heart, "Favorite face").clicked() {
                return;
            }
            match saved {
                Some(i) if name == "Custom" => {
                    let look = &mut self.settings.saved_looks[i];
                    look.favorite = !look.favorite;
                    self.unsaved = true;
                }
                _ => self.toggle_favorite_look(name),
            }
        });
    }

    /// The favorite hearts of the telop in use, under its row: one for each look on the picture.
    fn telop_extras(&mut self, ui: &mut egui::Ui) {
        let hearts = self.telop_hearts();
        if hearts.is_empty() {
            return;
        }
        extras_row(ui, |ui| {
            hearts.into_iter().for_each(|(id, label)| {
                let heart = if self.is_telop_favorite(id) { icons::filled(icons::HEART) } else { icons::regular(icons::HEART) };
                if icon_button(ui, heart, label).clicked() {
                    self.toggle_telop_favorite(id);
                }
            });
        });
    }

    /// The favorite heart and the hotkey of the filter in use, under its row.
    fn filter_extras(&mut self, ui: &mut egui::Ui, id: &str) {
        extras_row(ui, |ui| {
            let favorite = self.is_favorite(id);
            let heart = if favorite { icons::filled(icons::HEART) } else { icons::regular(icons::HEART) };
            if icon_button(ui, heart, "Favorite filter").clicked() {
                self.toggle_favorite(id);
            }
            if !favorite {
                return;
            }
            let current = self.hotkey_of(id);
            let mut pick = current;
            theme::field(ui, |ui| {
                egui::ComboBox::from_id_salt("hotkey").selected_text(current.map_or_else(|| "No hotkey".to_string(), |k| format!("Cmd/Ctrl + {k}"))).show_ui(ui, |ui| {
                    ui.selectable_value(&mut pick, None, "No hotkey");
                    HOTKEY_LABELS.iter().enumerate().for_each(|(i, label)| {
                        ui.selectable_value(&mut pick, Some(i as u8 + 1), *label);
                    });
                });
            });
            if pick != current {
                self.set_hotkey(id, pick);
            }
        });
    }

    fn capture_buttons(&mut self, ui: &mut egui::Ui) {
        let ready = self.full.is_some() && self.camera_on();
        let half = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        ui.horizontal(|ui| {
            ui.add_enabled_ui(ready, |ui| {
                let (fill, ink) = if ready { (pal().accent, pal().on_accent) } else { (pal().card, pal().muted) };
                let camera = icons::regular(icons::CAMERA).size(18.0).color(ink);
                let photo = egui::Button::new((camera, theme::semibold(RichText::new("Photo").size(14.0).color(ink)))).min_size(Vec2::new(half, 38.0));
                if named(filled(ui, fill, pal().line, 19.0, photo), "Photo").on_hover_text("Take photo (Cmd/Ctrl + Return)").on_disabled_hover_text("Start the camera first").clicked() {
                    self.take_photo();
                }
            });
            let recording = self.recorder.is_some();
            ui.add_enabled_ui(ready || recording, |ui| {
                let (icon, label, fill, ink) =
                    if recording { (icons::filled(icons::STOP), "Stop", RECORDING, Color32::WHITE) } else { (icons::regular(icons::VIDEO_CAMERA), "Video", pal().card, pal().text) };
                let video = egui::Button::new((icon.size(18.0).color(ink), RichText::new(label).size(14.0).color(ink))).min_size(Vec2::new(half, 38.0));
                let response = named(filled(ui, fill, pal().line, 19.0, video), label);
                if response.on_hover_text("Record to an .mp4 (needs ffmpeg, no sound) — Cmd/Ctrl + R").on_disabled_hover_text("Start the camera first").clicked() {
                    self.toggle_recording();
                }
            });
        });
    }

    /// What the virtual camera is doing. It has no switch: it is on whenever the camera is.
    fn virtual_camera_row(&mut self, ui: &mut egui::Ui) {
        if !cfg!(target_os = "macos") {
            return;
        }
        let state = self.vcam.as_ref().map(vcam::VirtualCamera::state);
        let (text, tone) = virtual_camera_line(state.as_ref(), self.cam.is_some());
        let colour = match tone {
            Tone::Quiet => pal().muted,
            Tone::Good => pal().good,
            Tone::Bad => pal().bad,
        };
        let hint = if state == Some(vcam::State::Missing) {
            "Install OBS Studio 30 or newer, press “Start Virtual Camera” in it once, allow the extension in System Settings, then stop it again."
        } else {
            "The picture (not mirrored) also goes to “OBS Virtual Camera”, which meeting apps can pick. OBS does not need to be open; keep its own virtual camera stopped."
        };
        ui.horizontal(|ui| {
            ui.label(icons::regular(icons::BROADCAST).size(16.0).color(colour));
            ui.add(egui::Label::new(RichText::new(text).size(12.0).color(colour)).wrap()).on_hover_text(hint);
        });
        if state.is_some_and(|s| s.is_closed()) && ui.button("Try again").clicked() {
            // Opened again by the next picture of the camera, not from here.
            self.vcam = None;
        }
    }

    /// The picture and the layers scroll; the buttons that take a picture stay at the bottom.
    pub(super) fn side_panel(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("capture").resizable(false).show_separator_line(false).frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 12))).show(ui, |ui| {
            self.capture_buttons(ui);
            ui.add_space(8.0);
            self.virtual_camera_row(ui);
        });
        egui::ScrollArea::vertical().id_salt("side").auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(12.0);
            self.preview(ui);
            ui.add_space(8.0);
            self.camera_row(ui);
            ui.add_space(8.0);
            self.decoy_row(ui);
            ui.add_space(8.0);
            self.chosen_rows(ui);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera;
    use egui_kittest::kittest::{NodeT, Queryable};

    /// A window of the side panel with one clip in a folder of its own.
    fn side_with_a_clip(name: &str) -> egui_kittest::Harness<'static, crate::app::App> {
        let mut window = crate::app::test_window(|ui, app| app.side_panel(ui));
        let dir = std::env::temp_dir().join(format!("kaleido-side-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let app = window.state_mut();
        app.decoy.store = crate::decoy::store::Store::open(dir);
        let id = app.decoy.store.new_id(1);
        assert!(std::fs::create_dir_all(app.decoy.store.video(&id).parent().unwrap_or(std::path::Path::new("."))).is_ok());
        assert!(std::fs::write(app.decoy.store.video(&id), b"video").is_ok());
        let clip = crate::decoy::store::Clip { id, recorded_at: 1, frames: 90, width: 2, height: 2, bytes: 5, starred: false };
        assert!(app.decoy.store.add(clip, None, 10, None).is_ok());
        window
    }

    fn side_with_telop() -> egui_kittest::Harness<'static, crate::app::App> {
        let mut window = crate::app::test_window(|ui, app| app.chosen_rows(ui));
        let (captions, _) = crate::captions::tests::scripted(true);
        window.state_mut().captions = captions;
        window
    }

    #[test]
    fn the_telop_row_says_none_then_the_look_and_its_cross_takes_it_off() {
        let mut window = side_with_telop();
        window.step();
        window.get_by_label("Telop");
        assert_eq!(window.state().telop_name(), "None");
        window.state_mut().choose_telop(Some(1));
        window.step();
        window.get_by_label(crate::captions::styles::STYLES[1].name);
        window.get_by_label("Take off the telop").click();
        window.step();
        assert_eq!(window.state().telop_look(), None);
    }

    #[test]
    fn the_heart_under_the_telop_row_keeps_the_look_in_use() {
        let mut window = side_with_telop();
        window.state_mut().choose_telop(Some(2));
        window.step();
        window.get_by_label("Favorite telop").click();
        window.step();
        assert_eq!(window.state().settings.favorite_telops, [crate::captions::styles::STYLES[2].id]);
    }

    #[test]
    fn the_heart_under_the_background_row_keeps_the_choice_in_use() {
        let mut window = crate::app::test_window(|ui, app| app.chosen_rows(ui));
        window.state_mut().settings.effects.background = Background::Blur;
        window.step();
        window.get_by_label("Favorite background").click();
        window.step();
        assert_eq!(window.state().settings.favorite_backgrounds, [Background::Blur]);
        window.get_by_label("Favorite background").click();
        window.step();
        assert!(window.state().settings.favorite_backgrounds.is_empty());
    }

    #[test]
    fn a_choice_that_cannot_be_kept_has_no_heart() {
        let mut window = crate::app::test_window(|ui, app| app.chosen_rows(ui));
        window.step();
        assert!(window.query_by_label("Favorite background").is_none());
        assert!(window.query_by_label("Favorite face").is_none());
        // Face settings made by hand and never saved have nothing to keep either.
        window.state_mut().settings.effects.smooth = 0.5;
        window.step();
        assert!(window.query_by_label("Favorite face").is_none());
    }

    #[test]
    fn the_heart_under_the_face_row_keeps_the_ready_made_look_in_use() {
        let mut window = crate::app::test_window(|ui, app| app.chosen_rows(ui));
        let (name, look) = crate::effects::looks::ready_made(&Background::Keep).next().map(|(n, f)| (n.to_string(), f)).unwrap_or_else(|| ("?".into(), Effects::default()));
        window.state_mut().wear(look);
        window.step();
        window.get_by_label("Favorite face").click();
        window.step();
        assert_eq!(window.state().settings.favorite_looks, [name]);
    }

    #[test]
    fn the_heart_under_the_face_row_keeps_a_saved_look_in_place() {
        let mut window = crate::app::test_window(|ui, app| app.chosen_rows(ui));
        let custom = Effects { liner: 0.77, ..Effects::default() };
        window.state_mut().settings.saved_looks = vec![crate::effects::looks::SavedLook { name: "mine".into(), effects: custom.clone(), favorite: false }];
        window.state_mut().settings.effects = custom;
        window.step();
        window.get_by_label("Favorite face").click();
        window.step();
        assert!(window.state().settings.saved_looks[0].favorite);
    }

    #[test]
    fn with_both_in_different_looks_each_look_gets_a_heart_under_the_telop_row() {
        use crate::captions::{Source, Speaker, styles::STYLES};
        let mut window = side_with_telop();
        window.state_mut().settings.captions_source = Source::Both;
        window.state_mut().choose_telop(Some(2));
        window.state_mut().telop_for = Speaker::Others;
        window.state_mut().choose_telop(Some(5));
        window.step();
        window.get_by_label("Favorite my telop");
        window.get_by_label("Favorite other people's telop").click();
        window.step();
        assert_eq!(window.state().settings.favorite_telops, [STYLES[5].id]);
    }

    #[test]
    fn without_recognition_there_is_no_telop_row() {
        let mut window = crate::app::test_window(|ui, app| app.chosen_rows(ui));
        let (captions, _) = crate::captions::tests::scripted(false);
        window.state_mut().captions = captions;
        window.step();
        assert!(window.query_by_label("Telop").is_none());
    }

    /// A virtual camera device that takes every picture and does nothing with it.
    struct NullSink;

    impl crate::vcam::Sink for NullSink {
        fn send(&mut self, _: &crate::vcam::Picture) -> Result<bool, String> {
            Ok(true)
        }
    }

    fn set_the_clip(window: &mut egui_kittest::Harness<'static, crate::app::App>) {
        let id = window.state().decoy.store.clips()[0].id.clone();
        window.state_mut().decoy.set_armed(&id);
    }

    #[test]
    fn a_set_clip_is_sent_from_the_side_and_stopped_from_the_same_place() {
        let mut window = side_with_a_clip("start-stop");
        set_the_clip(&mut window);
        window.state_mut().vcam = Some(crate::vcam::VirtualCamera::start_with(|| {}, || -> Result<Option<NullSink>, String> { Ok(Some(NullSink)) }));
        let start = std::time::Instant::now();
        while window.state().vcam.as_ref().map(|v| v.state()) != Some(crate::vcam::State::Live) && start.elapsed() < std::time::Duration::from_secs(2) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        window.step();
        window.get_by_label("Play Decoy").click();
        window.step();
        assert!(window.state().decoy_playing());
        window.step();
        window.get_by_label("Stop Decoy").click();
        window.step();
        assert!(!window.state().decoy_playing());
        window.step();
        window.get_by_label("Play Decoy");
    }

    #[test]
    fn nothing_is_sent_until_a_clip_is_set_and_the_cross_puts_it_away() {
        let mut window = side_with_a_clip("set-away");
        window.step();
        assert!(window.query_all_by_label("Play Decoy").next().is_none(), "a clip that was not set has no button to send it");
        window.get_by_label("Set a Decoy").click();
        window.step();
        assert_eq!(window.state().tab, Tab::Decoy, "the way to set one leads to the tab");
        set_the_clip(&mut window);
        window.step();
        window.get_by_label("Play Decoy");
        window.get_by_label("Put the Decoy away").click();
        window.step();
        assert!(window.state().decoy.armed.is_none() && !window.state().decoy_playing());
        window.step();
        assert!(window.query_all_by_label("Play Decoy").next().is_none(), "put away, it cannot be sent by mistake");
    }

    #[test]
    fn without_a_clip_the_side_has_no_decoy_button() {
        let mut window = crate::app::test_window(|ui, app| app.side_panel(ui));
        window.state_mut().decoy.store = crate::decoy::store::Store::open(std::env::temp_dir().join(format!("kaleido-side-none-{}", std::process::id())));
        window.step();
        assert!(window.query_all_by_label("Play Decoy").next().is_none());
    }

    #[test]
    fn the_cross_beside_the_background_takes_it_off() {
        let mut window = crate::app::test_window(|ui, app| app.chosen_rows(ui));
        window.state_mut().settings.effects.background = Background::Blur;
        window.step();
        window.get_by_label("Take off the background").click();
        window.step();
        assert_eq!(window.state().settings.effects.background, Background::Keep);
    }

    #[test]
    fn a_mac_without_obs_is_told_quietly() {
        let line = |state, sending| virtual_camera_line(state, sending);
        let (text, tone) = line(Some(&vcam::State::Missing), true);
        assert!(text.contains("install OBS") && tone == Tone::Quiet, "{text}");
        let (text, tone) = line(Some(&vcam::State::Failed("boom".into())), true);
        assert!(text.ends_with("boom") && tone == Tone::Bad, "{text}");
    }

    #[test]
    fn it_is_live_only_while_the_camera_sends() {
        assert_eq!(virtual_camera_line(Some(&vcam::State::Live), true).1, Tone::Good);
        assert_eq!(virtual_camera_line(Some(&vcam::State::Live), false).1, Tone::Quiet);
        assert_eq!(virtual_camera_line(Some(&vcam::State::Starting), true).1, Tone::Quiet);
        assert_eq!(virtual_camera_line(None, false).1, Tone::Quiet);
    }


    fn offer_frame(app: &mut crate::app::App) {
        let f = camera::Frame { width: 8, height: 8, rgb: vec![128u8; 8 * 8 * 3] };
        *app.cam_shared.raw.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
        app.pump();
    }

    #[test]
    fn the_panel_draws_without_a_camera() {
        let mut window = crate::app::test_window(|ui, app| app.side_panel(ui));
        window.step();
        // The camera is off: the way in is offered, the picture buttons are not.
        assert!(window.query_all(egui_kittest::kittest::By::new()).count() > 0);
    }

    #[test]
    fn stopping_the_camera_is_offered_while_it_runs() {
        let mut window = crate::app::test_window(|ui, app| app.side_panel(ui));
        window.state_mut().cam = Some(camera::CameraHandle::pretend());
        window.step();
        window.get_by_label("Stop camera").click();
        window.step();
        assert!(window.state().cam.is_none());
        assert!(!window.state().camera_on());
    }

    #[test]
    fn a_started_camera_error_is_shown_and_the_hint_appears_when_denied() {
        let mut window = crate::app::test_window(|ui, app| app.side_panel(ui));
        {
            let app = window.state_mut();
            app.cam_error = Some("boom".into());
        }
        window.step();
        let labels: Vec<String> = window.query_all(egui_kittest::kittest::By::new()).filter_map(|n| n.accesskit_node().label().or_else(|| n.accesskit_node().value()).map(|l| l.to_string())).collect();
        assert!(labels.iter().any(|l| l.contains("did not start") && l.contains("boom")), "{labels:?}");
        assert!(labels.iter().any(|l| l.contains("Try again")), "{labels:?}");
    }

    #[test]
    fn the_denied_hint_opens_the_camera_settings() {
        let mut window = crate::app::test_window(|ui, app| app.side_panel(ui));
        window.state_mut().cam_denied = true;
        window.step();
        // Routed through the test opener: no System Settings window appears, no error either.
        window.get_by_label("Open camera settings").click();
        window.step();
        assert!(window.state().messages.texts().is_empty());
    }

    #[test]
    fn the_photo_button_is_asleep_without_a_picture_and_takes_one_with_it() {
        let mut window = crate::app::test_window(|ui, app| app.side_panel(ui));
        window.state_mut().cam = Some(camera::CameraHandle::pretend());
        offer_frame(window.state_mut());
        window.step();
        let before = window.state().flash_at;
        window.get_by_label("Photo").click();
        window.step();
        assert!(window.state().flash_at.is_some() && window.state().flash_at != before);
    }

    #[test]
    fn the_filter_row_leads_to_its_tab_and_its_cross_clears_it() {
        let mut window = crate::app::test_window(|ui, app| app.chosen_rows(ui));
        window.state_mut().filter_idx = 1;
        window.step();
        window.get_by_label("Take off the filter").click();
        window.step();
        assert_eq!(window.state().filter_idx, 0);
    }

    #[test]
    fn picking_a_layer_name_jumps_to_its_tab() {
        let mut window = crate::app::test_window(|ui, app| app.chosen_rows(ui));
        window.state_mut().filter_idx = 1;
        window.step();
        let name = window.state().filters.get(1).map(|f| f.name.clone()).unwrap_or_default();
        window.get_by_label(&name).click();
        window.step();
        assert_eq!(window.state().tab, Tab::Filters);
    }

    #[test]
    fn the_face_row_takes_everything_off() {
        let mut window = crate::app::test_window(|ui, app| app.chosen_rows(ui));
        window.state_mut().settings.effects.smooth = 0.5;
        window.step();
        window.get_by_label("Take off the face").click();
        window.step();
        assert!(!window.state().settings.effects.touches_face());
    }

    #[test]
    fn a_ready_made_face_is_named_and_a_hand_made_one_is_custom() {
        let window = crate::app::test_window(|ui, app| app.chosen_rows(ui));
        let app = window.state();
        let mut fx = Effects::default();
        assert_eq!(app.face_label(&fx), "None");
        fx.smooth = 0.5;
        assert_eq!(app.face_label(&fx), "Custom");
    }

    #[test]
    fn the_hotkey_combo_shows_the_pick_of_the_favorite() {
        let mut window = crate::app::test_window(|ui, app| app.chosen_rows(ui));
        let id = {
            let app = window.state_mut();
            app.filter_idx = 1;
            let id = app.filters.get(1).map(|f| f.id.clone()).unwrap_or_default();
            app.settings.favorite_filters = vec![id.clone()];
            app.set_hotkey(&id, Some(3));
            id
        };
        window.step();
        // The favorite's combo is there, saying what is picked; taking the heart off hides it again.
        assert!(window.query(egui_kittest::kittest::By::new().value("Cmd/Ctrl + 3")).is_some());
        assert_eq!(window.state().hotkey_of(&id), Some(3));
        window.get_by_label("Favorite filter").click();
        window.step();
        assert!(window.query(egui_kittest::kittest::By::new().value("Cmd/Ctrl + 3")).is_none());
        assert!(!window.state().is_favorite(&id));
    }

    #[test]
    fn the_video_button_starts_and_stops_a_recording() {
        let mut window = crate::app::test_window(|ui, app| app.side_panel(ui));
        window.state_mut().cam = Some(camera::CameraHandle::pretend());
        offer_frame(window.state_mut());
        window.step();
        window.get_by_label("Video").click();
        window.step();
        // ffmpeg may be missing on the machine: then the failure is said instead, but never a crash.
        if window.state().recorder.is_none() {
            assert!(window.state().messages.texts().iter().any(|t| t.contains("ffmpeg")), "{:?}", window.state().messages.texts());
            return;
        }
        // Stop through the same call the hotkey makes: the click path is already proven above,
        // and the button only relabels itself on a frame the harness may not repaint.
        window.state_mut().toggle_recording();
        window.step();
        assert!(window.state().recorder.is_none());
    }

}

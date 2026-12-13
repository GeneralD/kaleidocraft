//! One turn of the window: camera work, then drawing.

use super::controls::{focus_ring, icon_button};
use super::gallery::{search_id, window_drag};
use super::{Action, App, Page, Tab};
use crate::gpu;
use crate::icons;
use crate::menu_bar;
use crate::theme::{self, pal};
use eframe::egui::{self, RichText, Stroke};
use std::time::Duration;

/// True when Cmd/Ctrl + `key` went down in this frame; a held key does not count again. The press
/// is taken, so that no widget acts on it too.
fn pressed_with_command(ctx: &egui::Context, key: egui::Key) -> bool {
    ctx.input_mut(|i| {
        let fresh = i.events.iter().any(|e| matches!(e, egui::Event::Key { key: k, pressed: true, repeat: false, modifiers, .. } if *k == key && modifiers.command));
        i.consume_key(egui::Modifiers::COMMAND, key);
        fresh
    })
}

/// Width of the right-hand panel: wider on a wider window, so the preview grows with it.
fn side_width(window: f32) -> f32 {
    (window * 0.34).clamp(300.0, 520.0)
}

impl App {
    /// Bring the window forward once it exists, and only then ask for the camera (the system
    /// permission question must not hold up the first picture).
    fn startup(&mut self, ctx: &egui::Context) {
        // egui only draws when something changes; keep drawing until startup is done.
        if self.frames < 40 {
            ctx.request_repaint();
        }
        if self.frames == 3 {
            menu_bar::set(self.settings.menu_bar_only, ctx);
            if !self.settings.menu_bar_only {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
        // Not while the welcome page is up: "Get started" asks for the camera then.
        if self.frames == 30 && self.page != Page::Onboarding {
            self.begin_capture(ctx);
        }
    }

    /// Start what Settings asks to start with the app.
    pub(super) fn begin_capture(&mut self, ctx: &egui::Context) {
        if self.settings.auto_start_camera {
            self.start_camera(ctx);
        }
        if self.settings.virtual_camera {
            self.set_virtual_camera(true, ctx);
        }
    }

    /// Menu-bar mode: closing the window only hides it, and the menu-bar item shows or quits.
    fn menu_bar_window(&self, ctx: &egui::Context) {
        match menu_bar::take_request() {
            Some(menu_bar::Request::Show) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            Some(menu_bar::Request::Quit) => {
                menu_bar::begin_quit();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            None => {}
        }
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && self.settings.menu_bar_only && !menu_bar::quitting() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
    }

    /// Apply the menu-bar switch from Settings; turning it off brings the window back.
    pub(super) fn apply_menu_bar_mode(&self, ctx: &egui::Context) {
        menu_bar::set(self.settings.menu_bar_only, ctx);
        if !self.settings.menu_bar_only {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    }

    fn hotkeys(&mut self, ctx: &egui::Context) {
        use egui::Key::*;
        if pressed_with_command(ctx, F) {
            ctx.memory_mut(|m| m.request_focus(search_id()));
        }
        let ready = self.full.is_some() && self.camera_on();
        if pressed_with_command(ctx, Enter) && ready {
            self.take_photo();
        }
        if pressed_with_command(ctx, R) && (ready || self.recorder.is_some()) {
            self.toggle_recording();
        }
        for (digit, key) in (1u8..).zip([Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9]) {
            if !ctx.input(|i| i.modifiers.command && i.key_pressed(key)) {
                continue;
            }
            let id = self.settings.hotkeys.iter().find(|(_, d)| *d == digit).map(|(l, _)| l.clone());
            if let Some(i) = id.and_then(|id| self.filters.iter().position(|f| f.id == id)) {
                self.select_filter(i);
            }
        }
    }

    fn main_page(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top").exact_size(58.0).frame(egui::Frame::new().fill(pal().panel).inner_margin(egui::Margin::symmetric(4, 0))).show(ui, |ui| {
            self.top_bar(ui);
            let r = ui.max_rect();
            let line = egui::Rect::from_min_max(egui::pos2(r.left(), r.bottom() - 2.0), r.right_bottom());
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(line.left_top(), pal().accent);
            mesh.colored_vertex(line.right_top(), pal().accent2);
            mesh.colored_vertex(line.right_bottom(), pal().accent2);
            mesh.colored_vertex(line.left_bottom(), pal().accent);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            ui.painter().add(egui::Shape::mesh(mesh));
        });
        let side = side_width(ui.available_width());
        egui::Panel::right("side").exact_size(side).resizable(false).frame(egui::Frame::new().fill(pal().panel).stroke(Stroke::new(1.0, pal().line))).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::Frame::new().inner_margin(egui::Margin::symmetric(14, 0)).show(ui, |ui| self.side_panel(ui));
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(pal().bg).inner_margin(egui::Margin::same(16))).show(ui, |ui| {
            self.tabs_row(ui);
            ui.add_space(8.0);
            match self.tab {
                Tab::Face => self.face_tab(ui),
                Tab::Background => self.background_tab(ui),
                Tab::Filters => self.filters_tab(ui),
            }
        });
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        let Some((toast, at)) = &self.toast else { return };
        // A message with something to do about it stays a little longer.
        let stays = Duration::from_secs(if toast.action.is_some() { 8 } else { 4 });
        if !toast.sticky && at.elapsed() > stays {
            self.toast = None;
            return;
        }
        let (text, action, sticky) = (toast.text.clone(), toast.action.clone(), toast.sticky);
        let has_button = action.is_some() || sticky;
        // Over the gallery, so it never hides the buttons that take a picture.
        let window = ctx.content_rect().width();
        let side = if self.page == Page::Main { side_width(window) } else { 0.0 };
        // What the text may take: the buttons beside it are set aside first, or they overlap.
        let buttons = if action.is_some() { 180.0 } else { 0.0 } + if sticky { 40.0 } else { 0.0 };
        let room = (window - side - 64.0).min(520.0) - buttons;
        let mut close = false;
        let mut chosen = None;
        egui::Area::new(egui::Id::unique("toast")).anchor(egui::Align2::CENTER_BOTTOM, [-side / 2.0, -16.0]).order(egui::Order::Foreground).show(ctx, |ui| {
            let edge = if sticky { pal().bad } else { pal().accent };
            egui::Frame::new().fill(pal().card).stroke(Stroke::new(1.0, edge)).corner_radius(16.0).shadow(theme::shadow()).inner_margin(egui::Margin::symmetric(16, 8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_max_width(room);
                        // Level with the words on the buttons beside it.
                        if has_button {
                            ui.add_space((ui.spacing().interact_size.y - ui.text_style_height(&egui::TextStyle::Body)).max(0.0) / 2.0);
                        }
                        ui.add(egui::Label::new(RichText::new(text).color(pal().text)).wrap());
                    });
                    if let Some(action) = action {
                        let label = match action {
                            Action::Show(_) => "Show in Finder",
                            Action::Copy(_) => "Copy install command",
                            Action::Wear(_) => "Undo",
                        };
                        let button = ui.button(RichText::new(label).color(pal().accent));
                        focus_ring(ui, &button, 10.0);
                        if button.clicked() {
                            chosen = Some(action);
                        }
                    }
                    if sticky {
                        close = icon_button(ui, icons::regular(icons::X), "Close this message").clicked();
                    }
                });
            });
        });
        match chosen {
            Some(Action::Show(path)) => self.show_file(&path),
            Some(Action::Copy(command)) => {
                ctx.copy_text(command.to_string());
                self.say(format!("Copied: {command}"));
            }
            Some(Action::Wear(face)) => {
                // Cleared first: putting settings back may offer an Undo of its own.
                self.toast = None;
                self.wear(face);
            }
            None => {}
        }
        if close {
            self.toast = None;
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}

impl eframe::App for App {
    /// Camera pictures are filtered, recorded and sent here, not in `ui`: this also runs while
    /// another window (a meeting, say) covers ours.
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.gpu.is_none() && self.gpu_error.is_none() {
            match frame.gl() {
                Some(gl) => match gpu::Gpu::new(gl.clone()) {
                    Ok(g) => self.gpu = Some(g),
                    Err(e) => self.gpu_error = Some(e),
                },
                None => self.gpu_error = Some("OpenGL is not available".into()),
            }
        }
        self.pump();
        self.menu_bar_window(ctx);
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.update_preview(&ctx);
        self.frames += 1;
        if self.shot.is_some() {
            self.drive_shot(&ctx);
        } else {
            self.startup(&ctx);
        }
        if self.page != Page::Main || self.tab != Tab::Filters {
            self.recent_shown = None;
        }
        if self.page == Page::Main {
            self.hotkeys(&ctx);
        } else if cfg!(target_os = "macos") {
            egui::Panel::top("chrome").exact_size(30.0).frame(egui::Frame::new().fill(pal().bg)).show(ui, |ui| window_drag(ui, ui.max_rect(), "drag_chrome"));
        }
        match self.page {
            Page::Onboarding => {
                egui::CentralPanel::default().frame(egui::Frame::new().fill(pal().bg)).show(ui, |ui| self.onboarding_page(ui));
            }
            Page::Settings => {
                egui::CentralPanel::default().frame(egui::Frame::new().fill(pal().bg).inner_margin(egui::Margin::same(20))).show(ui, |ui| self.settings_page(ui));
            }
            Page::Main => self.main_page(ui),
        }
        if self.unsaved && !ctx.input(|i| i.pointer.any_down()) {
            self.unsaved = false;
            self.save_settings();
        }
        self.draw_thumbs(&ctx);
        self.draw_look_thumbs(&ctx);
        self.show_question(&ctx);
        self.show_toast(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_shortcut_counts_once() {
        let ctx = egui::Context::default();
        let down = egui::Event::Key { key: egui::Key::R, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
        // The second frame is the key repeating: egui marks it so itself.
        let counted: Vec<bool> = (0..2)
            .map(|_| {
                let mut pressed = false;
                let input = egui::RawInput { events: vec![down.clone()], ..Default::default() };
                ctx.run_ui(input, |ui| pressed = pressed_with_command(ui.ctx(), egui::Key::R)).textures_delta.clear();
                pressed
            })
            .collect();
        assert_eq!(counted, [true, false]);
    }
}

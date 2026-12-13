//! One turn of the window: camera work, then drawing.

use super::gallery::window_drag;
use super::{App, Page, Tab};
use crate::gpu;
use crate::menu_bar;
use crate::theme::pal;
use eframe::egui::{self, RichText, Stroke};
use std::time::Duration;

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
        if self.frames == 30 {
            if self.settings.auto_start_camera {
                self.start_camera(ctx);
            }
            if self.settings.virtual_camera {
                self.set_virtual_camera(true, ctx);
            }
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
        egui::Panel::right("side").exact_size(340.0).resizable(false).frame(egui::Frame::new().fill(pal().panel).stroke(Stroke::new(1.0, pal().line))).show(ui, |ui| {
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
        let Some((text, at)) = &self.toast else { return };
        if at.elapsed() > Duration::from_secs(4) {
            self.toast = None;
            return;
        }
        let text = text.clone();
        egui::Area::new(egui::Id::unique("toast")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -16.0]).show(ctx, |ui| {
            egui::Frame::new().fill(pal().card).stroke(Stroke::new(1.0, pal().accent)).corner_radius(18.0).inner_margin(egui::Margin::symmetric(16, 8)).show(ui, |ui| {
                ui.label(RichText::new(text).color(pal().text));
            });
        });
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
        self.show_toast(&ctx);
    }
}

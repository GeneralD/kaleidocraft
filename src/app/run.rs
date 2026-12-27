//! One turn of the window: camera work, then drawing.

use super::gallery::{search_id, window_drag};
use super::{App, Page, Tab};
use crate::gpu;
use crate::menu_bar;
use crate::theme::pal;
use eframe::egui::{self, Stroke};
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

/// Put the window on the screen and in front.
fn bring_forward(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
}

/// The frame on which what starts with the app is started: the window is up by then.
pub(super) const CAPTURE_AT_FRAME: u32 = 30;

/// Width of the right-hand panel: wider on a wider window, so the preview grows with it.
pub(super) fn side_width(window: f32) -> f32 {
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
            self.show_menu_bar(ctx);
            if !self.settings.menu_bar_only {
                bring_forward(ctx);
            }
        }
        // Not while the welcome page is up: "Get started" asks for the camera then.
        if self.frames == CAPTURE_AT_FRAME && self.page != Page::Onboarding {
            self.begin_capture(ctx);
        }
    }

    /// Start what Settings asks to start with the app.
    pub(super) fn begin_capture(&mut self, ctx: &egui::Context) {
        if self.settings.auto_start_camera {
            self.start_camera(ctx);
        }
    }

    /// Menu-bar mode: closing the window only hides it, and the menu-bar item shows, opens
    /// Settings or quits.
    fn menu_bar_window(&mut self, ctx: &egui::Context) {
        match menu_bar::take_request() {
            // Nothing is sent or fired from under the welcome page.
            Some(menu_bar::Request::Decoy | menu_bar::Request::Captions | menu_bar::Request::Fx(_)) if self.page == Page::Onboarding => {}
            Some(menu_bar::Request::Show) => bring_forward(ctx),
            Some(menu_bar::Request::Settings) => {
                // The welcome page is finished first.
                if self.page != Page::Onboarding {
                    self.page = Page::Settings;
                }
                bring_forward(ctx);
            }
            Some(menu_bar::Request::Decoy) => self.toggle_decoy(ctx),
            Some(menu_bar::Request::Captions) => self.toggle_captions(),
            Some(menu_bar::Request::Fx(at)) if at < crate::burst::BURSTS.len() => self.fire(at),
            Some(menu_bar::Request::Fx(_)) => {}
            Some(menu_bar::Request::Quit) => {
                menu_bar::begin_quit();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            None => {}
        }
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && self.settings.menu_bar_only && !menu_bar::quitting() {
            // Hidden, nobody types the new shortcut: the one before is taken again.
            self.cancel_shortcut_recording(ctx);
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
    }

    /// Apply the menu-bar switch from Settings; turning it off brings the window back.
    pub(super) fn apply_menu_bar_mode(&mut self, ctx: &egui::Context) {
        self.show_menu_bar(ctx);
        if !self.settings.menu_bar_only {
            bring_forward(ctx);
        }
    }

    /// The menu-bar item is there in menu-bar mode, and whenever a shortcut is to open it.
    fn show_menu_bar(&mut self, ctx: &egui::Context) {
        // The item is there for a saved shortcut even while it is being changed; a screenshot run
        // takes none from the person's own copy of the app.
        let saved = if self.shot.is_none() { self.settings.menu_shortcut.as_str() } else { "" };
        menu_bar::set(self.settings.menu_bar_only, self.settings.menu_bar_only || !saved.is_empty(), ctx);
        let live = self.live_shortcut();
        if let Err(e) = menu_bar::set_shortcut(&live) {
            self.say_error(format!("Can't use {} to open the menu: {e}", menu_bar::shortcut::shown(&live)));
            // What cannot be taken is not held: a shortcut kept from before would go on opening
            // the menu while Settings shows this one. A release that fails leaves nothing more to do.
            menu_bar::set_shortcut("").ok();
        }
    }

    /// The shortcut that is to open the menu now: the saved one, but none while a new one is being
    /// typed (its keys must reach Settings) or in a screenshot run.
    fn live_shortcut(&self) -> String {
        match (self.shot.is_none(), self.recording_shortcut) {
            (true, false) => self.settings.menu_shortcut.clone(),
            _ => String::new(),
        }
    }

    fn hotkeys(&mut self, ctx: &egui::Context) {
        // While a new shortcut is being typed, its keys are not commands. Leaving Settings,
        // however it is left, gives the typing up.
        if self.recording_shortcut {
            if self.page == Page::Settings {
                return;
            }
            self.cancel_shortcut_recording(ctx);
        }
        use egui::Key::*;
        if pressed_with_command(ctx, Comma) {
            self.page = Page::Settings;
        }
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
        if pressed_with_command(ctx, D) {
            self.toggle_decoy(ctx);
        }
        self.fx_keys(ctx);
        // A favorite takes the key of its place: the first ten answer to Cmd/Ctrl + 1…0.
        for (slot, key) in [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9, Num0].into_iter().enumerate() {
            if !ctx.input(|i| i.modifiers.command && i.key_pressed(key)) {
                continue;
            }
            if let Some(i) = self.settings.favorite_filters.get(slot).and_then(|id| self.filters.iter().position(|f| f.id == *id)) {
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
                Tab::Decoy => self.decoy_tab(ui),
                Tab::Fx => self.fx_tab(ui),
                Tab::Telop => self.telop_tab(ui),
            }
        });
    }
}

impl App {
    /// Everything a frame does apart from the window itself — split off `logic` so the menu-bar
    /// answers and the steady ticks are testable without an eframe event loop.
    pub(super) fn logic_tick(&mut self, ctx: &egui::Context) {
        self.pump();
        self.online_answers(ctx);
        self.open_virtual_camera(ctx);
        self.menu_bar_window(ctx);
        self.tell_menu_bar();
        self.pump_fx(ctx);
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    /// The whole window apart from eframe's frame handle, which `ui` never uses — split off so
    /// the pages, the startup sequence and the overlays are testable in a bare harness.
    pub(super) fn drawn(&mut self, ui: &mut egui::Ui) {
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
        self.show_toasts(&ctx);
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
        self.logic_tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.drawn(ui);
    }

    /// Quitting right after Stop must not lose the clip that is being closed.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.settle_decoy_recordings();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera;
    use egui_kittest::kittest::Queryable;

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

    fn with_input(events: Vec<egui::Event>, act: impl FnOnce(&egui::Context)) {
        let ctx = egui::Context::default();
        let mut act = Some(act);
        ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
            if let Some(act) = act.take() {
                act(ui.ctx());
            }
        })
        .textures_delta
        .clear();
    }

    fn cmd(key: egui::Key) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }
    }

    #[test]
    fn the_main_window_draws_its_tabs_side_panel_and_top_bar() {
        let mut window = crate::app::test_window(|ui, app| app.drawn(ui));
        window.state_mut().page = Page::Main;
        window.step();
        window.step();
        for label in ["Filters", "Background", "Face"] {
            assert!(window.query_all_by_label(label).next().is_some(), "{label} is on the window");
        }
    }

    #[test]
    fn the_fx_tab_is_drawn_in_the_main_window() {
        let mut window = crate::app::test_window(|ui, app| app.drawn(ui));
        window.state_mut().page = Page::Main;
        window.state_mut().tab = crate::app::Tab::Fx;
        window.step();
        window.step();
        assert!(window.query_all_by_label("Color Bars").next().is_some());
    }

    #[test]
    fn the_startup_sequence_runs_frame_by_frame() {
        let mut window = crate::app::test_window(|ui, app| app.drawn(ui));
        window.state_mut().page = Page::Main;
        for _ in 0..super::CAPTURE_AT_FRAME + 2 {
            window.step();
        }
        assert!(window.state().frames > super::CAPTURE_AT_FRAME, "the frames count up");
    }


    #[test]
    fn the_menu_bar_settings_request_opens_the_preferences() {
        let ctx = egui::Context::default();
        let mut app = App::with(&ctx, crate::settings::Settings::default(), None);
        app.page = Page::Main;
        let _turn = menu_bar::test_turn();
        menu_bar::request(menu_bar::SETTINGS);
        app.logic_tick(&ctx);
        assert_eq!(app.page, Page::Settings);
    }

    #[test]
    fn the_menu_bar_show_request_leaves_the_page_alone() {
        let ctx = egui::Context::default();
        let mut app = App::with(&ctx, crate::settings::Settings::default(), None);
        app.page = Page::Main;
        let _turn = menu_bar::test_turn();
        menu_bar::request(menu_bar::SHOW);
        app.logic_tick(&ctx);
        assert_eq!(app.page, Page::Main, "showing the window changes nothing else");
    }

    #[test]
    fn the_menu_bar_quit_request_begins_the_quit() {
        let ctx = egui::Context::default();
        let mut app = App::with(&ctx, crate::settings::Settings::default(), None);
        app.page = Page::Main;
        let _turn = menu_bar::test_turn();
        menu_bar::request(menu_bar::QUIT);
        app.logic_tick(&ctx);
        assert!(menu_bar::quitting());
    }

    #[test]
    fn the_welcome_and_preferences_pages_draw_inside_the_window() {
        let mut window = crate::app::test_window(|ui, app| app.drawn(ui));
        window.state_mut().page = Page::Onboarding;
        window.step();
        window.get_by_label("Get started");
        window.state_mut().page = Page::Settings;
        window.step();
        window.get_by_label("Back");
    }

    /// The key events of one shortcut, with the modifier state the input carries beside them.
    fn pressing(key: egui::Key) -> Vec<egui::Event> {
        vec![egui::Event::ModifiersChanged(egui::Modifiers::COMMAND), cmd(key)]
    }

    #[test]
    fn the_comma_opens_the_settings() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.page = Page::Main;
        with_input(pressing(egui::Key::Comma), |ctx| app.hotkeys(ctx));
        assert_eq!(app.page, Page::Settings);
    }

    #[test]
    fn enter_takes_a_photo_only_when_the_camera_is_ready() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.page = Page::Main;
        with_input(pressing(egui::Key::Enter), |ctx| app.hotkeys(ctx));
        assert!(app.flash_at.is_none(), "without a picture nothing happens");
        app.cam = Some(camera::CameraHandle::pretend());
        app.full = Some(camera::Frame { width: 4, height: 4, rgb: vec![9u8; 4 * 4 * 3] });
        with_input(pressing(egui::Key::Enter), |ctx| app.hotkeys(ctx));
        assert!(app.flash_at.is_some(), "with a picture the photo is taken");
    }

    #[test]
    fn a_digit_picks_the_favorite_in_its_place() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.page = Page::Main;
        let id = app.filters.get(2).map(|f| f.id.clone()).unwrap_or_default();
        app.settings.favorite_filters = vec![id];
        with_input(pressing(egui::Key::Num1), |ctx| app.hotkeys(ctx));
        assert_eq!(app.filter_idx, 2);
        with_input(pressing(egui::Key::Num9), |ctx| app.hotkeys(ctx));
        assert_eq!(app.filter_idx, 2, "a place without a favorite changes nothing");
    }

    #[test]
    fn r_starts_a_recording_or_nothing_without_a_picture() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.page = Page::Main;
        with_input(pressing(egui::Key::R), |ctx| app.hotkeys(ctx));
        assert!(app.recorder.is_none());
    }

    #[test]
    fn cmd_f_focuses_the_search_box() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.page = Page::Main;
        let mut focused = None;
        let press = pressing(egui::Key::F);
        with_input(press, |ctx| {
            app.hotkeys(ctx);
            focused = ctx.memory(|m| m.focused());
        });
        assert_eq!(focused, Some(crate::app::gallery::search_id()), "the search box takes the focus");
    }

    #[test]
    fn unsaved_changes_are_written_once_the_pointer_is_up() {
        let mut window = crate::app::test_window(|ui, app| app.drawn(ui));
        window.state_mut().page = Page::Main;
        window.step();
        window.state_mut().unsaved = true;
        window.step();
        assert!(!window.state().unsaved, "the changes are written and the mark is cleared");
    }

    #[test]
    fn r_with_a_ready_camera_records_and_finishes() {
        if crate::recorder::ffmpeg_path().is_none() {
            return; // no ffmpeg on this machine
        }
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.page = Page::Main;
        app.cam = Some(camera::CameraHandle::pretend());
        app.full = Some(camera::Frame { width: 64, height: 64, rgb: vec![80u8; 64 * 64 * 3] });
        with_input(pressing(egui::Key::R), |ctx| app.hotkeys(ctx));
        assert!(app.recorder.is_some(), "the recording starts");
        app.toggle_recording();
        assert!(app.recorder.is_none(), "and it finishes on the second toggle");
        let start = std::time::Instant::now();
        loop {
            app.pump();
            if app.messages.texts().iter().any(|t| t.contains("Video saved")) {
                break;
            }
            assert!(start.elapsed() < std::time::Duration::from_secs(10), "ffmpeg finishes the file");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    #[test]
    fn d_with_no_clip_leads_to_the_decoy_tab_and_the_menu_bar_item_does_the_same() {
        let ctx = egui::Context::default();
        let mut app = App::with(&ctx, crate::settings::Settings::default(), None);
        app.decoy.store = crate::decoy::store::Store::open(std::env::temp_dir().join(format!("kaleido-run-d-{}", std::process::id())));
        app.page = Page::Main;
        with_input(pressing(egui::Key::D), |ctx| app.hotkeys(ctx));
        assert_eq!(app.tab, Tab::Decoy);
        assert!(app.messages.texts().iter().any(|t| t.contains("Record a Decoy clip first")));
        app.tab = Tab::Filters;
        let _turn = menu_bar::test_turn();
        menu_bar::request(menu_bar::DECOY);
        app.logic_tick(&ctx);
        assert_eq!(app.tab, Tab::Decoy, "the item asks for the same as the key");
    }

    #[test]
    fn the_side_grows_with_the_window_within_reason() {
        assert_eq!(side_width(100.0), 300.0);
        assert_eq!(side_width(10000.0), 520.0);
        let middle = side_width(1200.0);
        assert!(middle > 300.0 && middle < 520.0);
    }

    #[test]
    fn the_whole_main_page_draws() {
        let mut window = crate::app::test_window(|ui, app| app.main_page(ui));
        window.state_mut().page = Page::Main;
        window.step();
        window.step();
        // The three tabs of the central panel are all drawn one after another.
        for tab in [Tab::Filters, Tab::Background, Tab::Face, Tab::Decoy] {
            window.state_mut().tab = tab;
            window.step();
        }
    }

    #[test]
    fn a_favorite_from_the_menu_is_fired_and_one_that_does_not_exist_is_ignored() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.page = Page::Main;
        let ctx = egui::Context::default();
        let _turn = menu_bar::test_turn();
        let said = app.messages.texts().len();
        menu_bar::request(menu_bar::FX + u8::try_from(crate::burst::BURSTS.len()).unwrap_or(u8::MAX));
        app.menu_bar_window(&ctx);
        assert_eq!(app.messages.texts().len(), said, "no such effect, nothing said");
        menu_bar::request(menu_bar::FX);
        app.menu_bar_window(&ctx);
        // With no graphics card here the effect says so; with one it runs.
        assert!(app.gpu.is_some() || app.messages.texts().iter().any(|t| t.starts_with("Effects need")), "{:?}", app.messages.texts());
    }

    #[test]
    fn hiding_the_window_gives_up_typing_a_shortcut() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.settings.menu_bar_only = true;
        app.recording_shortcut = true;
        let ctx = egui::Context::default();
        let _turn = menu_bar::test_turn();
        let mut raw = egui::RawInput::default();
        raw.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        ctx.run_ui(raw, |ui| app.menu_bar_window(ui.ctx())).textures_delta.clear();
        assert!(!app.recording_shortcut);
    }

    #[test]
    fn keys_are_not_commands_while_a_shortcut_is_typed_on_the_preferences() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.page = Page::Settings;
        app.recording_shortcut = true;
        with_input(pressing(egui::Key::D), |ctx| app.hotkeys(ctx));
        assert!(app.recording_shortcut && app.page == Page::Settings && !app.decoy_playing());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_saved_shortcut_that_cannot_be_used_is_said_once_at_the_start() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.settings.menu_shortcut = "KeyK".into();
        app.show_menu_bar(&egui::Context::default());
        assert!(app.messages.texts().iter().any(|t| t.starts_with("Can't use K to open the menu")), "{:?}", app.messages.texts());
    }

    #[test]
    fn the_saved_shortcut_is_not_live_while_a_new_one_is_typed() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.settings.menu_shortcut = "control+alt+KeyJ".into();
        assert_eq!(app.live_shortcut(), "control+alt+KeyJ");
        app.recording_shortcut = true;
        assert_eq!(app.live_shortcut(), "", "the keys must reach Settings, not open the menu");
    }

    #[test]
    fn resetting_gives_up_typing_a_shortcut() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.recording_shortcut = true;
        app.reset(&egui::Context::default());
        assert!(!app.recording_shortcut);
    }

    #[test]
    fn typing_a_shortcut_is_given_up_on_leaving_and_esc_only_cancels_it() {
        let mut window = crate::app::test_window(|ui, app| app.drawn(ui));
        window.state_mut().page = Page::Settings;
        window.state_mut().recording_shortcut = true;
        window.step();
        window.key_press(egui::Key::Escape);
        window.step();
        window.step();
        assert!(window.state().page == Page::Settings, "Esc cancels the typing, not the page");
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.page = Page::Main;
        app.recording_shortcut = true;
        app.hotkeys(&egui::Context::default());
        assert!(!app.recording_shortcut);
    }

    #[test]
    fn the_menu_sends_nothing_from_under_the_welcome_page() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.page = Page::Onboarding;
        let ctx = egui::Context::default();
        let _turn = menu_bar::test_turn();
        menu_bar::request(menu_bar::DECOY);
        app.menu_bar_window(&ctx);
        assert!(app.page == Page::Onboarding && app.tab != crate::app::Tab::Decoy);
    }

    #[test]
    fn startup_waits_for_the_welcome_page_before_the_camera() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.page = Page::Onboarding;
        app.settings.auto_start_camera = true;
        let ctx = egui::Context::default();
        app.frames = CAPTURE_AT_FRAME;
        let before = app.cam.is_some();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            app.startup(ui.ctx());
        }).textures_delta.clear();
        assert_eq!(app.cam.is_some(), before, "on the welcome page the camera is not started yet");
    }
}

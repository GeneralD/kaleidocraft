//! The window: its state and what the buttons do. Drawing is in the modules below.

mod ask;
mod background_tab;
mod brand;
mod capture;
mod cards;
mod controls;
mod face_tab;
mod gallery;
mod look_thumbs;
mod pages;
mod run;
mod shot;
mod stand_in;
mod side;
mod thumbs;

use crate::settings::Settings;
use crate::{camera, effects, filters, gpu, recorder, theme, vcam};
use eframe::egui;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Filters,
    Background,
    Face,
}

#[derive(PartialEq)]
enum Page {
    Onboarding,
    Main,
    Settings,
}

/// A short message over the bottom of the window, sometimes with one thing to do about it.
pub(crate) struct Toast {
    text: String,
    action: Option<Action>,
    /// An error: it stays until it is closed.
    sticky: bool,
}

#[derive(Clone)]
pub(crate) enum Action {
    /// Show this file in the file manager.
    Show(PathBuf),
    /// Put this command on the clipboard.
    Copy(&'static str),
    /// Put these face settings back.
    Wear(effects::Effects),
}

impl Toast {
    fn info(text: impl Into<String>) -> Toast {
        Toast { text: text.into(), action: None, sticky: false }
    }

    fn error(text: impl Into<String>) -> Toast {
        Toast { text: text.into(), action: None, sticky: true }
    }

    fn with(self, action: Action) -> Toast {
        Toast { action: Some(action), ..self }
    }
}

pub struct App {
    logo: egui::TextureHandle,
    settings: Settings,
    page: Page,
    tab: Tab,
    /// Category chosen on the Filters tab ("recent" for those used lately); `None` shows all.
    category: Option<&'static str>,
    search_text: String,
    /// The order "Recent" was opened with, while it is on screen.
    recent_shown: Option<Vec<String>>,
    /// What a tab lists has just changed: show it from the top.
    to_top: bool,
    /// The part of the Face tab on screen.
    face_section: face_tab::FaceSection,
    /// Messages from worker threads.
    tx: Sender<Toast>,
    rx: Receiver<Toast>,
    toast: Option<(Toast, Instant)>,
    // camera
    cam_tx: Sender<camera::CamMsg>,
    cam_rx: Receiver<camera::CamMsg>,
    cam: Option<camera::CameraHandle>,
    cam_status: String,
    /// The status is bad news: a running camera that sends no pictures.
    cam_trouble: bool,
    cam_denied: bool,
    /// Why the camera did not start, until it is tried again.
    cam_error: Option<String>,
    /// When the last photo was taken, for the flash over the preview.
    flash_at: Option<Instant>,
    cam_tex: Option<egui::TextureHandle>,
    cam_shared: Arc<camera::Shared>,
    camera_names: Vec<String>,
    // filters
    filters: Vec<Arc<filters::Filter>>,
    filter_idx: usize,
    /// Card pictures by index into `filters`, with when they were drawn.
    thumbs: HashMap<usize, (thumbs::Thumb, Instant)>,
    /// Cards on screen in this frame.
    wanted: Vec<usize>,
    gpu: Option<gpu::Gpu>,
    gpu_error: Option<String>,
    /// Name typed for the next saved look.
    look_name: String,
    /// The faces on the look cards.
    look_thumbs: look_thumbs::LookThumbs,
    /// Kind of scene chosen on the Background tab; `None` shows all.
    scene_kind: Option<&'static str>,
    /// The sample portrait with the chosen effects, shown while no camera runs.
    stand_in: Option<camera::Frame>,
    stand_in_at: Option<Instant>,
    /// Small pictures of the backgrounds, by name.
    background_thumbs: HashMap<String, Option<egui::TextureHandle>>,
    /// The saved look whose delete cross was clicked once.
    delete_asked: Option<usize>,
    /// When that was: the question goes away again after a few seconds.
    delete_asked_at: Instant,
    /// The question on screen, if any.
    asking: Option<ask::Ask>,
    /// Settings changed; they are written when the mouse button is up.
    unsaved: bool,
    // picture
    studio: effects::Studio,
    effects_error: Option<String>,
    /// Newest finished full-size picture (photos are taken from it).
    full: Option<camera::Frame>,
    /// A small copy of the newest picture BEFORE the filter, which the cards are drawn from.
    card_source: Option<(usize, usize, Vec<u8>, Instant)>,
    recorder: Option<recorder::Recorder>,
    /// Feeds the picture to the virtual camera other apps can pick.
    vcam: Option<vcam::VirtualCamera>,
    /// The newest picture has not been put on the screen yet.
    preview_dirty: bool,
    started: Instant,
    frames: u32,
    /// Set when the app was asked for a screenshot.
    shot: Option<shot::Shot>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<String>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        let logo = brand::logo(&cc.egui_ctx);
        let settings = Settings::load();
        theme::apply(&cc.egui_ctx, &settings.theme);
        let list = filters::load_all();
        let show_onboarding = settings.show_onboarding && screenshot.is_none();
        let (tx, rx) = channel();
        let (cam_tx, cam_rx) = channel();
        let mut app = App {
            logo,
            settings,
            page: if show_onboarding { Page::Onboarding } else { Page::Main },
            tab: Tab::Filters,
            category: None,
            search_text: String::new(),
            recent_shown: None,
            to_top: false,
            face_section: Default::default(),
            tx,
            rx,
            toast: None,
            cam_tx,
            cam_rx,
            cam: None,
            cam_status: "Camera not started".into(),
            cam_denied: false,
            cam_error: None,
            cam_trouble: false,
            flash_at: None,
            cam_tex: None,
            cam_shared: Arc::new(camera::Shared::new()),
            camera_names: vec![],
            filters: list.into_iter().map(Arc::new).collect(),
            filter_idx: 0,
            thumbs: HashMap::new(),
            wanted: vec![],
            gpu: None,
            gpu_error: None,
            look_name: String::new(),
            background_thumbs: HashMap::new(),
            scene_kind: None,
            look_thumbs: Default::default(),
            stand_in: None,
            stand_in_at: None,
            delete_asked: None,
            delete_asked_at: Instant::now(),
            asking: None,
            unsaved: false,
            studio: effects::Studio::default(),
            effects_error: None,
            full: None,
            card_source: None,
            recorder: None,
            vcam: None,
            preview_dirty: false,
            started: Instant::now(),
            frames: 0,
            shot: None,
        };
        if let Some(path) = screenshot {
            app.prepare_shot(path);
        }
        app
    }

    fn show(&mut self, toast: Toast) {
        self.toast = Some((toast, Instant::now()));
    }

    fn say(&mut self, text: impl Into<String>) {
        self.show(Toast::info(text));
    }

    fn say_error(&mut self, text: impl Into<String>) {
        self.show(Toast::error(text));
    }

    fn save_settings(&self) {
        if self.shot.is_none() {
            self.settings.save();
        }
    }

    /// Show a folder in the file manager, creating it first.
    fn reveal(&mut self, folder: &Path) {
        if let Err(e) = std::fs::create_dir_all(folder).and_then(|()| open::that(folder)) {
            self.say_error(format!("Can't open {}: {e}", folder.display()));
        }
    }

    /// Point at a file in the file manager.
    fn show_file(&mut self, file: &Path) {
        let shown = if cfg!(target_os = "macos") { std::process::Command::new("/usr/bin/open").arg("-R").arg(file).status().map(|_| ()) } else { open::that(file.parent().unwrap_or(file)) };
        if let Err(e) = shown {
            self.say_error(format!("Can't show {}: {e}", file.display()));
        }
    }

    fn select_filter(&mut self, i: usize) {
        let Some(f) = self.filters.get(i) else { return };
        if let Some(why) = &f.unsupported {
            let msg = format!("\"{}\" cannot run yet: {why}", f.name);
            self.say_error(msg);
            return;
        }
        self.filter_idx = i;
        if i != 0 {
            let id = f.id.clone();
            self.settings.recent_filters.retain(|x| *x != id);
            self.settings.recent_filters.insert(0, id);
            self.settings.recent_filters.truncate(30);
            self.save_settings();
        }
    }

    fn is_favorite(&self, id: &str) -> bool {
        self.settings.favorite_filters.iter().any(|x| x == id)
    }

    fn toggle_favorite(&mut self, id: &str) {
        if id == "none" {
            return;
        }
        if self.is_favorite(id) {
            self.settings.favorite_filters.retain(|x| x != id);
            self.settings.hotkeys.retain(|(x, _)| x != id);
        } else {
            self.settings.favorite_filters.insert(0, id.to_string());
        }
        self.save_settings();
    }

    fn hotkey_of(&self, id: &str) -> Option<u8> {
        self.settings.hotkeys.iter().find(|(l, _)| l == id).map(|(_, k)| *k)
    }

    fn set_hotkey(&mut self, id: &str, key: Option<u8>) {
        let from = moved_hotkey(&mut self.settings.hotkeys, id, key);
        if let (Some(from), Some(k)) = (from, key) {
            let name = self.filters.iter().find(|f| f.id == from).map_or(from.clone(), |f| f.name.clone());
            self.say(format!("Cmd/Ctrl + {k} moved from {name}"));
        }
        self.save_settings();
    }

    fn reset(&mut self) {
        Settings::erase_saved();
        self.stop_camera();
        self.vcam = None;
        self.settings = Settings::default();
        self.tab = Tab::Filters;
        self.category = None;
        self.filter_idx = 0;
        self.say("App state was reset");
    }
}

/// Give `id` the digit `key` (or none); returns the id of the filter the digit was taken from.
fn moved_hotkey(hotkeys: &mut Vec<(String, u8)>, id: &str, key: Option<u8>) -> Option<String> {
    let from = hotkeys.iter().find(|(l, k)| l != id && Some(*k) == key).map(|(l, _)| l.clone());
    hotkeys.retain(|(l, k)| l != id && Some(*k) != key);
    hotkeys.extend(key.map(|k| (id.to_string(), k)));
    from
}

#[cfg(test)]
mod tests {
    use super::moved_hotkey;

    #[test]
    fn taking_a_digit_from_another_filter_says_which() {
        let mut keys = vec![("vhs".to_string(), 3), ("mono".to_string(), 1)];
        assert_eq!(moved_hotkey(&mut keys, "sepia", Some(3)).as_deref(), Some("vhs"));
        assert_eq!(keys, [("mono".to_string(), 1), ("sepia".to_string(), 3)]);
        // Choosing the digit it already has, or none, takes nothing from anybody.
        assert_eq!(moved_hotkey(&mut keys, "sepia", Some(3)), None);
        assert_eq!(moved_hotkey(&mut keys, "sepia", None), None);
        assert_eq!(keys, [("mono".to_string(), 1)]);
    }
}

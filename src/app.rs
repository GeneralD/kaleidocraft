//! The window: its state and what the buttons do. Drawing is in the modules below.

mod ask;
mod background_tab;
mod brand;
mod capture;
mod captions_settings;
mod telop_speakers;
mod telop_tab;
mod cards;
mod controls;
mod culling;
mod decoy;
mod decoy_demo;
mod decoy_tab;
mod delete;
mod face_tab;
mod fx;
mod gallery;
mod look_thumbs;
mod online_tab;
mod pages;
mod run;
mod shortcut_row;
mod shot;
mod stand_in;
mod side;
mod thumbs;
mod toasts;

use crate::settings::Settings;
use crate::{camera, effects, filters, gpu, recorder, theme, vcam};
use eframe::egui;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;
use toasts::{Action, Messages, Toast};

#[derive(Clone, Copy, PartialEq, Hash, Debug)]
enum Tab {
    Filters,
    Background,
    Face,
    Decoy,
    Fx,
    Telop,
}

#[derive(PartialEq, Debug)]
enum Page {
    Onboarding,
    Main,
    Settings,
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
    /// What this tab lists has just changed: show it from the top.
    to_top: Option<Tab>,
    /// The part of the Face tab on screen.
    face_section: face_tab::FaceSection,
    /// Messages from worker threads.
    tx: Sender<Toast>,
    rx: Receiver<Toast>,
    messages: Messages,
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
    /// Card pictures by index into `filters`, with when they were drawn and whether from a copy
    /// that showed the face and background in full.
    thumbs: HashMap<usize, (thumbs::Thumb, Instant, bool)>,
    /// Cards on screen in this frame.
    wanted: Vec<usize>,
    /// Those of them whose picture may move.
    moving: Vec<usize>,
    gpu: Option<gpu::Gpu>,
    gpu_error: Option<String>,
    /// Name typed for the next saved look.
    look_name: String,
    /// The faces on the look cards.
    look_thumbs: look_thumbs::LookThumbs,
    /// Kind of scene chosen on the Background tab; `None` shows all.
    scene_kind: Option<&'static str>,
    /// What was looked for on the net, under that tab's "Online" chip.
    online: online_tab::Online,
    /// The sample portrait with the chosen effects, shown while no camera runs.
    stand_in: Option<camera::Frame>,
    stand_in_at: Option<Instant>,
    /// Small pictures of the backgrounds, by name.
    background_thumbs: HashMap<String, Option<egui::TextureHandle>>,
    /// What a delete cross was clicked once for.
    delete_asked: Option<delete::Doomed>,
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
    /// The picture in `full` as it was before the words went on, kept while words are on it: the
    /// Decoy card, a camera that stalled and the end of an effect start from it.
    captionless: Option<camera::Frame>,
    /// A small copy of a new picture BEFORE the filter, which the filter cards are drawn from.
    card_source: thumbs::CardSource,
    recorder: Option<recorder::Recorder>,
    /// Clips of the person to send in place of the camera, and the one being recorded or played.
    decoy: decoy::Decoy,
    /// Feeds the picture to the virtual camera other apps can pick.
    vcam: Option<vcam::VirtualCamera>,
    fx: fx::Fx,
    /// What is said, shown over the picture.
    captions: crate::captions::Captions,
    /// What the menu-bar item was last told about the captions: whether they exist, whether they are on.
    captions_told: Option<(bool, bool)>,
    /// The failure of the captions that was last said, so that it is said once.
    captions_failure: Option<String>,
    /// The Telop tab's cards: 0 is the plain picture of the "off" card, 1 and up are the looks in order.
    telop_thumbs: HashMap<usize, egui::TextureHandle>,
    /// The width and side the cards' pictures were drawn for, and the cards still to be drawn again for a change of them.
    telop_thumbs_layout: Option<(u8, crate::captions::Align)>,
    telop_redo: Vec<usize>,
    /// Whose look the Telop tab chooses while both the person and the others are listened to.
    telop_for: crate::captions::Speaker,
    menu_favorites_told: Option<Vec<crate::menu_bar::Favorite>>,
    /// Settings waits for the keys of a new menu shortcut.
    recording_shortcut: bool,
    /// The newest picture has not been put on the screen yet.
    preview_dirty: bool,
    started: Instant,
    frames: u32,
    /// Set when the app was asked for a screenshot.
    shot: Option<shot::Shot>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<String>) -> Self {
        App::with(&cc.egui_ctx, Settings::load(), screenshot)
    }

    /// The window with `settings`, drawn in `ctx`.
    fn with(ctx: &egui::Context, settings: Settings, screenshot: Option<String>) -> Self {
        theme::install_fonts(ctx);
        let logo = brand::logo(ctx);
        theme::apply(ctx, &settings.theme);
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
            to_top: None,
            face_section: Default::default(),
            tx,
            rx,
            messages: Messages::default(),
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
            moving: vec![],
            gpu: None,
            gpu_error: None,
            look_name: String::new(),
            background_thumbs: HashMap::new(),
            scene_kind: None,
            online: Default::default(),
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
            captionless: None,
            card_source: Default::default(),
            recorder: None,
            decoy: decoy::Decoy::open(screenshot.is_some()),
            vcam: None,
            fx: Default::default(),
            captions: crate::captions::Captions::system(),
            captions_told: None,
            captions_failure: None,
            telop_thumbs: HashMap::new(),
            telop_thumbs_layout: None,
            telop_redo: vec![],
            telop_for: crate::captions::Speaker::Me,
            menu_favorites_told: None,
            recording_shortcut: false,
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
        self.messages.push(toast);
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
        if let Err(e) = std::fs::create_dir_all(folder).and_then(|()| open_in_os(folder)) {
            self.say_error(format!("Can't open {}: {e}", folder.display()));
        }
    }

    /// Point at a file in the file manager.
    fn show_file(&mut self, file: &Path) {
        if let Err(e) = reveal_in_os(file) {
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

    fn reset(&mut self, ctx: &egui::Context) {
        Settings::erase_saved();
        self.stop_camera();
        self.settings = Settings::default();
        // What is applied once and then stays has to be applied again.
        theme::apply(ctx, &self.settings.theme);
        // The shortcut of the defaults is taken again, whatever was being typed.
        self.recording_shortcut = false;
        self.apply_menu_bar_mode(ctx);
        self.tab = Tab::Filters;
        self.category = None;
        self.filter_idx = 0;
        self.telop_for = crate::captions::Speaker::Me;
        self.say("App state was reset");
    }
}

/// The window in a test harness, drawn by `draw`.
#[cfg(test)]
fn test_window(draw: impl FnMut(&mut egui::Ui, &mut App) + 'static) -> egui_kittest::Harness<'static, App> {
    let app = App::with(&egui::Context::default(), Settings::default(), None);
    egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 1400.0)).with_context_setup(theme::install_fonts).build_ui_state(draw, app)
}

/// `open` ends with a failure when it cannot show the file (one moved away, say): that is said too.
fn succeeded(status: std::process::ExitStatus) -> std::io::Result<()> {
    status.success().then_some(()).ok_or_else(|| std::io::Error::other(format!("the file manager gave up ({status})")))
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
    use super::{moved_hotkey, succeeded, test_window};

    #[cfg(unix)]
    #[test]
    fn a_command_that_ends_badly_is_an_error() -> Result<(), Box<dyn std::error::Error>> {
        use std::os::unix::process::ExitStatusExt;
        use std::process::ExitStatus;
        // The exit code sits in the second byte of the wait status.
        assert!(succeeded(ExitStatus::from_raw(0)).is_ok());
        assert!(succeeded(ExitStatus::from_raw(1 << 8)).is_err());
        Ok(())
    }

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

    #[test]
    fn showing_a_file_or_a_folder_never_bothers_the_file_manager_in_a_test() {
        let mut app = test_window(|_, _| {}).into_state();
        // Both calls answer quietly: in a test open_in_os is a no-op, but the paths are exercised.
        app.show_file(std::path::Path::new("/tmp/probe.txt"));
        app.reveal(std::path::Path::new("/tmp"));
        assert!(app.messages.texts().is_empty(), "nothing to complain about: {:?}", app.messages.texts());
    }
}

/// Open with the system opener. The tests only pretend, or every run would cover the screen
/// with file-manager windows and browser tabs.
/// On a mac the file itself is pointed at; anywhere else its folder is good enough.
/// The tests never bother the file manager at all, so only their side is ever built.
#[cfg(all(target_os = "macos", not(test)))]
fn reveal_in_os(file: &Path) -> std::io::Result<()> {
    std::process::Command::new("/usr/bin/open").arg("-R").arg(file).status().and_then(succeeded)
}

#[cfg(any(not(target_os = "macos"), test))]
fn reveal_in_os(file: &Path) -> std::io::Result<()> {
    open_in_os(file.parent().unwrap_or(file))
}

#[cfg(test)]
pub(super) fn open_in_os<T: AsRef<std::ffi::OsStr> + ?Sized>(_: &T) -> std::io::Result<()> {
    Ok(())
}

#[cfg(not(test))]
pub(super) fn open_in_os<T: AsRef<std::ffi::OsStr> + ?Sized>(target: &T) -> std::io::Result<()> {
    open::that(target)
}

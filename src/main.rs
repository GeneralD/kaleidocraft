mod app;
mod invoke;
mod bundle;
mod burst;
mod camera;
mod captions;
mod decoy;
mod effects;
mod filters;
mod flash;
mod gpu;
mod icons;
mod menu_bar;
mod online;
mod mailbox;
mod recorder;
mod settings;
mod theme;
mod vcam;
mod vision;

use eframe::egui;
use invoke::{invocation, Invocation, window_size};
use settings::Settings;

/// Picture of the window and the Dock entry.
fn app_icon() -> egui::IconData {
    image::load_from_memory(include_bytes!("../assets/icon/icon.png"))
        .map(|i| {
            let i = i.to_rgba8();
            egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }
        })
        .unwrap_or_default()
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let Invocation { reset, screenshot } = invocation(&args);
    if reset {
        Settings::erase_saved();
    }
    if screenshot.is_none() && bundle::relaunch_as_bundle(&args) {
        return Ok(()); // the app bundle ran and has now quit
    }
    let size = window_size(std::env::var("KALEIDOCRAFT_WINDOW").ok().as_deref());
    let mut viewport = egui::ViewportBuilder::default().with_title("KaleidoCraft").with_icon(app_icon()).with_inner_size(size).with_min_inner_size([760.0, 520.0]);
    if cfg!(target_os = "macos") {
        // The app bar runs under the title bar, so the two read as one piece.
        viewport = viewport.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false);
    }
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    // Menu-bar mode is decided before the window exists: no Dock icon and no window flash at launch.
    let menu_bar_only = settings::Settings::load().menu_bar_only;
    viewport = viewport.with_visible(!menu_bar_only);
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Glow, event_loop_builder: menu_bar_only.then(menu_bar::event_loop_hook), ..Default::default() };
    eframe::run_native("KaleidoCraft", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, screenshot)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_decodes() {
        let icon = app_icon();
        assert!(icon.width > 0 && icon.height > 0);
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    }
}

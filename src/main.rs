mod app;
mod bundle;
mod camera;
mod effects;
mod filters;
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
    if args.iter().any(|a| a == "--reset") {
        Settings::erase_saved();
    }
    let screenshot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1).cloned());
    if screenshot.is_none() && bundle::relaunch_as_bundle(&args) {
        return Ok(()); // the app bundle ran and has now quit
    }
    // KALEIDOCRAFT_WINDOW=1000x1500 opens a taller window (handy for screenshots of long lists).
    let size = std::env::var("KALEIDOCRAFT_WINDOW")
        .ok()
        .and_then(|v| v.split_once('x').and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?])))
        .unwrap_or([1000.0, 660.0]);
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

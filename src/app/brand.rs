//! The name and the mark of the app.

use crate::theme::{display, pal};
use eframe::egui::{self, FontId, TextFormat, epaint::text::VariationCoords, text::LayoutJob};

/// The mark is drawn at this many points; it is stored at twice as many pixels and more.
pub(super) const LOGO_SIZE: f32 = 26.0;
const LOGO_PIXELS: u32 = 96;

/// "KaleidoCraft" as one heavy word, its second half in the accent colour.
pub(super) fn wordmark(size: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (part, color) in [("Kaleido", pal().text), ("Craft", pal().accent)] {
        let format = TextFormat { font_id: FontId::new(size, display()), color, coords: VariationCoords::new([("wght", 700.0)]), ..Default::default() };
        job.append(part, 0.0, format);
    }
    job
}

/// The chameleon of the app icon, cut to its rounded tile. Empty if the picture cannot be read.
pub(super) fn logo(ctx: &egui::Context) -> egui::TextureHandle {
    let image = image::load_from_memory(include_bytes!("../../assets/icon/icon.png"))
        .map(|icon| {
            // The icon has the margins of a macOS tile: 100 and 824 of 1024.
            let (margin, side) = (icon.width() * 100 / 1024, icon.width() * 824 / 1024);
            let tile = icon.crop_imm(margin, margin, side, side).resize_exact(LOGO_PIXELS, LOGO_PIXELS, image::imageops::FilterType::Lanczos3).to_rgba8();
            egui::ColorImage::from_rgba_unmultiplied([LOGO_PIXELS as usize; 2], &tile)
        })
        .unwrap_or_default();
    ctx.load_texture("logo", image, egui::TextureOptions::LINEAR)
}

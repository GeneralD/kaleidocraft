//! The one icon set of the app (Phosphor).
//!
//! It is drawn with font families of its own: the text font has letters at some of the same code
//! points, and the icon font has blank a–z, so neither can stand in for the other. Use
//! [`regular`] or [`filled`] for an icon, never a constant inside ordinary text.

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontSelection, RichText, text::LayoutJob};
use egui_phosphor::Variant;
pub use egui_phosphor::regular::*;
use std::sync::Arc;

const REGULAR: &str = "icons";
const FILLED: &str = "icons-fill";

pub fn family() -> FontFamily {
    FontFamily::Name(REGULAR.into())
}

/// The solid form of the same icons.
pub fn filled_family() -> FontFamily {
    FontFamily::Name(FILLED.into())
}

/// An icon in outline; it takes the colour of the widget it sits in unless one is given.
pub fn regular(icon: &str) -> RichText {
    RichText::new(icon).family(family())
}

pub fn filled(icon: &str) -> RichText {
    RichText::new(icon).family(filled_family())
}

/// An icon followed by words, for a place that takes one piece of text.
pub fn titled(ui: &egui::Ui, icon: RichText, title: RichText) -> LayoutJob {
    let mut job = LayoutJob::default();
    icon.append_to(&mut job, ui.style(), FontSelection::Default, egui::Align::Center);
    title.append_to(&mut job, ui.style(), FontSelection::Default, egui::Align::Center);
    if let Some(words) = job.sections.last_mut() {
        words.leading_space = 6.0;
    }
    job
}

/// Add the two icon families. Call after the text fonts are set up.
pub fn install(fonts: &mut FontDefinitions) {
    let text = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (name, variant) in [(REGULAR, Variant::Regular), (FILLED, Variant::Fill)] {
        // Phosphor sits a little high on the text line.
        let data = FontData::from_static(variant.font_bytes()).tweak(egui::FontTweak { y_offset_factor: 0.1, ..Default::default() });
        fonts.font_data.insert(name.to_string(), Arc::new(data));
        let list = std::iter::once(name.to_string()).chain(text.iter().cloned()).collect();
        fonts.families.insert(FontFamily::Name(name.into()), list);
    }
}

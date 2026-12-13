//! Colours, fonts and widget looks for the dark and the light theme.
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, RichText, Stroke, TextStyle, Vec2, Visuals};
use std::cell::Cell;
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Pal {
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub line: Color32,
    /// Edges and rails of controls: 3:1 against the panel, so they can be found.
    pub control: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent2: Color32,
    pub on_accent: Color32,
    pub good: Color32,
    pub bad: Color32,
    pub preview_bg: Color32,
}

fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub fn dark_pal() -> Pal {
    Pal {
        dark: true,
        bg: c(0x0A, 0x0C, 0x11),
        panel: c(0x0F, 0x12, 0x18),
        card: c(0x15, 0x19, 0x22),
        card_hover: c(0x1C, 0x22, 0x30),
        line: c(0x25, 0x2C, 0x3B),
        control: c(0x5F, 0x6A, 0x85),
        text: c(0xE8, 0xEC, 0xF5),
        muted: c(0x8B, 0x95, 0xAA),
        accent: c(0x22, 0xD3, 0xEE),
        accent2: c(0x8B, 0x5C, 0xF6),
        on_accent: c(0x04, 0x14, 0x1A),
        good: c(0x34, 0xD3, 0x99),
        bad: c(0xF8, 0x71, 0x71),
        preview_bg: c(0x05, 0x06, 0x09),
    }
}

pub fn light_pal() -> Pal {
    Pal {
        dark: false,
        bg: c(0xF3, 0xF5, 0xF9),
        panel: c(0xFF, 0xFF, 0xFF),
        card: c(0xFF, 0xFF, 0xFF),
        card_hover: c(0xEC, 0xF1, 0xF8),
        line: c(0xDF, 0xE4, 0xEE),
        control: c(0x7F, 0x8A, 0x9E),
        text: c(0x10, 0x15, 0x21),
        muted: c(0x5A, 0x64, 0x78),
        accent: c(0x0E, 0x74, 0x90),
        accent2: c(0x7C, 0x3A, 0xED),
        on_accent: c(0xFF, 0xFF, 0xFF),
        good: c(0x04, 0x78, 0x57),
        bad: c(0xDC, 0x26, 0x26),
        preview_bg: c(0x14, 0x17, 0x1E),
    }
}

thread_local! {
    static PAL: Cell<Pal> = Cell::new(dark_pal());
}

pub fn pal() -> Pal {
    PAL.with(|p| p.get())
}

/// Font family for headings and the logo.
pub fn display() -> FontFamily {
    FontFamily::Name("display".into())
}

/// Font family for the handwritten names on the cards.
pub fn hand() -> FontFamily {
    FontFamily::Name("hand".into())
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.to_string(), Arc::new(FontData::from_static(bytes)));
    };
    add("Inter", include_bytes!("../assets/fonts/Inter.ttf"));
    add("MPLUS1p", include_bytes!("../assets/fonts/MPLUS1p-Regular.ttf"));
    add("Orbitron", include_bytes!("../assets/fonts/Orbitron.ttf"));
    add("Kalam", include_bytes!("../assets/fonts/Kalam-Regular.ttf"));
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        let list = fonts.families.entry(fam).or_default();
        list.insert(0, "MPLUS1p".into());
        list.insert(0, "Inter".into());
    }
    let defaults = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut display_list: Vec<String> = vec!["Orbitron".into()];
    display_list.extend(defaults.clone());
    fonts.families.insert(display(), display_list);
    let mut hand_list: Vec<String> = vec!["Kalam".into()];
    hand_list.extend(defaults);
    fonts.families.insert(hand(), hand_list);
    crate::icons::install(&mut fonts);
    ctx.set_fonts(fonts);
}

/// The weight of a choice that is in force and of the main action.
pub fn semibold(text: RichText) -> RichText {
    text.variation("wght", 600.0)
}

/// The one shadow: under the sheets of paper, menus and messages.
pub fn shadow() -> egui::Shadow {
    egui::Shadow { offset: [0, 3], blur: 10, spread: 0, color: Color32::from_black_alpha(if pal().dark { 120 } else { 40 }) }
}

/// Four text sizes, space in steps of four, and buttons tall enough to hit.
fn measures(style: &mut egui::Style) {
    style.text_styles = [
        (TextStyle::Small, FontId::proportional(12.0)),
        (TextStyle::Body, FontId::proportional(14.0)),
        (TextStyle::Button, FontId::proportional(14.0)),
        (TextStyle::Heading, FontId::proportional(20.0)),
        (TextStyle::Monospace, FontId::monospace(12.0)),
    ]
    .into();
    style.spacing.item_spacing = Vec2::new(8.0, 4.0);
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.slider_width = 200.0;
    // No grey wash over the last row of a list.
    style.spacing.scroll.fade.strength = 0.0;
}

/// Draw text fields and tick boxes with an edge that can be found (see `Pal::control`).
pub fn field<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.0, pal().control);
        add(ui)
    })
    .inner
}

/// Draw sliders with a rail that can be found.
pub fn rail<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        let visuals = ui.visuals_mut();
        visuals.widgets.inactive.bg_fill = pal().control;
        // The part up to the value is painted in the accent colour.
        visuals.slider_trailing_fill = true;
        visuals.selection.bg_fill = pal().accent;
        add(ui)
    })
    .inner
}

/// Pick the palette and restyle every widget. `mode` is "dark", "light" or "system".
pub fn apply(ctx: &egui::Context, mode: &str) {
    let dark = match mode {
        "light" => false,
        "system" => ctx.system_theme().map(|t| t == egui::Theme::Dark).unwrap_or(true),
        _ => true,
    };
    let p = if dark { dark_pal() } else { light_pal() };
    PAL.with(|cell| cell.set(p));

    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.extreme_bg_color = if dark { p.bg } else { Color32::WHITE };
    v.faint_bg_color = p.card;
    v.hyperlink_color = p.accent;
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.window_stroke = Stroke::new(1.0, p.line);
    let r = CornerRadius::same(10);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.noninteractive.corner_radius = r;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = r;
        w.fg_stroke = Stroke::new(1.0, p.text);
    }
    v.widgets.inactive.bg_fill = p.card;
    v.widgets.inactive.weak_bg_fill = p.card;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.line);
    v.widgets.hovered.bg_fill = p.card_hover;
    v.widgets.hovered.weak_bg_fill = p.card_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent.gamma_multiply(0.7));
    v.widgets.active.bg_fill = p.accent.gamma_multiply(0.3);
    v.widgets.active.weak_bg_fill = p.accent.gamma_multiply(0.3);
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.open.bg_fill = p.card_hover;
    v.widgets.open.weak_bg_fill = p.card_hover;
    v.popup_shadow = shadow();
    v.window_shadow = shadow();
    ctx.all_styles_mut(measures);
    ctx.set_visuals(v);
}

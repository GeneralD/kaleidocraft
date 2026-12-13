//! Buttons shared by the pages: each shows hover, press and keyboard focus, and has a name a
//! screen reader can speak.

use crate::theme::pal;
use eframe::egui::{self, Color32, Response, Stroke};

/// The smallest a button made of one symbol gets, in points.
pub(super) const ICON_BUTTON: f32 = 28.0;

/// A ring just outside the widget that has the keyboard focus.
pub(super) fn focus_ring(ui: &egui::Ui, response: &Response, radius: f32) {
    if response.has_focus() {
        let ring = response.rect.expand(2.0);
        ui.painter().rect_stroke(ring, radius + 2.0, Stroke::new(2.0, pal().text), egui::StrokeKind::Outside);
    }
}

/// Add a button filled with `fill` and edged with `edge` that still lightens under the pointer
/// and darkens while pressed.
pub(super) fn filled(ui: &mut egui::Ui, fill: Color32, edge: Color32, radius: f32, button: egui::Button<'_>) -> Response {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        let towards = if pal().dark { Color32::WHITE } else { Color32::BLACK };
        widgets.inactive.weak_bg_fill = fill;
        widgets.hovered.weak_bg_fill = fill.lerp_to_gamma(towards, 0.12);
        widgets.active.weak_bg_fill = fill.lerp_to_gamma(towards, 0.24);
        widgets.inactive.bg_stroke = Stroke::new(1.0, edge);
        widgets.hovered.bg_stroke = Stroke::new(1.0, pal().accent);
        widgets.active.bg_stroke = Stroke::new(1.0, pal().accent);
        for state in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active] {
            state.expansion = 0.0;
        }
        let response = ui.add(button.corner_radius(radius));
        focus_ring(ui, &response, radius);
        response
    })
    .inner
}

/// The words a screen reader says for a button, in place of the icon drawn on it.
pub(super) fn named(response: Response, name: &str) -> Response {
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), name));
    response
}

/// A button showing only an icon; `name` is its tooltip and what a screen reader says.
pub(super) fn icon_button(ui: &mut egui::Ui, icon: egui::RichText, name: &str) -> Response {
    let button = egui::Button::new(icon.size(18.0)).min_size(egui::Vec2::splat(ICON_BUTTON));
    let response = ui.add(button);
    let response = named(response, name);
    focus_ring(ui, &response, 10.0);
    response.on_hover_text(name)
}

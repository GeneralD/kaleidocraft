//! Buttons shared by the pages: each shows hover, press and keyboard focus, and has a name a
//! screen reader can speak.

use crate::theme::pal;
use eframe::egui::{self, Color32, Response, Stroke};

/// The smallest a button made of one symbol gets, in points.
pub(super) const ICON_BUTTON: f32 = 28.0;

/// Scroll a control into view when the keyboard focus arrives on it: Tab also reaches the ones a
/// list has scrolled away. A scrolling list only takes requests made inside it, so a control above
/// or beside the list does not move it.
pub(super) fn follow_focus(response: &Response) {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
}

/// A ring just outside the widget that has the keyboard focus, which is also brought into view.
pub(super) fn focus_ring(ui: &egui::Ui, response: &Response, radius: f32) {
    follow_focus(response);
    if response.has_focus() {
        let ring = response.rect.expand(2.0);
        ui.painter().rect_stroke(ring, radius + 2.0, Stroke::new(2.0, pal().text), egui::StrokeKind::Outside);
    }
}

/// Add a button filled with `fill` and edged with `edge` that still lightens under the pointer
/// and darkens while pressed. It is added to `ui` itself, not to a child of it: a button in a
/// child cannot move to the next row of a wrapped layout.
pub(super) fn filled(ui: &mut egui::Ui, fill: Color32, edge: Color32, radius: f32, button: egui::Button<'_>) -> Response {
    let usual = ui.visuals().widgets.clone();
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
    ui.visuals_mut().widgets = usual;
    focus_ring(ui, &response, radius);
    response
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filled_buttons_in_a_wrapped_row_move_to_the_next_row() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 300.0));
        let mut rects = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
            ui.horizontal_wrapped(|ui| {
                let button = |i| egui::Button::new(format!("button {i}")).wrap_mode(egui::TextWrapMode::Extend);
                rects = (0..6).map(|i| filled(ui, Color32::BLACK, Color32::BLACK, 16.0, button(i)).rect).collect();
            });
        });
        // Nothing is on screen here, so the font textures are thrown away.
        output.textures_delta.clear();
        assert!(rects.iter().all(|r| r.right() <= screen.right()), "{rects:?}");
        assert!(rects.iter().any(|r| r.top() > rects[0].top()), "{rects:?}");
    }
}

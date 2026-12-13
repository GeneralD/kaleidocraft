//! Which cards a pass leaves out: those out of view, but never the one whose heart has the
//! keyboard focus. And following a card that its own heart has moved.

use super::cards::heart_id;
use eframe::egui;

/// Scrolls to the card at `rect` once, on the pass after its heart was pressed without the mouse,
/// to where the favorites moved it. Following it on every pass would hold the list still.
pub(super) fn follow(ui: &egui::Ui, rect: egui::Rect, card: egui::Id) {
    let pressed = ui.data_mut(|d| d.remove_temp::<u64>(card));
    if pressed.is_some_and(|pass| pass + 1 == ui.ctx().cumulative_pass_nr()) {
        ui.scroll_to_rect(rect, None);
    }
}

/// Whether the card at `rect` has to be drawn: it is in view, or its heart has the keyboard focus,
/// which egui takes from a control that is left out.
pub(super) fn drawn(ui: &egui::Ui, rect: egui::Rect, card: egui::Id) -> bool {
    follow(ui, rect, card);
    ui.is_rect_visible(rect) || ui.memory(|m| m.has_focus(heart_id(card)))
}

/// Whether the heart was pressed. A press from the keyboard, or by assistive technology, is also
/// noted so that the card is followed; a mouse click leaves the list where the pointer is.
pub(super) fn heart_pressed(ui: &egui::Ui, card: egui::Id, heart: &egui::Response) -> bool {
    if !heart.clicked() || heart.clicked_by(egui::PointerButton::Primary) {
        return heart.clicked();
    }
    let pass = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|d| d.insert_temp(card, pass));
    ui.ctx().request_repaint();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::cards::{Card, Picked, card, heart_button};
    use crate::theme;
    use eframe::egui::Vec2;

    /// Draws the card with id `id` and flips `liked` when its heart is pressed.
    type Draw = fn(&mut egui::Ui, egui::Id, &mut bool);

    /// As the filter list draws a card: left out when out of view.
    fn filter_card(ui: &mut egui::Ui, id: egui::Id, liked: &mut bool) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(100.0, 60.0), egui::Sense::hover());
        if drawn(ui, rect, id) && heart_pressed(ui, id, &heart_button(ui, id, rect.center(), *liked, false, "x")) {
            *liked = !*liked;
        }
    }

    /// As the background and face lists draw one.
    fn ready_made_card(ui: &mut egui::Ui, id: egui::Id, liked: &mut bool) {
        if matches!(card(ui, id, Card { name: "x", favorite: Some(*liked), ..Card::default() }), Some(Picked::Heart)) {
            *liked = !*liked;
        }
    }

    /// One pass of a list 100 points high, where the heart adds 300 points above its card as the
    /// first favorite does. Returns how far the list is scrolled.
    fn pass(ctx: &egui::Context, second: f64, draw: Draw, liked: &mut bool, events: Vec<egui::Event>) -> f32 {
        let id = egui::Id::unique("card");
        let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 300.0)));
        let mut scrolled = 0.0;
        let mut output = ctx.run_ui(egui::RawInput { events, screen_rect, time: Some(second), ..Default::default() }, |ui| {
            let list = egui::ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                if *liked {
                    ui.allocate_space(Vec2::new(200.0, 300.0));
                }
                draw(ui, id, liked);
                ui.allocate_space(Vec2::new(200.0, 300.0));
            });
            scrolled = list.state.clamped_offset().y;
        });
        output.textures_delta.clear();
        scrolled
    }

    /// One pass for each of `events`, then quiet ones so that the scrolling finishes.
    fn run(ctx: &egui::Context, second: &mut f64, draw: Draw, liked: &mut bool, events: Vec<egui::Event>) -> f32 {
        events.into_iter().map(|e| vec![e]).chain(std::iter::repeat_n(vec![], 40)).fold(0.0, |_, events| {
            *second += 0.05;
            pass(ctx, *second, draw, liked, events)
        })
    }

    fn key(key: egui::Key, pressed: bool) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() }
    }

    fn heart_focused(ctx: &egui::Context) -> bool {
        ctx.memory(|m| m.has_focus(heart_id(egui::Id::unique("card"))))
    }

    #[test]
    fn a_heart_pressed_from_the_keyboard_is_followed_once_and_keeps_the_focus() -> Result<(), Box<dyn std::error::Error>> {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let (mut liked, mut second) = (false, 0.0);
        run(&ctx, &mut second, filter_card, &mut liked, vec![key(egui::Key::Tab, true), key(egui::Key::Tab, false)]);
        assert!(heart_focused(&ctx));
        let followed = run(&ctx, &mut second, filter_card, &mut liked, vec![key(egui::Key::Enter, true), key(egui::Key::Enter, false)]);
        assert!(liked && heart_focused(&ctx) && followed > 200.0, "{followed}");
        // Scrolled away by hand: the list stays there, and the heart keeps the focus out of view.
        let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, 1000.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Default::default() };
        let left = run(&ctx, &mut second, filter_card, &mut liked, vec![egui::Event::PointerMoved(egui::pos2(50.0, 50.0)), wheel]);
        assert!(left < 50.0 && heart_focused(&ctx), "{left}");
        Ok(())
    }

    #[test]
    fn a_heart_on_a_background_or_face_card_is_followed_too() -> Result<(), Box<dyn std::error::Error>> {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let (mut liked, mut second) = (false, 0.0);
        // The card itself takes the first stop, its heart the second.
        let tabs = [true, false, true, false].map(|pressed| key(egui::Key::Tab, pressed));
        run(&ctx, &mut second, ready_made_card, &mut liked, tabs.to_vec());
        assert!(heart_focused(&ctx));
        let followed = run(&ctx, &mut second, ready_made_card, &mut liked, vec![key(egui::Key::Enter, true), key(egui::Key::Enter, false)]);
        assert!(liked && heart_focused(&ctx) && followed > 200.0, "{liked} {followed}");
        Ok(())
    }

    #[test]
    fn a_focused_heart_clicked_with_the_mouse_leaves_the_list_where_it_is() -> Result<(), Box<dyn std::error::Error>> {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let (mut liked, mut second) = (false, 0.0);
        run(&ctx, &mut second, filter_card, &mut liked, vec![key(egui::Key::Tab, true), key(egui::Key::Tab, false)]);
        let at = egui::pos2(50.0, 30.0);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let scrolled = run(&ctx, &mut second, filter_card, &mut liked, vec![egui::Event::PointerMoved(at), button(true), button(false)]);
        assert!(liked && scrolled == 0.0, "{liked} {scrolled}");
        Ok(())
    }
}

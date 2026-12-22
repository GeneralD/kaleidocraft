//! The questions asked before something is forgotten for good.

use super::App;
use super::controls::focus_ring;
use crate::theme::{pal, semibold};
use eframe::egui::{self, RichText};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Ask {
    /// "Clear favorites and recents"
    Clear,
    /// "Reset app state"
    Reset,
}

/// "3 favorites, 1 recent filter and 2 hotkeys": each thing there is at least one of, or `None`
/// when there is nothing at all.
fn counted(things: &[(usize, &str)]) -> Option<String> {
    let mut named: Vec<String> = things.iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!("{n} {what}{}", if *n == 1 { "" } else { "s" })).collect();
    let last = named.pop()?;
    Some(if named.is_empty() { last } else { format!("{} and {last}", named.join(", ")) })
}

impl App {
    /// The favorites, recents and hotkeys kept at the moment.
    fn picks(&self) -> [(usize, &'static str); 3] {
        let s = &self.settings;
        let favorites = s.favorite_filters.len() + s.favorite_looks.len() + s.favorite_backgrounds.len() + s.saved_looks.iter().filter(|l| l.favorite).count() + s.favorite_fx.len() + s.favorite_telops.len();
        [(favorites, "favorite"), (s.recent_filters.len(), "recent filter"), (s.hotkeys.len(), "hotkey")]
    }

    pub(super) fn has_picks(&self) -> bool {
        counted(&self.picks()).is_some()
    }

    pub(super) fn forget_picks(&mut self) {
        self.settings.favorite_looks.clear();
        self.settings.favorite_backgrounds.clear();
        self.settings.saved_looks.iter_mut().for_each(|l| l.favorite = false);
        self.settings.favorite_filters.clear();
        self.settings.recent_filters.clear();
        self.settings.hotkeys.clear();
        self.settings.favorite_fx.clear();
        self.settings.fx_keys.clear();
        self.settings.favorite_telops.clear();
        self.save_settings();
        self.say("Favorites and recents cleared");
    }

    /// The open question, over the whole window. Cancel has the keyboard, and Esc or a click
    /// outside cancels too.
    pub(super) fn show_question(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.asking else { return };
        let (title, yes, body) = match ask {
            Ask::Clear => {
                let lost = counted(&self.picks()).unwrap_or_else(|| "Nothing".to_string());
                ("Clear favorites and recents?", "Clear", format!("{lost} will be forgotten. Saved looks are kept."))
            }
            Ask::Reset => {
                let looks = [(self.settings.saved_looks.len(), "saved look")];
                let lost = counted(&[&looks[..], &self.picks()[..]].concat()).map_or_else(String::new, |lost| format!("{lost} will be deleted. "));
                ("Reset app state?", "Reset", format!("{lost}Preferences go back to their defaults. This cannot be undone."))
            }
        };
        let mut answer = None;
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(egui::Margin::same(16));
        let modal = egui::Modal::new(egui::Id::unique("question")).frame(frame).show(ctx, |ui| {
            ui.set_width(320.0);
            ui.label(semibold(RichText::new(title).size(16.0).color(pal().text)));
            ui.add_space(8.0);
            ui.add(egui::Label::new(body).wrap());
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                let cancel = ui.button("Cancel");
                let confirm = ui.button(RichText::new(yes).color(pal().bad));
                focus_ring(ui, &cancel, 10.0);
                focus_ring(ui, &confirm, 10.0);
                // The safe answer has the keyboard until Tab moves it to the other one.
                if !cancel.has_focus() && !confirm.has_focus() {
                    cancel.request_focus();
                }
                if cancel.clicked() {
                    answer = Some(false);
                }
                if confirm.clicked() {
                    answer = Some(true);
                }
            });
        });
        if modal.should_close() {
            answer.get_or_insert(false);
        }
        let Some(yes) = answer else { return };
        self.asking = None;
        match ask {
            Ask::Clear if yes => self.forget_picks(),
            Ask::Reset if yes => self.reset(ctx),
            Ask::Clear | Ask::Reset => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    fn window_with(ask: Ask) -> egui_kittest::Harness<'static, App> {
        let mut window = crate::app::test_window(|ui, app| app.show_question(ui.ctx()));
        window.state_mut().asking = Some(ask);
        window.state_mut().settings.favorite_filters = vec!["mono".into()];
        window.state_mut().settings.recent_filters = vec!["vhs".into()];
        window
    }

    #[test]
    fn a_cancelled_clear_keeps_everything() {
        let mut window = window_with(Ask::Clear);
        window.step();
        window.step();
        window.get_by_label("Cancel").click();
        window.step();
        assert_eq!(window.state().asking, None);
        assert_eq!(window.state().settings.favorite_filters, ["mono"]);
    }

    #[test]
    fn a_confirmed_clear_forgets_the_picks() {
        let mut window = window_with(Ask::Clear);
        window.step();
        window.step();
        window.get_by_label("Clear").click();
        window.step();
        assert_eq!(window.state().asking, None);
        assert!(window.state().settings.favorite_filters.is_empty() && window.state().settings.recent_filters.is_empty());
    }

    #[test]
    fn a_confirmed_reset_brings_back_the_defaults() {
        let mut window = window_with(Ask::Reset);
        window.step();
        window.step();
        window.get_by_label("Reset").click();
        window.step();
        assert_eq!(window.state().asking, None);
        assert!(window.state().settings.favorite_filters.is_empty());
        assert_eq!(window.state().settings.theme, "dark");
    }

    #[test]
    fn esc_answers_no() {
        let mut window = window_with(Ask::Clear);
        window.step();
        window.step();
        window.input_mut().events.push(egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() });
        window.step();
        window.input_mut().events.push(egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() });
        window.step();
        assert_eq!(window.state().asking, None);
        assert_eq!(window.state().settings.favorite_filters, ["mono"]);
    }

    #[test]
    fn the_question_says_what_is_lost() {
        let mut window = window_with(Ask::Clear);
        window.step();
        window.step();
        assert!(window.query_by_label("1 favorite and 1 recent filter will be forgotten. Saved looks are kept.").is_some());
    }

#[test]
    fn only_what_there_is_gets_counted() {
        assert_eq!(counted(&[(3, "favorite"), (1, "recent filter"), (2, "hotkey")]).as_deref(), Some("3 favorites, 1 recent filter and 2 hotkeys"));
        assert_eq!(counted(&[(0, "favorite"), (1, "recent filter"), (0, "hotkey")]).as_deref(), Some("1 recent filter"));
        assert_eq!(counted(&[(0, "favorite")]), None);
    }
}

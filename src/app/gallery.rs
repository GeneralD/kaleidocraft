//! The app bar, the tabs and the filter cards.

use super::brand::{LOGO_SIZE, wordmark};
use super::cards::{BAD_ON_PAPER, CORNER, FAINT, INK, cover, fitted, gap, grid, heart_button, low_window, name_on_card, paper, tick, written};
use super::controls::{filled, focus_ring, follow_focus, icon_button};
use super::culling::{drawn, heart_pressed};
use super::thumbs::{REDRAW_AFTER_MS, Thumb};
use super::{App, Page, Tab};
use crate::filters;
use crate::icons;
use crate::theme::{self, display, pal};
use eframe::egui::{self, Color32, RichText, Stroke, Vec2};
use std::time::Duration;

/// Move `list[from]` to sit at `to` — drop-reorder and the arrow-key nudge share this.
fn move_to<T>(list: &mut Vec<T>, from: usize, to: usize) {
    let x = list.remove(from);
    list.insert(to, x);
}

/// Room the window buttons need at the top left when the app bar runs under the title bar.
const WINDOW_BUTTONS_PAD: f32 = if cfg!(target_os = "macos") { 78.0 } else { 0.0 };

/// Let a stretch of the app bar move (and double-click to zoom) the window, because the system title bar is hidden on macOS.
pub(super) fn window_drag(ui: &egui::Ui, rect: egui::Rect, name: &str) {
    if !cfg!(target_os = "macos") {
        return;
    }
    // Not a stop for Tab: there is nothing here to press with the keyboard.
    let r = ui.interact(rect, ui.scope_id().with(name), egui::Sense::CLICK | egui::Sense::DRAG);
    if r.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if r.double_clicked() {
        let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }
}

/// The search field, so that Cmd/Ctrl + F can put the keyboard in it.
pub(super) fn search_id() -> egui::Id {
    egui::Id::unique("search")
}

/// Cards sit this far apart.
pub(super) const CARD_GAP: f32 = 16.0;

/// The title of a section, how many things are in it, and a rule to the edge.
pub(super) fn heading(ui: &mut egui::Ui, icon: Option<RichText>, title: &str, count: Option<usize>) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        // Its own spacing: a card grid above leaves the wider gap of the cards behind.
        ui.spacing_mut().item_spacing.x = 8.0;
        if let Some(icon) = icon {
            ui.label(icon.size(16.0).color(pal().accent));
        }
        ui.label(RichText::new(title).font(egui::FontId::new(14.0, display())).variation("wght", 700.0).color(pal().accent));
        if let Some(count) = count {
            ui.label(RichText::new(format!("· {count}")).size(12.0).color(pal().muted));
        }
        let (rest, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
        ui.painter().hline(rest.x_range(), rest.center().y, egui::Stroke::new(1.0, pal().line));
    });
    ui.add_space(4.0);
}

/// A tab's scrolling list. `to_top` names the tab whose list has just changed; only that list
/// takes it, however many other tabs are drawn first.
pub(super) fn list(tab: Tab, to_top: &mut Option<Tab>) -> egui::ScrollArea {
    let area = egui::ScrollArea::vertical().id_salt(tab).auto_shrink([false, false]);
    if to_top.take_if(|t| *t == tab).is_some() { area.vertical_scroll_offset(0.0) } else { area }
}

/// Nothing to list: an icon, what is missing, and the button that helps. True when it was clicked.
pub(super) fn empty_state(ui: &mut egui::Ui, icon: &str, message: &str, action: &str) -> bool {
    ui.vertical_centered(|ui| {
        ui.add_space(48.0);
        ui.label(icons::regular(icon).size(32.0).color(pal().muted));
        ui.add_space(8.0);
        ui.label(RichText::new(message).size(14.0).color(pal().muted));
        ui.add_space(12.0);
        let button = ui.button(action);
        focus_ring(ui, &button, 10.0);
        button.clicked()
    })
    .inner
}

/// A rounded on/off button, used for tabs, categories and backgrounds.
pub(super) fn chip(ui: &mut egui::Ui, icon: Option<&str>, label: &str, on: bool, size: f32) -> bool {
    let ink = if on { pal().on_accent } else { pal().muted };
    let text = RichText::new(label).size(size).color(ink);
    let text = if on { theme::semibold(text) } else { text };
    let button = match icon {
        Some(icon) => egui::Button::new((icons::regular(icon).size(size + 1.0).color(ink), text)),
        None => egui::Button::new(text),
    };
    // A chip that does not fit goes to the next row whole, instead of folding its word.
    let button = button.wrap_mode(egui::TextWrapMode::Extend).min_size(Vec2::new(0.0, (size * 2.0).max(28.0)));
    let (fill, edge) = if on { (pal().accent, pal().accent) } else { (pal().card, pal().line) };
    let response = filled(ui, fill, edge, 16.0, button);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, label));
    response.clicked()
}


fn matches(f: &filters::Filter, query: &str) -> bool {
    query.is_empty() || [&f.id, &f.name, &f.description].iter().any(|t| t.to_lowercase().contains(query))
}

impl App {
    pub(super) fn top_bar(&mut self, ui: &mut egui::Ui) {
        window_drag(ui, ui.max_rect(), "drag_top");
        // A full-screen window has no buttons in its corner.
        let fullscreen = ui.ctx().input(|i| i.viewport().fullscreen.unwrap_or(false));
        ui.horizontal_centered(|ui| {
            ui.add_space(12.0 + if fullscreen { 0.0 } else { WINDOW_BUTTONS_PAD });
            ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(LOGO_SIZE)));
            ui.label(wordmark(20.0));
            ui.add_space(16.0);
            // One piece of text: two would be spread to the two ends of the field.
            let hint = icons::titled(ui, icons::regular(icons::MAGNIFYING_GLASS).color(pal().muted), RichText::new("Search filters").color(pal().muted));
            let search = egui::TextEdit::singleline(&mut self.search_text).id(search_id()).hint_text(hint).desired_width(260.0).margin(egui::Margin::symmetric(10, 6));
            if theme::field(ui, |ui| ui.add(search)).accessible_name("Search filters").on_hover_text("Cmd/Ctrl + F").changed() {
                self.tab = Tab::Filters;
                self.to_top = Some(Tab::Filters);
            }
            if !self.search_text.is_empty() && icon_button(ui, icons::regular(icons::X), "Clear search").clicked() {
                self.search_text.clear();
                self.to_top = Some(Tab::Filters);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(12.0);
                let icon = if pal().dark { icons::SUN } else { icons::MOON };
                if icon_button(ui, icons::regular(icon), "Switch dark / light").clicked() {
                    self.settings.theme = if pal().dark { "light" } else { "dark" }.to_string();
                    theme::apply(ui.ctx(), &self.settings.theme);
                    self.save_settings();
                }
                if icon_button(ui, icons::regular(icons::GEAR), "Settings").clicked() {
                    self.page = Page::Settings;
                }
            });
        });
    }

    pub(super) fn tabs_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // The telop needs speech recognition, which only newer systems have.
            // What stays on the picture comes first (they are the rows of the side panel), then what
            // is fired or sent on a press.
            let telop = self.captions.available().then_some((icons::SUBTITLES, "Telop", Tab::Telop));
            let layers = [(icons::SLIDERS_HORIZONTAL, "Filters", Tab::Filters), (icons::MOUNTAINS, "Background", Tab::Background), (icons::SMILEY, "Face", Tab::Face)];
            let actions = [(icons::SPARKLE, "FX", Tab::Fx), (icons::GHOST, "Decoy", Tab::Decoy)];
            for (icon, label, tab) in layers.into_iter().chain(telop).chain(actions) {
                if chip(ui, Some(icon), label, self.tab == tab, 14.0) {
                    self.tab = tab;
                }
            }
        });
    }

    fn by_ids(&self, ids: &[String]) -> Vec<usize> {
        ids.iter().filter_map(|id| self.filters.iter().position(|f| f.id == *id)).collect()
    }

    /// Indices of the filters shown, and of the favorites shown above them.
    fn listed(&self) -> (Vec<usize>, Vec<usize>) {
        let query = self.search_text.trim().to_lowercase();
        let shown = |i: &usize| matches(&self.filters[*i], &query);
        let in_category = |i: &usize| self.category.is_none_or(|c| self.filters[*i].category == c);
        if self.category == Some("recent") {
            let ids = self.recent_shown.as_ref().unwrap_or(&self.settings.recent_filters);
            return (self.by_ids(ids).into_iter().filter(shown).collect(), vec![]);
        }
        let all = (0..self.filters.len()).filter(in_category).filter(shown).collect();
        let favorites = self.by_ids(&self.settings.favorite_filters).into_iter().filter(in_category).filter(shown).collect();
        (all, favorites)
    }

    fn category_row(&mut self, ui: &mut egui::Ui) {
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            if chip(ui, None, "All", self.category.is_none(), 12.0) {
                chosen = Some(None);
            }
            if chip(ui, Some(icons::CLOCK_COUNTER_CLOCKWISE), "Recent", self.category == Some("recent"), 12.0) {
                chosen = Some(Some("recent"));
            }
            for (key, icon, label) in filters::CATEGORIES {
                if chip(ui, Some(icon), label, self.category == Some(key), 12.0) {
                    chosen = Some(Some(key));
                }
            }
        });
        if let Some(category) = chosen {
            self.show_category(category);
        }
    }

    /// List the filters of `category` (all with `None`), from the top.
    fn show_category(&mut self, category: Option<&'static str>) {
        self.category = category;
        self.recent_shown = None;
        self.to_top = Some(Tab::Filters);
    }

    /// `section` tells apart the two cards of a filter that is listed twice.
    fn filter_grid(&mut self, ui: &mut egui::Ui, section: &'static str, listed: &[usize]) {
        let (cols, size) = grid(ui);
        gap(ui);
        for row in listed.chunks(cols) {
            ui.horizontal(|ui| {
                for i in row {
                    self.filter_card(ui, section, *i, size);
                }
            });
        }
    }

    /// The favorites in their order: a card dragged onto another takes its place, and the
    /// order is the keys — the first ten answer to Cmd/Ctrl + 1…0.
    fn favorite_grid(&mut self, ui: &mut egui::Ui, listed: &[usize]) {
        let (cols, size) = grid(ui);
        gap(ui);
        let mut dropped = None;
        // The card asking to move with the arrow keys: keyboard and assistive tech get the
        // same reorder as the drop, one place at a time.
        let mut nudged = None;
        for row in listed.chunks(cols) {
            ui.horizontal(|ui| {
                for i in row {
                    let Some(resp) = self.filter_card(ui, "favorites", *i, size) else { continue };
                    // Bring back a card the keys moved out of sight.
                    let scroll_key = egui::Id::unique("favorites_scroll_to");
                    if ui.ctx().data_mut(|d| d.get_temp::<egui::Id>(scroll_key)) == Some(resp.id) {
                        // `None`: no scrolling while the card is already in sight.
                        resp.scroll_to_me(None);
                        ui.ctx().data_mut(|d| d.remove::<egui::Id>(scroll_key));
                    }
                    if resp.dnd_hover_payload::<usize>().is_some() {
                        ui.painter().rect_stroke(resp.rect, CORNER, Stroke::new(1.5, pal().accent), egui::StrokeKind::Outside);
                    }
                    if let Some(from) = resp.dnd_release_payload::<usize>() {
                        dropped = Some((*from, *i));
                    }
                    // Bare arrows move egui focus itself, and the modifier of the key event is
                    // matched — not the current state, so releasing it in the same frame works.
                    if resp.has_focus() {
                        let arrowed = |key: egui::Key| ui.input(|i| i.events.iter().any(|e| {
                            matches!(e, egui::Event::Key { key: k, pressed: true, modifiers, .. } if *k == key && modifiers.any())
                        }));
                        if arrowed(egui::Key::ArrowLeft) {
                            nudged = Some((self.filters[*i].id.clone(), -1i64, resp.id));
                        }
                        if arrowed(egui::Key::ArrowRight) {
                            nudged = Some((self.filters[*i].id.clone(), 1i64, resp.id));
                        }
                    }
                }
            });
        }
        let moved: Option<(usize, usize)> = if let Some((from, to)) = dropped {
            let (from_id, to_id) = (self.filters[from].id.clone(), self.filters[to].id.clone());
            let list = &self.settings.favorite_filters;
            match (list.iter().position(|x| *x == from_id), list.iter().position(|x| *x == to_id)) {
                (Some(f), Some(t)) => Some((f, t)),
                _ => None,
            }
        } else {
            nudged.and_then(|(id, dir, card)| {
                self.settings.favorite_filters.iter().position(|x| *x == id).and_then(|pos| {
                    let target = pos.checked_add_signed(dir as isize).filter(|t| *t < self.settings.favorite_filters.len())?;
                    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("favorites_scroll_to"), card));
                    Some((pos, target))
                })
            })
        };
        let Some((from, to)) = moved else { return };
        move_to(&mut self.settings.favorite_filters, from, to);
        self.save_settings();
    }

    /// What the list under the favorites holds.
    fn section_title(&self) -> String {
        if !self.search_text.trim().is_empty() {
            return "MATCHES".to_string();
        }
        match self.category {
            None => "ALL FILTERS".to_string(),
            Some("recent") => "RECENT".to_string(),
            Some(key) => filters::CATEGORIES.iter().find(|c| c.0 == key).map_or(key, |c| c.2).to_uppercase(),
        }
    }

    pub(super) fn filters_tab(&mut self, ui: &mut egui::Ui) {
        self.category_row(ui);
        if let Some(e) = &self.gpu_error {
            ui.label(RichText::new(format!("Filters are off: {e}")).size(12.0).color(pal().bad));
        }
        ui.add_space(8.0);
        // Recent keeps the order it was opened with, or a second click would land on another filter.
        if self.category == Some("recent") && self.recent_shown.is_none() {
            self.recent_shown = Some(self.settings.recent_filters.clone());
        }
        let (listed, favorites) = self.listed();
        if listed.is_empty() {
            let searching = !self.search_text.trim().is_empty();
            let (icon, message) = match self.category {
                _ if searching => (icons::MAGNIFYING_GLASS, "No filter matches the search."),
                Some("recent") => (icons::CLOCK_COUNTER_CLOCKWISE, "Filters you pick will show up here."),
                _ => (icons::SLIDERS_HORIZONTAL, "Nothing here."),
            };
            if empty_state(ui, icon, message, "Show all filters") {
                self.search_text.clear();
                self.show_category(None);
            }
            return;
        }
        // Where favorites will go, until there is one; not on a low window, where it costs a row.
        let invite = self.category.is_none() && self.search_text.trim().is_empty() && !low_window(ui.ctx());
        list(Tab::Filters, &mut self.to_top).show(ui, |ui| {
            if !favorites.is_empty() {
                heading(ui, Some(icons::filled(icons::HEART)), "FAVORITES", Some(favorites.len()));
                ui.label(RichText::new("Drag to order (or Ctrl/Shift + ←/→ on a focused card) — the first ten answer to Cmd/Ctrl + 1…0.").size(12.0).color(pal().muted));
                self.favorite_grid(ui, &favorites);
                ui.add_space(8.0);
            } else if invite {
                heading(ui, Some(icons::filled(icons::HEART)), "FAVORITES", None);
                ui.label(RichText::new("Click the heart on a card to keep it here.").size(12.0).color(pal().muted));
                ui.add_space(8.0);
            }
            // "None" is the way to switch filters off, not one of them.
            heading(ui, None, &self.section_title(), Some(listed.iter().filter(|i| **i != 0).count()));
            self.filter_grid(ui, "all", &listed);
        });
        if self.cam.is_some() && !self.settings.reduce_motion {
            ui.ctx().request_repaint_after(Duration::from_millis(REDRAW_AFTER_MS as u64));
        }
    }

    /// The response of the card, so a grid can ask it about a drop; `None` only when `index` is
    /// past the filters, which the callers do not do.
    fn filter_card(&mut self, ui: &mut egui::Ui, section: &'static str, index: usize, size: f32) -> Option<egui::Response> {
        let Some(f) = self.filters.get(index).cloned() else { return None };
        let p = pal();
        // Nearly square picture, like the face cards, with a strip below for the name.
        let pic_h = size * 0.9;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(size, pic_h + 56.0), egui::Sense::hover());
        // Named by the filter, so the keyboard focus stays put when the favorites appear above.
        let resp = ui.interact(rect, egui::Id::unique(("filter", section, &f.id)), if section == "favorites" { egui::Sense::click_and_drag() } else { egui::Sense::click() });
        // A favorite card carries its place while dragged, to be ordered by drops.
        if section == "favorites" {
            resp.dnd_set_drag_payload(index);
        }
        // Before the early return: a card out of view is scrolled to, not left unseen.
        follow_focus(&resp);
        if !drawn(ui, rect, resp.id) {
            return Some(resp);
        }
        self.wanted.push(index);
        let selected = self.filter_idx == index;
        // A flashing card holds still until it is pointed at or picked, so its warning comes first.
        if !f.flashes() || selected || ui.rect_contains_pointer(rect) {
            self.moving.push(index);
        }
        let usable = f.unsupported.is_none();
        paper(ui, rect, resp.hovered() && usable, selected);
        let img_rect = egui::Rect::from_min_size(rect.min + Vec2::splat(7.0), Vec2::new(size - 14.0, pic_h - 7.0));
        let mut problem = f.unsupported.clone();
        match self.thumbs.get(&index) {
            Some((Thumb::Ready(tex), ..)) => {
                let uv = cover(tex.resolution_vec2(), img_rect.size());
                let uv = if self.settings.mirror_preview { egui::Rect::from_min_max(egui::pos2(uv.max.x, uv.min.y), egui::pos2(uv.min.x, uv.max.y)) } else { uv };
                let img = egui::Image::new(egui::load::SizedTexture::new(tex.id(), img_rect.size())).uv(uv).corner_radius(CORNER);
                // Painted, not added: adding would shift the spacing of the grid.
                (if usable { img } else { img.tint(Color32::from_white_alpha(70)) }).paint_at(ui, img_rect);
            }
            Some((Thumb::Failed(e), ..)) => {
                problem.get_or_insert_with(|| e.clone());
                ui.painter().rect_filled(img_rect, CORNER, p.preview_bg);
            }
            None => {
                ui.painter().rect_filled(img_rect, CORNER, p.preview_bg);
            }
        }
        let width = size - 24.0;
        let (name, font) = name_on_card(ui, &f.name, width);
        ui.painter().text(rect.left_top() + Vec2::new(14.0, pic_h + 8.0), egui::Align2::LEFT_TOP, name, font, INK);
        if selected {
            tick(ui, rect);
        }
        let (sub, colour) = match &problem {
            Some(_) => ("cannot run".to_string(), BAD_ON_PAPER),
            None => (fitted(ui, &f.description, &written(14.0), width), FAINT),
        };
        ui.painter().text(rect.left_top() + Vec2::new(14.0, pic_h + 31.0), egui::Align2::LEFT_TOP, sub, written(14.0), colour);
        // The filter already in use is switched off by a second click: back to None.
        if resp.clicked() {
            self.select_filter(if selected { 0 } else { index });
        }
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, usable, selected, format!("{}: {}", f.name, f.description)));
        focus_ring(ui, &resp, 4.0);
        let id = resp.id;
        resp.clone().on_hover_text(problem.unwrap_or_else(|| format!("{} — {}\nClick to use", f.name, f.description)));
        // The heart sits on the picture's corner, like the face and background cards. "None"
        // cannot be a favorite.
        if index == 0 {
            return Some(resp);
        }
        let heart = heart_button(ui, id, img_rect.right_bottom() - Vec2::splat(14.0), self.is_favorite(&f.id), true, &f.name);
        if heart_pressed(ui, id, &heart) {
            self.toggle_favorite(&f.id);
        }
        Some(resp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_sent_to_its_top_only_by_its_own_tab() -> Result<(), Box<dyn std::error::Error>> {
        let mut to_top = Some(Tab::Filters);
        let _ = list(Tab::Background, &mut to_top);
        assert_eq!(to_top, Some(Tab::Filters));
        let _ = list(Tab::Filters, &mut to_top);
        assert_eq!(to_top, None);
        Ok(())
    }
    fn filters_window() -> egui_kittest::Harness<'static, App> {
        crate::app::test_window(|ui, app| app.filters_tab(ui))
    }

    #[test]
    fn searching_leaves_only_the_matches_and_the_empty_answer_offers_a_way_back() {
        use egui_kittest::kittest::Queryable;
        let mut window = crate::app::test_window(|ui, app| app.top_bar(ui));
        window.step();
        let field = window.get_by_label("Search filters");
        field.click();
        field.type_text("zzz-no-such-filter");
        window.step();
        assert_eq!(window.state().tab, Tab::Filters);
        assert_eq!(window.state().to_top, Some(Tab::Filters));

        let mut window = filters_window();
        window.state_mut().search_text = "zzz-no-such-filter".into();
        window.step();
        window.get_by_label("Show all filters").click();
        window.step();
        assert!(window.state().search_text.is_empty() && window.state().category.is_none());
    }

    #[test]
    fn the_cross_empties_the_search() {
        use egui_kittest::kittest::Queryable;
        let mut window = crate::app::test_window(|ui, app| app.top_bar(ui));
        window.state_mut().search_text = "vhs".into();
        window.step();
        window.get_by_label("Clear search").click();
        window.step();
        assert!(window.state().search_text.is_empty());
        assert_eq!(window.state().to_top, Some(Tab::Filters));
    }

    #[test]
    fn the_gear_opens_the_preferences_and_the_lamp_flips_the_theme() {
        use egui_kittest::kittest::Queryable;
        let mut window = crate::app::test_window(|ui, app| app.top_bar(ui));
        window.step();
        window.get_by_label("Switch dark / light").click();
        window.step();
        assert_eq!(window.state().settings.theme, "light");
        window.get_by_label("Settings").click();
        window.step();
        assert_eq!(window.state().page, Page::Settings);
    }

    #[test]
    fn the_tabs_switch() {
        use egui_kittest::kittest::Queryable;
        let mut window = crate::app::test_window(|ui, app| app.tabs_row(ui));
        window.step();
        window.get_by_label("Background").click();
        window.step();
        assert_eq!(window.state().tab, Tab::Background);
        window.get_by_label("Face").click();
        window.step();
        assert_eq!(window.state().tab, Tab::Face);
    }

    #[test]
    fn a_category_chip_narrows_the_list_and_all_widens_it() {
        use egui_kittest::kittest::Queryable;
        let mut window = filters_window();
        window.step();
        window.get_by_label("Film").click();
        window.step();
        assert_eq!(window.state().category, Some("film"));
        window.get_by_label("All").click();
        window.step();
        assert_eq!(window.state().category, None);
    }

    #[test]
    fn the_recent_list_keeps_the_order_it_was_opened_with() {
        let mut window = filters_window();
        let first = window.state().filters[1].id.clone();
        let second = window.state().filters[2].id.clone();
        window.state_mut().settings.recent_filters = vec![first, second];
        window.step();
        window.state_mut().show_category(Some("recent"));
        window.step();
        // The snapshot is taken once, when the category opens.
        let snapshot = window.state().recent_shown.clone();
        assert_eq!(snapshot, Some(window.state().settings.recent_filters.clone()));
        // A change behind its back is not followed.
        window.state_mut().settings.recent_filters.clear();
        window.step();
        assert_eq!(window.state().recent_shown, snapshot);
    }

    #[test]
    fn a_card_pick_selects_the_filter_and_a_second_pick_turns_it_off() {
        use egui_kittest::kittest::Queryable;
        let mut window = filters_window();
        window.step();
        window.step();
        let (name, description) = {
            let f = &window.state().filters[1];
            (f.name.clone(), f.description.clone())
        };
        let label = format!("{name}: {description}");
        window.get_by_label(&label).click();
        window.step();
        assert_eq!(window.state().filter_idx, 1);
        assert_eq!(window.state().settings.recent_filters.first().map(|s| s.as_str()), Some(window.state().filters[1].id.as_str()));
        window.get_by_label(&label).click();
        window.step();
        assert_eq!(window.state().filter_idx, 0);
    }

    #[test]
    fn the_heart_keeps_a_favorite_and_the_section_lists_it() {
        use egui_kittest::kittest::Queryable;
        let mut window = filters_window();
        window.step();
        window.step();
        let name = window.state().filters[1].name.clone();
        window.get_by_label(format!("Add {name} to Favorites").as_str()).click();
        window.step();
        assert_eq!(window.state().settings.favorite_filters.len(), 1);
        window.step();
        window.step();
        // The card is listed twice now (Favorites and All); either heart answers.
        window.get_all_by_label(format!("Remove {name} from Favorites").as_str()).next().expect("a heart").click();
        window.step();
        assert!(window.state().settings.favorite_filters.is_empty());
    }

    #[test]
    fn favorites_are_listed_above_the_rest() {
        let mut window = filters_window();
        let id = window.state().filters[3].id.clone();
        window.state_mut().settings.favorite_filters = vec![id];
        window.step();
        let (listed, favorites) = window.state().listed();
        assert_eq!(favorites.len(), 1);
        assert!(listed.len() > 1);
    }

    #[test]
    fn a_search_matches_id_name_and_description() {
        let window = filters_window();
        let f = window.state().filters[1].clone();
        for query in [f.id.clone(), f.name.clone(), f.description.clone()] {
            assert!(matches(&f, &query.to_lowercase()), "{query}");
        }
        assert!(!matches(&f, "zzz"));
        assert!(matches(&f, ""));
    }

    #[test]
    fn the_section_title_follows_the_listing() {
        let mut window = filters_window();
        assert_eq!(window.state().section_title(), "ALL FILTERS");
        window.state_mut().search_text = "x".into();
        assert_eq!(window.state().section_title(), "MATCHES");
        window.state_mut().search_text.clear();
        window.state_mut().category = Some("recent");
        assert_eq!(window.state().section_title(), "RECENT");
        window.state_mut().category = Some("film");
        assert_eq!(window.state().section_title(), "FILM");
    }

    #[test]
    fn an_empty_recent_list_says_what_it_is_for() {
        use egui_kittest::kittest::Queryable;
        let mut window = filters_window();
        window.state_mut().category = Some("recent");
        window.step();
        assert!(window.query_by_label("Filters you pick will show up here.").is_some());
    }

    #[test]
    fn a_gpu_error_is_shown_in_plain_text() {
        use egui_kittest::kittest::Queryable;
        let mut window = filters_window();
        window.state_mut().gpu_error = Some("no GL".into());
        window.step();
        assert!(window.query_by_label_contains("Filters are off").is_some());
    }

    #[test]
    fn arrow_keys_reorder_the_focused_favorite_card() {
        use egui_kittest::kittest::{by, Queryable};
        let mut window = filters_window();
        let ids: Vec<String> = window.state().filters[1..4].iter().map(|f| f.id.clone()).collect();
        window.state_mut().settings.favorite_filters = ids.clone();
        window.step();
        let name = window.state().filters[2].name.clone();
        let label = format!("{name}: ");
        let card = window.get_all(by().label_contains(&label)).next().expect("favorite card");
        card.focus();
        window.step();
        let card = window.get_all(by().label_contains(&label)).next().expect("favorite card");
        assert!(card.is_focused(), "card did not take focus");
        window.event_modifiers(
            egui::Event::Key { key: egui::Key::ArrowLeft, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::CTRL },
            egui::Modifiers::NONE,
        );
        window.step();
        window.step();
        assert_eq!(window.state().settings.favorite_filters, [ids[1].clone(), ids[0].clone(), ids[2].clone()]);
        window.event_modifiers(
            egui::Event::Key { key: egui::Key::ArrowRight, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::CTRL },
            egui::Modifiers::NONE,
        );
        window.step();
        window.step();
        assert_eq!(window.state().settings.favorite_filters, ids);
    }

    #[test]
    fn move_to_carries_the_card_forward_backward_and_onto_itself() {
        let l = || vec!["a", "b", "c", "d"];
        let mut v = l();
        move_to(&mut v, 0, 2);
        assert_eq!(v, ["b", "c", "a", "d"]);
        let mut v = l();
        move_to(&mut v, 3, 0);
        assert_eq!(v, ["d", "a", "b", "c"]);
        // A drop onto itself, and a nudge past the ends, leave the order alone.
        let mut v = l();
        move_to(&mut v, 1, 1);
        assert_eq!(v, l());
        let mut v = l();
        move_to(&mut v, 0, 0);
        move_to(&mut v, 3, 3);
        assert_eq!(v, l());
    }
}

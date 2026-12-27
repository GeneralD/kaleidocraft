//! The Face tab: favorites, ready-made looks, touch-up, make-up and the looks you saved.

use super::cards::{Card, Picked, card, gap, grid, picture_area};
use super::controls::named;
use super::delete::Doomed;
use super::gallery::{chip, empty_state, heading, list};
use super::look_thumbs::PICTURE;
use super::{Action, App, Tab, Toast};
use crate::effects::looks::{SavedLook, TOUCH_UPS, face_name, free_name, ready_made};
use crate::effects::{Background, Effects};
use crate::icons;
use crate::theme::pal;
use eframe::egui::{self, RichText};
use std::time::Instant;

/// Width of the column of slider names.
const SLIDER_NAME: f32 = 96.0;

/// The parts of the Face tab, shown one at a time.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub(super) enum FaceSection {
    /// The ready-made looks and the favorites.
    #[default]
    Looks,
    /// The sliders, and saving them.
    Adjust,
    /// The saved looks.
    Mine,
}

const SECTIONS: [(FaceSection, &str); 3] = [(FaceSection::Looks, "Looks"), (FaceSection::Adjust, "Adjust"), (FaceSection::Mine, "My looks")];

/// A look card `cell` points wide: the sample face wearing the look.
fn worn(c: Card<'_>, cell: f32) -> Card<'_> {
    Card { picture_size: Some(picture_area(cell, PICTURE)), ..c }
}

impl App {
    /// Take over a face look, leaving the background as it is. Settings that no card can bring
    /// back are offered again with Undo.
    pub(super) fn wear(&mut self, face: Effects) {
        let before = self.settings.effects.clone();
        self.settings.effects = Effects { background: before.background.clone(), ..face };
        self.unsaved = true;
        if lost(&before, &self.settings.effects, &self.settings.saved_looks) {
            self.show(Toast::info("Your face settings were replaced").with(Action::Wear(before)));
        }
    }

    pub(super) fn toggle_favorite_look(&mut self, name: &str) {
        let list = &mut self.settings.favorite_looks;
        match list.iter().position(|x| x == name) {
            Some(i) => {
                list.remove(i);
            }
            None => list.push(name.to_string()),
        }
        self.unsaved = true;
    }

    /// Cards for the ready-made looks in `names`.
    fn ready_made_cards(&mut self, ui: &mut egui::Ui, favorites_only: bool, cell: f32) {
        let now = self.settings.effects.clone();
        for (name, look) in ready_made(&now.background) {
            let liked = self.settings.favorite_looks.iter().any(|x| x == name);
            if favorites_only && !liked {
                continue;
            }
            let face = self.look_thumbs.get(&look);
            match card(
                ui,
                egui::Id::unique(("look", favorites_only, name)),
                worn(Card { name, on: face_name(&now) == name, favorite: Some(liked), picture: Some(face.as_ref().ok_or("…")), ..Card::default() }, cell),
            ) {
                // A click on the look already worn takes it off again.
                Some(Picked::Use) if face_name(&now) == name => self.wear(Effects::default()),
                Some(Picked::Use) => self.wear(look),
                Some(Picked::Heart) => self.toggle_favorite_look(name),
                Some(Picked::Delete) | None => {}
            }
        }
    }

    /// Cards for the saved looks, oldest first; each has a heart and a delete cross.
    fn saved_cards(&mut self, ui: &mut egui::Ui, favorites_only: bool, cell: f32) {
        self.expire_delete_question(ui);
        let now = self.settings.effects.clone();
        let mut asked = None;
        for (i, look) in self.settings.saved_looks.iter().enumerate() {
            if favorites_only && !look.favorite {
                continue;
            }
            let face = self.look_thumbs.get(&look.effects);
            let c = worn(
                Card {
                    name: &look.name,
                    on: now.same_face(&look.effects),
                    favorite: Some(look.favorite),
                    picture: Some(face.as_ref().ok_or("…")),
                    delete: Some(self.delete_asked == Some(Doomed::Look(i))),
                    ..Card::default()
                },
                cell,
            );
            // The settings file can hold two looks of one name: the earlier ones are counted.
            let twin = self.settings.saved_looks[..i].iter().filter(|other| other.name == look.name).count();
            if let Some(picked) = card(ui, egui::Id::unique(("saved-look", favorites_only, &look.name, twin)), c) {
                asked = Some((i, picked));
            }
        }
        let Some((i, picked)) = asked else { return };
        // A click on the saved look already worn takes it off again.
        let worn_now = self.settings.saved_looks.get(i).is_some_and(|look| now.same_face(&look.effects));
        if matches!(picked, Picked::Use) && worn_now {
            self.wear(Effects::default());
        } else if let Some(face) = picked_saved(&mut self.settings.saved_looks, &mut self.delete_asked, i, picked) {
            self.wear(face);
        }
        if self.delete_asked == Some(Doomed::Look(i)) {
            self.delete_asked_at = Instant::now();
        }
        self.unsaved = true;
    }

    fn favorite_looks(&mut self, ui: &mut egui::Ui) {
        if self.settings.favorite_looks.is_empty() && !self.settings.saved_looks.iter().any(|l| l.favorite) {
            return;
        }
        let favorites = self.settings.favorite_looks.len() + self.settings.saved_looks.iter().filter(|l| l.favorite).count();
        heading(ui, Some(icons::filled(icons::HEART)), "FAVORITES", Some(favorites));
        let cell = grid(ui).1;
        ui.horizontal_wrapped(|ui| {
            gap(ui);
            self.ready_made_cards(ui, true, cell);
            self.saved_cards(ui, true, cell);
        });
        ui.add_space(12.0);
    }

    fn all_looks(&mut self, ui: &mut egui::Ui) {
        heading(ui, None, "LOOKS", Some(ready_made(&Background::Keep).count()));
        let cell = grid(ui).1;
        ui.horizontal_wrapped(|ui| {
            gap(ui);
            let off = !self.settings.effects.touches_face();
            let bare = self.look_thumbs.get(&Effects::default());
            if card(ui, egui::Id::unique("no-look"), worn(Card { name: "None", on: off, picture: Some(bare.as_ref().ok_or("…")), ..Card::default() }, cell)).is_some() {
                self.wear(Effects::default());
            }
            self.ready_made_cards(ui, false, cell);
        });
    }

    fn save_look(&mut self) {
        let look = SavedLook {
            name: free_name(&self.settings.saved_looks, &self.look_name),
            effects: Effects { background: Default::default(), ..self.settings.effects.clone() },
            favorite: false,
        };
        self.say(format!("Saved \"{}\"", look.name));
        self.settings.saved_looks.push(look);
        self.look_name.clear();
        self.unsaved = true;
    }

    /// Keep the sliders as they are now, under a name.
    fn save_row(&mut self, ui: &mut egui::Ui) {
        heading(ui, Some(icons::regular(icons::FLOPPY_DISK)), "SAVE AS A LOOK", None);
        ui.horizontal(|ui| {
            let name = egui::TextEdit::singleline(&mut self.look_name).hint_text("Name (optional)").desired_width(200.0);
            let entered = crate::theme::field(ui, |ui| ui.add(name)).accessible_name("Saved look name").lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let can = self.settings.effects.touches_face();
            let button = named(ui.add_enabled(can, egui::Button::new((icons::regular(icons::FLOPPY_DISK), "Save"))), "Save");
            if button.on_hover_text("Save the current face settings").on_disabled_hover_text("Turn on a face setting first").clicked() || (entered && can) {
                self.save_look();
            }
        });
    }

    fn my_looks(&mut self, ui: &mut egui::Ui) {
        let saved = self.settings.saved_looks.len();
        if saved == 0 {
            if empty_state(ui, icons::FLOPPY_DISK, "No saved looks yet. Set the sliders as you like and save them.", "Open Adjust") {
                self.face_section = FaceSection::Adjust;
                self.to_top = Some(Tab::Face);
            }
            return;
        }
        heading(ui, Some(icons::regular(icons::FLOPPY_DISK)), "MY LOOKS", Some(saved));
        let cell = grid(ui).1;
        ui.horizontal_wrapped(|ui| {
            gap(ui);
            self.saved_cards(ui, false, cell);
        });
    }

    fn touch_up(&mut self, ui: &mut egui::Ui) {
        heading(ui, None, "TOUCH-UP", None);
        let mut picked = None;
        ui.horizontal(|ui| {
            let fx = &self.settings.effects;
            for (label, [smooth, under_eye, bright_eyes]) in TOUCH_UPS {
                let on = fx.smooth == smooth && fx.under_eye == under_eye && fx.bright_eyes == bright_eyes;
                if chip(ui, None, label, on, 12.0) {
                    picked = Some(Effects { smooth, under_eye, bright_eyes, ..fx.clone() });
                }
            }
        });
        if let Some(face) = picked {
            self.wear(face);
        }
        let fx = &mut self.settings.effects;
        let rows = [("Smooth skin", &mut fx.smooth), ("Brighten", &mut fx.brighten), ("Dark circles", &mut fx.under_eye), ("Bright eyes", &mut fx.bright_eyes)];
        for (label, value) in rows {
            ui.horizontal(|ui| {
                ui.add_space(ui.spacing().interact_size.x + ui.spacing().item_spacing.x);
                self.unsaved |= strength(ui, value, label);
            });
        }
    }

    fn make_up(&mut self, ui: &mut egui::Ui) {
        heading(ui, None, "MAKE-UP", None);
        let fx = &mut self.settings.effects;
        let rows = [
            ("Lip colour", &mut fx.lips, Some(&mut fx.lip_colour)),
            ("Blush", &mut fx.blush, Some(&mut fx.blush_colour)),
            ("Eyeshadow", &mut fx.shadow, Some(&mut fx.shadow_colour)),
            ("Eyeliner", &mut fx.liner, None),
            ("Lashes", &mut fx.lashes, None),
            ("Brows", &mut fx.brows, None),
        ];
        for (label, value, colour) in rows {
            ui.horizontal(|ui| {
                match colour {
                    Some(c) => self.unsaved |= ui.color_edit_button_srgb(c).on_hover_text("Choose the colour").changed(),
                    None => ui.add_space(ui.spacing().interact_size.x + ui.spacing().item_spacing.x),
                }
                self.unsaved |= strength(ui, value, label);
            });
        }
    }

    pub(super) fn face_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (section, label) in SECTIONS {
                if chip(ui, None, label, self.face_section == section, 12.0) {
                    self.face_section = section;
                    self.to_top = Some(Tab::Face);
                }
            }
        });
        ui.add_space(8.0);
        list(Tab::Face, &mut self.to_top).show(ui, |ui| {
            self.effects_status(ui);
            match self.face_section {
                FaceSection::Looks => {
                    self.favorite_looks(ui);
                    self.all_looks(ui);
                }
                FaceSection::Adjust => {
                    ui.spacing_mut().slider_width = 220.0;
                    self.touch_up(ui);
                    ui.add_space(12.0);
                    self.make_up(ui);
                    ui.add_space(12.0);
                    self.save_row(ui);
                }
                FaceSection::Mine => self.my_looks(ui),
            }
            ui.add_space(12.0);
        });
    }

    /// What Vision is seeing, in words.
    pub(super) fn effects_status(&self, ui: &mut egui::Ui) {
        let (text, is_error) = match &self.effects_error {
            Some(e) => (e.clone(), true),
            None => status_text(&self.settings.effects, self.studio.status(), self.camera_on()),
        };
        // Nothing to say: no line at all.
        if text.is_empty() {
            return;
        }
        ui.label(RichText::new(text).size(12.0).color(if is_error { pal().bad } else { pal().muted }));
    }
}

/// Whether going from `before` to `after` throws away face settings that no card brings back.
fn lost(before: &Effects, after: &Effects, saved: &[SavedLook]) -> bool {
    before.touches_face() && !before.same_face(after) && face_name(before) == "Custom" && !saved.iter().any(|look| before.same_face(&look.effects))
}

/// What a click on saved look `i` does to the list; returns the look to put on.
/// Deleting takes a second click on the same look.
fn picked_saved(looks: &mut Vec<SavedLook>, asked: &mut Option<Doomed>, i: usize, picked: Picked) -> Option<Effects> {
    let confirmed = asked.take() == Some(Doomed::Look(i));
    let look = looks.get_mut(i)?;
    match picked {
        Picked::Use => return Some(look.effects.clone()),
        Picked::Heart => look.favorite = !look.favorite,
        Picked::Delete if confirmed => {
            looks.remove(i);
        }
        Picked::Delete => *asked = Some(Doomed::Look(i)),
    }
    None
}

/// One row of the sliders: its name, the rail filled up to the value, the value.
fn strength(ui: &mut egui::Ui, value: &mut f32, label: &str) -> bool {
    let cell = egui::vec2(SLIDER_NAME, ui.spacing().interact_size.y);
    let name = ui.allocate_ui_with_layout(cell, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(SLIDER_NAME);
        ui.label(label)
    });
    let slider = egui::Slider::new(value, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0));
    crate::theme::rail(ui, |ui| ui.add(slider)).labelled_by(name.inner.id).changed()
}

fn status_text(fx: &Effects, seen: Option<Result<(usize, bool), String>>, camera_on: bool) -> (String, bool) {
    match seen {
        _ if fx.is_off() => ("Face and background are left as they are.".into(), false),
        _ if !camera_on => ("Shown on a sample picture. Start the camera to see yourself.".into(), false),
        None => ("Looking for you…".into(), false),
        Some(Err(e)) => (e, true),
        // Whether a face is in view can change from one picture to the next, and a line that came
        // and went with it would move the list under it each time.
        Some(Ok(_)) if fx.touches_face() => (String::new(), false),
        Some(Ok(_)) => ("Following your outline.".into(), false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::Background;

    #[test]
    fn a_saved_look_is_a_favorite_on_one_click_and_deleted_only_on_the_second() {
        let named = |name: &str| SavedLook { name: name.into(), ..Default::default() };
        let mut looks = vec![named("a"), named("b")];
        let mut asked = None;
        picked_saved(&mut looks, &mut asked, 1, Picked::Heart);
        assert!(looks[1].favorite);
        picked_saved(&mut looks, &mut asked, 0, Picked::Delete);
        assert_eq!((looks.len(), &asked), (2, &Some(Doomed::Look(0))));
        // Doing anything else takes the question back.
        assert!(picked_saved(&mut looks, &mut asked, 1, Picked::Use).is_some());
        picked_saved(&mut looks, &mut asked, 0, Picked::Delete);
        assert_eq!(looks.len(), 2);
        picked_saved(&mut looks, &mut asked, 0, Picked::Delete);
        assert_eq!((looks.len(), looks[0].name.as_str(), asked), (1, "b", None));
    }

    #[test]
    fn only_hand_made_settings_are_offered_again() {
        let ready = ready_made(&Background::Keep).next().map(|(_, f)| f).unwrap_or_default();
        let hand = Effects { liner: 0.77, ..ready.clone() };
        assert!(lost(&hand, &ready, &[]));
        assert!(lost(&hand, &Effects::default(), &[]));
        // A ready-made look or a saved one is a click away, and nothing changed loses nothing.
        assert!(!lost(&ready, &Effects::default(), &[]));
        assert!(!lost(&hand, &ready, &[SavedLook { name: "mine".into(), effects: hand.clone(), favorite: false }]));
        assert!(!lost(&hand, &hand, &[]));
        assert!(!lost(&Effects::default(), &ready, &[]));
    }

    #[test]
    fn no_line_comes_and_goes_with_the_face() {
        let fx = ready_made(&Background::Keep).next().map(|(_, f)| f).unwrap_or_default();
        assert_eq!(status_text(&fx, Some(Ok((0, false))), true), status_text(&fx, Some(Ok((1, false))), true));
        assert_eq!(status_text(&fx, Some(Ok((0, false))), true).0, "");
        assert_eq!(status_text(&Effects::default(), None, true).0, "Face and background are left as they are.");
        assert!(status_text(&fx, Some(Err("boom".into())), true).1);
    }
    fn face_window() -> egui_kittest::Harness<'static, App> {
        crate::app::test_window(|ui, app| app.face_tab(ui))
    }

    fn first_look() -> (String, Effects) {
        ready_made(&Background::Keep).next().map(|(n, f)| (n.to_string(), f)).unwrap_or_else(|| ("?".into(), Effects::default()))
    }

    #[test]
    fn the_sections_switch() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = face_window();
        window.step();
        window.get_by_label("Adjust").click();
        window.step();
        assert_eq!(window.state().face_section, FaceSection::Adjust);
        window.get_by_label("My looks").click();
        window.step();
        assert_eq!(window.state().face_section, FaceSection::Mine);
        window.get_by_label("Looks").click();
        window.step();
        assert_eq!(window.state().face_section, FaceSection::Looks);
        Ok(())
    }

    #[test]
    fn a_look_card_puts_the_look_on_and_a_second_click_takes_it_off() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = face_window();
        window.step();
        window.step();
        let (name, look) = first_look();
        window.get_by_label(name.as_str()).click();
        window.step();
        assert!(window.state().settings.effects.same_face(&look), "worn");
        window.get_by_label(name.as_str()).click();
        window.step();
        assert!(!window.state().settings.effects.touches_face(), "off again");
        Ok(())
    }

    #[test]
    fn the_heart_marks_a_ready_made_look() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = face_window();
        window.step();
        window.step();
        let (name, _) = first_look();
        window.get_by_label(format!("Add {name} to Favorites").as_str()).click();
        window.step();
        assert_eq!(window.state().settings.favorite_looks, [name.clone()]);
        window.step();
        window.step();
        window.get_all_by_label(format!("Remove {name} from Favorites").as_str()).next().ok_or("a heart")?.click();
        window.step();
        assert!(window.state().settings.favorite_looks.is_empty());
        Ok(())
    }

    #[test]
    fn the_bare_card_takes_everything_off() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = face_window();
        let (_, look) = first_look();
        window.state_mut().settings.effects = look;
        window.step();
        window.step();
        window.get_by_label("None").click();
        window.step();
        assert!(!window.state().settings.effects.touches_face());
        Ok(())
    }

    #[test]
    fn replacing_hand_made_settings_offers_them_back() {
        let mut window = face_window();
        let (_, look) = first_look();
        let hand = Effects { liner: 0.77, ..Default::default() };
        window.state_mut().settings.effects = hand.clone();
        window.state_mut().wear(look);
        let texts = window.state().messages.texts();
        assert!(texts.iter().any(|t| t.contains("replaced")), "{texts:?}");
    }

    #[test]
    fn a_touch_up_chip_sets_its_three_sliders() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = face_window();
        window.state_mut().face_section = FaceSection::Adjust;
        window.step();
        let (label, [smooth, under_eye, bright_eyes]) = TOUCH_UPS[1];
        window.get_by_label(label).click();
        window.step();
        let fx = &window.state().settings.effects;
        assert_eq!((fx.smooth, fx.under_eye, fx.bright_eyes), (smooth, under_eye, bright_eyes));
        Ok(())
    }

    #[test]
    fn saving_is_offered_once_a_face_setting_is_on() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = face_window();
        window.state_mut().face_section = FaceSection::Adjust;
        window.step();
        let (_, look) = first_look();
        window.state_mut().settings.effects = look;
        window.state_mut().look_name = "mine".into();
        window.step();
        window.get_by_label("Save").click();
        window.step();
        assert_eq!(window.state().settings.saved_looks.len(), 1);
        assert_eq!(window.state().settings.saved_looks[0].name, "mine");
        assert!(window.state().look_name.is_empty());
        Ok(())
    }

    #[test]
    fn enter_in_the_name_field_saves_too() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = face_window();
        window.state_mut().face_section = FaceSection::Adjust;
        let (_, look) = first_look();
        window.state_mut().settings.effects = look;
        window.step();
        let field = window.get_by_label("Saved look name");
        field.click();
        field.type_text("evening");
        window.step();
        window.input_mut().events.push(egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() });
        window.step();
        assert_eq!(window.state().settings.saved_looks.len(), 1);
        Ok(())
    }

    #[test]
    fn the_empty_mine_list_points_to_adjust() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = face_window();
        window.state_mut().face_section = FaceSection::Mine;
        window.step();
        window.get_by_label("Open Adjust").click();
        window.step();
        assert_eq!(window.state().face_section, FaceSection::Adjust);
        Ok(())
    }

    #[test]
    fn a_saved_look_is_worn_favorited_and_deleted_from_the_mine_list() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = face_window();
        let (_, look) = first_look();
        window.state_mut().settings.saved_looks = vec![SavedLook { name: "mine".into(), effects: look.clone(), favorite: false }];
        window.state_mut().face_section = FaceSection::Mine;
        window.step();
        window.step();
        // Wear it.
        window.get_by_label("mine").click();
        window.step();
        assert!(window.state().settings.effects.same_face(&look), "worn");
        // Favorite it.
        window.get_by_label("Add mine to Favorites").click();
        window.step();
        assert!(window.state().settings.saved_looks[0].favorite);
        // Deleting takes two clicks on the cross.
        window.get_by_label("Delete mine").click();
        window.step();
        assert_eq!(window.state().settings.saved_looks.len(), 1, "only asked so far");
        window.get_by_label("Delete mine").click();
        window.step();
        assert!(window.state().settings.saved_looks.is_empty(), "gone");
        Ok(())
    }

    #[test]
    fn a_worn_saved_look_comes_off_on_a_second_click() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = face_window();
        let (_, look) = first_look();
        window.state_mut().settings.saved_looks = vec![SavedLook { name: "mine".into(), effects: look.clone(), favorite: false }];
        window.state_mut().face_section = FaceSection::Mine;
        window.state_mut().settings.effects = look;
        window.step();
        window.step();
        window.get_by_label("mine").click();
        window.step();
        assert!(!window.state().settings.effects.touches_face());
        Ok(())
    }

    #[test]
    fn what_is_lost_is_named_and_nothing_else() {
        let before = Effects { liner: 0.7, ..Default::default() };
        let after = Effects::default();
        assert!(lost(&before, &after, &[]));
        assert!(!lost(&before, &before, &[]));
    }

    #[test]
    fn the_status_line_covers_the_camera_states() {
        let fx = Effects { liner: 0.7, ..Default::default() };
        assert_eq!(status_text(&fx, None, false).0, "Shown on a sample picture. Start the camera to see yourself.");
        assert_eq!(status_text(&fx, None, true).0, "Looking for you…");
        assert_eq!(status_text(&Effects { background: Background::Blur, ..Default::default() }, Some(Ok((1, true))), true).0, "Following your outline.");
    }

    #[test]
    fn an_effects_error_is_shown_as_one() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = face_window();
        window.state_mut().effects_error = Some("vision broke".into());
        window.step();
        assert!(window.query_by_label("vision broke").is_some());
        Ok(())
    }
}

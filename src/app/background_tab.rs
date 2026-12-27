//! The Background tab: favorites first, then keep the room, blur it, or show a picture.

use super::cards::{Keeper, Card, Picked, SCENE_SHAPE, card, gap, grid, picture_area};
use super::delete::Doomed;
use super::gallery::{chip, heading, list};
use super::online_tab::ONLINE_KIND;
use super::{App, Tab, stand_in};
use crate::effects::{self, Background};
use crate::icons;
use eframe::egui;

/// (folder under `assets/backgrounds/`, icon, label)
const SCENE_KINDS: [(&str, &str, &str); 4] = [("nature", icons::TREE, "Nature"), ("city", icons::BUILDINGS, "City"), ("room", icons::COUCH, "Room"), ("fantasy", icons::ROCKET, "Fantasy")];

/// The kind of the person's own pictures; unlike the others it has no folder under `assets/`.
const OWN_KIND: (&str, &str, &str) = ("mine", icons::IMAGES, "My pictures");

/// Every kind the list can be narrowed to, as the chips show them.
pub(super) fn kinds() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    SCENE_KINDS.into_iter().chain([OWN_KIND])
}

/// Small pictures decoded per frame, so that opening the tab does not stall.
const NEW_PER_FRAME: usize = 3;
/// The size of those pictures: enough for the widest card on a sharp screen.
const PIXELS: [usize; 2] = [414, 228];

/// "tropical-island" → "Tropical Island".
fn title(id: &str) -> String {
    let capital = |word: &str| word.chars().take(1).flat_map(char::to_uppercase).chain(word.chars().skip(1)).collect::<String>();
    id.split('-').map(capital).collect::<Vec<_>>().join(" ")
}

/// Whether `choice` is listed under the chosen kind: everything when none is chosen, else only what
/// is of that kind.
fn of_kind(choice: &Background, kind: Option<&str>) -> bool {
    match (kind, choice) {
        (None, _) => true,
        (Some(kind), Background::Own(_)) => kind == OWN_KIND.0,
        (Some(kind), Background::Scene(id)) => effects::SCENES.iter().any(|(k, scene, _)| *k == kind && *scene == id.as_str()),
        (Some(_), Background::Keep | Background::Blur) => false,
    }
}

pub(super) fn background_name(choice: &Background) -> String {
    match choice {
        Background::Keep => "None".into(),
        Background::Blur => "Blur".into(),
        Background::Scene(id) => title(id),
        Background::Own(_) => "My Picture".into(),
    }
}

impl App {
    /// Keep the choice in the favorite backgrounds, or take it off again: the list the tab
    /// and the side panel both edit.
    pub(super) fn toggle_favorite_background(&mut self, choice: &Background) {
        let list = &mut self.settings.favorite_backgrounds;
        match list.iter().position(|x| x == choice) {
            Some(i) => {
                list.remove(i);
            }
            None => list.push(choice.clone()),
        }
        self.unsaved = true;
    }

    /// The sample picture as the room looks (`blur` false) or blurred, so the two room cards show
    /// what they do; loaded once.
    fn room_thumb(&mut self, ctx: &egui::Context, key: &'static str, blur: bool) -> Result<egui::TextureHandle, &'static str> {
        if let Some(known) = self.background_thumbs.get(key) {
            return known.clone().ok_or("Can't open");
        }
        let (w, h, portrait) = stand_in::large();
        let loaded = image::RgbImage::from_raw(*w as u32, *h as u32, portrait.clone()).map(|full| {
            let small = image::DynamicImage::ImageRgb8(full).resize_to_fill(PIXELS[0] as u32, PIXELS[1] as u32, image::imageops::FilterType::Triangle).to_rgb8();
            let shown = if blur { image::imageops::blur(&small, 7.5) } else { small };
            ctx.load_texture(key, egui::ColorImage::from_rgb(PIXELS, shown.as_raw()), egui::TextureOptions::LINEAR)
        });
        self.background_thumbs.insert(key.to_string(), loaded.clone());
        loaded.ok_or("Can't open")
    }

    /// The small picture of a scene, loaded once; `Err` holds the word shown instead.
    fn background_thumb(&mut self, ctx: &egui::Context, choice: &Background, budget: &mut usize) -> Result<egui::TextureHandle, &'static str> {
        let id = match choice {
            Background::Keep => return self.room_thumb(ctx, "keep", false),
            Background::Blur => return self.room_thumb(ctx, "blur", true),
            Background::Scene(id) | Background::Own(id) => id,
        };
        if let Some(known) = self.background_thumbs.get(id) {
            return known.clone().ok_or("Can't open");
        }
        if *budget == 0 {
            ctx.request_repaint();
            return Err("…");
        }
        *budget -= 1;
        let loaded = match effects::background_picture(choice) {
            Ok(p) => p.and_then(|p| image::RgbImage::from_raw(p.width as u32, p.height as u32, p.rgb)).map(|full| {
                // Cut to the card's shape, then shrink.
                let small = image::DynamicImage::ImageRgb8(full).resize_to_fill(PIXELS[0] as u32, PIXELS[1] as u32, image::imageops::FilterType::Triangle).to_rgb8();
                ctx.load_texture(id.clone(), egui::ColorImage::from_rgb(PIXELS, small.as_raw()), egui::TextureOptions::LINEAR)
            }),
            Err(e) => {
                eprintln!("background: {e}");
                None
            }
        };
        self.background_thumbs.insert(id.clone(), loaded.clone());
        loaded.ok_or("Can't open")
    }

    /// `add`: begin the grid with the card that asks for a picture of the person's own.
    /// `section` tells apart the two cards of a background that is listed twice.
    fn background_cards(&mut self, ui: &mut egui::Ui, section: &'static str, choices: &[Background], add: bool, budget: &mut usize) {
        let picture_size = Some(picture_area(grid(ui).1, SCENE_SHAPE));
        ui.horizontal_wrapped(|ui| {
            gap(ui);
            if add {
                self.add_picture_card(ui, picture_size);
            }
            let ctx = ui.ctx().clone();
            for choice in choices {
                let thumb = self.background_thumb(&ctx, choice, budget);
                let liked = self.settings.favorite_backgrounds.contains(choice);
                let name = background_name(choice);
                // Only the person's own pictures can be deleted.
                let own = match choice {
                    Background::Own(file) => Some(file),
                    _ => None,
                };
                let c = Card {
                    live: false,
                    detail: "",
            badge: None,
                    name: &name,
                    on: self.settings.effects.background == *choice,
                    favorite: (*choice != Background::Keep).then_some(liked),
                    picture: Some(thumb.as_ref().map_err(|word| *word)),
                    picture_size,
                    delete: own.map(|file| self.delete_asked == Some(Doomed::Picture(file.clone()))),
                    keeper: Keeper::Heart,
                };
                let picked = card(ui, egui::Id::unique(("background", section, choice)), c);
                // Doing anything else takes the delete question back.
                if matches!(picked, Some(Picked::Use | Picked::Heart)) {
                    self.delete_asked = None;
                }
                match picked {
                    Some(Picked::Use) => {
                        // A click on the background already in use takes it off again.
                        let off = self.settings.effects.background == *choice;
                        self.choose_background(if off { Background::Keep } else { choice.clone() });
                    }
                    Some(Picked::Heart) => self.toggle_favorite_background(choice),
                    Some(Picked::Delete) => {
                        if let Some(file) = own {
                            self.delete_picture(file);
                        }
                    }
                    None => {}
                }
            }
        });
    }

    fn scene_kinds_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if chip(ui, None, "All", self.scene_kind.is_none(), 12.0) {
                self.scene_kind = None;
                self.to_top = Some(Tab::Background);
            }
            for (key, icon, label) in kinds() {
                if chip(ui, Some(icon), label, self.scene_kind == Some(key), 12.0) {
                    self.scene_kind = Some(key);
                    self.to_top = Some(Tab::Background);
                }
            }
            if chip(ui, Some(icons::GLOBE), "Online", self.scene_kind == Some(ONLINE_KIND), 12.0) {
                self.scene_kind = Some(ONLINE_KIND);
                self.to_top = Some(Tab::Background);
            }
        });
    }

    /// The "+" card: asks for a picture of the person's own and uses it as the background.
    fn add_picture_card(&mut self, ui: &mut egui::Ui, picture_size: Option<[f32; 2]>) {
        let add = Card { name: "Add picture", picture: Some(Err(icons::PLUS)), picture_size, ..Card::default() };
        if let Some(Picked::Use) = card(ui, egui::Id::unique("add-picture"), add) {
            self.add_own_picture();
        }
    }

    fn add_own_picture(&mut self) {
        let Some(path) = effects::choose_picture() else { return };
        self.use_own_picture(&path);
    }

    fn use_own_picture(&mut self, path: &std::path::Path) {
        match effects::keep_picture(path) {
            Ok(name) => {
                self.choose_background(Background::Own(name));
                // Under a kind of scene the new picture would be out of sight.
                if self.scene_kind.is_some() {
                    self.scene_kind = Some(OWN_KIND.0);
                }
            }
            Err(e) => self.say_error(e),
        }
    }

    pub(super) fn background_tab(&mut self, ui: &mut egui::Ui) {
        self.expire_delete_question(ui);
        self.scene_kinds_row(ui);
        ui.add_space(8.0);
        if self.scene_kind == Some(ONLINE_KIND) {
            return self.online_panel(ui);
        }
        list(Tab::Background, &mut self.to_top).show(ui, |ui| {
            self.effects_status(ui);
            let mut budget = NEW_PER_FRAME;
            let kind = self.scene_kind;
            let favorites: Vec<Background> = self.settings.favorite_backgrounds.iter().filter(|b| of_kind(b, kind)).cloned().collect();
            if !favorites.is_empty() {
                heading(ui, Some(icons::filled(icons::HEART)), "FAVORITES", Some(favorites.len()));
                self.background_cards(ui, "favorites", &favorites, false, &mut budget);
                ui.add_space(12.0);
            }
            // Keeping or blurring the room belongs to no kind of scene; the person's own pictures come next.
            let room = [Background::Keep, Background::Blur].into_iter();
            let own = effects::own_pictures().into_iter().map(Background::Own);
            let scenes = effects::SCENES.iter().map(|(_, id, _)| Background::Scene((*id).to_string()));
            let shown: Vec<Background> = room.chain(own).chain(scenes).filter(|b| of_kind(b, kind)).collect();
            let title = kinds().find(|k| Some(k.0) == kind).map_or("ALL BACKGROUNDS".to_string(), |k| k.2.to_uppercase());
            heading(ui, None, &title, Some(shown.iter().filter(|b| **b != Background::Keep).count()));
            self.background_cards(ui, "all", &shown, true, &mut budget);
            ui.add_space(12.0);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn a_card_puts_its_background_on_and_a_second_click_takes_it_off() {
        let mut window = crate::app::test_window(|ui, app| app.background_tab(ui));
        for (click, after) in [("Blur", Background::Blur), ("Blur", Background::Keep)] {
            window.get_by_label(click).click();
            window.step();
            assert_eq!(window.state().settings.effects.background, after);
        }
    }

    #[test]
    fn the_online_chip_opens_the_search() {
        let mut window = crate::app::test_window(|ui, app| app.background_tab(ui));
        window.get_by_label("Online").click();
        window.step();
        window.step();
        assert_eq!(window.state().scene_kind, Some(ONLINE_KIND));
        window.get_by_label("Search");
    }

    #[test]
    fn an_added_picture_is_used_and_shown_with_the_others_of_its_kind() -> Result<(), Box<dyn std::error::Error>> {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.scene_kind = Some("nature");
        let file = std::env::temp_dir().join(format!("kaleidocraft-added-{}.jpg", std::process::id()));
        std::fs::write(&file, crate::online::stand_in::jpeg(32, 18))?;
        app.use_own_picture(&file);
        std::fs::remove_file(&file)?;
        let Background::Own(name) = app.settings.effects.background.clone() else { return Err("no picture in use".into()) };
        effects::remove_picture(&name)?;
        assert_eq!((app.scene_kind, app.unsaved), (Some(OWN_KIND.0), true));
        // Without a kind chosen, all are shown already.
        app.scene_kind = None;
        app.use_own_picture(&file);
        assert!(app.messages.texts().iter().any(|text| text.starts_with("Can't read that picture")));
        assert_eq!(app.scene_kind, None);
        Ok(())
    }

    #[test]
    fn a_kind_lists_its_own_scenes_only() {
        let (kind, id, _) = effects::SCENES[0];
        let scene = Background::Scene(id.to_string());
        assert!(of_kind(&scene, None) && of_kind(&scene, Some(kind)) && of_kind(&Background::Blur, None));
        assert!(!of_kind(&scene, Some("another")) && !of_kind(&Background::Blur, Some(kind)));
    }

    #[test]
    fn the_persons_own_pictures_are_a_kind_of_their_own() {
        let (scene_kind, id, _) = effects::SCENES[0];
        let own = Background::Own("a.jpg".into());
        assert!(of_kind(&own, None) && of_kind(&own, Some(OWN_KIND.0)));
        assert!(!of_kind(&own, Some(scene_kind)));
        assert!(!of_kind(&Background::Scene(id.to_string()), Some(OWN_KIND.0)) && !of_kind(&Background::Blur, Some(OWN_KIND.0)));
        assert_eq!(kinds().last().map(|k| k.0), Some(OWN_KIND.0));
    }
}

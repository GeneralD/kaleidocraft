//! The Background tab: favorites first, then keep the room, blur it, or show a built-in scene.

use super::cards::{Card, Picked, card, gap};
use super::{App, stand_in};
use super::gallery::{chip, heading};
use crate::effects::{self, Background};
use crate::icons;
use eframe::egui;

/// (folder under `assets/backgrounds/`, icon, label)
pub(super) const SCENE_KINDS: [(&str, &str, &str); 4] =
    [("nature", icons::TREE, "Nature"), ("city", icons::BUILDINGS, "City"), ("room", icons::COUCH, "Room"), ("fantasy", icons::ROCKET, "Fantasy")];

/// Small pictures decoded per frame, so that opening the tab does not stall.
const NEW_PER_FRAME: usize = 3;

/// "tropical-island" → "Tropical Island".
fn title(id: &str) -> String {
    let capital = |word: &str| word.chars().take(1).flat_map(char::to_uppercase).chain(word.chars().skip(1)).collect::<String>();
    id.split('-').map(capital).collect::<Vec<_>>().join(" ")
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
    /// The sample picture as the room looks (`blur` false) or blurred, so the two room cards show
    /// what they do; loaded once.
    fn room_thumb(&mut self, ctx: &egui::Context, key: &'static str, blur: bool) -> Result<egui::TextureHandle, &'static str> {
        if let Some(known) = self.background_thumbs.get(key) {
            return known.clone().ok_or("Can't open");
        }
        let (w, h, portrait) = stand_in::large();
        let loaded = image::RgbImage::from_raw(*w as u32, *h as u32, portrait.clone()).map(|full| {
            let small = image::DynamicImage::ImageRgb8(full).resize_to_fill(276, 152, image::imageops::FilterType::Triangle).to_rgb8();
            let shown = if blur { image::imageops::blur(&small, 5.0) } else { small };
            ctx.load_texture(key, egui::ColorImage::from_rgb([276, 152], shown.as_raw()), egui::TextureOptions::LINEAR)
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
                let small = image::DynamicImage::ImageRgb8(full).resize_to_fill(276, 152, image::imageops::FilterType::Triangle).to_rgb8();
                ctx.load_texture(id.clone(), egui::ColorImage::from_rgb([276, 152], small.as_raw()), egui::TextureOptions::LINEAR)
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
    fn background_cards(&mut self, ui: &mut egui::Ui, choices: &[Background], add: bool, budget: &mut usize) {
        ui.horizontal_wrapped(|ui| {
            gap(ui);
            if add {
                self.add_picture_card(ui);
            }
            let ctx = ui.ctx().clone();
            for choice in choices {
                let thumb = self.background_thumb(&ctx, choice, budget);
                let liked = self.settings.favorite_backgrounds.contains(choice);
                let name = background_name(choice);
                let c = Card {
                    name: &name,
                    on: self.settings.effects.background == *choice,
                    favorite: (*choice != Background::Keep).then_some(liked),
                    picture: Some(thumb.as_ref().map_err(|word| *word)),
                    ..Card::default()
                };
                match card(ui, c) {
                    Some(Picked::Use) => {
                        // A click on the background already in use takes it off again.
                        let off = self.settings.effects.background == *choice;
                        self.settings.effects.background = if off { Background::Keep } else { choice.clone() };
                        self.unsaved = true;
                    }
                    Some(Picked::Heart) => {
                        let list = &mut self.settings.favorite_backgrounds;
                        match list.iter().position(|x| x == choice) {
                            Some(i) => {
                                list.remove(i);
                            }
                            None => list.push(choice.clone()),
                        }
                        self.unsaved = true;
                    }
                    Some(Picked::Delete) | None => {}
                }
            }
        });
    }

    fn scene_kinds_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if chip(ui, None, "All", self.scene_kind.is_none(), 12.0) {
                self.scene_kind = None;
            }
            for (key, icon, label) in SCENE_KINDS {
                if chip(ui, Some(icon), label, self.scene_kind == Some(key), 12.0) {
                    self.scene_kind = Some(key);
                }
            }
        });
    }

    /// The "+" card: asks for a picture of the person's own and uses it as the background.
    fn add_picture_card(&mut self, ui: &mut egui::Ui) {
        let add = Card { name: "Add picture", picture: Some(Err(icons::PLUS)), ..Card::default() };
        if let Some(Picked::Use) = card(ui, add) {
            self.add_own_picture();
        }
    }

    fn add_own_picture(&mut self) {
        let Some(path) = effects::choose_picture() else { return };
        match effects::keep_picture(&path) {
            Ok(name) => {
                self.settings.effects.background = Background::Own(name);
                self.unsaved = true;
            }
            Err(e) => self.say_error(e),
        }
    }

    pub(super) fn background_tab(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("background").auto_shrink([false, false]).show(ui, |ui| {
            self.effects_status(ui);
            ui.add_space(8.0);
            let mut budget = NEW_PER_FRAME;
            if !self.settings.favorite_backgrounds.is_empty() {
                let favorites = self.settings.favorite_backgrounds.clone();
                heading(ui, Some(icons::filled(icons::HEART)), "FAVORITES", Some(favorites.len()));
                self.background_cards(ui, &favorites, false, &mut budget);
                ui.add_space(12.0);
            }
            self.scene_kinds_row(ui);
            ui.add_space(8.0);
            // Keeping or blurring the room belongs to no kind of scene; the person's own pictures come next.
            let room = [Background::Keep, Background::Blur].into_iter().filter(|_| self.scene_kind.is_none());
            let own = effects::own_pictures().into_iter().map(Background::Own).filter(|_| self.scene_kind.is_none());
            let scenes = effects::SCENES.iter().filter(|(kind, _, _)| self.scene_kind.is_none_or(|k| k == *kind));
            let shown: Vec<Background> = room.chain(own).chain(scenes.map(|(_, id, _)| Background::Scene((*id).to_string()))).collect();
            let title = SCENE_KINDS.iter().find(|k| Some(k.0) == self.scene_kind).map_or("ALL BACKGROUNDS".to_string(), |k| k.2.to_uppercase());
            heading(ui, None, &title, Some(shown.iter().filter(|b| **b != Background::Keep).count()));
            self.background_cards(ui, &shown, true, &mut budget);
            ui.add_space(12.0);
        });
    }
}

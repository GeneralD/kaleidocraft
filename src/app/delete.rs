//! Deleting something the person made: the cross on its card asks first, a second click deletes.

use super::App;
use crate::effects::{self, Background};
use crate::settings::Settings;
use eframe::egui;
use std::time::{Duration, Instant};

/// How long a clicked delete cross waits for the second click.
const QUESTION: Duration = Duration::from_secs(3);

/// What a delete cross was clicked once for.
#[derive(PartialEq, Debug)]
pub(super) enum Doomed {
    /// A saved look, by its place in the list.
    Look(usize),
    /// A picture the person added, by its file name.
    Picture(String),
    /// A Decoy clip, by its id.
    Clip(String),
}

/// A click on a delete cross for `doomed`: the first one only asks, the second one confirms.
/// `true` when it was the second.
pub(super) fn confirmed(asked: &mut Option<Doomed>, doomed: Doomed) -> bool {
    let second = asked.take().as_ref() == Some(&doomed);
    if !second {
        *asked = Some(doomed);
    }
    second
}

/// Take a deleted picture out of everything that names it. Where it was in use the room is
/// blurred, not shown sharp: other people may be watching.
fn forget_picture(settings: &mut Settings, name: &str) {
    let gone = Background::Own(name.to_string());
    settings.favorite_backgrounds.retain(|kept| *kept != gone);
    if settings.effects.background == gone {
        settings.effects.background = Background::Blur;
    }
}

/// A click on the cross of picture `name`: the first one only asks, the second one throws the
/// file away with `remove`. `true` when the picture is gone.
fn picture_clicked(
    asked: &mut Option<Doomed>,
    settings: &mut Settings,
    name: &str,
    remove: impl FnOnce(&str) -> Result<(), String>,
) -> Result<bool, String> {
    if !confirmed(asked, Doomed::Picture(name.to_string())) {
        return Ok(false);
    }
    remove(name)?;
    forget_picture(settings, name);
    Ok(true)
}

impl App {
    /// Take the question back once it has waited too long, or on Escape.
    pub(super) fn expire_delete_question(&mut self, ui: &egui::Ui) {
        if self.delete_asked.is_none() {
            return;
        }
        if self.delete_asked_at.elapsed() > QUESTION
            || ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.delete_asked = None;
        } else {
            ui.ctx().request_repaint_after(QUESTION);
        }
    }

    /// The cross on the card of an added picture was clicked.
    pub(super) fn delete_picture(&mut self, name: &str) {
        match picture_clicked(
            &mut self.delete_asked,
            &mut self.settings,
            name,
            effects::remove_picture,
        ) {
            Ok(true) => {
                self.background_thumbs.remove(name);
                self.unsaved = true;
            }
            Ok(false) => self.delete_asked_at = Instant::now(),
            Err(e) => self.say_error(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings_using(name: &str) -> Settings {
        let own = Background::Own(name.to_string());
        let mut settings = Settings {
            favorite_backgrounds: vec![Background::Blur, own.clone()],
            ..Settings::default()
        };
        settings.effects.background = own;
        settings
    }

    #[test]
    fn a_picture_is_deleted_only_on_the_second_click() {
        let mut settings = settings_using("a.jpg");
        // The question about something else does not count for this picture.
        let mut asked = Some(Doomed::Picture("b.jpg".into()));
        let never = |_: &str| Err("asked only".to_string());
        assert_eq!(
            picture_clicked(&mut asked, &mut settings, "a.jpg", never),
            Ok(false)
        );
        assert_eq!(asked, Some(Doomed::Picture("a.jpg".into())));
        assert_eq!(settings.effects.background, Background::Own("a.jpg".into()));
        let mut removed = String::new();
        let remove = |name: &str| {
            removed = name.to_string();
            Ok(())
        };
        assert_eq!(
            picture_clicked(&mut asked, &mut settings, "a.jpg", remove),
            Ok(true)
        );
        assert_eq!((removed.as_str(), asked), ("a.jpg", None));
    }

    #[test]
    fn a_deleted_picture_leaves_the_room_blurred_and_no_favorite_behind() {
        let mut settings = settings_using("a.jpg");
        forget_picture(&mut settings, "a.jpg");
        assert_eq!(settings.effects.background, Background::Blur);
        assert_eq!(settings.favorite_backgrounds, [Background::Blur]);
        // A picture that is not in use leaves the background alone.
        settings.effects.background = Background::Keep;
        forget_picture(&mut settings, "b.jpg");
        assert_eq!(settings.effects.background, Background::Keep);
    }

    #[test]
    fn a_picture_that_could_not_be_removed_stays() {
        let mut settings = settings_using("a.jpg");
        let mut asked = Some(Doomed::Picture("a.jpg".into()));
        assert!(
            picture_clicked(&mut asked, &mut settings, "a.jpg", |_| Err("locked".into())).is_err()
        );
        assert_eq!(settings.effects.background, Background::Own("a.jpg".into()));
        assert_eq!(settings.favorite_backgrounds.len(), 2);
    }

    #[test]
    fn removing_a_picture_that_is_gone_is_not_an_error() {
        assert_eq!(effects::remove_picture("never-added.jpg"), Ok(()));
    }

    #[test]
    fn a_saved_name_that_is_a_path_is_not_read() -> Result<(), serde_json::Error> {
        let stored = serde_json::json!({ "Own": concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml") });
        assert!(serde_json::from_value::<crate::effects::Background>(stored)? == crate::effects::Background::Blur);
        Ok(())
    }

    #[test]
    fn only_a_bare_file_name_is_removed() {
        assert!(effects::remove_picture("/tmp/elsewhere.jpg").is_err());
        assert!(effects::remove_picture("../settings.json").is_err());
    }

    fn delete_test_app() -> crate::app::App {
        crate::app::test_window(|_, _| {}).into_state()
    }

    #[test]
    fn the_question_expires_after_the_wait_or_on_escape() {
        let ctx = egui::Context::default();
        let mut app = delete_test_app();
        // Nothing asked: nothing happens.
        ctx.run_ui(egui::RawInput::default(), |ui| app.expire_delete_question(ui)).textures_delta.clear();
        assert!(app.delete_asked.is_none());
        // Escape takes the question back.
        app.delete_asked = Some(Doomed::Picture("a.jpg".into()));
        app.delete_asked_at = Instant::now();
        let esc = egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        ctx.run_ui(egui::RawInput { events: vec![esc], ..Default::default() }, |ui| app.expire_delete_question(ui)).textures_delta.clear();
        assert!(app.delete_asked.is_none(), "escape takes the question back");
        // So does waiting too long.
        app.delete_asked = Some(Doomed::Picture("a.jpg".into()));
        app.delete_asked_at = Instant::now() - QUESTION - Duration::from_secs(1);
        ctx.run_ui(egui::RawInput::default(), |ui| app.expire_delete_question(ui)).textures_delta.clear();
        assert!(app.delete_asked.is_none(), "an old question is taken back");
    }

    #[test]
    fn a_second_click_deletes_the_picture_and_marks_unsaved() {
        let mut app = delete_test_app();
        app.settings = settings_using("gone.jpg");
        app.background_thumbs.insert("gone.jpg".into(), None);
        app.delete_picture("gone.jpg");
        assert_eq!(app.delete_asked, Some(Doomed::Picture("gone.jpg".into())), "the first click only asks");
        assert!(app.background_thumbs.contains_key("gone.jpg"));
        app.delete_picture("gone.jpg");
        assert!(app.delete_asked.is_none(), "the question is spent");
        assert!(!app.background_thumbs.contains_key("gone.jpg"), "the card is gone");
        assert!(app.unsaved, "the deletion is written when the pointer comes up");
        assert_eq!(app.settings.effects.background, Background::Blur, "the room is never shown sharp by mistake");
    }

    #[test]
    fn a_delete_that_is_refused_is_said_not_done() {
        let mut app = delete_test_app();
        app.settings = settings_using("x.jpg");
        app.delete_picture("/tmp/elsewhere.jpg");
        app.delete_picture("/tmp/elsewhere.jpg");
        assert!(app.messages.texts().iter().any(|t| t.contains("Not one of your pictures")), "the refusal reaches the person");
    }

}

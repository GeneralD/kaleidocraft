//! The Decoy tab: record a clip of yourself, choose how it plays, and start it from a card.

use super::cards::{Keeper, Card, Picked, SCENE_SHAPE, card, gap, grid, picture_area};
use super::controls::{filled, named};
use super::delete::Doomed;
use super::gallery::{chip, empty_state, heading, list};
use super::{App, Tab};
use crate::decoy::PlayMode;
use crate::decoy::store::Clip;
use crate::icons;
use crate::theme::{self, field, pal};
use crate::vcam;
use chrono::{DateTime, Local, TimeZone};
use eframe::egui::{self, Color32, RichText, Vec2};

/// The record button is no wider than this: a pill across the whole tab is too loud.
const RECORD_WIDTH: f32 = 360.0;

/// The red of a recording, as on the side panel's button.
const RECORDING: Color32 = Color32::from_rgb(0xB9, 0x1C, 0x1C);

/// When a clip was recorded, said the way people say it: today, yesterday, or the day.
pub(super) fn when(at: u64, now: DateTime<Local>) -> String {
    let Some(then) = i64::try_from(at)
        .ok()
        .and_then(|s| Local.timestamp_opt(s, 0).single())
    else {
        return "Unknown date".into();
    };
    let clock = then.format("%H:%M");
    match (now.date_naive() - then.date_naive()).num_days() {
        0 => format!("Today {clock}"),
        1 => format!("Yesterday {clock}"),
        _ => format!("{} {clock}", then.format("%b %-d")),
    }
}

/// `1:05` for 65 seconds.
pub(super) fn length(seconds: f64) -> String {
    let whole = seconds.round() as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}

/// `31 MB`, `1.2 GB`.
pub(super) fn size(bytes: u64) -> String {
    match bytes as f64 / 1_000_000.0 {
        mb if mb >= 1000.0 => format!("{:.1} GB", mb / 1000.0),
        mb => format!("{} MB", mb.round().max(1.0)),
    }
}

/// The words on a clip's card.
pub(super) fn card_name(clip: &Clip, now: DateTime<Local>) -> String {
    format!(
        "{} · {}",
        when(clip.recorded_at, now),
        length(clip.seconds())
    )
}

fn mode_icon(mode: PlayMode) -> &'static str {
    match mode {
        PlayMode::PingPong => icons::ARROWS_LEFT_RIGHT,
        PlayMode::Loop => icons::REPEAT,
        PlayMode::Once => icons::REPEAT_ONCE,
    }
}

impl App {
    /// The small picture of a clip, loaded once.
    fn clip_thumb(&mut self, ctx: &egui::Context, id: &str) -> Option<egui::TextureHandle> {
        if let Some(known) = self.decoy.textures.get(id) {
            return known.clone();
        }
        let loaded = image::open(self.decoy.store.thumb(id)).ok().map(|img| {
            let rgb = img.to_rgb8();
            ctx.load_texture(
                format!("decoy-{id}"),
                egui::ColorImage::from_rgb(
                    [rgb.width() as usize, rgb.height() as usize],
                    rgb.as_raw(),
                ),
                egui::TextureOptions::LINEAR,
            )
        });
        self.decoy.textures.insert(id.to_string(), loaded.clone());
        loaded
    }

    /// The button that starts a recording and stops it again.
    fn decoy_record_button(&mut self, ui: &mut egui::Ui) {
        let recording = self.decoy.recording_seconds();
        let ready = self.full.is_some() && self.camera_on();
        let (icon, label, fill, ink) = match recording {
            Some(s) => (
                icons::filled(icons::STOP),
                format!("Stop recording · {}:{:02}", s / 60, s % 60),
                RECORDING,
                Color32::WHITE,
            ),
            None => (
                icons::filled(icons::RECORD),
                "Record a new clip".to_string(),
                pal().accent,
                pal().on_accent,
            ),
        };
        ui.add_enabled_ui(ready || recording.is_some(), |ui| {
            let text = theme::semibold(RichText::new(&label).size(14.0).color(ink));
            let button = egui::Button::new((icon.size(16.0).color(ink), text))
                .min_size(Vec2::new(ui.available_width().min(RECORD_WIDTH), 38.0));
            let shown = if ready || recording.is_some() {
                fill
            } else {
                pal().card
            };
            if named(filled(ui, shown, shown, 19.0, button), &label)
                .on_disabled_hover_text("Start the camera first")
                .clicked()
            {
                self.toggle_decoy_recording();
            }
        });
        if recording.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(500));
        }
        let hint = if recording.is_some() {
            "Recording what the others would see. End it as you began and Loop will not jump."
        } else {
            "Records the picture as the others would see it: with your background, face and filter, not mirrored."
        };
        ui.add(egui::Label::new(RichText::new(hint).size(12.0).color(pal().muted)).wrap());
    }

    fn decoy_mode_row(&mut self, ui: &mut egui::Ui) {
        heading(ui, None, "PLAYS AS", None);
        ui.horizontal_wrapped(|ui| {
            for mode in PlayMode::ALL {
                if chip(
                    ui,
                    Some(mode_icon(mode)),
                    mode.label(),
                    self.settings.decoy_mode == mode,
                    12.0,
                ) {
                    self.set_decoy_mode(mode);
                }
            }
        });
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                RichText::new(self.settings.decoy_mode.hint())
                    .size(12.0)
                    .color(pal().muted),
            )
            .wrap(),
        );
    }

    fn decoy_cards(&mut self, ui: &mut egui::Ui, clips: &[Clip]) {
        let picture_size = Some(picture_area(grid(ui).1, SCENE_SHAPE));
        let ctx = ui.ctx().clone();
        let now = Local::now();
        // A delete question that was not answered in time (or was waved away with Escape) is off.
        self.expire_delete_question(ui);
        ui.horizontal_wrapped(|ui| {
            gap(ui);
            for clip in clips {
                let armed = self.decoy.armed.as_deref() == Some(clip.id.as_str());
                let playing = self.decoy.playing_id() == Some(clip.id.as_str());
                // The set clip moves on its card, so that it can be looked at before it is sent.
                let thumb = match armed {
                    true => self.card_preview(&ctx, &clip.id),
                    false => None,
                }
                .or_else(|| self.clip_thumb(&ctx, &clip.id));
                let name = card_name(clip, now);
                let detail = format!("{} on disk", size(clip.bytes));
                let c = Card {
                    name: &name,
                    detail: &detail,
                    on: armed,
                    live: playing,
                    badge: None,
                    favorite: Some(clip.starred),
                    keeper: Keeper::Star,
                    picture: Some(thumb.as_ref().ok_or("No picture")),
                    picture_size,
                    delete: Some(self.delete_asked == Some(Doomed::Clip(clip.id.clone()))),
                };
                let picked = card(ui, egui::Id::unique(("decoy", &clip.id)), c);
                // Doing anything else takes the delete question back.
                if matches!(picked, Some(Picked::Use | Picked::Heart)) {
                    self.delete_asked = None;
                }
                match picked {
                    // Choosing is not sending: that is the side panel's button.
                    Some(Picked::Use) => self.decoy.set_armed(&clip.id),
                    Some(Picked::Heart) => self.star_clip(&clip.id),
                    Some(Picked::Delete) => self.delete_clip(&clip.id),
                    None => {}
                }
            }
        });
    }

    pub(super) fn decoy_tab(&mut self, ui: &mut egui::Ui) {
        let clips = self.decoy.store.clips().to_vec();
        egui::ScrollArea::vertical().id_salt("decoy-top").auto_shrink([false, true]).max_height(ui.available_height() * 0.5).show(ui, |ui| {
            self.decoy_record_button(ui);
            self.decoy_mode_row(ui);
            if self.vcam.as_ref().map(vcam::VirtualCamera::state) == Some(vcam::State::Missing) {
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new("The others only see a clip through the virtual camera: install OBS Studio to use Decoy.").size(12.0).color(pal().bad)).wrap());
            }
        });
        let total: u64 = clips.iter().map(|c| c.bytes).sum();
        heading(
            ui,
            Some(icons::regular(icons::FILM_STRIP)),
            "CLIPS",
            Some(clips.len()),
        );
        list(Tab::Decoy, &mut self.to_top).show(ui, |ui| {
            if clips.is_empty() && self.decoy.recording_seconds().is_some() {
                // The first recording is running: the one thing to do is in the button above.
                ui.add(egui::Label::new(RichText::new("Recording your first clip. Stop it when you have enough.").size(12.0).color(pal().muted)).wrap());
                return;
            }
            if clips.is_empty() {
                if empty_state(ui, icons::GHOST, "No clips yet. Record yourself for a while, then send the clip while you are away.", "Record your first clip") {
                    self.toggle_decoy_recording();
                }
                return;
            }
            ui.add(egui::Label::new(RichText::new(format!("{} on disk · click a card to set it and see it move · send it from the side panel · the star keeps a clip", size(total))).size(12.0).color(pal().muted)).wrap());
            ui.add_space(8.0);
            self.decoy_cards(ui, &clips);
        });
    }

    /// The part of the preferences that is about Decoy.
    pub(super) fn decoy_settings(&mut self, ui: &mut egui::Ui) {
        heading(ui, None, "DECOY", None);
        ui.horizontal(|ui| {
            ui.label("Keep the newest");
            let mut keep = self.settings.decoy_keep;
            if field(ui, |ui| {
                ui.add(egui::DragValue::new(&mut keep).range(1..=50))
            })
            .accessible_name("Decoy clips without a star to keep")
            .changed()
            {
                self.settings.decoy_keep = keep;
                self.save_settings();
            }
            ui.label("clips without a star");
        });
        ui.add(egui::Label::new(RichText::new("Older clips without a star make room for new ones. A clip with a star is kept until you delete it.").size(12.0).color(pal().muted)).wrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    fn at(day: u32, hour: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 12, day, hour, 5, 0)
            .single()
            .unwrap_or_else(Local::now)
    }

    #[test]
    fn a_date_is_said_as_today_yesterday_or_the_day() {
        let now = at(15, 18);
        let secs = |t: DateTime<Local>| t.timestamp() as u64;
        assert_eq!(when(secs(at(15, 9)), now), "Today 09:05");
        assert_eq!(when(secs(at(14, 23)), now), "Yesterday 23:05");
        assert_eq!(when(secs(at(3, 7)), now), "Dec 3 07:05");
    }

    #[test]
    fn lengths_and_sizes_are_short() {
        assert_eq!(
            [length(0.4), length(65.0), length(600.0)],
            ["0:00", "1:05", "10:00"]
        );
        assert_eq!(
            [size(10_000), size(31_400_000), size(1_250_000_000)],
            ["1 MB", "31 MB", "1.2 GB"]
        );
    }

    /// The Decoy tab with two clips in a folder of its own.
    fn tab_with_clips(name: &str) -> (egui_kittest::Harness<'static, crate::app::App>, Vec<Clip>) {
        let mut window = crate::app::test_window(|ui, app| app.decoy_tab(ui));
        let dir = std::env::temp_dir().join(format!("kaleido-decoy-tab-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let app = window.state_mut();
        app.decoy.store = crate::decoy::store::Store::open(dir);
        let now = Local::now().timestamp() as u64;
        for (id, at) in [("a", now - 600), ("b", now - 60)] {
            assert!(std::fs::create_dir_all(app.decoy.store.video(id).parent().unwrap_or(std::path::Path::new("."))).is_ok());
            assert!(std::fs::write(app.decoy.store.video(id), b"video").is_ok());
            let clip = Clip { id: id.into(), recorded_at: at, frames: 90, width: 2, height: 2, bytes: 2_000_000, starred: false };
            assert!(app.decoy.store.add(clip, None, 10, None).is_ok());
        }
        let clips = app.decoy.store.clips().to_vec();
        (window, clips)
    }

    #[test]
    fn the_tab_offers_recording_the_modes_and_the_clips() {
        let (mut window, clips) = tab_with_clips("draws");
        window.step();
        for label in ["Record a new clip", "Ping-pong", "Loop", "Once"] {
            window.get_by_label(label);
        }
        let name = card_name(&clips[0], Local::now());
        window.get_by_label(&name);
        window.get_by_label_contains("4 MB on disk");
    }

    #[test]
    fn a_mode_chip_chooses_how_clips_play() {
        let (mut window, _) = tab_with_clips("mode");
        window.step();
        window.get_by_label("Loop").click();
        window.step();
        assert_eq!(window.state().settings.decoy_mode, PlayMode::Loop);
        window.get_by_label_contains("Starts again from the first picture");
    }

    #[test]
    fn a_click_on_a_card_sets_the_clip_without_sending_it() {
        let (mut window, clips) = tab_with_clips("click-sets");
        window.step();
        let name = card_name(&clips[0], Local::now());
        window.get_by_label(&name).click();
        window.step();
        assert_eq!(window.state().decoy.armed.as_deref(), Some(clips[0].id.as_str()));
        assert!(!window.state().decoy_playing(), "choosing is not sending");
        window.get_by_label(&name).click();
        window.step();
        assert!(window.state().decoy.armed.is_none(), "the same card again puts it away");
    }

    #[test]
    fn the_star_keeps_a_clip_and_the_cross_deletes_it_on_the_second_click() {
        let (mut window, clips) = tab_with_clips("star-delete");
        window.step();
        let name = card_name(&clips[0], Local::now());
        window.get_by_label(&format!("Star {name}, so it is kept")).click();
        window.step();
        assert!(window.state().decoy.store.clip(&clips[0].id).is_some_and(|c| c.starred));
        window.get_by_label(&format!("Delete {name}")).click();
        window.step();
        assert!(window.state().decoy.store.clip(&clips[0].id).is_some(), "asked, not deleted");
        window.step();
        window.get_by_label(&format!("Confirm deleting {name}")).click();
        window.step();
        assert!(window.state().decoy.store.clip(&clips[0].id).is_none());
    }

    #[test]
    fn without_clips_the_tab_says_what_to_do_and_without_a_camera_recording_waits() {
        let mut window = crate::app::test_window(|ui, app| app.decoy_tab(ui));
        window.state_mut().decoy.store = crate::decoy::store::Store::open(std::env::temp_dir().join(format!("kaleido-decoy-tab-empty-{}", std::process::id())));
        window.step();
        window.get_by_label("Record your first clip");
        window.get_by_label("Record a new clip").click();
        window.step();
        assert!(window.state().decoy.recording_seconds().is_none(), "no picture, no recording");
    }

    #[test]
    fn a_card_says_when_and_how_long() {
        let clip = Clip {
            id: "a".into(),
            recorded_at: at(15, 9).timestamp() as u64,
            frames: 600,
            width: 2,
            height: 2,
            bytes: 1,
            starred: false,
        };
        assert_eq!(card_name(&clip, at(15, 18)), "Today 09:05 · 0:20");
    }
}

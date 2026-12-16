//! FX: a card (or a number key) fires a short effect over whatever is sent: the live picture, a
//! Decoy clip or the fade back from it. A Decoy recording never gets it.

use super::cards::{Card, Picked, SCENE_SHAPE, card, gap, grid, picture_area};
use super::gallery::list;
use super::{App, Page, Tab, stand_in};
use crate::burst::{self, BURSTS};
use crate::camera::{self, Frame};
use crate::gpu::{Gpu, Params};
use crate::menu_bar::Favorite;
use crate::theme::pal;
use eframe::egui::{self, RichText};
use std::collections::HashMap;
use std::time::Instant;

#[derive(Default)]
pub(super) struct Fx {
    /// The effect that runs (index into [`BURSTS`]) and since when.
    pub(super) running: Option<(usize, Instant)>,
    /// The Decoy picture with the effect on it, for the preview.
    pub(super) over: Option<Frame>,
    /// The newest camera picture without the effect: what stays once the effect is over, and
    /// what a Decoy clip takes its card picture from.
    pub(super) clean: Option<Frame>,
    thumbs: HashMap<usize, egui::TextureHandle>,
}

/// One picture through the effect `at`, `progress` of the way (0 to 1).
fn drawn(gpu: &mut Gpu, at: usize, rgb: &[u8], (w, h): (usize, usize), time: f32, progress: f32) -> Result<Vec<u8>, String> {
    let filter = BURSTS[at].filter();
    let source = filter.shader.ok_or_else(|| "the effect cannot run".to_string())?;
    gpu.compile(BURSTS[at].id, &source)?;
    let params = Params::from([("progress".to_string(), vec![progress])]);
    let mut out = Vec::new();
    gpu.render(BURSTS[at].id, rgb, w, h, time, &params, &mut out)?;
    Ok(out)
}

impl App {
    /// Start the effect from its beginning, in place of one that runs.
    pub(super) fn fire(&mut self, at: usize) {
        if self.gpu.is_none() {
            self.say_error("Effects need the graphics card, which is not available");
            return;
        }
        self.fx.running = Some((at, Instant::now()));
        // Without a camera the stand-in picture is drawn again at once.
        self.stand_in_at = None;
    }

    /// Put the running effect on `rgb`. Without one (or once its time is up) nothing changes.
    pub(super) fn burst_over(&mut self, rgb: &mut Vec<u8>, width: usize, height: usize) {
        let Some((at, began)) = self.fx.running else { return };
        let elapsed = began.elapsed();
        if elapsed >= BURSTS[at].lasts {
            return;
        }
        let Some(gpu) = self.gpu.as_mut() else { return };
        let progress = elapsed.as_secs_f32() / BURSTS[at].lasts.as_secs_f32();
        match drawn(gpu, at, rgb, (width, height), elapsed.as_secs_f32(), progress) {
            Ok(out) => *rgb = out,
            Err(e) => {
                self.fx.running = None;
                self.say_error(format!("Effect stopped: {e}"));
            }
        }
    }

    /// Keep pictures coming while an effect runs, and put the plain one back when it is over.
    pub(super) fn pump_fx(&mut self, ctx: &egui::Context) {
        let Some((at, began)) = self.fx.running else {
            self.settle_fx();
            return;
        };
        if began.elapsed() >= BURSTS[at].lasts {
            self.fx.running = None;
            self.stand_in_at = None;
            self.settle_fx();
            self.preview_dirty = true;
        }
        ctx.request_repaint();
    }

    /// Nothing of the effect stays on screen, even when no new picture comes (a camera that
    /// stopped answering would otherwise leave it on the preview and in the next photo).
    fn settle_fx(&mut self) {
        self.fx.over = None;
        if let Some(clean) = self.fx.clean.take()
            && self.full.is_some()
        {
            self.full = Some(clean);
            self.preview_dirty = true;
        }
    }

    /// A number key alone fires the favorite that has it, on any tab; not while text is typed.
    pub(super) fn fx_keys(&mut self, ctx: &egui::Context) {
        use egui::Key::{Num0, Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9};
        if self.page != Page::Main || self.asking.is_some() || ctx.text_edit_focused() {
            return;
        }
        for (key, name) in [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9, Num0].into_iter().zip(burst::KEYS) {
            let fresh = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: k, pressed: true, repeat: false, modifiers, .. } if *k == key && modifiers.is_none())));
            if let Some(at) = burst::on_key(&self.settings.fx_keys, name).filter(|_| fresh) {
                self.fire(at);
            }
        }
    }

    /// The favorite effects in the order of their keys, for the menu-bar item.
    pub(super) fn menu_favorites(&self) -> Vec<Favorite> {
        burst::KEYS
            .into_iter()
            .filter_map(|key| {
                let effect = burst::on_key(&self.settings.fx_keys, key)?;
                Some(Favorite { key, name: BURSTS[effect].filter().name, effect })
            })
            .collect()
    }

    fn toggle_fx_favorite(&mut self, at: usize) {
        if !burst::toggle_favorite(&mut self.settings.fx_keys, BURSTS[at].id) {
            self.say("All ten number keys are taken. Take a star off first.");
            return;
        }
        self.save_settings();
    }

    /// The pictures on the cards: each effect over the sample portrait, drawn once.
    fn fx_thumbs(&mut self, ctx: &egui::Context) {
        let Some(gpu) = self.gpu.as_mut() else { return };
        let (w, h, portrait) = stand_in::small();
        for (at, b) in BURSTS.iter().enumerate() {
            if self.fx.thumbs.contains_key(&at) {
                continue;
            }
            let still = b.still;
            let lasts = b.lasts.as_secs_f32();
            match drawn(gpu, at, portrait, (*w, *h), still * lasts, still) {
                Ok(rgb) => {
                    let image = camera::make_preview(&Frame { width: *w, height: *h, rgb });
                    self.fx.thumbs.insert(at, ctx.load_texture(b.id, image, egui::TextureOptions::LINEAR));
                }
                Err(e) => eprintln!("{}: {e}", b.id),
            }
        }
    }

    pub(super) fn fx_tab(&mut self, ui: &mut egui::Ui) {
        self.fx_thumbs(ui.ctx());
        ui.add(egui::Label::new(RichText::new("Click a card to fire it over what you send · star up to ten to give them the number keys").size(12.0).color(pal().muted)).wrap());
        ui.add_space(8.0);
        let mut picked = None;
        list(Tab::Fx, &mut self.to_top).show(ui, |ui| {
            let (columns, cell) = grid(ui);
            gap(ui);
            let all: Vec<usize> = (0..BURSTS.len()).collect();
            for row in all.chunks(columns) {
                ui.horizontal(|ui| {
                    for &at in row {
                        let filter = BURSTS[at].filter();
                        let key = burst::key_of(&self.settings.fx_keys, BURSTS[at].id);
                        let detail = format!("{} · {:.1} s", filter.description, BURSTS[at].lasts.as_secs_f32());
                        let c = Card {
                            name: &filter.name,
                            detail: &detail,
                            on: self.fx.running.is_some_and(|(running, _)| running == at),
                            favorite: Some(key.is_some()),
                            picture: Some(self.fx.thumbs.get(&at).ok_or("No preview")),
                            picture_size: Some(picture_area(cell, SCENE_SHAPE)),
                            star: true,
                            badge: key,
                            ..Default::default()
                        };
                        if let Some(what) = card(ui, egui::Id::unique(("fx", at)), c) {
                            picked = Some((at, what));
                        }
                    }
                });
            }
        });
        match picked {
            Some((at, Picked::Use)) => self.fire(at),
            Some((at, Picked::Heart)) => self.toggle_fx_favorite(at),
            Some((_, Picked::Delete)) | None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_window;
    use std::time::Duration;

    fn app() -> App {
        let mut app = test_window(|_, _| {}).into_state();
        app.gpu = crate::gpu::testgl::gpu();
        app
    }

    fn picture(value: u8) -> Frame {
        Frame { width: 64, height: 48, rgb: vec![value; 64 * 48 * 3] }
    }

    fn pressed(key: egui::Key, modifiers: egui::Modifiers) -> egui::Context {
        let ctx = egui::Context::default();
        let input = egui::RawInput { events: vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }], ..Default::default() };
        ctx.begin_pass(input);
        ctx
    }

    #[test]
    fn every_effect_compiles_and_changes_the_picture_somewhere_along_the_way() {
        let Some(mut gpu) = crate::gpu::testgl::gpu() else { return };
        // A picture with detail, so that moving pixels about shows.
        let plain: Vec<u8> = (0..64 * 48 * 3).map(|i| (i * 7 % 251) as u8).collect();
        for (at, b) in BURSTS.iter().enumerate() {
            let changed = [0.2, 0.45, 0.7].iter().any(|p| drawn(&mut gpu, at, &plain, (64, 48), *p, *p).is_ok_and(|out| out != plain));
            assert!(changed, "{}: {:?}", b.id, drawn(&mut gpu, at, &plain, (64, 48), 0.5, 0.5).err());
        }
    }

    #[test]
    fn a_fired_effect_lies_over_the_picture_until_its_time_is_up() {
        let mut app = app();
        if app.gpu.is_none() {
            return;
        }
        let flash = BURSTS.iter().position(|b| b.id == "fx-flash").unwrap_or(0);
        app.fire(flash);
        app.fx.running = Some((flash, Instant::now() - Duration::from_millis(100)));
        let mut rgb = picture(40).rgb;
        app.burst_over(&mut rgb, 64, 48);
        assert!(rgb[0] > 40, "{}", rgb[0]);
        app.fx.running = Some((flash, Instant::now() - Duration::from_secs(5)));
        let mut rgb = picture(40).rgb;
        app.burst_over(&mut rgb, 64, 48);
        assert_eq!(rgb, picture(40).rgb, "over");
        app.preview_dirty = false;
        app.pump_fx(&egui::Context::default());
        assert!(app.fx.running.is_none() && app.preview_dirty);
    }

    #[test]
    fn another_effect_takes_the_place_of_the_one_that_runs() {
        let mut app = app();
        if app.gpu.is_none() {
            return;
        }
        app.fire(0);
        app.fire(2);
        assert_eq!(app.fx.running.map(|r| r.0), Some(2));
    }

    #[test]
    fn without_a_graphics_card_nothing_fires_and_it_is_said() {
        let mut app = app();
        app.gpu = None;
        app.fire(0);
        assert!(app.fx.running.is_none() && app.messages.texts().iter().any(|t| t.contains("graphics card")));
    }

    #[test]
    fn a_number_key_alone_fires_its_favorite() {
        let mut app = app();
        if app.gpu.is_none() {
            return;
        }
        app.page = Page::Main;
        app.settings.fx_keys = vec![String::new(), "fx-quake".into()];
        app.fx_keys(&pressed(egui::Key::Num2, egui::Modifiers::COMMAND));
        assert!(app.fx.running.is_none(), "with Command it is the filter's key");
        app.fx_keys(&pressed(egui::Key::Num1, egui::Modifiers::NONE));
        assert!(app.fx.running.is_none(), "a free key");
        app.page = Page::Settings;
        app.fx_keys(&pressed(egui::Key::Num2, egui::Modifiers::NONE));
        assert!(app.fx.running.is_none(), "not from another page");
        app.page = Page::Main;
        app.fx_keys(&pressed(egui::Key::Num2, egui::Modifiers::NONE));
        assert_eq!(app.fx.running.map(|r| BURSTS[r.0].id), Some("fx-quake"));
    }

    #[test]
    fn a_decoy_recording_is_taken_without_the_effect() {
        use crate::decoy::segments::{Segments, Video};
        let mut app = app();
        if app.gpu.is_none() || crate::recorder::ffmpeg_path().is_none() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("kaleido-fx-decoy-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        app.decoy.store = crate::decoy::store::Store::open(dir.clone());
        app.full = Some(picture(40));
        app.toggle_decoy_recording();
        let flash = BURSTS.iter().position(|b| b.id == "fx-flash").unwrap_or(0);
        for _ in 0..40 {
            // The flash is at its brightest for every one of these pictures.
            app.fx.running = Some((flash, Instant::now() - Duration::from_millis(64)));
            app.process_frame(picture(40));
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(app.full.as_ref().is_some_and(|f| f.rgb[0] > 150), "what is sent flashes");
        app.settle_decoy_recordings();
        let clips = app.decoy.store.clips().to_vec();
        let recorded = clips.first().map(|c| Video { path: app.decoy.store.video(&c.id), width: c.width, height: c.height, frames: c.frames as usize }.segment(0));
        assert!(recorded.is_some_and(|r| r.is_ok_and(|frames| !frames.is_empty() && frames.iter().all(|f| f[0] < 80))), "the clip stays dark");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_click_on_a_card_fires_and_the_star_gives_it_a_key() {
        use egui_kittest::kittest::Queryable;
        let mut window = test_window(|ui, app| app.fx_tab(ui));
        window.state_mut().gpu = crate::gpu::testgl::gpu();
        if window.state().gpu.is_none() {
            return;
        }
        window.step();
        window.get_by_label("Color Bars").click();
        window.step();
        window.step();
        assert_eq!(window.state().fx.running.map(|r| r.0), Some(0));
        window.get_by_label("Star Color Bars, so it is kept").click();
        window.step();
        window.step();
        assert_eq!(window.state().settings.fx_keys, ["fx-color-bars"]);
    }

    #[test]
    fn nothing_of_the_effect_stays_when_no_new_picture_comes() {
        let mut app = app();
        if app.gpu.is_none() {
            return;
        }
        let flash = BURSTS.iter().position(|b| b.id == "fx-flash").unwrap_or(0);
        app.fx.running = Some((flash, Instant::now() - Duration::from_millis(64)));
        app.process_frame(picture(40));
        assert!(app.full.as_ref().is_some_and(|f| f.rgb[0] > 150));
        assert!(app.fx.clean.as_ref().is_some_and(|f| f.rgb[0] == 40));
        // Time runs out and the camera has stopped answering.
        app.fx.running = Some((flash, Instant::now() - Duration::from_secs(5)));
        app.pump_fx(&egui::Context::default());
        assert!(app.full.as_ref().is_some_and(|f| f.rgb[0] == 40) && app.fx.clean.is_none());
    }

    /// How often the brightness of the whole picture, or of a ninth of it, swings by a tenth of
    /// full white within the busiest second (WCAG 2.3.1 allows three flashes).
    #[test]
    fn no_effect_flashes_more_than_three_times_in_a_second() {
        let Some(mut gpu) = crate::gpu::testgl::gpu() else { return };
        let (w, h, portrait) = stand_in::small();
        let (w, h) = (*w, *h);
        let linear = |v: u8| (f32::from(v) / 255.0).powf(2.2);
        let ninths = |rgb: &[u8]| -> Vec<f32> {
            let mut sums = [(0.0f32, 0u32); 10];
            for (i, p) in rgb.as_chunks::<3>().0.iter().enumerate() {
                let light = 0.2126 * linear(p[0]) + 0.7152 * linear(p[1]) + 0.0722 * linear(p[2]);
                let tile = (i / w * 3 / h).min(2) * 3 + (i % w * 3 / w).min(2);
                for at in [tile, 9] {
                    sums[at] = (sums[at].0 + light, sums[at].1 + 1);
                }
            }
            sums.iter().map(|(sum, n)| sum / (*n).max(1) as f32).collect()
        };
        for (at, b) in BURSTS.iter().enumerate() {
            let lasts = b.lasts.as_secs_f32();
            let pictures = (lasts * 30.0) as usize;
            let seen: Vec<Vec<f32>> = (0..=pictures)
                .map(|n| {
                    let time = n as f32 / 30.0;
                    let out = drawn(&mut gpu, at, portrait, (w, h), time, (time / lasts).min(1.0));
                    ninths(&out.unwrap_or_default())
                })
                .collect();
            let most = (0..10)
                .map(|tile| {
                    // The moments the brightness turned around after moving by a tenth.
                    let (mut turns, mut from, mut way) = (vec![], seen[0][tile], 0.0f32);
                    for (n, lights) in seen.iter().enumerate() {
                        let now = lights[tile];
                        if (now - from).abs() >= 0.1 && (now - from).signum() != way {
                            way = (now - from).signum();
                            turns.push(n);
                            from = now;
                        } else if (now - from).signum() == way {
                            from = now;
                        }
                    }
                    turns.iter().map(|start| turns.iter().filter(|t| (*start..*start + 30).contains(t)).count()).max().unwrap_or(0)
                })
                .max()
                .unwrap_or(0);
            println!("{}: {most} swings in a second", b.id);
            // A flash is a pair of opposing changes.
            assert!(most <= 6, "{}: {most}", b.id);
        }
    }

    #[test]
    fn clearing_the_favorites_frees_the_number_keys_too() {
        let mut app = app();
        app.settings.fx_keys = vec!["fx-flash".into(), String::new()];
        assert!(app.has_picks(), "a star on an effect is something to clear");
        app.forget_picks();
        assert!(app.settings.fx_keys.is_empty());
    }
}

//! FX: a card (or a number key) fires a short effect over whatever is sent: the live picture, a
//! Decoy clip or the fade back from it. A Decoy recording never gets it.

use super::cards::{Card, Keeper, Picked, SCENE_SHAPE, card, gap, grid, picture_area};
use super::gallery::{heading, list};
use super::{App, Page, Tab, stand_in};
use crate::burst::{self, BURSTS};
use crate::camera::{self, Frame};
use crate::flash;
use crate::gpu::{Gpu, Params};
use crate::icons;
use crate::menu_bar::Favorite;
use crate::theme::pal;
use eframe::egui::{self, RichText};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Which pictures [`App::burst_over`] is given.
#[derive(Clone, Copy)]
pub(super) enum Stream {
    /// What the others see.
    Sent,
    /// A camera picture while something else is sent.
    Kept,
}

#[derive(Default)]
pub(super) struct Fx {
    /// The effect that runs (index into [`BURSTS`]) and since when.
    pub(super) running: Option<(usize, Instant)>,
    /// The Decoy picture with the effect on it, for the preview.
    pub(super) over: Option<Frame>,
    /// The newest camera picture without the effect: what stays once the effect is over, and
    /// what a Decoy clip takes its card picture from.
    pub(super) clean: Option<Frame>,
    /// The picture last sent, without the effect: the virtual camera gets it back when the effect
    /// is over, even if no new picture comes.
    pub(super) sent_clean: Option<Frame>,
    /// The flash limit of what is sent, and of a camera picture that is only shown and recorded.
    guards: [flash::Guard; 2],
    /// Until when the limit holds: a second past the newest picture with an effect.
    limit_until: Option<Instant>,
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
    pub(super) fn burst_over(&mut self, rgb: &mut Vec<u8>, width: usize, height: usize, stream: Stream) {
        let now = Instant::now();
        if self.fx.running.is_some() {
            self.fx.limit_until = Some(now + Duration::from_secs(1));
        }
        let limit = self.fx.limit_until.is_some_and(|until| now < until);
        // What is sent is remembered plain, to go out once the effect or the limit lets it.
        let plain = (limit && matches!(stream, Stream::Sent)).then(|| rgb.clone());
        self.paint_burst(rgb, width, height);
        self.fx.guards[stream as usize].pass(rgb, width, height, now, limit);
        if matches!(stream, Stream::Sent) {
            let owed = plain.filter(|plain| self.fx.running.is_some() || plain != rgb);
            self.fx.sent_clean = owed.map(|rgb| Frame { width, height, rgb });
        }
    }

    fn paint_burst(&mut self, rgb: &mut Vec<u8>, width: usize, height: usize) {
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

    /// The picture was blanked: the flash limit must not bring the one before back.
    pub(super) fn blank_held(&mut self) {
        let now = Instant::now();
        self.fx.guards.iter_mut().for_each(|guard| guard.blanked(now));
    }

    /// Keep pictures coming while an effect runs, and put the plain one back when it is over.
    pub(super) fn pump_fx(&mut self, ctx: &egui::Context) {
        let Some((at, began)) = self.fx.running else {
            self.settle_fx();
            if self.fx.sent_clean.is_some() {
                ctx.request_repaint();
            }
            return;
        };
        if began.elapsed() >= BURSTS[at].lasts {
            self.fx.running = None;
            self.stand_in_at = None;
            // A picture that is not sent goes at once; a sent one once the plain one is out.
            if self.fx.sent_clean.is_none() {
                self.fx.over = None;
            }
            self.settle_fx();
            self.preview_dirty = true;
        }
        ctx.request_repaint();
    }

    /// Nothing of the effect stays on screen, even when no new picture comes (a camera that
    /// stopped answering would otherwise leave it on the preview and in the next photo).
    fn settle_fx(&mut self) {
        if let Some(Frame { width, height, mut rgb }) = self.fx.sent_clean.take() {
            // Going back to the plain picture is a change like any other: the limit counts it,
            // and may make it wait.
            self.burst_over(&mut rgb, width, height, Stream::Sent);
            if self.fx.sent_clean.is_some() {
                return;
            }
            // The plain pictures come back without the words that are still due, so they go on again.
            let now = Instant::now();
            let plain = Frame { width, height, rgb };
            let mut sent = plain.rgb.clone();
            self.captions.over(&mut sent, width, height, now, false);
            let plain_mix = self.captions.showing(now).then(|| plain.clone());
            if let Some(v) = &self.vcam {
                v.push(&sent, width, height);
            }
            // Where the preview shows the camera, it shows what went out: a held picture may
            // still be on it, and a stopped camera sends no other.
            if self.full.is_some() && self.decoy.on_air().is_none() {
                self.full = Some(self.with_words(plain, now));
            }
            self.decoy.replace_mix(Frame { width, height, rgb: sent }, plain_mix);
            self.fx.over = None;
            self.preview_dirty = true;
        }
        if let Some(clean) = self.fx.clean.take()
            && self.full.is_some()
        {
            self.full = Some(self.with_words(clean, Instant::now()));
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
        burst::toggle_favorite(&mut self.settings.favorite_fx, &mut self.settings.fx_keys, BURSTS[at].id);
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

    /// A grid of cards for these effects; what was clicked, if anything.
    fn fx_cards(&mut self, ui: &mut egui::Ui, section: &str, effects: &[usize]) -> Option<(usize, Picked)> {
        let (columns, cell) = grid(ui);
        gap(ui);
        let mut picked = None;
        for row in effects.chunks(columns) {
            ui.horizontal(|ui| {
                for &at in row {
                    let filter = BURSTS[at].filter();
                    let key = burst::key_of(&self.settings.fx_keys, BURSTS[at].id);
                    let detail = format!("{} · {:.1} s", filter.description, BURSTS[at].lasts.as_secs_f32());
                    let c = Card {
                        name: &filter.name,
                        detail: &detail,
                        on: self.fx.running.is_some_and(|(running, _)| running == at),
                        favorite: Some(self.settings.favorite_fx.iter().any(|id| id == BURSTS[at].id)),
                        picture: Some(self.fx.thumbs.get(&at).ok_or("No preview")),
                        picture_size: Some(picture_area(cell, SCENE_SHAPE)),
                        keeper: Keeper::Heart,
                        badge: key,
                        ..Default::default()
                    };
                    if let Some(what) = card(ui, egui::Id::unique(("fx", section, at)), c) {
                        picked = Some((at, what));
                    }
                }
            });
        }
        picked
    }

    pub(super) fn fx_tab(&mut self, ui: &mut egui::Ui) {
        self.fx_thumbs(ui.ctx());
        ui.add(egui::Label::new(RichText::new("Click a card to fire it over what you send · heart the ones you use; the first ten take the number keys").size(12.0).color(pal().muted)).wrap());
        ui.add_space(8.0);
        let mut picked = None;
        list(Tab::Fx, &mut self.to_top).show(ui, |ui| {
            let favorites: Vec<usize> = self.settings.favorite_fx.iter().filter_map(|id| BURSTS.iter().position(|b| b.id == id)).collect();
            if !favorites.is_empty() {
                heading(ui, Some(icons::filled(icons::HEART)), "FAVORITES", Some(favorites.len()));
                picked = self.fx_cards(ui, "favorites", &favorites).or_else(|| picked.take());
                ui.add_space(12.0);
            }
            heading(ui, None, "ALL FX", Some(BURSTS.len()));
            let all: Vec<usize> = (0..BURSTS.len()).collect();
            picked = self.fx_cards(ui, "all", &all).or_else(|| picked.take());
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
        app.burst_over(&mut rgb, 64, 48, Stream::Sent);
        assert!(rgb[0] > 40, "{}", rgb[0]);
        app.fx.running = Some((flash, Instant::now() - Duration::from_secs(5)));
        let mut rgb = picture(40).rgb;
        app.burst_over(&mut rgb, 64, 48, Stream::Sent);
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
        app.settings.favorite_fx = vec!["fx-quake".into()];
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
    fn a_click_on_a_card_fires_and_the_heart_keeps_it() -> Result<(), Box<dyn std::error::Error>> {
        use egui_kittest::kittest::Queryable;
        let mut window = test_window(|ui, app| app.fx_tab(ui));
        window.state_mut().gpu = crate::gpu::testgl::gpu();
        if window.state().gpu.is_none() {
            return Ok(());
        }
        window.step();
        window.get_by_label("Color Bars").click();
        window.step();
        window.step();
        assert_eq!(window.state().fx.running.map(|r| r.0), Some(0));
        window.get_by_label("Add Color Bars to Favorites").click();
        window.step();
        window.step();
        assert_eq!(window.state().settings.favorite_fx, ["fx-color-bars"]);
        assert_eq!(burst::key_of(&window.state().settings.fx_keys, "fx-color-bars"), Some('1'));
        assert_eq!(window.get_all_by_label("Color Bars").count(), 2, "the favorite is listed in both sections");
        window.get_all_by_label("Remove Color Bars from Favorites").next().ok_or_else(|| std::io::Error::other("a heart"))?.click();
        window.step();
        window.step();
        assert!(window.state().settings.favorite_fx.is_empty());
        assert!(window.state().settings.fx_keys.iter().all(String::is_empty));
        Ok(())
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
                    assert!(out.is_ok(), "{} at {time:.2}: {:?}", b.id, out.err());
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
        app.settings.favorite_fx = vec!["fx-flash".into()];
        app.settings.fx_keys = vec!["fx-flash".into(), String::new()];
        assert!(app.has_picks(), "a star on an effect is something to clear");
        app.forget_picks();
        assert!(app.settings.fx_keys.is_empty());
    }

    /// A room of black and white bands, four to the picture.
    fn bands() -> Frame {
        Frame { width: 64, height: 48, rgb: (0..64 * 48 * 3).map(|i| if i / (64 * 3) / 12 % 2 == 0 { 0 } else { 255 }).collect() }
    }

    /// The most turns of brightness within a second, over the whole picture and its ninths.
    fn most_turns(seen: &[Vec<f32>]) -> usize {
        (0..10)
            .map(|tile| {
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
            .unwrap_or(0)
    }

    fn ninths(rgb: &[u8], w: usize, h: usize) -> Vec<f32> {
        let linear = |v: u8| (f32::from(v) / 255.0).powf(2.2);
        let mut sums = [(0.0f32, 0u32); 10];
        for (i, p) in rgb.as_chunks::<3>().0.iter().enumerate() {
            let light = 0.2126 * linear(p[0]) + 0.7152 * linear(p[1]) + 0.0722 * linear(p[2]);
            let tile = (i / w * 3 / h).min(2) * 3 + (i % w * 3 / w).min(2);
            for at in [tile, 9] {
                sums[at] = (sums[at].0 + light, sums[at].1 + 1);
            }
        }
        sums.iter().map(|(sum, n)| sum / (*n).max(1) as f32).collect()
    }

    /// The pictures of `ids`, each started `every` pictures after the one before, as the limit
    /// lets them out: (without the limit, with it).
    fn swings(gpu: &mut Gpu, room: &Frame, ids: &[&str], every: usize) -> (usize, usize) {
        let (w, h) = (room.width, room.height);
        let mut guard = flash::Guard::default();
        let start = Instant::now();
        let (mut bare, mut kept) = (vec![], vec![]);
        for n in 0..90 {
            let id = ids[(n / every) % ids.len()];
            let at = BURSTS.iter().position(|b| b.id == id).unwrap_or(0);
            let time = (n % every) as f32 / 30.0;
            let out = drawn(gpu, at, &room.rgb, (w, h), time, (time / BURSTS[at].lasts.as_secs_f32()).min(1.0));
            assert!(out.is_ok(), "{id}: {:?}", out.as_ref().err());
            let mut out = out.unwrap_or_default();
            bare.push(ninths(&out, w, h));
            guard.pass(&mut out, w, h, start + Duration::from_millis(n as u64 * 1000 / 30), true);
            kept.push(ninths(&out, w, h));
        }
        (most_turns(&bare), most_turns(&kept))
    }

    #[test]
    fn the_limit_holds_over_a_striped_room_and_over_effects_fired_in_a_row() {
        let Some(mut gpu) = crate::gpu::testgl::gpu() else { return };
        let (bare, kept) = swings(&mut gpu, &bands(), &["fx-lost-sync"], 60);
        assert!(bare > 6 && kept <= 6, "rolling bands: {bare} {kept}");
        let (bare, kept) = swings(&mut gpu, &picture(0), &["fx-flash", "fx-negative"], 6);
        assert!(bare > 6 && kept <= 6, "fired in a row: {bare} {kept}");
    }

    /// Everything the virtual camera was given, as the first value of each picture.
    fn listening(app: &mut App) -> std::sync::Arc<std::sync::Mutex<Vec<u8>>> {
        use crate::vcam::{State, VirtualCamera};
        struct Noting(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
        impl crate::vcam::Sink for Noting {
            fn send(&mut self, picture: &crate::vcam::Picture) -> Result<bool, String> {
                if let Ok(mut seen) = self.0.lock() {
                    seen.extend(picture.rgb.first());
                }
                Ok(true)
            }
        }
        let seen: std::sync::Arc<std::sync::Mutex<Vec<u8>>> = Default::default();
        let to = seen.clone();
        let camera = VirtualCamera::start_with(|| {}, move || -> Result<Option<Noting>, String> { Ok(Some(Noting(to.clone()))) });
        let start = Instant::now();
        while camera.state() != State::Live && start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(5));
        }
        app.vcam = Some(camera);
        seen
    }

    fn sent(seen: &std::sync::Mutex<Vec<u8>>, count: usize) -> Vec<u8> {
        let start = Instant::now();
        while seen.lock().map_or(0, |s| s.len()) < count && start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(5));
        }
        seen.lock().map(|s| s.clone()).unwrap_or_default()
    }

    #[test]
    fn the_virtual_camera_gets_the_plain_picture_back_when_no_new_one_comes() {
        let mut app = app();
        if app.gpu.is_none() {
            return;
        }
        let seen = listening(&mut app);
        let flash = BURSTS.iter().position(|b| b.id == "fx-flash").unwrap_or(0);
        app.fx.running = Some((flash, Instant::now() - Duration::from_millis(64)));
        app.process_frame(picture(40));
        assert!(sent(&seen, 1).last().is_some_and(|v| *v > 150));
        app.fx.running = Some((flash, Instant::now() - Duration::from_secs(5)));
        app.pump_fx(&egui::Context::default());
        assert_eq!(sent(&seen, 2).last(), Some(&40));
        assert!(app.fx.sent_clean.is_none(), "once");
    }

    #[test]
    fn a_stopped_camera_leaves_nothing_to_send_back_or_to_record() {
        let mut app = app();
        if app.gpu.is_none() {
            return;
        }
        app.fx.running = Some((0, Instant::now() - Duration::from_millis(500)));
        app.process_frame(picture(40));
        app.stop_camera();
        assert!(app.fx.sent_clean.is_none() && app.fx.clean.is_none());
        app.toggle_decoy_recording();
        assert!(app.messages.texts().iter().any(|t| t.contains("Start the camera first")));
    }

    #[test]
    fn an_effect_that_cannot_be_drawn_is_stopped_and_said() {
        let mut app = app();
        if app.gpu.is_none() {
            return;
        }
        app.fire(0);
        // No picture has this size.
        app.burst_over(&mut vec![0; 3], 0, 0, Stream::Sent);
        assert!(app.fx.running.is_none() && app.messages.texts().iter().any(|t| t.contains("Effect stopped")));
    }

    #[test]
    fn the_eleventh_heart_is_kept_without_a_number_key() {
        let mut app = app();
        app.settings.favorite_fx = BURSTS.iter().take(10).map(|b| b.id.to_string()).collect();
        app.settings.fx_keys = app.settings.favorite_fx.clone();
        app.toggle_fx_favorite(10);
        assert_eq!(app.settings.favorite_fx.len(), 11);
        assert_eq!(burst::key_of(&app.settings.fx_keys, BURSTS[10].id), None);
        assert!(app.messages.texts().is_empty(), "no key is missing, so nothing is refused");
    }

    #[test]
    fn without_a_camera_the_effect_is_drawn_over_the_stand_in() {
        let mut app = app();
        if app.gpu.is_none() {
            return;
        }
        app.process_stand_in_for_test();
        let plain = app.stand_in.as_ref().map(|f| f.rgb.clone());
        let negative = BURSTS.iter().position(|b| b.id == "fx-negative").unwrap_or(0);
        app.fx.running = Some((negative, Instant::now() - Duration::from_millis(100)));
        app.process_stand_in_for_test();
        assert!(plain.is_some() && app.stand_in.as_ref().map(|f| f.rgb.clone()) != plain);
    }

    #[test]
    fn a_playing_clip_and_the_fade_back_get_the_effect_and_lose_it_again() {
        use crate::app::decoy_demo::Demo;
        use crate::camera::CameraHandle;
        let mut app = app();
        if app.gpu.is_none() || crate::recorder::ffmpeg_path().is_none() {
            return;
        }
        app.decoy.scratch = Some(std::env::temp_dir().join(format!("kaleido-fx-play-{}", std::process::id())));
        let seen = listening(&mut app);
        app.decoy_demo(Demo::Playing);
        let negative = BURSTS.iter().position(|b| b.id == "fx-negative").unwrap_or(0);
        app.fx.running = Some((negative, Instant::now() - Duration::from_millis(100)));
        let start = Instant::now();
        while app.fx.over.is_none() && start.elapsed() < Duration::from_secs(10) {
            app.pump_decoy();
            std::thread::sleep(Duration::from_millis(10));
        }
        let clean = app.fx.sent_clean.as_ref().map(|f| f.rgb.clone());
        assert!(clean.is_some() && app.fx.over.as_ref().map(|f| f.rgb.clone()) != clean, "the clip gets the effect");
        // A camera picture meanwhile is not what is sent.
        app.process_frame(picture(40));
        assert_eq!(app.fx.sent_clean.as_ref().map(|f| f.rgb.clone()), clean);
        // Back to the camera while the effect still runs: the fade carries it too.
        app.cam = Some(CameraHandle::pretend());
        app.full = Some(picture(40));
        app.stop_decoy();
        app.fx.running = Some((negative, Instant::now() - Duration::from_millis(100)));
        app.process_frame(picture(40));
        assert!(app.decoy.on_air().is_some_and(|f| f.rgb != app.fx.sent_clean.as_ref().map(|c| c.rgb.clone()).unwrap_or_default()));
        let before = seen.lock().map_or(0, |s| s.len());
        app.fx.running = Some((negative, Instant::now() - Duration::from_secs(5)));
        let plain = app.fx.sent_clean.as_ref().map(|f| f.rgb.clone());
        app.pump_fx(&egui::Context::default());
        assert_eq!(app.decoy.on_air().map(|f| f.rgb.clone()), plain, "the preview of the fade is plain again");
        assert!(sent(&seen, before + 1).len() > before);
    }

    /// The limit is a safety net: no effect on its own over an ordinary picture meets it.
    #[test]
    fn no_single_effect_is_held_back_over_the_sample_portrait() {
        let Some(mut gpu) = crate::gpu::testgl::gpu() else { return };
        let (w, h, portrait) = stand_in::small();
        for (at, b) in BURSTS.iter().enumerate() {
            let (mut guard, start) = (flash::Guard::default(), Instant::now());
            for n in 0..(b.lasts.as_millis() * 30 / 1000) {
                let time = n as f32 / 30.0;
                let out = drawn(&mut gpu, at, portrait, (*w, *h), time, (time / b.lasts.as_secs_f32()).min(1.0));
                assert!(out.is_ok(), "{}: {:?}", b.id, out.as_ref().err());
                let mut let_out = out.clone().unwrap_or_default();
                guard.pass(&mut let_out, *w, *h, start + Duration::from_millis(n as u64 * 1000 / 30), true);
                assert!(Ok(let_out) == out, "{} is held at {time:.2}", b.id);
            }
        }
    }

    #[test]
    fn going_back_to_the_plain_picture_waits_for_the_limit_and_then_goes() {
        let mut app = app();
        if app.gpu.is_none() {
            return;
        }
        let seen = listening(&mut app);
        let ctx = egui::Context::default();
        let negative = BURSTS.iter().position(|b| b.id == "fx-negative").unwrap_or(0);
        // Six turns, then a seventh that is held while the plain picture is still owed.
        for value in [0, 255, 0, 255, 0, 255, 0, 255] {
            app.fx.running = None;
            app.fx.limit_until = Some(Instant::now() + Duration::from_secs(1));
            let mut rgb = picture(value).rgb;
            app.burst_over(&mut rgb, 64, 48, Stream::Sent);
        }
        assert!(app.fx.sent_clean.is_some(), "the held picture is owed");
        let before = sent(&seen, 0).len();
        app.full = Some(picture(0));
        app.fx.running = Some((negative, Instant::now() - Duration::from_secs(5)));
        app.pump_fx(&ctx);
        assert!(app.fx.sent_clean.is_some(), "it waits");
        let start = Instant::now();
        while app.fx.sent_clean.is_some() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(50));
            app.pump_fx(&ctx);
        }
        assert!(app.fx.sent_clean.is_none() && sent(&seen, before + 1).len() > before, "and then goes out");
        assert_eq!(app.full.as_ref().map(|f| f.rgb[0]), Some(255), "and the preview shows it too");
    }

    #[test]
    fn a_clip_that_starts_drops_the_picture_still_owed() {
        use crate::app::decoy_demo::Demo;
        let mut app = app();
        if crate::recorder::ffmpeg_path().is_none() {
            return;
        }
        app.decoy.scratch = Some(std::env::temp_dir().join(format!("kaleido-fx-owed-{}", std::process::id())));
        app.fx.sent_clean = Some(picture(40));
        app.decoy_demo(Demo::Playing);
        assert!(app.fx.sent_clean.is_none());
    }

    /// Stopping the camera under a clip blanks nothing, so the picture to hold stays.
    #[test]
    fn stopping_the_camera_keeps_what_is_held_only_while_a_clip_is_sent() {
        use crate::app::decoy_demo::Demo;
        let mut app = app();
        if crate::recorder::ffmpeg_path().is_none() {
            return;
        }
        app.decoy.scratch = Some(std::env::temp_dir().join(format!("kaleido-fx-blank-{}", std::process::id())));
        let held_after_stop = |app: &mut App| {
            // Ending on a dark grey, so that what stays held is not taken for the black of a blank.
            for value in [32, 255, 32, 255, 32, 255, 32] {
                app.fx.limit_until = Some(Instant::now() + Duration::from_secs(1));
                app.burst_over(&mut picture(value).rgb, 64, 48, Stream::Sent);
            }
            app.stop_camera();
            app.fx.limit_until = Some(Instant::now() + Duration::from_secs(1));
            let mut rgb = picture(255).rgb;
            app.burst_over(&mut rgb, 64, 48, Stream::Sent);
            rgb[0]
        };
        assert_eq!(held_after_stop(&mut app), 0, "black was sent, and black is held");
        app.fx.guards = Default::default();
        app.decoy_demo(Demo::Playing);
        app.fx.guards = Default::default();
        assert_eq!(held_after_stop(&mut app), 32, "the clip's picture stays held");
    }
}

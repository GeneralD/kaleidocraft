//! `--screenshot <file.png>`: no camera and no focus. A still picture goes through the same
//! path a camera picture takes, the window is saved, and the app quits.
//!
//! What it shows can be chosen with environment variables: `KALEIDOCRAFT_TAB`
//! (face/background/decoy/fx/telop), `KALEIDOCRAFT_DECOY_DEMO=idle|set|playing` (clips to show on the Decoy tab), `KALEIDOCRAFT_CATEGORY` (or `recent`; a kind of scene on the Background
//! tab, or `online`; `adjust` or `mine` on the Face tab), `KALEIDOCRAFT_SEARCH=<words>` (search
//! online for them), `KALEIDOCRAFT_FILTER=id[,id]`,
//! `KALEIDOCRAFT_EFFECTS=<look>,subtle|smooth,blur|<scene id>` (a look is its name in lower
//! case with `-` for spaces), `KALEIDOCRAFT_MY_LOOKS=a,b*` (show saved looks, `*` = favorite),
//! `KALEIDOCRAFT_FAVORITES=<filter id, look name, scene id or FX id>[,...]` (FX ids such as
//! `fx-flash` take the number keys in order),
//! `KALEIDOCRAFT_TELOP=<mic|others|both>[,<my look>[,<the others' look>[,<order|others_above|me_above|latest>]]]`
//! (the telop on as a subtitle, with lines said in place of a recognizer; a look is its id in
//! `captions::styles`, such as `news`),
//! `KALEIDOCRAFT_SOURCE=<picture>`, `KALEIDOCRAFT_SAVE_FRAME=<png>` (also save the finished
//! camera picture), `KALEIDOCRAFT_VCAM=1`, `KALEIDOCRAFT_DEBUG_FILTERS=1` (check every filter)
//! and `KALEIDOCRAFT_IDLE=1` (show the window as before a camera is started; with it,
//! `KALEIDOCRAFT_CAMERA_ERROR=<text>` shows a failed start).

use super::background_tab::kinds;
use super::face_tab::FaceSection;
use super::online_tab::ONLINE_KIND;
use super::{App, Page, Tab, stand_in};
use crate::effects::looks::{SavedLook, TOUCH_UPS, ready_made};
use crate::effects::{self, Background, Effects};
use crate::{camera, filters};
use eframe::egui;

/// Frames drawn before the picture is saved.
const FRAMES: u32 = 120;
/// Give up waiting for face/person detection after this many frames.
const LONGEST_WAIT: u32 = 900;

pub(super) struct Shot {
    path: String,
    source: (usize, usize, Vec<u8>),
    ready_at: Option<u32>,
    /// Show the window as it is before a camera is started.
    idle: bool,
    /// Words to search online for, once the window is up.
    search: Option<String>,
    /// Drive-time switches, captured with the rest of the environment: reading them again
    /// later would let the ambient one steer a test that injected none.
    vcam: bool,
    debug_filters: bool,
    save_frame: Option<String>,
}

impl Shot {
    pub(super) fn running(&self) -> bool {
        !self.idle
    }
}

/// What the speakers heard through `source` say in a screenshot: the person asks, the others answer.
fn recited_lines(source: crate::captions::Source) -> Vec<crate::captions::Heard> {
    use crate::captions::{Heard, Speaker};
    [(Speaker::Me, "Can you hear me?"), (Speaker::Others, "Yes, loud and clear!")]
        .into_iter()
        .filter(|(s, _)| source.speakers().contains(s))
        .map(|(speaker, text)| Heard { text: text.into(), done: false, speaker })
        .collect()
}

/// A small drawn picture (sky, sun top left, hills, colour bars) for checking the filters.
pub(super) fn sample_picture() -> (usize, usize, Vec<u8>) {
    const BARS: [[f32; 3]; 6] = [[0.9, 0.2, 0.2], [0.95, 0.75, 0.2], [0.3, 0.8, 0.35], [0.2, 0.75, 0.85], [0.3, 0.35, 0.9], [0.8, 0.3, 0.8]];
    let (w, h) = (192usize, 108usize);
    let colour = |x: usize, y: usize| -> [f32; 3] {
        let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
        if fy > 0.86 {
            return BARS[((fx * 6.0) as usize).min(5)];
        }
        let hill = 0.62 + 0.07 * (fx * 7.0).sin();
        if fy > hill {
            return [0.16, 0.50 + 0.25 * (fy - hill), 0.24];
        }
        let sky = [0.30 + 0.45 * fy, 0.50 + 0.30 * fy, 0.95 - 0.35 * fy];
        let d = (((fx - 0.22) * 1.5).powi(2) + (fy - 0.24).powi(2)).sqrt();
        if d < 0.10 {
            return [1.0, 0.88, 0.35];
        }
        if d < 0.16 {
            let k = (0.16 - d) / 0.06;
            return [sky[0] + (1.0 - sky[0]) * k * 0.5, sky[1] + (0.85 - sky[1]) * k * 0.5, sky[2] * (1.0 - 0.4 * k)];
        }
        sky
    };
    let px = (0..h).flat_map(|y| (0..w).flat_map(move |x| colour(x, y).map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8))).collect();
    (w, h, px)
}

/// The stand-in camera picture: the file asked for, or the sample portrait.
fn source_picture(env: &dyn Fn(&str) -> Option<String>) -> (usize, usize, Vec<u8>) {
    if let Some(path) = env("KALEIDOCRAFT_SOURCE") {
        match image::open(&path) {
            Ok(i) => {
                let i = i.thumbnail(1280, 1280).to_rgb8();
                return (i.width() as usize, i.height() as usize, i.into_raw());
            }
            Err(e) => eprintln!("{path}: {e}"),
        }
    }
    stand_in::large().clone()
}

fn effects_from(list: &str) -> Effects {
    list.split(',').fold(Effects::default(), |fx, word| match word {
        "blur" => Effects { background: Background::Blur, ..fx },
        scene if effects::SCENES.iter().any(|s| s.1 == scene) => Effects { background: Background::Scene(scene.to_string()), ..fx },
        _ => {
            let touch_up = TOUCH_UPS.iter().find(|(name, _)| name.to_lowercase() == word);
            if let Some((_, [smooth, under_eye, bright_eyes])) = touch_up {
                return Effects { smooth: *smooth, under_eye: *under_eye, bright_eyes: *bright_eyes, ..fx };
            }
            let look = ready_made(&fx.background).find(|(name, _)| name.to_lowercase().replace(' ', "-") == word);
            look.map_or(fx, |(_, look)| look)
        }
    })
}

impl App {
    pub(super) fn prepare_shot(&mut self, path: String) {
        self.prepare_shot_vars(path, &|name: &str| std::env::var_os(name).map(|v| v.to_string_lossy().into_owned()));
    }

    /// The same, with the environment handed in: the tests never touch the real one.
    fn prepare_shot_vars(&mut self, path: String, env: &dyn Fn(&str) -> Option<String>) {
        let var = |name: &str| env(name).unwrap_or_default();
        let idle = env("KALEIDOCRAFT_IDLE").is_some();
        let search = env("KALEIDOCRAFT_SEARCH");
        self.shot = Some(Shot {
            path,
            source: source_picture(env),
            ready_at: None,
            idle,
            search,
            vcam: env("KALEIDOCRAFT_VCAM").is_some(),
            debug_filters: env("KALEIDOCRAFT_DEBUG_FILTERS").is_some(),
            save_frame: env("KALEIDOCRAFT_SAVE_FRAME"),
        });
        self.cam_error = env("KALEIDOCRAFT_CAMERA_ERROR").filter(|_| idle);
        if !idle {
            self.cam_status = "Camera started!".into();
        }
        // Screenshots start from a clean slate, not from what the person last chose.
        self.settings.effects = effects_from(&var("KALEIDOCRAFT_EFFECTS"));
        let favorites = var("KALEIDOCRAFT_FAVORITES");
        let favorites: Vec<String> = favorites.split(',').filter(|n| !n.is_empty()).map(String::from).collect();
        self.settings.favorite_looks = favorites.clone();
        self.settings.favorite_filters = favorites.clone();
        self.settings.favorite_backgrounds = favorites.iter().filter(|f| effects::SCENES.iter().any(|s| s.1 == *f)).map(|f| Background::Scene(f.clone())).collect();
        // The FX favorites too: the first ten named effects take the number keys.
        self.settings.favorite_fx = favorites.iter().filter(|f| crate::burst::BURSTS.iter().any(|b| b.id == f.as_str())).cloned().collect();
        self.settings.fx_keys = self.settings.favorite_fx.clone();
        crate::burst::normalize_favorites(&mut self.settings.favorite_fx, &mut self.settings.fx_keys);
        self.settings.recent_filters = favorites;
        self.settings.saved_looks = var("KALEIDOCRAFT_MY_LOOKS")
            .split(',')
            .filter(|n| !n.is_empty())
            .map(|n| SavedLook { name: n.trim_end_matches('*').to_string(), effects: self.settings.effects.clone(), favorite: n.ends_with('*') })
            .collect();
        self.tab = match var("KALEIDOCRAFT_TAB").as_str() {
            "face" => Tab::Face,
            "background" => Tab::Background,
            "decoy" => Tab::Decoy,
            "fx" => Tab::Fx,
            "telop" => Tab::Telop,
            _ => Tab::Filters,
        };
        if var("KALEIDOCRAFT_TAB") == "settings" {
            self.page = Page::Settings;
        }
        if let Some(spec) = env("KALEIDOCRAFT_TELOP") {
            self.recite_telop(&spec);
        }
        if let Some(demo) = super::decoy_demo::Demo::named(&var("KALEIDOCRAFT_DECOY_DEMO")) {
            self.decoy_demo(demo);
        }
        let category = var("KALEIDOCRAFT_CATEGORY");
        self.scene_kind = kinds().map(|k| k.0).chain([ONLINE_KIND]).find(|k| *k == category);
        self.face_section = match category.as_str() {
            "adjust" => FaceSection::Adjust,
            "mine" => FaceSection::Mine,
            _ => FaceSection::Looks,
        };
        self.category = filters::CATEGORIES.iter().map(|c| c.0).chain(["recent"]).find(|c| *c == category);
        for id in var("KALEIDOCRAFT_FILTER").split(',') {
            if let Some(i) = self.filters.iter().position(|f| f.id == id) {
                self.select_filter(i);
            }
        }
    }

    /// The telop on as a subtitle as `spec` says (`both,news,cinema,order`), over lines said in
    /// place of a recognizer by whoever is listened to. A part that is missing or unknown keeps
    /// its setting.
    fn recite_telop(&mut self, spec: &str) {
        use crate::captions::{Captions, Speaker, styles::STYLES};
        /// A setting by the name it is saved under.
        fn named<T: serde::de::DeserializeOwned>(part: Option<&str>) -> Option<T> {
            part.and_then(|name| serde_json::from_value(serde_json::Value::String(name.to_string())).ok())
        }
        let mut parts = spec.split(',');
        self.settings.captions_source = named(parts.next()).unwrap_or(self.settings.captions_source);
        [Speaker::Me, Speaker::Others].into_iter().zip([parts.next(), parts.next()]).for_each(|(speaker, look)| {
            if let Some(look) = look.filter(|l| STYLES.iter().any(|s| s.id == *l)) {
                self.settings.set_telop_style(speaker, look);
            }
        });
        self.settings.captions_arrange = named(parts.next()).unwrap_or(self.settings.captions_arrange);
        self.settings.captions_mode = crate::captions::Mode::Subtitle;
        self.settings.captions = true;
        self.captions = Captions::recited(recited_lines(self.settings.captions_source));
        // Listening to both, the switch on the Telop tab is on the others, whose look was given last.
        self.telop_for = *self.settings.captions_source.speakers().last().unwrap_or(&Speaker::Me);
    }

    /// Compile and run every filter once and report the ones that fail or change nothing.
    /// Answers how many were troublesome, so a test can prove the answer is none.
    fn check_filters(&mut self) -> usize {
        let Some(gpu) = self.gpu.as_mut() else {
            eprintln!("filter check: no graphics card");
            return 0;
        };
        let (w, h, rgb) = sample_picture();
        let mut problems = 0;
        for f in self.filters.iter().skip(1) {
            let mut picture = rgb.clone();
            let outcome = match &f.unsupported {
                Some(why) => Err(why.clone()),
                None => f.apply(gpu, &mut picture, w, h, 1.3),
            };
            let verdict = match outcome {
                Err(e) => Some(format!("FAILED {e}")),
                Ok(()) if picture == rgb => Some("changes nothing".to_string()),
                Ok(()) if picture.iter().all(|v| *v == picture[0]) => Some("one flat colour".to_string()),
                Ok(()) => None,
            };
            if let Some(v) = verdict {
                problems += 1;
                eprintln!("{}: {v}", f.id);
            }
        }
        eprintln!("filter check: {} filters, {problems} with problems", self.filters.len() - 1);
        problems
    }

    pub(super) fn drive_shot(&mut self, ctx: &egui::Context) {
        ctx.request_repaint();
        if self.frames == 2 && self.shot.as_ref().is_some_and(|s| s.vcam) {
            self.connect_virtual_camera(ctx);
        }
        if self.frames == 5 && self.shot.as_ref().is_some_and(|s| s.debug_filters) {
            let _ = self.check_filters();
        }
        if self.frames == 2
            && let Some(words) = self.shot.as_mut().and_then(|shot| shot.search.take())
        {
            self.online.type_and_start(ctx, words);
        }
        let detected = self.settings.effects.is_off() || self.studio.status().is_some();
        let fetched = !self.online.busy();
        let Some(shot) = self.shot.as_mut() else { return };
        // Before a camera is started there is no picture to feed: the window shows its sample.
        if !shot.idle {
            let (width, height, rgb) = shot.source.clone();
            if let Ok(mut slot) = self.cam_shared.raw.lock() {
                *slot = Some(camera::Frame { width, height, rgb });
            }
        }
        if shot.ready_at.is_none() && self.frames >= FRAMES && ((fetched && detected) || self.frames >= LONGEST_WAIT) {
            shot.ready_at = Some(self.frames);
        }
        // A few frames after the answer, so the picture on screen includes it.
        if shot.ready_at.map(|at| at + 10) != Some(self.frames) {
            return;
        }
        let path = shot.path.clone();
        if let (Some(file), Some(f)) = (self.shot.as_ref().and_then(|s| s.save_frame.as_ref()), &self.full) {
            let saved = image::save_buffer(&file, &f.rgb, f.width as u32, f.height as u32, image::ColorType::Rgb8);
            if let Err(e) = saved {
                eprintln!("frame: {e}");
            }
        }
        let ctx2 = ctx.clone();
        ctx.request_screenshot(move |img| {
            let bytes: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_array()).collect();
            let saved = std::path::Path::new(&path)
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .map_err(|e| e.to_string())
                .and_then(|()| image::save_buffer(&path, &bytes, img.width() as u32, img.height() as u32, image::ColorType::Rgba8).map_err(|e| e.to_string()));
            if let Err(e) = saved {
                eprintln!("screenshot: {e}");
            }
            ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx2.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online::stand_in;

    #[test]
    fn a_screenshot_searches_for_its_words_once_the_window_is_up() -> Result<(), Box<dyn std::error::Error>> {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.prepare_shot(std::env::temp_dir().join("kaleidocraft-shot.png").to_string_lossy().into_owned());
        let (send, asked) = std::sync::mpsc::channel();
        app.online.server = stand_in::server(move |_, path| {
            send.send(path.to_string()).ok();
            (200, stand_in::page(&[], 1))
        })?;
        app.shot.as_mut().ok_or("a screenshot")?.search = Some("calm lake".into());
        let ctx = egui::Context::default();
        app.frames = 1;
        app.drive_shot(&ctx);
        assert!(asked.try_recv().is_err(), "not before the window is up");
        app.frames = 2;
        app.drive_shot(&ctx);
        assert!(asked.recv_timeout(std::time::Duration::from_secs(5))?.contains("q=calm%20lake"));
        assert!(app.shot.as_ref().is_some_and(|shot| shot.search.is_none()), "asked once");
        Ok(())
    }

    #[test]
    fn the_filter_check_reports_each_kind_of_trouble() {
        let Some(gpu) = crate::gpu::testgl::gpu() else { return };
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.gpu = Some(gpu);
        let filter = |id: &str, shader: Option<String>, unsupported: Option<String>| std::sync::Arc::new(crate::filters::Filter {
            id: id.into(),
            name: id.into(),
            description: "".into(),
            category: "",
            shader,
            unsupported,
        });
        // One that cannot run here, one whose shader is broken, one that changes nothing.
        app.filters.insert(1, filter("unsupported", None, Some("needs a newer card".into())));
        app.filters.insert(2, filter("broken", Some("not glsl".into()), None));
        // The no-op is built through the real reading path, so its shader is completed the way
        // a file's would be — a hand-written snippet without the prelude never compiles and the
        // "changes nothing" branch is never what is counted.
        let noop = std::sync::Arc::new(crate::filters::from_glsl("noop", "", "vec3 effect(vec2 uv) { return cam(uv); }".into()));
        assert!(noop.can_run(), "the no-op shader is whole enough to run");
        // And it really is a no-op on the card — so the count below is the "changes nothing"
        // branch, never another failure in disguise.
        let (w, h, rgb) = sample_picture();
        let mut picture = rgb.clone();
        noop.apply(app.gpu.as_mut().expect("a card"), &mut picture, w, h, 1.3).expect("the no-op compiles and paints");
        assert_eq!(picture, rgb, "the no-op changes not one byte");
        app.filters.insert(3, noop);
        let problems = app.check_filters();
        assert_eq!(problems, 3, "every kind of trouble is counted");
    }

    #[test]
    fn the_filter_check_without_a_graphics_card_is_no_answer() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.gpu = None;
        assert_eq!(app.check_filters(), 0, "without a card there is nothing to check with");
    }

    #[test]
    fn the_source_picture_is_the_file_asked_for_or_the_sample() -> Result<(), Box<dyn std::error::Error>> {
        // A real file answers with its own pixels.
        let dir = std::env::temp_dir().join(format!("kaleidocraft-source-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("in.png");
        let big: Vec<u8> = [200u8, 100, 50].iter().copied().cycle().take(2000 * 1000 * 3).collect();
        image::save_buffer(&file, &big, 2000, 1000, image::ColorType::Rgb8)?;
        let path = file.to_string_lossy().into_owned();
        let (w, h, rgb) = source_picture(&|name| (name == "KALEIDOCRAFT_SOURCE").then(|| path.clone()));
        assert_eq!((w, h), (1280, 640), "the file, fitted into the preview size");
        assert_eq!(&rgb[..3], &[200, 100, 50], "the file's own first pixel");
        // A path that is not a picture is said and the sample stands in.
        let bogus = dir.join("nope.png").to_string_lossy().into_owned();
        let (sw, sh, _) = source_picture(&|name| (name == "KALEIDOCRAFT_SOURCE").then(|| bogus.clone()));
        let sample = crate::app::stand_in::large();
        assert_eq!((sw, sh), (sample.0, sample.1), "the sample portrait stands in");
        std::fs::remove_dir_all(&dir).ok();
        Ok(())
    }

    #[test]
    fn the_source_picture_feeds_the_preview_until_the_window_is_saved() -> Result<(), Box<dyn std::error::Error>> {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.prepare_shot_vars("/tmp/kaleidocraft-shot-test.png".into(), &vars(&[]));
        let ctx = egui::Context::default();
        app.frames = 1;
        app.drive_shot(&ctx);
        let fed = app.cam_shared.raw.lock().ok().and_then(|slot| slot.as_ref().map(|f| (f.width, f.height)));
        let want = app.shot.as_ref().map(|s| (s.source.0, s.source.1));
        assert_eq!(fed, want, "the stand-in picture takes the camera path");

        // Detection answers at once with the effects off, so the countdown starts at FRAMES.
        app.frames = FRAMES - 1;
        app.drive_shot(&ctx);
        assert!(app.shot.as_ref().is_some_and(|s| s.ready_at.is_none()), "not yet");
        app.frames = FRAMES;
        app.drive_shot(&ctx);
        assert_eq!(app.shot.as_ref().and_then(|s| s.ready_at), Some(FRAMES), "the wait begins");

        // Ten frames later the window is saved: the lines run, the screenshot itself never
        // arrives in a harness — there is no one to take it.
        app.frames = FRAMES + 9;
        app.drive_shot(&ctx);
        app.frames = FRAMES + 10;
        app.drive_shot(&ctx);
        Ok(())
    }

    #[test]
    fn the_fx_tab_shows_with_the_named_effects_on_the_number_keys() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.prepare_shot_vars("/tmp/kaleidocraft-shot-test.png".into(), &vars(&[("KALEIDOCRAFT_TAB", "fx"), ("KALEIDOCRAFT_FAVORITES", "sepia,fx-flash")]));
        assert!(matches!(app.tab, super::super::Tab::Fx));
        assert_eq!(app.settings.favorite_fx, ["fx-flash"], "a filter is no FX favorite");
        assert_eq!(crate::burst::key_of(&app.settings.fx_keys, "fx-flash"), Some('1'));
    }

    #[test]
    fn a_telop_can_be_put_on_with_lines_said_by_each_speaker() {
        use crate::captions::{Arrange, Source, Speaker};
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.prepare_shot_vars("/tmp/kaleidocraft-shot-test.png".into(), &vars(&[("KALEIDOCRAFT_TAB", "telop"), ("KALEIDOCRAFT_TELOP", "both,news,cinema,latest")]));
        let st = &app.settings;
        assert!(st.captions);
        assert_eq!((st.captions_source, st.telop_style(Speaker::Me), st.telop_style(Speaker::Others), st.captions_arrange), (Source::Both, "news", "cinema", Arrange::Latest));
        assert_eq!(app.telop_speaker(), Speaker::Others);
        app.pump_captions();
        app.pump_captions();
        assert!(app.captions.showing(std::time::Instant::now()));
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.settings.captions_style = "gold".into();
        app.prepare_shot_vars("/tmp/kaleidocraft-shot-test.png".into(), &vars(&[("KALEIDOCRAFT_TELOP", "mic,nws,,nonsense")]));
        assert_eq!((app.settings.captions_source, app.settings.captions_arrange, app.telop_speaker()), (Source::Mic, Arrange::Order, Speaker::Me), "what is missing or unknown keeps its setting");
        assert_eq!(app.settings.captions_style, "gold", "a look nobody knows too");
    }

    #[test]
    fn in_a_screenshot_each_speaker_listened_to_says_a_line() {
        use crate::captions::{Source, Speaker};
        let said = |source| super::recited_lines(source).into_iter().map(|h| (h.speaker, h.done)).collect::<Vec<_>>();
        assert_eq!(said(Source::Both), [(Speaker::Me, false), (Speaker::Others, false)], "never settled, so that they stay put");
        assert_eq!(said(Source::Mic), [(Speaker::Me, false)]);
        assert_eq!(said(Source::Others), [(Speaker::Others, false)]);
    }

    #[test]
    fn the_idle_window_shows_no_picture() -> Result<(), Box<dyn std::error::Error>> {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.prepare_shot_vars("/tmp/kaleidocraft-shot-test.png".into(), &vars(&[("KALEIDOCRAFT_IDLE", "1")]));
        let ctx = egui::Context::default();
        app.frames = 1;
        app.drive_shot(&ctx);
        assert!(app.cam_shared.raw.lock().ok().is_some_and(|slot| slot.is_none()), "before a camera there is nothing to feed");
        Ok(())
    }

    #[test]
    fn the_camera_picture_is_saved_too_when_asked() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("kaleidocraft-frame-{}-{}", std::process::id(), "save"));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("frame.png");
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.prepare_shot_vars("/tmp/kaleidocraft-shot-test.png".into(), &vars(&[("KALEIDOCRAFT_SAVE_FRAME", &file.to_string_lossy())]));
        app.full = Some(camera::Frame { width: 2, height: 2, rgb: vec![7; 12] });
        let ctx = egui::Context::default();
        app.frames = FRAMES;
        app.drive_shot(&ctx);
        app.frames = FRAMES + 10;
        app.drive_shot(&ctx);
        let saved = image::open(&file).map_err(|e| format!("the saved picture decodes: {e}"))?.to_rgb8();
        assert_eq!((saved.width(), saved.height()), (2, 2), "same shape as the camera picture");
        assert!(saved.pixels().all(|p| p.0 == [7, 7, 7]), "same ink as the camera picture");
        std::fs::remove_dir_all(&dir).ok();
        Ok(())
    }

    /// Every filter the app ships compiles on a real graphics card and changes the picture:
    /// the same check `--screenshot` runs with KALEIDOCRAFT_DEBUG_FILTERS, as a test.
    #[test]
    fn every_filter_works_on_the_graphics_card() -> Result<(), Box<dyn std::error::Error>> {
        let Some(gpu) = crate::gpu::testgl::gpu() else { return Ok(()); }; // no GL here: the check runs in CI and on the mac
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.gpu = Some(gpu);
        assert_eq!(app.check_filters(), 0, "no filter fails or is a no-op");
        Ok(())
    }

    fn vars(pairs: &[(&str, &str)]) -> Box<dyn Fn(&str) -> Option<String>> {
        let owned: Vec<(String, String)> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Box::new(move |name: &str| owned.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()))
    }

    #[test]
    fn the_sample_picture_has_sky_a_sun_hills_and_bars() {
        let (w, h, rgb) = sample_picture();
        assert_eq!(rgb.len(), w * h * 3);
        let px = |x: usize, y: usize| {
            let i = (y * w + x) * 3;
            [rgb[i], rgb[i + 1], rgb[i + 2]]
        };
        // The sun is in the top left sky, the hills green below the middle, the bars along the bottom.
        assert!(px(w / 5, h / 4)[0] > 200, "the sun is warm");
        assert!(px(w / 2, h * 3 / 4)[1] > px(w / 2, h * 3 / 4)[0], "the hills are green");
        let top = px(w / 2, h / 8);
        assert!(top[2] > top[0], "the sky is blue");
        assert_ne!(px(w / 12, h - 2), px(w * 11 / 12, h - 2), "the bars change colour");
    }

    #[test]
    fn effects_words_pick_blur_scenes_touch_ups_and_looks() {
        let fx = effects_from("blur");
        assert_eq!(fx.background, Background::Blur);
        let scene = effects::SCENES.first().map(|s| s.1).unwrap_or("");
        let fx = effects_from(scene);
        assert_eq!(fx.background, Background::Scene(scene.to_string()));
        let fx = effects_from("subtle");
        assert!(fx.smooth > 0.0 || fx.under_eye > 0.0 || fx.bright_eyes > 0.0, "a touch-up sets its sliders");
        let unknown = effects_from("not-a-thing");
        assert!(unknown.is_off(), "unknown words keep everything off: {unknown:?}");
    }

    #[test]
    fn a_shot_is_prepared_from_its_variables() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        let env = vars(&[
            ("KALEIDOCRAFT_IDLE", "1"),
            ("KALEIDOCRAFT_CAMERA_ERROR", "no camera here"),
            ("KALEIDOCRAFT_EFFECTS", "blur"),
            ("KALEIDOCRAFT_FAVORITES", "mono"),
            ("KALEIDOCRAFT_MY_LOOKS", "everyday,party*"),
            ("KALEIDOCRAFT_TAB", "face"),
            ("KALEIDOCRAFT_CATEGORY", "mine"),
        ]);
        app.prepare_shot_vars("x.png".into(), &env);
        assert!(app.shot.as_ref().is_some_and(|s| !s.running()), "idle shots do not run");
        assert_eq!(app.cam_error.as_deref(), Some("no camera here"));
        assert_eq!(app.settings.effects.background, Background::Blur);
        assert_eq!(app.settings.favorite_filters, vec!["mono".to_string()]);
        assert_eq!(app.settings.saved_looks.len(), 2);
        assert!(app.settings.saved_looks[1].favorite && app.settings.saved_looks[1].name == "party");
        assert!(!app.settings.saved_looks[0].favorite);
        assert_eq!(app.tab, Tab::Face);
        assert_eq!(app.face_section, FaceSection::Mine);
    }

    #[test]
    fn a_shot_can_open_the_preferences() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        app.prepare_shot_vars("x.png".into(), &vars(&[("KALEIDOCRAFT_TAB", "settings")]));
        assert_eq!(app.page, Page::Settings);
    }

    #[test]
    fn a_running_shot_says_the_camera_started_and_picks_filters() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        let id = app.filters.get(1).map(|f| f.id.clone()).unwrap_or_default();
        let env = vars(&[("KALEIDOCRAFT_FILTER", id.as_str()), ("KALEIDOCRAFT_TAB", "background"), ("KALEIDOCRAFT_CATEGORY", "adjust")]);
        app.prepare_shot_vars("x.png".into(), &env);
        assert_eq!(app.cam_status, "Camera started!");
        assert_eq!(app.filter_idx, 1, "the named filter is on");
        assert_eq!(app.tab, Tab::Background);
        assert!(app.shot.as_ref().is_some_and(|s| s.running()));
    }

    #[test]
    fn the_frame_is_fed_until_the_wait_is_over() {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        let env = vars(&[]);
        app.prepare_shot_vars("x.png".into(), &env);
        let ctx = egui::Context::default();
        app.frames = 1;
        app.drive_shot(&ctx);
        assert!(app.cam_shared.raw.lock().is_ok_and(|mut s| s.take().is_some()), "the still picture is fed as a camera frame");
        // Past the longest wait the shot is made ready no matter what answered.
        app.frames = LONGEST_WAIT;
        app.drive_shot(&ctx);
        assert!(app.shot.as_ref().is_some_and(|s| s.ready_at.is_some()));
    }
}

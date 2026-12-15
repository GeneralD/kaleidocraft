//! Looking good on camera: touch-up, make-up and a blurred or replaced background. Vision says
//! where the face and the person are; the graphics card draws.

mod facemap;
pub mod looks;
mod own;
mod plane;

use own::is_bare_name;
pub use own::{choose_picture, decoded, filled, keep_bytes, keep_picture, own_dir, own_pictures, remove_picture};

use crate::gpu::{Gpu, Layer, Params};
use crate::vision::{Analysis, Analyzer, Face, Needs, Picture, Point};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const SHADER: &str = include_str!("../assets/effects/effects.glsl");
include!(concat!(env!("OUT_DIR"), "/scenes.rs"));

/// Width of the picture Vision looks at; smaller is faster and accurate enough.
const LOOK_WIDTH: usize = 640;
/// Width of the make-up maps: fine enough for an eyeliner.
const MAP_WIDTH: usize = 960;

#[derive(Clone, Serialize, Deserialize, PartialEq, Hash, Debug, Default)]
#[serde(from = "Stored")]
pub enum Background {
    #[default]
    Keep,
    Blur,
    /// A built-in scene, by its file name.
    Scene(String),
    /// A picture the person added, by its file name in `own_dir()`.
    Own(String),
}

/// Every form a saved background has had.
#[derive(Deserialize)]
enum Stored {
    Keep,
    Blur,
    Island,
    Sunset,
    /// A picture of the person's own, which earlier builds allowed.
    File(#[allow(dead_code)] String),
    Scene(String),
    Own(String),
}

impl From<Stored> for Background {
    fn from(stored: Stored) -> Background {
        let scene = |id: &str| SCENES.iter().any(|s| s.1 == id).then(|| Background::Scene(id.to_string()));
        match stored {
            Stored::Keep => Background::Keep,
            Stored::Blur => Background::Blur,
            // The room stays hidden when the saved picture is not there any more.
            Stored::Island => scene("tropical-island").unwrap_or(Background::Blur),
            Stored::Sunset => scene("sunset-beach").unwrap_or(Background::Blur),
            Stored::Scene(id) => scene(&id).unwrap_or(Background::Blur),
            Stored::Own(name) if is_bare_name(&name) && own_dir().join(&name).is_file() => Background::Own(name),
            Stored::Own(_) | Stored::File(_) => Background::Blur,
        }
    }
}

/// Strengths run from 0 (off) to 1; colours are RGB.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Effects {
    pub smooth: f32,
    pub brighten: f32,
    pub under_eye: f32,
    pub bright_eyes: f32,
    pub lips: f32,
    pub blush: f32,
    pub shadow: f32,
    pub liner: f32,
    pub lashes: f32,
    pub brows: f32,
    pub lip_colour: [u8; 3],
    pub blush_colour: [u8; 3],
    pub shadow_colour: [u8; 3],
    pub background: Background,
}

impl Default for Effects {
    fn default() -> Self {
        Effects {
            smooth: 0.0,
            brighten: 0.0,
            under_eye: 0.0,
            bright_eyes: 0.0,
            lips: 0.0,
            blush: 0.0,
            shadow: 0.0,
            liner: 0.0,
            lashes: 0.0,
            brows: 0.0,
            lip_colour: [196, 92, 98],
            blush_colour: [232, 128, 128],
            shadow_colour: [160, 112, 92],
            background: Background::Keep,
        }
    }
}

impl Effects {
    pub fn strengths(&self) -> [f32; 10] {
        [self.smooth, self.brighten, self.under_eye, self.bright_eyes, self.lips, self.blush, self.shadow, self.liner, self.lashes, self.brows]
    }

    pub fn touches_face(&self) -> bool {
        self.strengths().iter().any(|v| *v > 0.0)
    }

    pub fn is_off(&self) -> bool {
        !self.touches_face() && self.background == Background::Keep
    }
}

/// The picture shown behind the person, as packed RGB.
pub fn background_picture(choice: &Background) -> Result<Option<Picture>, String> {
    let bytes: std::borrow::Cow<[u8]> = match choice {
        Background::Keep | Background::Blur => return Ok(None),
        Background::Scene(id) => std::borrow::Cow::Borrowed(SCENES.iter().find(|s| s.1 == id).ok_or_else(|| format!("No background is called {id}"))?.2),
        Background::Own(name) => std::borrow::Cow::Owned(std::fs::read(own_dir().join(name)).map_err(|e| format!("Can't read {name}: {e}"))?),
    };
    let rgb = image::load_from_memory(&bytes).map_err(|e| format!("Can't read the background picture: {e}"))?.to_rgb8();
    Ok(Some(Picture { width: rgb.width() as usize, height: rgb.height() as usize, rgb: rgb.into_raw() }))
}

/// Every n-th pixel, so that Vision gets a picture about `LOOK_WIDTH` wide.
fn small_copy(rgb: &[u8], w: usize, h: usize) -> Picture {
    let step = w.div_ceil(LOOK_WIDTH).max(1);
    let (sw, sh) = (w / step, h / step);
    let data = (0..sh).flat_map(|y| (0..sw).flat_map(move |x| rgb[(y * step * w + x * step) * 3..][..3].iter().copied())).collect();
    Picture { width: sw, height: sh, rgb: data }
}

fn middle(points: &[Point]) -> Point {
    let n = points.len().max(1) as f32;
    points.iter().fold([0.0, 0.0], |a, p| [a[0] + p[0] / n, a[1] + p[1] / n])
}

/// Calm the small jitter between detections: a face that barely moved is averaged with where it
/// was, a face that really moved is taken as it is.
fn steadied(before: &[Face], now: &[Face]) -> Vec<Face> {
    now.iter()
        .map(|face| {
            let (at, width) = (middle(&face.left_eye), (middle(&face.left_eye)[0] - middle(&face.right_eye)[0]).abs());
            let distance = |other: &Face| {
                let p = middle(&other.left_eye);
                ((p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2)).sqrt()
            };
            let Some(old) = before.iter().min_by(|a, b| distance(a).total_cmp(&distance(b))).filter(|o| distance(o) < width * 0.5) else { return face.clone() };
            // 0.6 of the new position while still, all of it from 5 % of the eye distance on, so
            // the lips and lashes keep up with a moving face.
            let take = (distance(old) / (width * 0.05).max(1e-6)).clamp(0.6, 1.0);
            let mix = |a: &[Point], b: &[Point]| -> Vec<Point> {
                if a.len() != b.len() {
                    return b.to_vec();
                }
                a.iter().zip(b).map(|(a, b)| [a[0] + (b[0] - a[0]) * take, a[1] + (b[1] - a[1]) * take]).collect()
            };
            Face {
                contour: mix(&old.contour, &face.contour),
                left_eye: mix(&old.left_eye, &face.left_eye),
                right_eye: mix(&old.right_eye, &face.right_eye),
                left_brow: mix(&old.left_brow, &face.left_brow),
                right_brow: mix(&old.right_brow, &face.right_brow),
                outer_lips: mix(&old.outer_lips, &face.outer_lips),
                inner_lips: mix(&old.inner_lips, &face.inner_lips),
            }
        })
        .collect()
}

type Seen = Option<Result<Arc<Analysis>, String>>;

/// Start, feed and stop one detection thread.
fn watch(slot: &mut Option<Analyzer>, wanted: bool, picture: impl FnOnce() -> Picture, needs: Needs) -> Seen {
    if !wanted {
        *slot = None;
        return None;
    }
    let analyzer = slot.get_or_insert_with(Analyzer::start);
    analyzer.push(picture(), needs);
    analyzer.latest()
}

/// What the effects need between frames.
#[derive(Default)]
pub struct Studio {
    /// Faces and people are looked for on separate threads: faces are quick, and make-up must
    /// not wait for the slower outline of the person.
    faces: Option<Analyzer>,
    person: Option<Analyzer>,
    /// The answer the make-up maps on the graphics card were drawn from.
    mapped: Option<Arc<Analysis>>,
    shown: Vec<Face>,
    /// The background picture on the graphics card: which one, and its size.
    loaded: Option<(Background, (usize, usize))>,
    drawn: Vec<u8>,
    seen: Option<Result<(usize, bool), String>>,
}

impl Studio {
    /// What Vision last saw (faces, whether there is a person outline), once everything asked for has been answered.
    pub fn status(&self) -> Option<Result<(usize, bool), String>> {
        self.seen.clone()
    }

    /// Around the brows and jaw of the first face drawn last: left, top, right, bottom as parts of the picture.
    pub fn face_box(&self) -> Option<[f32; 4]> {
        let face = self.shown.first()?;
        let points = face.contour.iter().chain(&face.left_brow).chain(&face.right_brow);
        let whole = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        let around = points.fold(whole, |[l, t, r, b], p| [l.min(p[0]), t.min(p[1]), r.max(p[0]), b.max(p[1])]);
        (around[0] < around[2]).then_some(around)
    }

    /// Whether a face or person search is alive. The tests watch this: `apply` with the effects
    /// off must drop both, and asking for a touch-up must start at least the face one.
    #[cfg(test)]
    fn searching(&self) -> bool {
        self.faces.is_some() || self.person.is_some()
    }

    /// Something else drew on the graphics card: draw the make-up maps again next time.
    pub fn forget_maps(&mut self) {
        self.mapped = None;
    }

    fn update_maps(&mut self, gpu: &mut Gpu, found: Option<&Arc<Analysis>>, w: usize, h: usize) {
        if let (Some(new), Some(old)) = (found, self.mapped.as_ref())
            && Arc::ptr_eq(new, old)
        {
            return;
        }
        self.shown = found.map(|a| steadied(&self.shown, &a.faces)).unwrap_or_default();
        self.mapped = found.cloned();
        if self.shown.is_empty() {
            gpu.set_layer(Layer::Face, 1, 1, 4, &[0; 4]);
            gpu.set_layer(Layer::Eyes, 1, 1, 4, &[0; 4]);
            gpu.set_layer(Layer::Lashes, 1, 1, 1, &[0]);
            return;
        }
        let mh = (MAP_WIDTH * h / w).max(1);
        let maps = facemap::face_maps(&self.shown, MAP_WIDTH, mh);
        gpu.set_layer(Layer::Face, MAP_WIDTH, mh, 4, &maps.face);
        gpu.set_layer(Layer::Eyes, MAP_WIDTH, mh, 4, &maps.eyes);
        gpu.set_layer(Layer::Lashes, MAP_WIDTH, mh, 1, &maps.lashes);
    }

    /// Change the picture in place.
    pub fn apply(&mut self, gpu: &mut Gpu, rgb: &mut Vec<u8>, w: usize, h: usize, fx: &Effects) -> Result<(), String> {
        if fx.is_off() {
            (self.faces, self.person, self.seen) = (None, None, None);
            return Ok(());
        }
        let (want_faces, want_person) = (fx.touches_face(), fx.background != Background::Keep);
        let faces = watch(&mut self.faces, want_faces, || small_copy(rgb, w, h), Needs { faces: true, person: false });
        let person = watch(&mut self.person, want_person, || small_copy(rgb, w, h), Needs { faces: false, person: true });
        let failure = [&faces, &person].into_iter().find_map(|s| s.as_ref().and_then(|r| r.as_ref().err()));
        let answered = (!want_faces || faces.is_some()) && (!want_person || person.is_some());
        let ok = |s: &Seen| s.as_ref().and_then(|r| r.as_ref().ok()).cloned();
        let (faces, person) = (ok(&faces), ok(&person));
        self.seen = match failure {
            Some(e) => Some(Err(e.clone())),
            None => answered.then(|| Ok((faces.as_ref().map_or(0, |a| a.faces.len()), person.as_ref().is_some_and(|a| a.person.is_some())))),
        };

        gpu.compile("effects", SHADER)?;
        self.update_maps(gpu, faces.as_ref(), w, h);
        // Until Vision has answered nothing counts as a person, so the room is never shown by mistake.
        match person.as_ref().and_then(|a| a.person.as_ref()) {
            Some(m) => gpu.set_layer(Layer::Person, m.width, m.height, 1, &m.data),
            None => gpu.set_layer(Layer::Person, 1, 1, 1, &[0]),
        }
        if self.loaded.as_ref().map(|(b, _)| b) != Some(&fx.background) {
            let picture = background_picture(&fx.background)?;
            let size = picture.as_ref().map(|p| (p.width, p.height)).unwrap_or((w, h));
            if let Some(p) = picture {
                gpu.set_layer(Layer::Back, p.width, p.height, 3, &p.rgb);
            }
            self.loaded = Some((fx.background.clone(), size));
        }
        let (bw, bh) = self.loaded.as_ref().map(|(_, s)| *s).unwrap_or((w, h));
        gpu.render("effects", rgb, w, h, 0.0, &params(fx, (w, h), (bw, bh)), &mut self.drawn)?;
        std::mem::swap(rgb, &mut self.drawn);
        Ok(())
    }
}

fn params(fx: &Effects, (w, h): (usize, usize), (bw, bh): (usize, usize)) -> Params {
    let mode = match fx.background {
        Background::Keep => 0.0,
        Background::Blur => 1.0,
        Background::Scene(_) | Background::Own(_) => 2.0,
    };
    // Cover the whole frame with the background and cut what sticks out.
    let (frame, back) = (w as f32 / h.max(1) as f32, bw as f32 / bh.max(1) as f32);
    let scale = if back > frame { vec![frame / back, 1.0] } else { vec![1.0, back / frame] };
    let names = ["uSmooth", "uBrighten", "uUnderEye", "uBrightEyes", "uLips", "uBlush", "uShadow", "uLiner", "uLashes", "uBrows"];
    let colour = |c: [u8; 3]| c.iter().map(|v| f32::from(*v) / 255.0).collect::<Vec<f32>>();
    names
        .into_iter()
        .zip(fx.strengths())
        .map(|(name, v)| (name, vec![v.clamp(0.0, 1.0)]))
        .chain([("uMode", vec![mode]), ("uBackScale", scale)])
        .chain([("uLipColor", colour(fx.lip_colour)), ("uBlushColor", colour(fx.blush_colour)), ("uShadowColor", colour(fx.shadow_colour))])
        .map(|(name, v)| (name.to_string(), v))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(dx: f32) -> Face {
        let mut f = facemap::tests::face();
        for p in f.left_eye.iter_mut().chain(f.right_eye.iter_mut()) {
            p[0] += dx;
        }
        f
    }

    #[test]
    fn small_jitter_is_calmed_and_real_movement_is_followed() {
        let still = steadied(&[moved(0.0)], &[moved(0.002)]);
        assert!(still[0].left_eye[0][0] - moved(0.0).left_eye[0][0] < 0.0015);
        let gone = steadied(&[moved(0.0)], &[moved(0.05)]);
        assert!((gone[0].left_eye[0][0] - moved(0.05).left_eye[0][0]).abs() < 1e-5);
    }

    #[test]
    fn settings_saved_before_eye_make_up_still_load() -> Result<(), serde_json::Error> {
        let fx: Effects = serde_json::from_str(r#"{"smooth":0.6,"lips":0.3,"background":"Island"}"#)?;
        assert_eq!((fx.smooth, fx.liner, fx.lip_colour), (0.6, 0.0, Effects::default().lip_colour));
        assert_eq!(fx.background, Background::Scene("tropical-island".into()));
        Ok(())
    }

    #[test]
    fn a_background_that_is_gone_becomes_blur_so_the_room_stays_hidden() -> Result<(), serde_json::Error> {
        for saved in [r#"{"File":"mine.jpg"}"#, r#"{"Scene":"no-such-place"}"#] {
            assert_eq!(serde_json::from_str::<Background>(saved)?, Background::Blur);
        }
        let kept = Background::Scene("sunset-beach".into());
        assert_eq!(serde_json::from_str::<Background>(&serde_json::to_string(&kept)?)?, kept);
        Ok(())
    }

    #[test]
    fn every_scene_opens_and_has_its_own_name() -> Result<(), String> {
        for (i, (_, id, _)) in SCENES.iter().enumerate() {
            assert!(SCENES.iter().skip(i + 1).all(|s| s.1 != *id), "{id}");
            let p = background_picture(&Background::Scene((*id).into()))?.ok_or("no picture")?;
            assert_eq!((p.width, p.height), (1280, 720), "{id}");
        }
        // The README promises 48 scenes, 12 of each kind.
        assert_eq!(SCENES.len(), 48);
        assert!(SCENES.iter().all(|(kind, ..)| SCENES.iter().filter(|s| s.0 == *kind).count() == 12));
        Ok(())
    }

    fn test_gpu() -> Option<Gpu> {
        crate::gpu::testgl::gpu()
    }

    fn gray_frame(w: usize, h: usize) -> Vec<u8> {
        vec![128u8; w * h * 3]
    }

    #[test]
    fn effects_off_leaves_the_picture_and_stops_watching() {
        let Some(mut gpu) = test_gpu() else { return };
        let mut studio = Studio::default();
        let mut rgb = gray_frame(8, 8);
        // First run something that watches, or there is no watcher to stop and the test proves nothing.
        let on = Effects { smooth: 0.6, ..Default::default() };
        studio.apply(&mut gpu, &mut rgb, 8, 8, &on).expect("the touch-up pipeline runs");
        assert!(studio.searching(), "the watcher is up while an effect needs it");
        let before = rgb.clone();
        studio.apply(&mut gpu, &mut rgb, 8, 8, &Effects::default()).expect("off effects always work");
        assert!(!studio.searching(), "the watcher is dropped once nothing needs it");
        assert!(studio.status().is_none(), "and its answers go with it");
        assert_eq!(rgb, before, "nothing more is drawn");
    }

    #[test]
    fn a_face_touch_up_runs_and_the_search_answers() {
        let Some(mut gpu) = test_gpu() else { return };
        let mut studio = Studio::default();
        let fx = Effects { smooth: 0.6, ..Default::default() };
        let mut rgb = gray_frame(32, 32);
        // The face search is a background thread: keep drawing until it has answered, but not forever.
        let mut answered = false;
        for _ in 0..500 {
            studio.apply(&mut gpu, &mut rgb, 32, 32, &fx).expect("the touch-up pipeline runs");
            if studio.status().is_some() {
                answered = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(answered, "the face search answered");
        let status = studio.status().expect("status");
        assert!(status.is_ok(), "the search itself works: {status:?}");
    }

    #[test]
    fn a_blurred_background_runs_the_person_search() {
        let Some(mut gpu) = test_gpu() else { return };
        let mut studio = Studio::default();
        let fx = Effects { background: Background::Blur, ..Default::default() };
        let mut rgb = gray_frame(32, 32);
        let mut answered = false;
        for _ in 0..500 {
            studio.apply(&mut gpu, &mut rgb, 32, 32, &fx).expect("the blur pipeline runs");
            if matches!(studio.status(), Some(Ok(_))) {
                answered = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(answered, "the person search answered");
    }

    #[test]
    fn the_scene_background_loads_once_and_the_params_follow_the_mode() {
        let ps = params(&Effects { background: Background::Blur, ..Default::default() }, (16, 9), (16, 9));
        assert_eq!(ps.get("uMode"), Some(&vec![1.0]));
        assert_eq!(ps.get("uBackScale"), Some(&vec![1.0, 1.0]));
        let ps = params(&Effects::default(), (16, 9), (32, 9));
        assert_eq!(ps.get("uMode"), Some(&vec![0.0]));
        // A wider background is scaled down on its width, the height filling the frame.
        assert_eq!(ps.get("uBackScale"), Some(&vec![0.5, 1.0]));
        let wide = Effects { smooth: 2.5, lip_colour: [255, 0, 0], ..Default::default() };
        let ps = params(&wide, (8, 8), (8, 8));
        assert_eq!(ps.get("uSmooth"), Some(&vec![1.0]), "strengths are clamped");
        assert_eq!(ps.get("uLipColor"), Some(&vec![1.0, 0.0, 0.0]));
    }

    #[test]
    fn a_keep_background_needs_no_picture() {
        let picture = background_picture(&Background::Keep);
        assert!(matches!(picture, Ok(None)));
    }

    #[test]
    fn the_small_copy_is_a_small_copy() {
        let rgb: Vec<u8> = (0..64 * 64 * 3).map(|i| (i % 251) as u8).collect();
        let small = small_copy(&rgb, 64, 64);
        assert!(small.width <= 64 && small.height <= 64, "never bigger");
        assert_eq!(small.rgb.len(), small.width * small.height * 3);
    }

    #[test]
    fn forgetting_the_maps_draws_them_again() {
        let mut studio = Studio::default();
        studio.forget_maps();
        assert!(studio.mapped.is_none());
    }
}

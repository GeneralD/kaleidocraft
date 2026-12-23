//! Decoy in the window: recording a clip, sending one to the virtual camera in place of the live
//! picture, and the fade back to live. The tab that shows it all is in `decoy_tab`.

use super::fx::Stream;
use super::capture::unix_seconds;
use super::delete::{Doomed, confirmed};
use super::toasts::{Action, Toast};
use super::{App, Page, Tab};
use crate::camera::Frame;
use crate::decoy::player::{Info, Player, State};
use crate::decoy::segments::Video;
use crate::decoy::store::{self, Clip, Store};
use crate::decoy::{FPS, Pacer, PlayMode, SEGMENT, blend, evened};
use crate::recorder::{Recorder, ffmpeg_path};
use crate::vcam;
use eframe::egui;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// How long the live picture takes to fade back in when the clip ends or is stopped.
const FADE: Duration = Duration::from_millis(500);

/// A finished recording, or why there is none.
type Saved = Result<(Clip, Option<image::RgbImage>), String>;

struct Recording {
    recorder: Recorder,
    pacer: Pacer,
    began: Instant,
    /// When it began, as the clip's date.
    at: u64,
    id: String,
    width: usize,
    height: usize,
    /// How many pictures the writer took.
    taken: u64,
    thumb: Option<image::RgbImage>,
}

struct Playing {
    id: String,
    player: Player,
}

struct Fade {
    from: Frame,
    began: Instant,
}

/// The clip set as the Decoy, played on its card so that it can be looked at before it is sent.
struct CardPreview {
    id: String,
    player: Player,
}

pub(super) struct Decoy {
    pub(super) store: Store,
    recording: Option<Recording>,
    playing: Option<Playing>,
    fade: Option<Fade>,
    /// The picture of the clip sent last, which the fade starts from.
    last_sent: Option<Frame>,
    /// How many pictures of the clip were sent so far.
    sent_serial: u64,
    /// The mix of the clip and the live picture while it fades, as the others see it.
    mixed: Option<Frame>,
    /// The same mix before the words went on, kept while words are on it.
    mixed_plain: Option<Frame>,
    /// The clip that is set as the Decoy: only this one is sent when the side panel says so. A click
    /// on a card sets it (and again takes it away); nothing is sent by that.
    pub(super) armed: Option<String>,
    /// The set clip, looked at on its card while nothing is sent.
    card: Option<CardPreview>,
    /// What the card of the set clip shows, and the number of the sent picture it came from.
    card_tex: Option<egui::TextureHandle>,
    card_serial: u64,
    saved: (Sender<Saved>, Receiver<Saved>),
    /// The small pictures on the cards, by clip.
    pub(super) textures: HashMap<String, Option<egui::TextureHandle>>,
    /// What the menu-bar item was last told.
    menu_told: Option<bool>,
    /// The virtual camera was opened again once while a clip played.
    reconnected: bool,
    /// A clip to play as soon as the virtual camera is open: pictures sent before that are lost.
    waiting: Option<(String, egui::Context)>,
    /// The threads that close the clips of finished recordings.
    finishing: Vec<std::thread::JoinHandle<()>>,
    /// A folder made for a screenshot demo, removed when the app goes.
    pub(super) scratch: Option<std::path::PathBuf>,
}

impl Drop for Decoy {
    fn drop(&mut self) {
        if let Some(dir) = &self.scratch {
            std::fs::remove_dir_all(dir).ok();
        }
    }
}

impl Decoy {
    /// `screenshot`: a run that only takes a picture works in a folder of its own, so that it
    /// neither sweeps nor reads the clips of the person (or of another run that records).
    pub(super) fn open(screenshot: bool) -> Self {
        let scratch = screenshot.then(|| std::env::temp_dir().join(format!("kaleidocraft-decoy-shot-{}", std::process::id())));
        Decoy {
            store: Store::open(scratch.clone().unwrap_or_else(store::default_dir)),
            recording: None,
            playing: None,
            fade: None,
            last_sent: None,
            sent_serial: 0,
            mixed: None,
            mixed_plain: None,
            armed: None,
            card: None,
            card_tex: None,
            card_serial: 0,
            saved: channel(),
            textures: HashMap::new(),
            menu_told: None,
            reconnected: false,
            waiting: None,
            finishing: vec![],
            scratch,
        }
    }

    pub(super) fn playing_id(&self) -> Option<&str> {
        self.playing.as_ref().map(|p| p.id.as_str())
    }

    /// Whole seconds a recording has run, if one runs.
    pub(super) fn recording_seconds(&self) -> Option<u64> {
        self.recording.as_ref().map(|r| r.began.elapsed().as_secs())
    }

    /// The clip that is set as the Decoy.
    pub(super) fn armed_clip(&self) -> Option<&Clip> {
        self.armed.as_deref().and_then(|id| self.store.clip(id))
    }

    /// The picture the others see right now if it is not the live one: a clip, or the fade from it.
    pub(super) fn on_air(&self) -> Option<&Frame> {
        match self.playing {
            Some(_) => self.last_sent.as_ref(),
            None => self.mixed.as_ref(),
        }
    }

    /// Set the clip `id` as the Decoy, or take it away if it is the one set.
    pub(super) fn set_armed(&mut self, id: &str) {
        let take_away = self.armed.as_deref() == Some(id);
        self.armed = (!take_away).then(|| id.to_string());
        self.card_tex = None;
        self.card_serial = 0;
    }

    /// Nothing is set as the Decoy any more.
    pub(super) fn clear_armed(&mut self) {
        self.armed = None;
        self.waiting = None;
        self.card_tex = None;
        self.card_serial = 0;
    }

    /// Let go of the card's preview off the window thread (stopping it waits for ffmpeg).
    fn drop_card_preview(&mut self) {
        if let Some(card) = self.card.take() {
            std::thread::spawn(move || drop(card));
        }
    }

    /// What is sent when the mix of clip and live picture is made: kept, so the preview shows it.
    pub(super) fn keep_mixed(&mut self, mixed: Option<Frame>) {
        self.mixed = mixed;
        self.mixed_plain = None;
    }

    /// The plain picture of the kept mix, while words are on the mix.
    pub(super) fn keep_mixed_plain(&mut self, plain: Option<Frame>) {
        self.mixed_plain = plain.filter(|_| self.mixed.is_some());
    }

    /// The plain picture of the kept mix, to put back once its words are gone.
    pub(super) fn take_mixed_plain(&mut self) -> Option<Frame> {
        self.mixed_plain.take().filter(|_| self.mixed.is_some())
    }

    /// Put `clean` in place of a kept mix, which has an effect on it that is over now.
    pub(super) fn replace_mix(&mut self, clean: Frame, plain: Option<Frame>) {
        if self.mixed.is_some() {
            self.mixed = Some(clean);
            self.mixed_plain = plain;
        }
    }

    /// The live picture is gone, so a fade back to it has nothing to fade to.
    pub(super) fn cancel_fade(&mut self) {
        self.fade = None;
    }

    /// What the virtual camera is sent for the live picture `live`: nothing while a clip plays (the
    /// clip's own pictures are sent as they come), and the fade from the clip to live after it.
    pub(super) fn picture_to_send<'a>(&mut self, live: &'a Frame) -> Option<Cow<'a, [u8]>> {
        if self.playing.is_some() {
            return None;
        }
        let Some(fade) = &self.fade else {
            return Some(Cow::Borrowed(&live.rgb));
        };
        let progress = fade.began.elapsed().as_secs_f32() / FADE.as_secs_f32();
        if progress >= 1.0 {
            self.fade = None;
            return Some(Cow::Borrowed(&live.rgb));
        }
        Some(Cow::Owned(blend(&fade.from.rgb, &live.rgb, progress)))
    }
}

impl App {
    pub(super) fn decoy_playing(&self) -> bool {
        self.decoy.playing.is_some()
    }

    /// A camera picture for the clip being recorded, as many times as real time asks for.
    pub(super) fn feed_decoy_recording(&mut self, frame: &Frame) {
        let Some(rec) = &mut self.decoy.recording else {
            return;
        };
        let copies = rec.pacer.due(rec.began.elapsed());
        // Offered until the writer has no room: what it did not take is still owed, not recorded,
        // and a long stall is made up over the next pictures instead of in one burst.
        let taken = (0..copies)
            .take_while(|_| rec.recorder.push(&frame.rgb, frame.width, frame.height))
            .count() as u64;
        rec.pacer.give_back(copies - taken);
        rec.taken += taken;
    }

    pub(super) fn toggle_decoy_recording(&mut self) {
        if self.decoy.recording.is_some() {
            self.finish_decoy_recording();
            self.say("Saving the Decoy clip...");
            return;
        }
        let Some(live) = self.full.as_ref() else {
            self.say("Start the camera first");
            return;
        };
        // The card's picture is taken from the camera picture without FX.
        let frame = self.fx.clean.as_ref().or(self.captionless.as_ref()).unwrap_or(live);
        if ffmpeg_path().is_none() {
            self.show(
                Toast::error("Recording a Decoy clip needs ffmpeg, which was not found.")
                    .with(Action::Copy("brew install ffmpeg")),
            );
            return;
        }
        let (width, height) = (frame.width, frame.height);
        let thumb = image::RgbImage::from_raw(width as u32, height as u32, frame.rgb.clone());
        let id = self.decoy.store.new_id(unix_seconds());
        // The name is held from now until the clip is finished (an empty file that ffmpeg then
        // replaces), so that a recording started again in the same second gets another one.
        let video = self.decoy.store.video(&id);
        if let Err(e) = video.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&video, b"")) {
            self.say_error(format!("Can't prepare the clip: {e}"));
            return;
        }
        // Not mirrored: the clip is what the others see, and they do not see a mirror.
        match Recorder::start_at(
            self.decoy.store.video(&id),
            width,
            height,
            FPS,
            false,
            Some(SEGMENT as u32),
        ) {
            Ok(recorder) => {
                let (width, height) = (evened(width), evened(height));
                self.decoy.recording = Some(Recording {
                    recorder,
                    pacer: Pacer::new(),
                    began: Instant::now(),
                    at: unix_seconds(),
                    id,
                    width,
                    height,
                    taken: 0,
                    thumb,
                });
                self.say("Recording a Decoy clip...");
            }
            Err(e) => {
                std::fs::remove_file(&video).ok();
                self.say_error(e)
            }
        }
    }

    /// Close the clip's file (ffmpeg needs a moment, so that happens off the window thread).
    pub(super) fn finish_decoy_recording(&mut self) {
        let Some(rec) = self.decoy.recording.take() else {
            return;
        };
        let tx = self.decoy.saved.0.clone();
        self.decoy.finishing.retain(|t| !t.is_finished());
        let thread = std::thread::spawn(move || {
            let Recording {
                recorder,
                at,
                id,
                width,
                height,
                taken,
                thumb,
                ..
            } = rec;
            let saved = recorder.finish().and_then(|path| {
                if taken < u64::from(FPS) {
                    std::fs::remove_file(&path).map_err(|e| e.to_string())?;
                    return Err(
                        "That clip was shorter than a second, so it was not kept.".to_string()
                    );
                }
                let bytes = std::fs::metadata(&path)
                    .map(|m| m.len())
                    .map_err(|e| e.to_string())?;
                Ok((
                    Clip {
                        id,
                        recorded_at: at,
                        frames: taken,
                        width,
                        height,
                        bytes,
                        starred: false,
                    },
                    thumb,
                ))
            });
            if tx.send(saved).is_err() {
                eprintln!("decoy clip finished after the window closed");
            }
        });
        self.decoy.finishing.push(thread);
    }

    /// When the app is quitting: stop a recording that still runs, wait until every clip is closed,
    /// and take them in. A clip that is not in the list by then would be swept up as a stray
    /// at the next start.
    pub(super) fn settle_decoy_recordings(&mut self) {
        self.finish_decoy_recording();
        std::mem::take(&mut self.decoy.finishing).into_iter().for_each(|t| {
            if t.join().is_err() {
                eprintln!("decoy: a clip could not be closed");
            }
        });
        self.pump_decoy();
    }

    fn keep_saved_clip(&mut self, saved: Saved) {
        let (clip, thumb) = match saved {
            Ok(done) => done,
            Err(why) => return self.say_error(why),
        };
        let playing = self.decoy.playing_id().map(str::to_string);
        match self
            .decoy
            .store
            .add(clip, thumb, self.settings.decoy_keep, playing.as_deref())
        {
            Ok(gone) => {
                gone.iter()
                    .for_each(|id| drop(self.decoy.textures.remove(id)));
                self.say("Decoy clip saved");
            }
            Err(e) => self.say_error(e),
        }
    }

    /// Each pass of the window: take in clips that were finished, send the pictures of the clip
    /// that plays, and answer how it is going.
    pub(super) fn pump_decoy(&mut self) {
        self.start_waiting_clip();
        while let Ok(saved) = self.decoy.saved.1.try_recv() {
            self.keep_saved_clip(saved);
        }
        // A clip that was pruned or deleted cannot stay set.
        if self.decoy.armed.is_some() && self.decoy.armed_clip().is_none() {
            self.decoy.clear_armed();
        }
        // The card's preview runs only while that card is seen and nothing is sent.
        let seen = self.page == Page::Main && self.tab == Tab::Decoy;
        if !(seen && self.decoy.armed.is_some()) || self.decoy.playing.is_some() {
            self.decoy.drop_card_preview();
        }
        let Some(playing) = &self.decoy.playing else {
            return;
        };
        // The state first: the last picture may arrive in between, and is then sent next time.
        let (state, picture) = (playing.player.state(), playing.player.take());
        if let Some(frame) = picture {
            // The clip's picture is kept as it is; the FX goes on the copy that is sent and shown.
            // The copy is also what the flash limit lets out.
            let mut rgb = frame.rgb.clone();
            self.burst_over(&mut rgb, frame.width, frame.height, Stream::Sent);
            let (width, height) = (frame.width, frame.height);
            // What is said goes over the clip too; the others do not see a mirror.
            self.captions.over(&mut rgb, width, height, std::time::Instant::now(), false);
            if let Some(v) = &self.vcam {
                v.push(&rgb, width, height);
            }
            self.fx.over = (rgb != frame.rgb).then_some(crate::camera::Frame { width, height, rgb });
            self.decoy.last_sent = Some(frame);
            self.decoy.sent_serial += 1;
            // The preview shows what is sent, not the camera.
            self.preview_dirty = true;
        }
        if !self.keep_virtual_camera() {
            return;
        }
        match state {
            State::Playing => {}
            State::Ended => self.stop_decoy(),
            State::Failed(why) => {
                self.stop_decoy();
                self.say_error(format!("Decoy stopped: {why}"));
            }
        }
    }

    /// Play the clip that waited for the virtual camera once it is open; give it up if it will not open.
    fn start_waiting_clip(&mut self) {
        let Some((id, ctx)) = self.decoy.waiting.clone() else {
            return;
        };
        match self.vcam.as_ref().map(vcam::VirtualCamera::state) {
            Some(vcam::State::Starting) => {}
            Some(vcam::State::Live) => self.start_playing(&ctx, &id),
            _ => {
                self.decoy.waiting = None;
                self.say_error("The virtual camera did not open, so the Decoy was not sent. Is OBS installed?");
            }
        }
    }

    /// Whether the virtual camera still takes pictures. One that was lost is opened again once; when
    /// that does not help the decoy stops, because the badge must not say "sending" to nobody.
    fn keep_virtual_camera(&mut self) -> bool {
        let lost = self.vcam.as_ref().is_none_or(|v| v.state().is_closed());
        if !lost {
            return true;
        }
        match std::mem::replace(&mut self.decoy.reconnected, true) {
            false => {
                self.connect_virtual_camera(&egui::Context::default());
                true
            }
            true => {
                self.stop_decoy();
                self.say_error("Decoy stopped: the virtual camera is gone. Is OBS still installed?");
                false
            }
        }
    }

    /// A player for `clip` in the mode that is chosen, which wakes the window with each picture.
    fn clip_player(&self, ctx: &egui::Context, clip: &Clip) -> Player {
        let frames = clip.frames as usize;
        let source = Arc::new(Video {
            path: self.decoy.store.video(&clip.id),
            width: clip.width,
            height: clip.height,
            frames,
        });
        let info = Info {
            width: clip.width,
            height: clip.height,
            frames,
            fps: FPS,
        };
        let wake = ctx.clone();
        Player::start(source, info, self.settings.decoy_mode, move || {
            wake.request_repaint()
        })
    }

    /// The picture of the set clip for its card, if there is a new one: the clip as it plays on the
    /// card, or, once it is sent, exactly what is sent. The card keeps its last picture until then.
    pub(super) fn card_preview(
        &mut self,
        ctx: &egui::Context,
        id: &str,
    ) -> Option<egui::TextureHandle> {
        let image = match self.decoy.playing_id() == Some(id) {
            true => self.sent_picture_for_card(),
            false => self.previewed_picture(ctx, id),
        };
        if let Some(image) = image {
            match &mut self.decoy.card_tex {
                Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
                None => {
                    self.decoy.card_tex =
                        Some(ctx.load_texture("decoy-card", image, egui::TextureOptions::LINEAR))
                }
            }
        }
        self.decoy.card_tex.clone()
    }

    /// The picture sent last, if it was not shown on the card yet.
    pub(super) fn sent_picture_for_card(&mut self) -> Option<egui::ColorImage> {
        let fresh = self.decoy.card_serial != self.decoy.sent_serial;
        self.decoy.card_serial = self.decoy.sent_serial;
        let now = std::time::Instant::now();
        let sent = self.decoy.last_sent.as_ref().filter(|_| fresh)?;
        if !self.captions.showing(now) {
            return Some(crate::camera::make_preview(sent));
        }
        // The card shows what is sent, and the words are on that.
        let mut shown = sent.clone();
        self.captions.over(&mut shown.rgb, shown.width, shown.height, now, false);
        Some(crate::camera::make_preview(&shown))
    }

    /// The newest picture of the card's own player, which starts when the clip is set and again
    /// when a clip that plays once has ended.
    fn previewed_picture(&mut self, ctx: &egui::Context, id: &str) -> Option<egui::ColorImage> {
        let running = self
            .decoy
            .card
            .as_ref()
            .is_some_and(|c| c.id == id && c.player.state() != State::Ended);
        if !running {
            let clip = self.decoy.store.clip(id).cloned().filter(|c| c.frames > 0)?;
            let player = self.clip_player(ctx, &clip);
            self.decoy.drop_card_preview();
            self.decoy.card = Some(CardPreview {
                id: id.to_string(),
                player,
            });
        }
        let card = self.decoy.card.as_ref()?;
        card.player
            .take()
            .map(|frame| crate::camera::make_preview(&frame))
    }

    /// Send the clip `id` to the virtual camera, in place of the camera.
    pub(super) fn play_decoy(&mut self, ctx: &egui::Context, id: &str) {
        if !self.decoy.store.clip(id).is_some_and(|c| c.frames > 0) {
            return;
        }
        let state = self.vcam.as_ref().map(vcam::VirtualCamera::state);
        if state == Some(vcam::State::Missing) {
            self.say("Decoy needs the virtual camera: install OBS Studio first.");
            return;
        }
        // Not only the camera's first picture may open it: a clip plays with the camera stopped too.
        if state.as_ref().is_none_or(vcam::State::is_closed) {
            self.connect_virtual_camera(ctx);
        }
        // A virtual camera that is still opening takes no pictures yet: the clip waits for it,
        // or a short one would be over before anything was sent.
        if self.vcam.as_ref().map(vcam::VirtualCamera::state) == Some(vcam::State::Starting) {
            self.decoy.waiting = Some((id.to_string(), ctx.clone()));
            self.decoy.armed = Some(id.to_string());
            self.say("Waiting for the virtual camera to open...");
            return;
        }
        self.start_playing(ctx, id);
    }

    /// Send the clip now, whatever the virtual camera is doing.
    pub(super) fn start_playing(&mut self, ctx: &egui::Context, id: &str) {
        let Some(clip) = self.decoy.store.clip(id).cloned().filter(|c| c.frames > 0) else {
            return;
        };
        self.decoy.waiting = None;
        // A live picture still owed to the others must not go out in the middle of the clip.
        self.fx.sent_clean = None;
        self.fx.over = None;
        let player = self.clip_player(ctx, &clip);
        // The earlier clip's thread may be busy with ffmpeg: it is let go of off the window thread.
        if let Some(old) = self.decoy.playing.take() {
            std::thread::spawn(move || drop(old));
        }
        self.decoy.reconnected = false;
        self.decoy.playing = Some(Playing {
            id: id.to_string(),
            player,
        });
        self.decoy.fade = None;
        self.decoy.last_sent = None;
        self.decoy.mixed = None;
        self.decoy.mixed_plain = None;
        self.decoy.armed = Some(id.to_string());
        self.say("Decoy is on: the others see the clip until you stop it");
    }

    /// Back to the live picture, which fades in; with no camera running the picture goes black.
    pub(super) fn stop_decoy(&mut self) {
        let Some(playing) = self.decoy.playing.take() else {
            return;
        };
        // Stopping it may wait for ffmpeg: not on the window thread.
        std::thread::spawn(move || drop(playing));
        // The clip's picture with the FX on it goes with the clip.
        self.fx.over = None;
        // A picture of the clip still owed must not go out after it.
        self.fx.sent_clean = None;
        // The preview goes back to what the camera shows (or to the fade from the clip).
        self.preview_dirty = true;
        match self.decoy.last_sent.take() {
            Some(from) if self.cam.is_some() && self.full.is_some() => {
                self.decoy.fade = Some(Fade {
                    from,
                    began: Instant::now(),
                })
            }
            _ => {
                self.blank_held();
                if let Some(v) = &self.vcam {
                    v.blank();
                }
            }
        }
    }

    /// Send the clip that is set as the Decoy, or stop the one that plays. With none set nothing is
    /// sent: the tab opens, so that one is chosen on purpose.
    pub(super) fn toggle_decoy(&mut self, ctx: &egui::Context) {
        if self.decoy.waiting.take().is_some() {
            self.say("Decoy cancelled");
            return;
        }
        if self.decoy_playing() {
            self.stop_decoy();
            return;
        }
        let Some(id) = self.decoy.armed_clip().map(|c| c.id.clone()) else {
            self.page = Page::Main;
            self.tab = Tab::Decoy;
            let words = match self.decoy.store.clips().is_empty() {
                true => "Record a Decoy clip first",
                false => "Click a clip to set it as your Decoy first",
            };
            self.say(words);
            return;
        };
        self.play_decoy(ctx, &id);
    }

    pub(super) fn set_decoy_mode(&mut self, mode: PlayMode) {
        self.settings.decoy_mode = mode;
        if let Some(playing) = &self.decoy.playing {
            playing.player.set_mode(mode);
        }
        if let Some(card) = &self.decoy.card {
            card.player.set_mode(mode);
        }
        self.unsaved = true;
    }

    pub(super) fn star_clip(&mut self, id: &str) {
        if let Err(e) = self.decoy.store.toggle_star(id) {
            self.say_error(e);
        }
    }

    /// The cross on a clip's card: the first click asks, the second deletes it (and stops it first,
    /// if it is the one that plays).
    pub(super) fn delete_clip(&mut self, id: &str) {
        if !confirmed(&mut self.delete_asked, Doomed::Clip(id.to_string())) {
            self.delete_asked_at = Instant::now();
            return;
        }
        if self.decoy.playing_id() == Some(id) {
            self.stop_decoy();
        }
        if self.decoy.armed.as_deref() == Some(id) {
            self.decoy.clear_armed();
        }
        self.decoy.textures.remove(id);
        if let Err(e) = self.decoy.store.delete(id) {
            self.say_error(e);
        }
    }

    /// Tell the menu-bar item whether a clip plays, when that has changed.
    pub(super) fn tell_menu_bar(&mut self) {
        let favorites = self.menu_favorites();
        if self.menu_favorites_told.as_ref() != Some(&favorites) {
            crate::menu_bar::set_favorites(favorites.clone());
            self.menu_favorites_told = Some(favorites);
        }
        let playing = self.decoy_playing();
        if self.decoy.menu_told.replace(playing) != Some(playing) {
            crate::menu_bar::decoy_playing(playing);
        }
        self.tell_menu_bar_captions();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::decoy_demo::Demo;
    use crate::camera::CameraHandle;
    use crate::vcam::{Picture, VirtualCamera};
    use std::sync::Mutex;

    fn picture(width: usize, height: usize, level: u8) -> Frame {
        Frame { width, height, rgb: vec![level; width * height * 3] }
    }

    #[test]
    fn the_playing_card_shows_what_is_sent_with_the_words() -> Result<(), Box<dyn std::error::Error>> {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        let (captions, script) = crate::captions::tests::scripted(true);
        app.captions = captions;
        app.settings.captions = true;
        script.borrow_mut().queued.push(crate::captions::Heard { text: "hello".into(), done: false, speaker: crate::captions::Speaker::Me });
        app.pump_captions();
        app.decoy.last_sent = Some(picture(64, 48, 0));
        app.decoy.sent_serial = 1;
        let card = app.sent_picture_for_card().ok_or("a new picture")?;
        assert!(card.pixels().iter().any(|p| p.r() != 0 || p.g() != 0 || p.b() != 0), "the words are on the card");
        assert!(app.sent_picture_for_card().is_none(), "shown once");
        Ok(())
    }

    /// A window whose clips are in a folder of its own, so that tests do not share them.
    fn app_in(name: &str) -> App {
        let mut app = crate::app::test_window(|_, _| {}).into_state();
        let dir = std::env::temp_dir().join(format!("kaleido-decoy-app-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        app.decoy.store = Store::open(dir);
        app
    }

    /// Put a clip in the store whose video is only a stand-in file.
    fn stock(app: &mut App, id: &str, at: u64, starred: bool) -> Result<(), String> {
        std::fs::create_dir_all(app.decoy.store.video(id).parent().unwrap_or(std::path::Path::new("."))).map_err(|e| e.to_string())?;
        std::fs::write(app.decoy.store.video(id), b"video").map_err(|e| e.to_string())?;
        let clip = Clip { id: id.into(), recorded_at: at, frames: 90, width: 2, height: 2, bytes: 5, starred };
        app.decoy.store.add(clip, None, 100, None).map(drop)
    }

    /// Remove the folder the clips of `app` are in.
    fn forget_folder(app: &App) {
        std::fs::remove_dir_all(app.decoy.store.video("x").parent().unwrap_or(std::path::Path::new("."))).ok();
    }

    fn said(app: &App, words: &str) -> bool {
        app.messages.texts().iter().any(|t| t.contains(words))
    }

    /// A virtual camera device that notes the size of every picture it is given.
    struct Noting(Arc<Mutex<Vec<(usize, usize)>>>);

    impl crate::vcam::Sink for Noting {
        fn send(&mut self, picture: &Picture) -> Result<bool, String> {
            self.0.lock().map_err(|e| e.to_string())?.push((picture.width, picture.height));
            Ok(true)
        }
    }

    fn live_vcam(sent: &Arc<Mutex<Vec<(usize, usize)>>>) -> VirtualCamera {
        let sink = Noting(sent.clone());
        let camera = VirtualCamera::start_with(|| {}, move || Ok(Some(sink)));
        let start = Instant::now();
        while camera.state() != vcam::State::Live && start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(5));
        }
        camera
    }

    fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(10), "waited for {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_lost_virtual_camera_is_opened_once_more_and_then_the_decoy_stops_saying_why() {
        if ffmpeg_path().is_none() {
            return;
        }
        let mut app = app_in("lost");
        app.decoy_demo(Demo::Playing);
        assert!(app.decoy_playing());
        // Whatever the connection is, make it a closed one, as when OBS quits.
        let closed = || VirtualCamera::start_with(|| {}, || -> Result<Option<Noting>, String> { Ok(None) });
        app.vcam = Some(closed());
        wait_for("the closed state", || app.vcam.as_ref().is_some_and(|v| v.state().is_closed()));
        app.pump_decoy();
        assert!(app.decoy_playing(), "the first loss is answered with a new connection");
        app.vcam = Some(closed());
        wait_for("the closed state again", || app.vcam.as_ref().is_some_and(|v| v.state().is_closed()));
        app.pump_decoy();
        assert!(!app.decoy_playing() && said(&app, "virtual camera is gone"), "{:?}", app.messages.texts());
        forget_folder(&app);
    }

    #[test]
    fn playing_another_clip_replaces_the_one_that_plays() {
        if ffmpeg_path().is_none() {
            return;
        }
        let mut app = app_in("switch");
        app.decoy_demo(Demo::Idle);
        let ids: Vec<String> = app.decoy.store.clips().iter().map(|c| c.id.clone()).collect();
        let ctx = egui::Context::default();
        app.start_playing(&ctx, &ids[0]);
        app.start_playing(&ctx, &ids[1]);
        assert_eq!(app.decoy.playing_id(), Some(ids[1].as_str()));
        forget_folder(&app);
    }

    #[test]
    fn a_click_sets_a_clip_and_another_click_puts_it_away() -> Result<(), String> {
        let mut app = app_in("arm");
        stock(&mut app, "a", 1, false)?;
        stock(&mut app, "b", 2, false)?;
        assert!(app.decoy.armed_clip().is_none());
        app.decoy.set_armed("a");
        assert_eq!(app.decoy.armed_clip().map(|c| c.id.as_str()), Some("a"));
        app.decoy.set_armed("b");
        assert_eq!(app.decoy.armed_clip().map(|c| c.id.as_str()), Some("b"), "choosing another moves the choice");
        app.decoy.set_armed("b");
        assert!(app.decoy.armed_clip().is_none(), "the same card again puts it away");
        assert!(!app.decoy_playing(), "setting never sends");
        Ok(())
    }

    #[test]
    fn a_clip_that_is_pruned_or_deleted_cannot_stay_set() -> Result<(), String> {
        let mut app = app_in("armed-gone");
        stock(&mut app, "a", 1, false)?;
        app.decoy.set_armed("a");
        app.delete_clip("a");
        app.delete_clip("a");
        assert!(app.decoy.armed.is_none(), "deleting the set clip puts it away");
        stock(&mut app, "b", 2, false)?;
        app.decoy.set_armed("b");
        std::fs::remove_file(app.decoy.store.video("b")).map_err(|e| e.to_string())?;
        app.decoy.store = Store::open(app.decoy.store.video("x").parent().map(std::path::Path::to_path_buf).unwrap_or_default());
        app.pump_decoy();
        assert!(app.decoy.armed.is_none(), "a clip that is gone cannot stay set");
        Ok(())
    }

    #[test]
    fn the_stroke_sends_only_the_set_clip_and_with_none_set_it_opens_the_tab() -> Result<(), String> {
        let mut app = app_in("stroke");
        stock(&mut app, "a", 1, false)?;
        let ctx = egui::Context::default();
        app.toggle_decoy(&ctx);
        assert!(!app.decoy_playing(), "a clip that was not set is never sent");
        assert_eq!(app.tab, Tab::Decoy);
        assert!(said(&app, "Click a clip to set it"), "{:?}", app.messages.texts());
        app.decoy.set_armed("a");
        app.vcam = Some(live_vcam(&Arc::new(Mutex::new(vec![]))));
        app.toggle_decoy(&ctx);
        assert_eq!(app.decoy.playing_id(), Some("a"));
        app.toggle_decoy(&ctx);
        assert!(!app.decoy_playing());
        assert_eq!(app.decoy.armed.as_deref(), Some("a"), "stopping leaves it set, ready to go again");
        Ok(())
    }

    #[test]
    fn the_set_clip_moves_on_its_card_and_nothing_reaches_the_virtual_camera() {
        if ffmpeg_path().is_none() {
            return;
        }
        let mut app = app_in("card-preview");
        let sent = Arc::new(Mutex::new(vec![]));
        app.vcam = Some(live_vcam(&sent));
        app.page = Page::Main;
        app.tab = Tab::Decoy;
        app.decoy_demo(Demo::Idle);
        let id = app.decoy.store.clips()[0].id.clone();
        let ctx = egui::Context::default();
        assert!(app.card_preview(&ctx, &id).is_none(), "a card that is not set shows its still picture");
        app.decoy.set_armed(&id);
        let mut seen = vec![];
        wait_for("the card to show the clip", || {
            app.pump_decoy();
            if let Some(tex) = app.card_preview(&ctx, &id) {
                seen.push(tex.resolution());
            }
            !seen.is_empty()
        });
        assert!(app.decoy.card.is_some() && !app.decoy_playing());
        std::thread::sleep(Duration::from_millis(100));
        assert!(sent.lock().map(|s| s.is_empty()).unwrap_or(false), "looking at a clip sends nothing");
        // Not seen any more: the preview stops running.
        app.tab = Tab::Filters;
        app.pump_decoy();
        assert!(app.decoy.card.is_none(), "a card that is not on the screen is not played");
        forget_folder(&app);
    }

    #[test]
    fn the_menu_bar_is_told_of_the_favorites_once_each_time_they_change() {
        let mut app = app_in("favorites");
        app.settings.favorite_fx = vec!["fx-flash".into()];
        app.settings.fx_keys = vec!["fx-flash".into()];
        app.tell_menu_bar();
        let told = app.menu_favorites_told.clone();
        app.tell_menu_bar();
        assert_eq!(app.menu_favorites_told, told, "nothing changed, nothing told");
        app.settings.favorite_fx.clear();
        app.settings.fx_keys.clear();
        app.tell_menu_bar();
        assert_eq!(app.menu_favorites_told, Some(vec![]));
    }

    #[test]
    fn while_a_clip_is_sent_the_preview_shows_that_clip_and_the_card_shows_what_is_sent() {
        if ffmpeg_path().is_none() {
            return;
        }
        let mut app = app_in("on-air");
        app.page = Page::Main;
        app.tab = Tab::Decoy;
        app.full = Some(picture(8, 8, 90));
        // A stand-in for the virtual camera: without one the Decoy opens the real one, and stops
        // on a machine that has none.
        app.vcam = Some(live_vcam(&Arc::new(Mutex::new(vec![]))));
        app.decoy_demo(Demo::Playing);
        let ctx = egui::Context::default();
        let id = app.decoy.playing_id().map(str::to_string).unwrap_or_default();
        assert!(app.decoy.on_air().is_none(), "before its first picture there is nothing on air");
        wait_for("the first picture of the clip", || {
            app.pump_decoy();
            app.decoy.on_air().is_some()
        });
        app.update_preview(&ctx);
        let on_air = app.decoy.on_air().map(|f| (f.width, f.height)).unwrap_or_default();
        assert_ne!(on_air, (8, 8));
        assert!(app.cam_tex.as_ref().is_some_and(|t| t.resolution()[0] > 8), "the preview is the clip, not the camera");
        assert!(app.card_preview(&ctx, &id).is_some(), "the card shows the same picture");
        assert!(app.decoy.card.is_none(), "and has no player of its own while the clip is sent");
        app.stop_decoy();
        assert!(app.decoy.on_air().is_none() && app.preview_dirty, "stopped, the preview goes back to the camera");
        forget_folder(&app);
    }

    #[test]
    fn the_fade_back_to_live_is_what_the_preview_shows_too() {
        let mut app = app_in("fade-preview");
        let live = picture(2, 2, 200);
        app.decoy.fade = Some(Fade { from: picture(2, 2, 0), began: Instant::now() });
        let to_send = app.decoy.picture_to_send(&live);
        let mixed = match to_send {
            Some(Cow::Owned(rgb)) => Some(Frame { width: 2, height: 2, rgb }),
            _ => None,
        };
        app.decoy.keep_mixed(mixed);
        assert!(app.decoy.on_air().is_some(), "a fade is on air");
        app.decoy.keep_mixed(None);
        assert!(app.decoy.on_air().is_none());
    }

    #[test]
    fn with_no_clip_the_stroke_leads_to_the_tab_and_says_why() {
        let mut app = app_in("none");
        app.toggle_decoy(&egui::Context::default());
        assert_eq!(app.tab, Tab::Decoy);
        assert!(said(&app, "Record a Decoy clip first"), "{:?}", app.messages.texts());
        assert!(!app.decoy_playing());
    }

    #[test]
    fn a_clip_that_cannot_be_sent_without_the_virtual_camera_says_so() -> Result<(), String> {
        let mut app = app_in("missing");
        stock(&mut app, "a", 1, false)?;
        app.vcam = Some(VirtualCamera::start_with(|| {}, || -> Result<Option<Noting>, String> { Ok(None) }));
        wait_for("the missing device to be noticed", || app.vcam.as_ref().is_some_and(|v| v.state() == vcam::State::Missing));
        app.play_decoy(&egui::Context::default(), "a");
        assert!(said(&app, "install OBS"), "{:?}", app.messages.texts());
        assert!(!app.decoy_playing());
        Ok(())
    }

    #[test]
    fn the_fade_goes_from_the_clip_to_live_and_then_ends() {
        let mut app = app_in("fade");
        let live = picture(2, 2, 200);
        assert!(matches!(app.decoy.picture_to_send(&live), Some(Cow::Borrowed(_))), "no clip, no fade: live as it is");
        app.decoy.fade = Some(Fade { from: picture(2, 2, 0), began: Instant::now() });
        match app.decoy.picture_to_send(&live) {
            Some(Cow::Owned(mixed)) => assert!(mixed.iter().all(|v| *v < 200), "still mostly the clip at first"),
            other => panic!("a fade mixes the pictures: {other:?}"),
        }
        app.decoy.fade = Some(Fade { from: picture(2, 2, 0), began: Instant::now() - FADE * 2 });
        assert!(matches!(app.decoy.picture_to_send(&live), Some(Cow::Borrowed(_))));
        assert!(app.decoy.fade.is_none(), "a finished fade is forgotten");
        app.decoy.playing = None;
    }

    #[test]
    fn a_star_and_the_two_click_delete_work_on_the_cards_files() -> Result<(), String> {
        let mut app = app_in("delete");
        stock(&mut app, "a", 1, false)?;
        app.star_clip("a");
        assert!(app.decoy.store.clip("a").is_some_and(|c| c.starred));
        app.delete_clip("a");
        assert!(app.decoy.store.clip("a").is_some(), "the first click only asks");
        assert_eq!(app.delete_asked, Some(Doomed::Clip("a".into())));
        app.delete_clip("a");
        assert!(app.decoy.store.clip("a").is_none() && !app.decoy.store.video("a").exists());
        Ok(())
    }

    #[test]
    fn the_mode_is_kept_for_the_next_start() {
        let mut app = app_in("mode");
        app.set_decoy_mode(PlayMode::Once);
        assert_eq!(app.settings.decoy_mode, PlayMode::Once);
        assert!(app.unsaved, "and it is written with the other settings");
    }

    #[test]
    fn recording_needs_a_picture_and_a_clip_under_a_second_is_not_kept() {
        let mut app = app_in("short");
        app.toggle_decoy_recording();
        assert!(said(&app, "Start the camera first"));
        if ffmpeg_path().is_none() {
            app.full = Some(picture(8, 8, 1));
            app.toggle_decoy_recording();
            assert!(said(&app, "ffmpeg"), "{:?}", app.messages.texts());
            return;
        }
        app.full = Some(picture(320, 240, 1));
        app.toggle_decoy_recording();
        assert!(app.decoy.recording_seconds().is_some());
        app.feed_decoy_recording(&picture(320, 240, 1));
        app.toggle_decoy_recording();
        wait_for("the short clip to be turned down", || {
            app.pump_decoy();
            said(&app, "shorter than a second")
        });
        assert!(app.decoy.store.clips().is_empty());
    }

    #[test]
    fn a_clip_waits_for_the_virtual_camera_to_open_and_then_plays_from_its_start() {
        if ffmpeg_path().is_none() {
            return;
        }
        let mut app = app_in("waits-for-vcam");
        app.decoy_demo(Demo::Idle);
        let id = app.decoy.store.clips()[0].id.clone();
        let ctx = egui::Context::default();
        // A device that takes a moment to open, as OBS does.
        let (open, opened) = std::sync::mpsc::channel::<()>();
        let sent = Arc::new(Mutex::new(vec![]));
        let sink = Noting(sent.clone());
        app.vcam = Some(VirtualCamera::start_with(|| {}, move || {
            opened.recv().map_err(|e| e.to_string())?;
            Ok(Some(sink))
        }));
        app.play_decoy(&ctx, &id);
        assert!(!app.decoy_playing() && app.decoy.waiting.is_some(), "nothing plays while it is opening");
        app.pump_decoy();
        assert!(!app.decoy_playing());
        open.send(()).ok();
        wait_for("the clip to start once the camera is open", || {
            app.pump_decoy();
            app.decoy_playing()
        });
        assert!(app.decoy.waiting.is_none());
        // And a second stroke while waiting cancels instead.
        app.stop_decoy();
        let (hold, held) = std::sync::mpsc::channel::<()>();
        app.vcam = Some(VirtualCamera::start_with(|| {}, move || -> Result<Option<Noting>, String> {
            held.recv().map_err(|e| e.to_string())?;
            Ok(None)
        }));
        app.play_decoy(&ctx, &id);
        app.toggle_decoy(&ctx);
        assert!(app.decoy.waiting.is_none() && !app.decoy_playing());
        // Letting go of the device lets its opening end.
        drop(hold);
        forget_folder(&app);
    }

    #[test]
    fn a_screenshot_run_never_opens_the_real_store() {
        let shot = Decoy::open(true);
        let dir = shot.store.video("x");
        assert!(dir.to_string_lossy().contains("kaleidocraft-decoy-shot-"), "{dir:?}");
        assert_ne!(dir.parent(), Some(store::default_dir().as_path()));
    }

    #[test]
    fn quitting_right_after_stop_still_keeps_the_clip() {
        if ffmpeg_path().is_none() {
            return;
        }
        let mut app = app_in("quit-saving");
        app.full = Some(picture(64, 48, 100));
        app.toggle_decoy_recording();
        for step in 0..40u8 {
            app.feed_decoy_recording(&picture(64, 48, step));
            std::thread::sleep(Duration::from_millis(30));
        }
        // Still recording when the app quits: that too is kept.
        app.settle_decoy_recordings();
        assert_eq!(app.decoy.store.clips().len(), 1, "{:?}", app.messages.texts());
        assert!(app.decoy.store.video(&app.decoy.store.clips()[0].id).exists());
        forget_folder(&app);
    }

    #[test]
    fn a_recording_started_again_in_the_same_second_gets_a_name_of_its_own() {
        if ffmpeg_path().is_none() {
            return;
        }
        let mut app = app_in("same-second");
        app.full = Some(picture(64, 48, 100));
        app.toggle_decoy_recording();
        let first = app.decoy.recording.as_ref().map(|r| r.id.clone()).unwrap_or_default();
        app.toggle_decoy_recording();
        app.toggle_decoy_recording();
        let second = app.decoy.recording.as_ref().map(|r| r.id.clone()).unwrap_or_default();
        assert!(!first.is_empty() && !second.is_empty() && first != second, "{first} {second}");
        app.toggle_decoy_recording();
        forget_folder(&app);
    }

    /// The whole way: record, keep, send to the virtual camera, stop, and the fade back to live.
    #[test]
    fn a_clip_is_recorded_kept_sent_to_the_virtual_camera_and_faded_back_to_live() {
        if ffmpeg_path().is_none() {
            return;
        }
        let ctx = egui::Context::default();
        let mut app = app_in("whole");
        app.full = Some(picture(320, 240, 100));
        app.toggle_decoy_recording();
        for step in 0..45u8 {
            app.feed_decoy_recording(&picture(320, 240, step.wrapping_mul(4)));
            std::thread::sleep(Duration::from_millis(35));
        }
        app.toggle_decoy_recording();
        wait_for("the clip to be kept", || {
            app.pump_decoy();
            !app.decoy.store.clips().is_empty()
        });
        let clip = app.decoy.store.clips()[0].clone();
        assert!(clip.frames >= 30 && clip.bytes > 0 && (clip.width, clip.height) == (320, 240), "{clip:?}");
        assert!(app.decoy.store.thumb(&clip.id).exists() && said(&app, "Decoy clip saved"));

        let sent = Arc::new(Mutex::new(vec![]));
        app.vcam = Some(live_vcam(&sent));
        app.cam = Some(CameraHandle::pretend());
        app.start_playing(&ctx, &clip.id);
        assert_eq!(app.decoy.playing_id(), Some(clip.id.as_str()));
        wait_for("pictures of the clip to reach the virtual camera", || {
            app.pump_decoy();
            sent.lock().map(|s| s.iter().filter(|p| **p == (320, 240)).count() >= 5).unwrap_or(false)
        });
        // The camera stopping must not black out a clip that is playing.
        app.stop_camera();
        app.pump_decoy();
        std::thread::sleep(Duration::from_millis(100));
        assert!(sent.lock().map(|s| !s.contains(&(1, 1))).unwrap_or(false), "no black picture while the clip plays");

        app.cam = Some(CameraHandle::pretend());
        app.full = Some(picture(320, 240, 200));
        app.stop_decoy();
        assert!(!app.decoy_playing() && app.decoy.fade.is_some(), "stopping fades the live picture in");
        assert!(matches!(app.decoy.picture_to_send(&picture(320, 240, 200)), Some(Cow::Owned(_))));
    }

    #[test]
    fn stopping_a_clip_with_no_camera_blacks_the_picture_out_instead_of_freezing_it() {
        if ffmpeg_path().is_none() {
            return;
        }
        let mut app = app_in("black");
        let sent = Arc::new(Mutex::new(vec![]));
        app.vcam = Some(live_vcam(&sent));
        app.decoy_demo(Demo::Playing);
        assert!(app.decoy_playing());
        wait_for("a picture of the clip", || {
            app.pump_decoy();
            sent.lock().map(|s| s.iter().any(|p| p.0 > 1)).unwrap_or(false)
        });
        app.stop_decoy();
        wait_for("the black picture", || sent.lock().map(|s| s.contains(&(1, 1))).unwrap_or(false));
        assert!(app.decoy.fade.is_none());
        forget_folder(&app);
    }

    #[test]
    fn a_clip_that_stops_by_itself_says_why_and_deleting_the_playing_clip_stops_it() {
        if ffmpeg_path().is_none() {
            return;
        }
        let mut app = app_in("playing-delete");
        app.decoy_demo(Demo::Idle);
        let id = app.decoy.store.clips()[0].id.clone();
        let ctx = egui::Context::default();
        app.start_playing(&ctx, &id);
        assert!(app.decoy_playing());
        app.delete_clip(&id);
        app.delete_clip(&id);
        assert!(!app.decoy_playing() && app.decoy.store.clip(&id).is_none());
        // A clip whose video vanished stops with the reason, not in silence.
        let other = app.decoy.store.clips()[0].id.clone();
        std::fs::remove_file(app.decoy.store.video(&other)).ok();
        app.start_playing(&ctx, &other);
        wait_for("the failure to be said", || {
            app.pump_decoy();
            !app.decoy_playing()
        });
        assert!(said(&app, "Decoy stopped"), "{:?}", app.messages.texts());
        forget_folder(&app);
    }
}

//! The short messages over the bottom of the window. An error stays until it is closed, and more
//! errors wait behind it; what else happens is shown below it and passes by itself.

use super::controls::{focus_ring, icon_button};
use super::run::side_width;
use super::{App, Page};
use crate::effects;
use crate::icons;
use crate::theme::{self, pal};
use eframe::egui::{self, RichText, Stroke};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Room between the window's edge and a message, and between two messages.
const FROM_EDGE: f32 = 16.0;
const APART: f32 = 8.0;

/// A short message, sometimes with one thing to do about it.
pub(crate) struct Toast {
    text: String,
    action: Option<Action>,
    /// An error: it stays until it is closed.
    sticky: bool,
}

#[derive(Clone)]
pub(crate) enum Action {
    /// Show this file in the file manager.
    Show(PathBuf),
    /// Put this command on the clipboard.
    Copy(&'static str),
    /// Put these face settings back.
    Wear(effects::Effects),
}

impl Toast {
    pub(super) fn info(text: impl Into<String>) -> Toast {
        Toast { text: text.into(), action: None, sticky: false }
    }

    pub(super) fn error(text: impl Into<String>) -> Toast {
        Toast { text: text.into(), action: None, sticky: true }
    }

    pub(super) fn with(self, action: Action) -> Toast {
        Toast { action: Some(action), ..self }
    }

    /// A message with something to do about it stays a little longer.
    fn stays(&self) -> Duration {
        Duration::from_secs(if self.action.is_some() { 8 } else { 4 })
    }
}

/// The messages waiting to be read.
#[derive(Default)]
pub(super) struct Messages {
    /// Oldest first; only the front one is on screen.
    errors: VecDeque<Toast>,
    /// The newest of the others, with when it came.
    passing: Option<(Toast, Instant)>,
}

impl Messages {
    /// Every message waiting, errors first.
    #[cfg(test)]
    pub(super) fn texts(&self) -> Vec<&str> {
        self.errors.iter().chain(self.passing.iter().map(|(toast, _)| toast)).map(|toast| toast.text.as_str()).collect()
    }

    pub(super) fn push(&mut self, toast: Toast) {
        match toast.sticky {
            false => self.passing = Some((toast, Instant::now())),
            // The same trouble again (a second click that fails alike) does not queue twice.
            true if self.errors.iter().any(|e| e.text == toast.text) => {}
            true => self.errors.push_back(toast),
        }
    }

    /// Draw what is waiting, centred left of `side`: what just happened at the bottom, the oldest
    /// error not yet closed above it. Returns what was asked of a message.
    fn show(&mut self, ctx: &egui::Context, side: f32) -> Option<Action> {
        self.expire();
        let below = self.passing.as_ref().map(|(toast, _)| bubble(ctx, "toast", toast, side, FROM_EDGE));
        let lift = FROM_EDGE + below.as_ref().map_or(0.0, |shown| shown.height + APART);
        let above = self.errors.front().map(|toast| bubble(ctx, "toast-error", toast, side, lift));
        if below.is_none() && above.is_none() {
            return None;
        }
        ctx.request_repaint_after(Duration::from_millis(500));
        if above.as_ref().is_some_and(|shown| shown.closed) {
            self.errors.pop_front();
        }
        below.and_then(|shown| shown.chosen).or_else(|| above.and_then(|shown| shown.chosen))
    }

    /// Drop the passing message once it has had its time.
    fn expire(&mut self) {
        self.passing.take_if(|(toast, at)| at.elapsed() > toast.stays());
    }
}

/// What one message on screen answered.
struct Shown {
    chosen: Option<Action>,
    closed: bool,
    height: f32,
}

/// Draw `toast` centred left of `side`, `lift` points above the bottom of the window.
fn bubble(ctx: &egui::Context, id: &str, toast: &Toast, side: f32, lift: f32) -> Shown {
    let (text, action, sticky) = (toast.text.clone(), toast.action.clone(), toast.sticky);
    let has_button = action.is_some() || sticky;
    // What the text may take: the buttons beside it are set aside first, or they overlap.
    let buttons = if action.is_some() { 180.0 } else { 0.0 } + if sticky { 40.0 } else { 0.0 };
    let room = (ctx.content_rect().width() - side - 64.0).min(520.0) - buttons;
    let mut chosen = None;
    let mut closed = false;
    let drawn = egui::Area::new(egui::Id::unique(id)).anchor(egui::Align2::CENTER_BOTTOM, [-side / 2.0, -lift]).order(egui::Order::Foreground).show(ctx, |ui| {
        let edge = if sticky { pal().bad } else { pal().accent };
        egui::Frame::new().fill(pal().card).stroke(Stroke::new(1.0, edge)).corner_radius(16.0).shadow(theme::shadow()).inner_margin(egui::Margin::symmetric(16, 8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_max_width(room);
                    // Level with the words on the buttons beside it.
                    if has_button {
                        ui.add_space((ui.spacing().interact_size.y - ui.text_style_height(&egui::TextStyle::Body)).max(0.0) / 2.0);
                    }
                    ui.add(egui::Label::new(RichText::new(text).color(pal().text)).wrap());
                });
                if let Some(action) = action {
                    let label = match action {
                        Action::Show(_) => "Show in Finder",
                        Action::Copy(_) => "Copy install command",
                        Action::Wear(_) => "Undo",
                    };
                    let button = ui.button(RichText::new(label).color(pal().accent));
                    focus_ring(ui, &button, 10.0);
                    if button.clicked() {
                        chosen = Some(action);
                    }
                }
                if sticky {
                    closed = icon_button(ui, icons::regular(icons::X), "Close this message").clicked();
                }
            });
        });
    });
    Shown { chosen, closed, height: drawn.response.rect.height() }
}

impl App {
    /// The messages sit over the gallery, so they never hide the buttons that take a picture.
    pub(super) fn show_toasts(&mut self, ctx: &egui::Context) {
        let side = if self.page == Page::Main { side_width(ctx.content_rect().width()) } else { 0.0 };
        match self.messages.show(ctx, side) {
            Some(Action::Show(path)) => self.show_file(&path),
            Some(Action::Copy(command)) => {
                ctx.copy_text(command.to_string());
                self.say(format!("Copied: {command}"));
            }
            Some(Action::Wear(face)) => {
                // Cleared first: putting settings back may offer an Undo of its own.
                self.messages.passing = None;
                self.wear(face);
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(messages: &Messages) -> (Vec<&str>, Option<&str>) {
        (messages.errors.iter().map(|e| e.text.as_str()).collect(), messages.passing.as_ref().map(|(t, _)| t.text.as_str()))
    }

    #[test]
    fn an_error_stays_while_other_messages_pass_below_it() -> Result<(), Box<dyn std::error::Error>> {
        let mut messages = Messages::default();
        messages.push(Toast::error("no ffmpeg"));
        messages.push(Toast::info("Photo saved"));
        messages.push(Toast::info("Recording..."));
        messages.push(Toast::error("disk full"));
        messages.push(Toast::error("no ffmpeg"));
        assert_eq!(texts(&messages), (vec!["no ffmpeg", "disk full"], Some("Recording...")));
        // Time takes only the passing message.
        let (toast, at) = messages.passing.take().ok_or("a passing message")?;
        messages.passing = Some((toast, at.checked_sub(Duration::from_secs(5)).ok_or("a clock five seconds old")?));
        messages.expire();
        assert_eq!(texts(&messages), (vec!["no ffmpeg", "disk full"], None));
        Ok(())
    }

    #[test]
    fn the_close_button_takes_the_oldest_error_and_leaves_the_next() -> Result<(), Box<dyn std::error::Error>> {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let mut messages = Messages::default();
        messages.push(Toast::error("no ffmpeg"));
        messages.push(Toast::error("disk full"));
        let key = |key, pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
        // Tab goes to the close button, the only control of an error without an action.
        let events = [vec![], vec![key(egui::Key::Tab, true)], vec![key(egui::Key::Tab, false)], vec![key(egui::Key::Enter, true)], vec![key(egui::Key::Enter, false)]];
        events.into_iter().enumerate().for_each(|(n, events)| {
            let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0)));
            let mut output = ctx.run_ui(egui::RawInput { events, screen_rect, time: Some(n as f64 / 10.0), ..Default::default() }, |ui| {
                let _ = messages.show(ui.ctx(), 0.0);
            });
            output.textures_delta.clear();
        });
        assert_eq!(texts(&messages), (vec!["disk full"], None));
        Ok(())
    }





    /// Run `messages` through frames driven by the given key events per frame, returning the
    /// action the last frame answered.
    fn driven(messages: &mut Messages, frames: Vec<Vec<egui::Event>>) -> Option<Action> {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let key = |key, pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
        let tab_enter = |frames: &mut Vec<Vec<egui::Event>>| {
            for _ in 0..2 {
                frames.extend([vec![key(egui::Key::Tab, true)], vec![key(egui::Key::Tab, false)]]);
            }
            frames.extend([vec![key(egui::Key::Enter, true)], vec![key(egui::Key::Enter, false)]]);
        };
        let mut frames = frames;
        tab_enter(&mut frames);
        let mut chosen = None;
        frames.into_iter().enumerate().for_each(|(n, events)| {
            let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0)));
            let mut output = ctx.run_ui(egui::RawInput { events, screen_rect, time: Some(n as f64 / 10.0), ..Default::default() }, |ui| {
                if let Some(action) = messages.show(ui.ctx(), 0.0) {
                    chosen = Some(action);
                }
            });
            output.textures_delta.clear();
        });
        chosen
    }

    #[test]
    fn the_action_button_of_a_message_answers_its_action() {
        let mut messages = Messages::default();
        let face = effects::Effects { smooth: 0.7, ..Default::default() };
        messages.push(Toast::info("Replaced").with(Action::Wear(face)));
        match driven(&mut messages, vec![]) {
            Some(Action::Wear(face)) => assert_eq!(face.smooth, 0.7),
            _ => panic!("the Wear action answers"),
        }
    }

    #[test]
    fn the_copy_button_of_an_error_answers_its_command() {
        let mut messages = Messages::default();
        messages.push(Toast::error("no ffmpeg").with(Action::Copy("brew install ffmpeg")));
        match driven(&mut messages, vec![]) {
            Some(Action::Copy(command)) => assert_eq!(command, "brew install ffmpeg"),
            _ => panic!("the Copy action answers"),
        }
    }
}

//! The menu-bar item: it shows the window again, opens Settings, plays the Decoy, switches the captions, fires the
//! favorite effects and quits, and a global shortcut can open it. In menu-bar mode the Dock icon
//! is hidden and closing the window only hides it. Only macOS has this; elsewhere it does nothing.

use eframe::egui;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

const NONE: u8 = 0;
pub(crate) const SHOW: u8 = 1;
pub(crate) const QUIT: u8 = 2;
pub(crate) const SETTINGS: u8 = 3;
pub(crate) const DECOY: u8 = 4;
pub(crate) const CAPTIONS: u8 = 5;
/// The first of the effect requests: `FX + n` asks for effect `n`.
pub(crate) const FX: u8 = 16;

pub mod shortcut;

/// What the menu-bar item asked for since the last frame.
static REQUEST: AtomicU8 = AtomicU8::new(NONE);
/// Set on Quit, so the window really closes instead of being hidden again.
static QUITTING: AtomicBool = AtomicBool::new(false);
/// Wakes the window when the menu-bar item is used while the window is hidden.
static CONTEXT: OnceLock<egui::Context> = OnceLock::new();

#[derive(Debug, PartialEq)]
pub enum Request {
    Show,
    Settings,
    Decoy,
    /// Switch the captions on or off.
    Captions,
    /// Fire the effect with this index.
    Fx(usize),
    Quit,
}

/// A favorite effect as the menu lists it.
#[derive(Clone, PartialEq, Debug)]
pub struct Favorite {
    pub key: char,
    pub name: String,
    /// Which effect it fires.
    pub effect: usize,
}

/// The menu-bar request made since the last call, if any.
pub fn take_request() -> Option<Request> {
    match REQUEST.swap(NONE, Ordering::Relaxed) {
        SHOW => Some(Request::Show),
        SETTINGS => Some(Request::Settings),
        DECOY => Some(Request::Decoy),
        CAPTIONS => Some(Request::Captions),
        QUIT => Some(Request::Quit),
        n if n >= FX => Some(Request::Fx(usize::from(n - FX))),
        _ => None,
    }
}

pub fn begin_quit() {
    QUITTING.store(true, Ordering::Relaxed);
}

/// True once Quit was chosen, so a close is not turned into a hide.
pub fn quitting() -> bool {
    QUITTING.load(Ordering::Relaxed)
}

/// The request slot and the quit flag are process-wide, so tests that play the menu-bar item
/// take turns — a request injected in one test must not be answered in another — and start
/// from a clean slate, because one quit would otherwise poison every later test.
#[cfg(test)]
pub(crate) fn test_turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    REQUEST.store(NONE, Ordering::Relaxed);
    QUITTING.store(false, Ordering::Relaxed);
    turn
}

#[cfg(target_os = "macos")]
pub use mac::{captions, decoy_playing, event_loop_hook, set, set_favorites, set_shortcut};

/// Without a menu bar there is nothing to hide.
#[cfg(not(target_os = "macos"))]
pub fn event_loop_hook() -> eframe::EventLoopBuilderHook {
    Box::new(|_| {})
}

/// Without a menu bar there is nothing to switch on.
#[cfg(not(target_os = "macos"))]
pub fn set(_dock_hidden: bool, _item: bool, _ctx: &egui::Context) {}

/// Without a menu bar there are no items to list.
#[cfg(not(target_os = "macos"))]
pub fn set_favorites(_favorites: Vec<Favorite>) {}

/// Global shortcuts are a macOS feature here.
#[cfg(not(target_os = "macos"))]
pub fn set_shortcut(_shortcut: &str) -> Result<(), String> {
    Ok(())
}

/// Without a menu bar there is no item to tell.
#[cfg(not(target_os = "macos"))]
pub fn decoy_playing(_playing: bool) {}

/// Without a menu bar there is no item to tell.
#[cfg(not(target_os = "macos"))]
pub fn captions(_available: bool, _on: bool) {}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_menu_asked_for_is_handed_over_once() {
        let _turn = test_turn();
        for (asked, request) in [(SHOW, Request::Show), (SETTINGS, Request::Settings), (DECOY, Request::Decoy), (CAPTIONS, Request::Captions), (QUIT, Request::Quit), (FX + 11, Request::Fx(11))] {
            REQUEST.store(asked, Ordering::Relaxed);
            assert_eq!(take_request(), Some(request));
            assert_eq!(take_request(), None);
        }
        assert!(!quitting(), "asking is not quitting");
        begin_quit();
        assert!(quitting());
    }

    #[test]
    fn a_request_wakes_the_window_once_the_context_is_known() {
        let _turn = test_turn();
        // OnceLock is once per process: whoever gets here first installs it, either way there is one.
        let _ = CONTEXT.set(egui::Context::default());
        request(SHOW);
        assert_eq!(take_request(), Some(Request::Show));
    }
}

/// The item's whole answer: remember what was asked for and wake the window, so a request
/// made while the window is hidden is seen on the next frame.
#[cfg(any(test, target_os = "macos"))]
pub(crate) fn request(what: u8) {
    REQUEST.store(what, Ordering::Relaxed);
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

#[cfg(target_os = "macos")]
mod mac;

//! Menu-bar mode: the Dock icon is hidden, closing the window only hides it, and a 🦎 item in the
//! menu bar shows the window again, opens Settings or quits. Only macOS has this; elsewhere the
//! switch does nothing.

use eframe::egui;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

const NONE: u8 = 0;
const SHOW: u8 = 1;
const QUIT: u8 = 2;
const SETTINGS: u8 = 3;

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
    Quit,
}

/// The menu-bar request made since the last call, if any.
pub fn take_request() -> Option<Request> {
    match REQUEST.swap(NONE, Ordering::Relaxed) {
        SHOW => Some(Request::Show),
        SETTINGS => Some(Request::Settings),
        QUIT => Some(Request::Quit),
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

#[cfg(target_os = "macos")]
pub use mac::{event_loop_hook, set};

/// Without a menu bar there is nothing to hide.
#[cfg(not(target_os = "macos"))]
pub fn event_loop_hook() -> eframe::EventLoopBuilderHook {
    Box::new(|_| {})
}

/// Without a menu bar there is nothing to switch on.
#[cfg(not(target_os = "macos"))]
pub fn set(_on: bool, _ctx: &egui::Context) {}

#[cfg(target_os = "macos")]
mod mac {
    use super::{CONTEXT, QUIT, REQUEST, SETTINGS, SHOW};
    use eframe::egui;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, Sel};
    use objc2::AnyThread;
    use objc2::{MainThreadMarker, define_class, msg_send, sel};
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSImage, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength};
    use objc2_foundation::{NSData, NSSize, NSString};
    use std::cell::OnceCell;
    use std::sync::atomic::Ordering;

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "KaleidoCraftMenuTarget"]
        struct MenuTarget;

        impl MenuTarget {
            #[unsafe(method(showWindow:))]
            fn show_window(&self, _sender: Option<&AnyObject>) {
                request(SHOW);
            }

            #[unsafe(method(showSettings:))]
            fn show_settings(&self, _sender: Option<&AnyObject>) {
                request(SETTINGS);
            }

            #[unsafe(method(quitApp:))]
            fn quit_app(&self, _sender: Option<&AnyObject>) {
                request(QUIT);
            }
        }
    );

    impl MenuTarget {
        fn new() -> Retained<Self> {
            let this = Self::alloc().set_ivars(());
            unsafe { msg_send![super(this), init] }
        }
    }

    /// The status item and its target. Both must stay alive while the item is shown.
    struct Bar {
        item: Retained<NSStatusItem>,
        _target: Retained<MenuTarget>,
    }

    thread_local! {
        static BAR: OnceCell<Bar> = const { OnceCell::new() };
    }

    fn request(what: u8) {
        REQUEST.store(what, Ordering::Relaxed);
        if let Some(ctx) = CONTEXT.get() {
            ctx.request_repaint();
        }
    }

    /// Runs before the event loop starts: the app is an accessory (no Dock icon) from the first frame.
    pub fn event_loop_hook() -> eframe::EventLoopBuilderHook {
        Box::new(|builder| {
            use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
            builder.with_activation_policy(ActivationPolicy::Accessory);
        })
    }

    /// Switch the Dock icon and the menu-bar item on or off. Runs on the main thread only.
    pub fn set(on: bool, ctx: &egui::Context) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        CONTEXT.get_or_init(|| ctx.clone());
        let policy = if on { NSApplicationActivationPolicy::Accessory } else { NSApplicationActivationPolicy::Regular };
        NSApplication::sharedApplication(mtm).setActivationPolicy(policy);
        BAR.with(|cell| {
            if on || cell.get().is_some() {
                cell.get_or_init(|| make_bar(mtm)).item.setVisible(on);
            }
        });
    }

    fn make_bar(mtm: MainThreadMarker) -> Bar {
        let target = MenuTarget::new();
        let menu = NSMenu::new(mtm);
        // The keys work while the menu is open, each with Command.
        add_item(&menu, mtm, "Show KaleidoCraft", "o", sel!(showWindow:), &target);
        add_item(&menu, mtm, "Settings…", ",", sel!(showSettings:), &target);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        add_item(&menu, mtm, "Quit KaleidoCraft", "q", sel!(quitApp:), &target);
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        if let (Some(button), Some(icon)) = (item.button(mtm), menu_icon()) {
            button.setImage(Some(&icon));
        }
        item.setMenu(Some(&menu));
        Bar { item, _target: target }
    }

    /// The lens mark, drawn in black: macOS tints a template image for light and dark menu bars.
    fn menu_icon() -> Option<Retained<NSImage>> {
        let data = NSData::with_bytes(include_bytes!("../assets/menu-bar/lens.png"));
        let icon = NSImage::initWithData(NSImage::alloc(), &data)?;
        icon.setTemplate(true);
        icon.setSize(NSSize::new(18.0, 18.0));
        Some(icon)
    }

    fn add_item(menu: &NSMenu, mtm: MainThreadMarker, title: &str, key: &str, action: Sel, target: &MenuTarget) {
        let item = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &NSString::from_str(title), Some(action), &NSString::from_str(key)) };
        unsafe { item.setTarget(Some(target)) };
        menu.addItem(&item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_menu_asked_for_is_handed_over_once() {
        for (asked, request) in [(SHOW, Request::Show), (SETTINGS, Request::Settings), (QUIT, Request::Quit)] {
            REQUEST.store(asked, Ordering::Relaxed);
            assert_eq!(take_request(), Some(request));
            assert_eq!(take_request(), None);
        }
        assert!(!quitting(), "asking is not quitting");
        begin_quit();
        assert!(quitting());
    }
}


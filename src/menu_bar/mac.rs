use super::{CONTEXT, DECOY, QUIT, SETTINGS, SHOW, request};
use eframe::egui;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2::AnyThread;
use objc2::{MainThreadMarker, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSImage, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength};
use objc2_foundation::{NSData, NSSize, NSString};
use std::cell::OnceCell;
use std::sync::atomic::{AtomicBool, Ordering};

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

        #[unsafe(method(toggleDecoy:))]
        fn toggle_decoy(&self, _sender: Option<&AnyObject>) {
            request(DECOY);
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
    decoy: Retained<NSMenuItem>,
    _target: Retained<MenuTarget>,
}

thread_local! {
    static BAR: OnceCell<Bar> = const { OnceCell::new() };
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
    // The item may be made while a clip already plays (menu-bar mode switched on meanwhile).
    let decoy = add_item(&menu, mtm, decoy_title(PLAYING.load(Ordering::Relaxed)), "d", sel!(toggleDecoy:), &target);
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    add_item(&menu, mtm, "Quit KaleidoCraft", "q", sel!(quitApp:), &target);
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let (Some(button), Some(icon)) = (item.button(mtm), menu_icon()) {
        button.setImage(Some(&icon));
    }
    item.setMenu(Some(&menu));
    Bar { item, decoy, _target: target }
}

/// The lens mark, drawn in black: macOS tints a template image for light and dark menu bars.
fn menu_icon() -> Option<Retained<NSImage>> {
    let data = NSData::with_bytes(include_bytes!("../../assets/menu-bar/lens.png"));
    let icon = NSImage::initWithData(NSImage::alloc(), &data)?;
    icon.setTemplate(true);
    icon.setSize(NSSize::new(18.0, 18.0));
    Some(icon)
}

fn add_item(menu: &NSMenu, mtm: MainThreadMarker, title: &str, key: &str, action: Sel, target: &MenuTarget) -> Retained<NSMenuItem> {
    let item = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &NSString::from_str(title), Some(action), &NSString::from_str(key)) };
    unsafe { item.setTarget(Some(target)) };
    menu.addItem(&item);
    item
}

const DECOY_START: &str = "Play Decoy";
const DECOY_STOP: &str = "Stop Decoy";

/// The Decoy item says what it does next: start the clip, or stop the one that plays.
pub fn decoy_playing(playing: bool) {
    PLAYING.store(playing, Ordering::Relaxed);
    BAR.with(|cell| {
        if let Some(bar) = cell.get() {
            bar.decoy.setTitle(&NSString::from_str(decoy_title(playing)));
        }
    });
}

/// Whether a clip plays, as last told: an item made later starts from it.
static PLAYING: AtomicBool = AtomicBool::new(false);

fn decoy_title(playing: bool) -> &'static str {
    if playing { DECOY_STOP } else { DECOY_START }
}

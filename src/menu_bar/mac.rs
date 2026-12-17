use super::{CAPTIONS, CONTEXT, DECOY, FX, Favorite, QUIT, SETTINGS, SHOW, request};
use eframe::egui;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2::AnyThread;
use objc2::{MainThreadMarker, define_class, msg_send, sel};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSEventModifierFlags, NSImage, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength};
use objc2_foundation::{NSArray, NSData, NSRunLoopCommonModes, NSSize, NSString};
use std::cell::{OnceCell, RefCell};
use std::sync::Mutex;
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

        #[unsafe(method(toggleCaptions:))]
        fn toggle_captions(&self, _sender: Option<&AnyObject>) {
            request(CAPTIONS);
        }

        #[unsafe(method(fireEffect:))]
        fn fire_effect(&self, sender: Option<&AnyObject>) {
            let Some(sender) = sender else { return };
            let effect: isize = unsafe { msg_send![sender, tag] };
            if let Some(what) = u8::try_from(effect).ok().and_then(|e| FX.checked_add(e)) {
                request(what);
            }
        }

        #[unsafe(method(openMenu:))]
        fn open_menu(&self, _sender: Option<&AnyObject>) {
            let Some(mtm) = MainThreadMarker::new() else { return };
            if let Some(button) = BAR.with(|cell| cell.get().and_then(|bar| bar.item.button(mtm))) {
                // Opens the item's menu, as a click on it does; returns once the menu is closed.
                unsafe { button.performClick(None) };
            }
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
    menu: Retained<NSMenu>,
    decoy: Retained<NSMenuItem>,
    captions: Retained<NSMenuItem>,
    /// The favorite effects, with the line that ends their part.
    effects: RefCell<Vec<Retained<NSMenuItem>>>,
    target: Retained<MenuTarget>,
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

/// Hide or show the Dock icon, and the menu-bar item. Runs on the main thread only.
pub fn set(dock_hidden: bool, item: bool, ctx: &egui::Context) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    CONTEXT.get_or_init(|| ctx.clone());
    let policy = if dock_hidden { NSApplicationActivationPolicy::Accessory } else { NSApplicationActivationPolicy::Regular };
    NSApplication::sharedApplication(mtm).setActivationPolicy(policy);
    BAR.with(|cell| {
        if item || cell.get().is_some() {
            cell.get_or_init(|| make_bar(mtm)).item.setVisible(item);
        }
    });
}

/// The favorites as last told: an item made later starts from them.
static FAVORITES: Mutex<Vec<Favorite>> = Mutex::new(Vec::new());

/// List these effects in the menu, each with its key.
pub fn set_favorites(favorites: Vec<Favorite>) {
    if let Ok(mut kept) = FAVORITES.lock() {
        *kept = favorites;
    }
    let Some(mtm) = MainThreadMarker::new() else { return };
    BAR.with(|cell| {
        if let Some(bar) = cell.get() {
            list_favorites(bar, mtm);
        }
    });
}

/// Put the favorites below the Decoy item, in place of those listed before.
fn list_favorites(bar: &Bar, mtm: MainThreadMarker) {
    let mut listed = bar.effects.borrow_mut();
    listed.drain(..).for_each(|item| bar.menu.removeItem(&item));
    let favorites = FAVORITES.lock().map(|f| f.clone()).unwrap_or_default();
    if favorites.is_empty() {
        return;
    }
    let after = bar.menu.indexOfItem(&bar.decoy) + 1;
    let line = NSMenuItem::separatorItem(mtm);
    let items = std::iter::once(line).chain(favorites.iter().map(|favorite| {
        let item = new_item(mtm, &favorite.name, &favorite.key.to_string(), sel!(fireEffect:), &bar.target);
        item.setKeyEquivalentModifierMask(NSEventModifierFlags::empty());
        item.setTag(favorite.effect as isize);
        item
    }));
    for (at, item) in (after..).zip(items) {
        bar.menu.insertItem_atIndex(&item, at);
        listed.push(item);
    }
}

thread_local! {
    /// The registered shortcut; dropping the manager would end it.
    static SHORTCUT: RefCell<Option<(GlobalHotKeyManager, Option<HotKey>)>> = const { RefCell::new(None) };
}

/// Open the menu with this shortcut ("control+alt+KeyK") from any app; an empty text frees it.
/// The shortcut in use stays when the new one cannot be taken.
pub fn set_shortcut(shortcut: &str) -> Result<(), String> {
    // What cannot be registered is refused on any thread, and said so.
    let wanted: Option<HotKey> = super::shortcut::hotkey(shortcut)?;
    if MainThreadMarker::new().is_none() {
        return Ok(());
    }
    SHORTCUT.with(|cell| {
        let mut cell = cell.borrow_mut();
        if cell.is_none() {
            if shortcut.is_empty() {
                return Ok(());
            }
            let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
            GlobalHotKeyEvent::set_event_handler(Some(|event: GlobalHotKeyEvent| {
                if event.state == HotKeyState::Pressed {
                    open();
                }
            }));
            *cell = Some((manager, None));
        }
        let Some((manager, held)) = cell.as_mut() else { return Ok(()) };
        if wanted == *held {
            return Ok(());
        }
        if let Some(new) = wanted {
            manager.register(new).map_err(|e| e.to_string())?;
        }
        if let Some(old) = held.take() {
            manager.unregister(old).map_err(|e| e.to_string())?;
        }
        *held = wanted;
        Ok(())
    })
}

/// Open the menu once the current event has been handled: opening it from inside the handler
/// would hold the event loop in the middle of a frame.
fn open() {
    if MainThreadMarker::new().is_none() {
        return;
    }
    BAR.with(|cell| {
        let Some(bar) = cell.get() else { return };
        let modes = NSArray::from_slice(&[unsafe { NSRunLoopCommonModes }]);
        let _: () = unsafe { msg_send![&*bar.target, performSelector: sel!(openMenu:), withObject: None::<&AnyObject>, afterDelay: 0.0f64, inModes: &*modes] };
    });
}

fn make_bar(mtm: MainThreadMarker) -> Bar {
    let target = MenuTarget::new();
    let menu = NSMenu::new(mtm);
    // The keys work while the menu is open; the Decoy and the effects need no Command.
    add_item(&menu, mtm, "Show KaleidoCraft", "o", sel!(showWindow:), &target);
    add_item(&menu, mtm, "Settings…", ",", sel!(showSettings:), &target);
    // The item may be made while a clip already plays (menu-bar mode switched on meanwhile).
    let decoy = add_item(&menu, mtm, decoy_title(PLAYING.load(Ordering::Relaxed)), "d", sel!(toggleDecoy:), &target);
    decoy.setKeyEquivalentModifierMask(NSEventModifierFlags::empty());
    // Hidden where there is no speech recognition (before macOS 26).
    let captions = add_item(&menu, mtm, captions_title(CAPTIONS_ON.load(Ordering::Relaxed)), "c", sel!(toggleCaptions:), &target);
    captions.setKeyEquivalentModifierMask(NSEventModifierFlags::empty());
    captions.setHidden(!CAPTIONS_AVAILABLE.load(Ordering::Relaxed));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    add_item(&menu, mtm, "Quit KaleidoCraft", "q", sel!(quitApp:), &target);
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let (Some(button), Some(icon)) = (item.button(mtm), menu_icon()) {
        button.setImage(Some(&icon));
    }
    item.setMenu(Some(&menu));
    let bar = Bar { item, menu, decoy, captions, effects: RefCell::default(), target };
    list_favorites(&bar, mtm);
    bar
}

/// The lens mark, drawn in black: macOS tints a template image for light and dark menu bars.
fn menu_icon() -> Option<Retained<NSImage>> {
    let data = NSData::with_bytes(include_bytes!("../../assets/menu-bar/lens.png"));
    let icon = NSImage::initWithData(NSImage::alloc(), &data)?;
    icon.setTemplate(true);
    icon.setSize(NSSize::new(18.0, 18.0));
    Some(icon)
}

fn new_item(mtm: MainThreadMarker, title: &str, key: &str, action: Sel, target: &MenuTarget) -> Retained<NSMenuItem> {
    let item = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &NSString::from_str(title), Some(action), &NSString::from_str(key)) };
    unsafe { item.setTarget(Some(target)) };
    item
}

fn add_item(menu: &NSMenu, mtm: MainThreadMarker, title: &str, key: &str, action: Sel, target: &MenuTarget) -> Retained<NSMenuItem> {
    let item = new_item(mtm, title, key, action, target);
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

const CAPTIONS_SHOW: &str = "Show Captions";
const CAPTIONS_HIDE: &str = "Hide Captions";

/// The captions item exists only where captions can run, and says what it does next.
pub fn captions(available: bool, on: bool) {
    CAPTIONS_AVAILABLE.store(available, Ordering::Relaxed);
    CAPTIONS_ON.store(on, Ordering::Relaxed);
    BAR.with(|cell| {
        if let Some(bar) = cell.get() {
            bar.captions.setHidden(!available);
            bar.captions.setTitle(&NSString::from_str(captions_title(on)));
        }
    });
}

/// Whether captions exist and are on, as last told: an item made later starts from it.
static CAPTIONS_AVAILABLE: AtomicBool = AtomicBool::new(false);
static CAPTIONS_ON: AtomicBool = AtomicBool::new(false);

fn captions_title(on: bool) -> &'static str {
    if on { CAPTIONS_HIDE } else { CAPTIONS_SHOW }
}

/// Whether a clip plays, as last told: an item made later starts from it.
static PLAYING: AtomicBool = AtomicBool::new(false);

fn decoy_title(playing: bool) -> &'static str {
    if playing { DECOY_STOP } else { DECOY_START }
}

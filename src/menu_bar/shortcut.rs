//! The text of a global shortcut ("control+alt+KeyK"): made from a key press in Settings, and
//! shown with the symbols macOS uses.

use eframe::egui::{Key, Modifiers};
#[cfg(target_os = "macos")]
use global_hotkey::hotkey::{HotKey, Modifiers as Held};

/// The shortcut for a key pressed with its modifiers; `None` for a key that cannot be one.
/// It needs Control or Option: a bare key, or Command alone (copy, paste, quit), would be taken
/// from every app.
pub fn typed(key: Key, modifiers: Modifiers) -> Option<String> {
    if !(modifiers.ctrl || modifiers.alt) {
        return None;
    }
    let name = key.name();
    let code = match name.as_bytes() {
        [letter] if letter.is_ascii_uppercase() => format!("Key{name}"),
        [digit] if digit.is_ascii_digit() => format!("Digit{name}"),
        // F21 and up read, but macOS has no such key to register.
        [b'F', ..] if name[1..].parse::<u8>().is_ok_and(|n| n <= 20) => name.to_string(),
        _ if key == Key::Space => "Space".to_string(),
        _ => return None,
    };
    let held = [(modifiers.ctrl, "control"), (modifiers.alt, "alt"), (modifiers.shift, "shift"), (modifiers.mac_cmd, "super")];
    Some(held.iter().filter(|(on, _)| *on).map(|(_, word)| *word).chain([code.as_str()]).collect::<Vec<_>>().join("+"))
}

/// The hot key to register for the text of a shortcut; `None` for no shortcut. The settings file
/// is held to the same rule as typing: Control or Option.
#[cfg(target_os = "macos")]
pub fn hotkey(shortcut: &str) -> Result<Option<HotKey>, String> {
    if shortcut.is_empty() {
        return Ok(None);
    }
    let hotkey: HotKey = shortcut.parse().map_err(|e| format!("{e}"))?;
    if !hotkey.mods.intersects(Held::CONTROL | Held::ALT) {
        return Err("it needs Control or Option".to_string());
    }
    Ok(Some(hotkey))
}

/// The shortcut as a Mac shows it ("⌃⌥K"); "None" when there is none.
pub fn shown(shortcut: &str) -> String {
    if shortcut.is_empty() {
        return "None".to_string();
    }
    shortcut
        .split('+')
        .map(|part| match part {
            "control" => "⌃",
            "alt" => "⌥",
            "shift" => "⇧",
            "super" => "⌘",
            code => code.strip_prefix("Key").or_else(|| code.strip_prefix("Digit")).unwrap_or(code),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(ctrl: bool, alt: bool, shift: bool, command: bool) -> Modifiers {
        Modifiers { ctrl, alt, shift, mac_cmd: command, command }
    }

    #[test]
    fn a_key_with_control_or_option_makes_a_shortcut() {
        assert_eq!(typed(Key::K, held(true, true, false, false)).as_deref(), Some("control+alt+KeyK"));
        assert_eq!(typed(Key::Num3, held(false, true, true, true)).as_deref(), Some("alt+shift+super+Digit3"));
        assert_eq!(typed(Key::F5, held(true, false, false, false)).as_deref(), Some("control+F5"));
        assert_eq!(typed(Key::Space, held(false, true, false, false)).as_deref(), Some("alt+Space"));
    }

    #[test]
    fn a_bare_key_or_one_that_cannot_be_a_shortcut_is_refused() {
        assert_eq!(typed(Key::K, Modifiers::NONE), None);
        assert_eq!(typed(Key::K, held(false, false, true, false)), None, "Shift alone types a capital");
        assert_eq!(typed(Key::C, held(false, false, false, true)), None, "Command alone is every app's own");
        assert_eq!(typed(Key::Escape, held(true, false, false, false)), None);
        assert_eq!(typed(Key::F21, held(true, false, false, false)), None);
    }

    #[test]
    fn it_is_shown_with_the_mac_symbols() {
        assert_eq!(shown("control+alt+KeyK"), "⌃⌥K");
        assert_eq!(shown("shift+super+Digit3"), "⇧⌘3");
        assert_eq!(shown(""), "None");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_saved_shortcut_that_would_take_an_ordinary_key_is_not_registered() {
        assert!(hotkey("").is_ok_and(|k| k.is_none()));
        assert!(hotkey("control+alt+KeyK").is_ok_and(|k| k.is_some()));
        for taken in ["KeyK", "super+KeyC", "shift+KeyA", "nonsense"] {
            assert!(hotkey(taken).is_err(), "{taken}");
        }
    }

    /// What `typed` writes is what the registration reads.
    #[cfg(target_os = "macos")]
    #[test]
    fn every_typed_shortcut_can_be_registered_as_written() {
        let all = held(true, true, true, true);
        for key in Key::ALL {
            if let Some(text) = typed(*key, all) {
                assert!(text.parse::<global_hotkey::hotkey::HotKey>().is_ok(), "{text}");
            }
        }
        assert!("control+alt+KeyK".parse::<global_hotkey::hotkey::HotKey>().is_ok(), "the default");
    }
}

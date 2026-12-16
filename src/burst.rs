//! FX: short effects that take over the picture for a moment (`assets/builtin/burst/`, plain GLSL text
//! like the filters, with `progress` going from 0 to 1), and the ten keys that favorites take.

use crate::filters::{self, Filter};
use std::time::Duration;

#[derive(Debug)]
pub struct Burst {
    /// The shader program and settings are kept under this.
    pub id: &'static str,
    pub lasts: Duration,
    /// How far along the card's picture is drawn: a moment that shows what the effect does.
    pub still: f32,
    source: &'static str,
}

impl Burst {
    /// The shader, named from its first line like a filter.
    pub fn filter(&self) -> Filter {
        filters::from_glsl(self.id, "", self.source.to_string())
    }
}

macro_rules! burst {
    ($name:literal, $millis:literal, $still:literal) => {
        Burst {
            id: concat!("fx-", $name),
            lasts: Duration::from_millis($millis), still: $still,
            source: include_str!(concat!("../assets/builtin/burst/", $name, ".glsl")),
        }
    };
}

/// In the order shown.
pub const BURSTS: [Burst; 12] = [
    burst!("color-bars", 3000, 0.5),
    burst!("torn-stripes", 2000, 0.45),
    burst!("static-storm", 1500, 0.06),
    burst!("lost-sync", 2000, 0.3),
    burst!("flash", 800, 0.35),
    burst!("moire", 2000, 0.45),
    burst!("scanlines", 2000, 0.5),
    burst!("power-off", 2500, 0.2),
    burst!("block-noise", 1500, 0.45),
    burst!("rgb-shock", 1000, 0.15),
    burst!("quake", 1000, 0.45),
    burst!("negative", 1000, 0.2),
];

/// The keys favorites can take, in the order they are handed out.
pub const KEYS: [char; 10] = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'];

/// The key of the favorite `id`. `slots` holds one id per key, empty where a key is free.
pub fn key_of(slots: &[String], id: &str) -> Option<char> {
    slots
        .iter()
        .zip(KEYS)
        .find(|(slot, _)| *slot == id)
        .map(|(_, key)| key)
}

/// The effect on `key`.
pub fn on_key(slots: &[String], key: char) -> Option<usize> {
    let slot = KEYS.iter().position(|k| *k == key)?;
    let id = slots.get(slot).filter(|id| !id.is_empty())?;
    BURSTS.iter().position(|b| b.id == id)
}

/// Give `id` the first free key, or take its key back. The other keys stay where they are.
/// `false` when it asked for a key and all ten are taken.
pub fn toggle_favorite(slots: &mut Vec<String>, id: &str) -> bool {
    if let Some(slot) = slots.iter_mut().find(|slot| *slot == id) {
        slot.clear();
        return true;
    }
    // A slot that names an effect that no longer exists is free.
    let free = slots
        .iter()
        .take(KEYS.len())
        .position(|slot| !BURSTS.iter().any(|b| b.id == slot));
    match free {
        Some(at) => slots[at] = id.to_string(),
        None if slots.len() < KEYS.len() => slots.push(id.to_string()),
        None => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_is_complete_named_and_short() {
        let mut ids: Vec<&str> = BURSTS.iter().map(|b| b.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), BURSTS.len());
        for b in &BURSTS {
            let f = b.filter();
            assert!(
                f.can_run() && !f.name.is_empty() && !f.description.is_empty(),
                "{}",
                b.id
            );
            assert!(b.source.contains("uniform float progress;"), "{}", b.id);
            assert!(
                (Duration::from_millis(500)..=Duration::from_secs(3)).contains(&b.lasts),
                "{}",
                b.id
            );
        }
    }

    #[test]
    fn the_effects_that_flash_say_so() {
        let flashing: Vec<&str> = BURSTS
            .iter()
            .filter(|b| b.filter().flashes())
            .map(|b| b.id)
            .collect();
        assert_eq!(flashing, ["fx-flash", "fx-negative"]);
    }

    #[test]
    fn favorites_take_the_first_free_key_and_keep_it() {
        let mut slots = vec![];
        assert!(
            toggle_favorite(&mut slots, "fx-flash")
                && toggle_favorite(&mut slots, "fx-moire")
                && toggle_favorite(&mut slots, "fx-quake")
        );
        assert_eq!(key_of(&slots, "fx-moire"), Some('2'));
        assert!(toggle_favorite(&mut slots, "fx-flash"));
        assert_eq!(
            (key_of(&slots, "fx-flash"), key_of(&slots, "fx-moire")),
            (None, Some('2')),
            "the others do not move"
        );
        assert!(toggle_favorite(&mut slots, "fx-negative"));
        assert_eq!(key_of(&slots, "fx-negative"), Some('1'));
        assert_eq!(on_key(&slots, '2').map(|i| BURSTS[i].id), Some("fx-moire"));
        assert_eq!((on_key(&slots, '9'), on_key(&slots, 'x')), (None, None));
    }

    #[test]
    fn an_eleventh_favorite_gets_no_key() {
        let mut slots = vec![];
        assert!(
            BURSTS
                .iter()
                .take(10)
                .all(|b| toggle_favorite(&mut slots, b.id))
        );
        assert_eq!(key_of(&slots, BURSTS[9].id), Some('0'));
        assert!(!toggle_favorite(&mut slots, BURSTS[10].id));
        assert_eq!(slots.len(), 10);
        slots[3] = "fx-gone".into();
        assert!(
            toggle_favorite(&mut slots, BURSTS[10].id),
            "a key of a removed effect is free"
        );
        assert_eq!(key_of(&slots, BURSTS[10].id), Some('4'));
    }
}

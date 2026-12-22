//! FX: short effects that take over the picture for a moment (`assets/builtin/burst/`, plain GLSL text
//! like the filters, with `progress` going from 0 to 1), their favorites, and the ten number keys
//! that at most ten favorites take.

use crate::filters::{self, Filter};
use std::collections::HashSet;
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
pub const BURSTS: [Burst; 24] = [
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
    burst!("pixelate", 1500, 0.55),
    burst!("dissolve", 2000, 0.5),
    burst!("swirl", 2000, 0.5),
    burst!("kaleidoscope", 2500, 0.5),
    burst!("prism-fan", 1500, 0.55),
    burst!("ink-bleed", 2500, 0.5),
    burst!("thermal", 1800, 0.5),
    burst!("neon-edges", 1800, 0.5),
    burst!("rain-glass", 2500, 0.55),
    burst!("venetian-blinds", 2000, 0.5),
    burst!("zoom-punch", 1200, 0.5),
    burst!("night-vision", 2200, 0.5),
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

fn known(id: &str) -> bool {
    BURSTS.iter().any(|b| b.id == id)
}

/// Keep `favorites` and the key `slots` in agreement: every key belongs to a favorite, no id is
/// written twice, keys of effects that are gone are free, and free keys go to the first favorites
/// that have none. Keys already handed out stay where they are.
pub fn normalize_favorites(favorites: &mut Vec<String>, slots: &mut Vec<String>) {
    let mut seen = HashSet::new();
    favorites.retain(|id| seen.insert(id.clone()));
    slots.resize(KEYS.len(), String::new());
    slots.iter_mut().for_each(|slot| {
        if !known(slot) {
            slot.clear();
        }
    });
    let mut keyed = HashSet::new();
    slots.iter_mut().for_each(|slot| {
        if !slot.is_empty() && !keyed.insert(slot.clone()) {
            slot.clear();
        }
    });
    slots.iter().filter(|id| !id.is_empty()).cloned().collect::<Vec<_>>().into_iter().for_each(|id| {
        if !favorites.contains(&id) {
            favorites.push(id);
        }
    });
    let mut free = slots.iter().enumerate().filter_map(|(at, slot)| slot.is_empty().then_some(at)).collect::<Vec<_>>().into_iter();
    let assigned: HashSet<String> = slots.iter().filter(|id| !id.is_empty()).cloned().collect();
    for id in favorites.iter().filter(|id| known(id) && !assigned.contains(id.as_str())) {
        let Some(at) = free.next() else { break };
        slots[at] = id.clone();
    }
}

/// Add `id` to the favorites or take it off, then hand any free key to the first favorite without
/// one. A favorite beyond the ten keys is still a favorite; it simply has no key yet.
pub fn toggle_favorite(favorites: &mut Vec<String>, slots: &mut Vec<String>, id: &str) {
    match favorites.iter().position(|f| f == id) {
        Some(at) => {
            favorites.remove(at);
        }
        None => favorites.push(id.to_string()),
    }
    slots.iter_mut().for_each(|slot| {
        if slot == id {
            slot.clear();
        }
    });
    normalize_favorites(favorites, slots);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repertoire_is_at_least_twenty_four() {
        assert!(BURSTS.len() >= 24);
        let promised = format!("{} short effects", BURSTS.len());
        assert!(include_str!("../README.md").contains(&promised), "the README does not say {promised}");
    }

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
        let (mut favorites, mut slots) = (vec![], vec![]);
        toggle_favorite(&mut favorites, &mut slots, "fx-flash");
        toggle_favorite(&mut favorites, &mut slots, "fx-moire");
        toggle_favorite(&mut favorites, &mut slots, "fx-quake");
        assert_eq!(key_of(&slots, "fx-moire"), Some('2'));
        toggle_favorite(&mut favorites, &mut slots, "fx-flash");
        assert_eq!(
            (key_of(&slots, "fx-flash"), key_of(&slots, "fx-moire")),
            (None, Some('2')),
            "the others do not move"
        );
        toggle_favorite(&mut favorites, &mut slots, "fx-negative");
        assert_eq!(key_of(&slots, "fx-negative"), Some('1'));
        assert_eq!(on_key(&slots, '2').map(|i| BURSTS[i].id), Some("fx-moire"));
        assert_eq!((on_key(&slots, '9'), on_key(&slots, 'x')), (None, None));
    }

    #[test]
    fn an_eleventh_favorite_has_no_key_but_stays_a_favorite() {
        let (mut favorites, mut slots) = (vec![], vec![]);
        BURSTS.iter().take(10).for_each(|b| toggle_favorite(&mut favorites, &mut slots, b.id));
        assert_eq!(key_of(&slots, BURSTS[9].id), Some('0'));
        toggle_favorite(&mut favorites, &mut slots, BURSTS[10].id);
        assert_eq!(favorites.len(), 11);
        assert_eq!(key_of(&slots, BURSTS[10].id), None);
        assert!(slots.iter().all(|id| !id.is_empty()), "all ten keys are taken");
    }

    #[test]
    fn a_free_key_goes_to_the_first_favorite_that_has_none() {
        let (mut favorites, mut slots) = (vec![], vec![]);
        BURSTS.iter().take(11).for_each(|b| toggle_favorite(&mut favorites, &mut slots, b.id));
        toggle_favorite(&mut favorites, &mut slots, BURSTS[3].id);
        assert_eq!(key_of(&slots, BURSTS[3].id), None);
        assert_eq!(key_of(&slots, BURSTS[10].id), Some('4'), "the eleventh favorite inherits the free key");
        assert_eq!(key_of(&slots, BURSTS[4].id), Some('5'), "the keys already handed out do not move");
    }

    #[test]
    fn old_key_slots_become_favorites_without_losing_their_keys() {
        let (mut favorites, mut slots) = (vec![], vec!["fx-gone".into(), "fx-flash".into(), String::new(), "fx-moire".into()]);
        normalize_favorites(&mut favorites, &mut slots);
        assert_eq!(favorites, ["fx-flash", "fx-moire"]);
        assert_eq!(key_of(&slots, "fx-flash"), Some('2'));
        assert_eq!(key_of(&slots, "fx-moire"), Some('4'));
        assert_eq!(key_of(&slots, "fx-gone"), None, "a key of a removed effect is free");
    }

    #[test]
    fn repeated_ids_are_written_once() {
        let (mut favorites, mut slots) = (vec!["fx-flash".into(), "fx-flash".into()], vec!["fx-flash".into(), "fx-flash".into()]);
        normalize_favorites(&mut favorites, &mut slots);
        assert_eq!(favorites, ["fx-flash"]);
        assert_eq!(slots.iter().filter(|id| *id == "fx-flash").count(), 1);
    }
}

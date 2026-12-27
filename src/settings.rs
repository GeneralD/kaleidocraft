use crate::decoy::PlayMode;
use crate::effects::looks::SavedLook;
use crate::effects::{Background, Effects};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// "dark", "light" or "system"
    pub theme: String,
    pub mirror_preview: bool,
    pub show_onboarding: bool,
    pub camera_index: usize,
    pub auto_start_camera: bool,
    /// Filter id -> digit of the hand-picked keys versions before the favorites were ordered:
    /// read once to sort the favorites, never written again.
    #[serde(skip_serializing)]
    pub hotkeys: Vec<(String, u8)>,
    /// Ids (file names) of the favorite filters, in the order they were kept or dragged into;
    /// the first ten answer to Cmd/Ctrl + 1…0.
    pub favorite_filters: Vec<String>,
    /// Ids of the filters used lately, newest first.
    pub recent_filters: Vec<String>,
    /// Ids of the favorite effects, in the order they were kept. There is no count limit.
    pub favorite_fx: Vec<String>,
    /// The number keys of favorite effects, one per key (1-9 then 0); an empty string is a free key.
    pub fx_keys: Vec<String>,
    /// Face and background, applied before the filter.
    pub effects: Effects,
    /// Names of the favorite ready-made face looks.
    pub favorite_looks: Vec<String>,
    /// Face looks the person saved, oldest first.
    pub saved_looks: Vec<SavedLook>,
    pub favorite_backgrounds: Vec<Background>,
    /// Hide the Dock icon; closing the window keeps the app in the menu bar.
    pub menu_bar_only: bool,
    /// The global shortcut that opens the menu-bar item ("control+alt+KeyK"); empty is off.
    pub menu_shortcut: String,
    /// Card pictures are drawn once and a photo does not flash.
    pub reduce_motion: bool,
    /// Show what is said as captions over the picture (macOS 26 and later).
    pub captions: bool,
    /// The language spoken, as a locale ("ja-JP"); empty is the computer's own.
    pub captions_language: String,
    /// What the captions listen to: the microphone, the other people (the sound this Mac plays), or both.
    pub captions_source: crate::captions::Source,
    /// The id of the look of what the person says (`captions::styles`), which the others wear
    /// too until they get one of their own; one nobody knows means the first.
    pub captions_style: String,
    /// The id of the look of what the others say. Empty follows the person's look, until the
    /// others are given one of their own.
    pub captions_style_others: String,
    /// How the subtitles of the person and of the others are stacked while both are on screen.
    pub captions_arrange: crate::captions::Arrange,
    /// Ids of the favorite looks of the telop, in the order they were kept.
    pub favorite_telops: Vec<String>,
    /// How the telop is shown: fixed at the bottom, or scrolling across like Niconico comments.
    pub captions_mode: crate::captions::Mode,
    /// How much of the picture's width the telop may use, in percent.
    pub captions_width: u8,
    /// Where in that width the telop sits.
    pub captions_align: crate::captions::Align,
    /// How a Decoy clip is played.
    pub decoy_mode: PlayMode,
    /// How many Decoy clips without a star are kept; older ones make room for new ones.
    pub decoy_keep: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            mirror_preview: true,
            show_onboarding: true,
            camera_index: 0,
            auto_start_camera: true,
            hotkeys: vec![],
            favorite_filters: vec![],
            favorite_fx: vec![],
            fx_keys: vec![],
            recent_filters: vec![],
            effects: Effects::default(),
            favorite_looks: vec![],
            saved_looks: vec![],
            favorite_backgrounds: vec![],
            menu_bar_only: false,
            menu_shortcut: "control+alt+KeyK".into(),
            reduce_motion: false,
            captions: false,
            captions_language: String::new(),
            captions_source: crate::captions::Source::default(),
            captions_style: String::new(),
            captions_style_others: String::new(),
            captions_arrange: crate::captions::Arrange::default(),
            favorite_telops: vec![],
            captions_mode: crate::captions::Mode::default(),
            captions_width: crate::captions::DEFAULT_WIDTH,
            captions_align: crate::captions::Align::default(),
            decoy_mode: PlayMode::default(),
            decoy_keep: 10,
        }
    }
}

#[cfg(test)]
fn config_base() -> Option<PathBuf> {
    // The tests keep theirs apart from the person's — and from one another's: the harness
    // runs each test on its own thread, so a lazy thread-local folder is one per test.
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    thread_local! {
        static DIR: PathBuf = {
            let dir = std::env::temp_dir().join(format!("kaleidocraft-test-{}-settings-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            // A reused process id and counter would otherwise inherit the last run's leftovers.
            let _ = std::fs::remove_dir_all(&dir);
            dir
        };
    }
    Some(DIR.with(|d| d.clone()))
}

#[cfg(not(test))]
fn config_base() -> Option<PathBuf> {
    dirs::config_dir()
}

fn path() -> Option<PathBuf> {
    config_base().map(|d| d.join("kaleidocraft").join("settings.json"))
}

/// Read a settings file. One that cannot be understood is moved aside, not overwritten later,
/// because it may hold looks the person made.
fn read(file: &Path) -> Settings {
    let Ok(text) = std::fs::read_to_string(file) else { return Settings::default() };
    serde_json::from_str(&text)
        .map(|mut st: Settings| {
            crate::burst::normalize_favorites(&mut st.favorite_fx, &mut st.fx_keys);
            // Keys picked by hand decide the order the favorites take now. The model is
            // positional: sparse assignments compress — a favorite held on digit 2 alone lands
            // at index 0 and answers Cmd/Ctrl + 1. The picker could not express anything else.
            st.favorite_filters.sort_by_key(|id| st.hotkeys.iter().find(|(x, _)| x == id).map_or(u8::MAX, |(_, k)| *k));
            st.hotkeys.clear();
            st
        })
        .unwrap_or_else(|e| {
            let aside = file.with_extension("json.unreadable");
            eprintln!("settings: {e}; the file is kept as {}", aside.display());
            if let Err(e) = std::fs::rename(file, &aside) {
                eprintln!("settings: could not move it aside: {e}");
            }
            Settings::default()
        })
}

impl Settings {
    /// The id of the look of what `speaker` says.
    pub fn telop_style(&self, speaker: crate::captions::Speaker) -> &str {
        match speaker {
            crate::captions::Speaker::Others if !self.captions_style_others.is_empty() => &self.captions_style_others,
            crate::captions::Speaker::Me | crate::captions::Speaker::Others => &self.captions_style,
        }
    }

    /// Give what `speaker` says the look `id`.
    pub fn set_telop_style(&mut self, speaker: crate::captions::Speaker, id: &str) {
        let slot = match speaker {
            crate::captions::Speaker::Me => &mut self.captions_style,
            crate::captions::Speaker::Others => &mut self.captions_style_others,
        };
        *slot = id.to_string();
    }

    /// Forget everything saved (favorites, looks, recents, preferences).
    pub fn erase_saved() {
        let Some(p) = path() else { return };
        if let Err(e) = std::fs::remove_file(&p)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("settings: could not erase {}: {e}", p.display());
        }
    }

    pub fn load() -> Self {
        let mut st = path().map(|p| read(&p)).unwrap_or_default();
        if let Ok(t) = std::env::var("KALEIDOCRAFT_THEME") {
            st.theme = t;
        }
        st
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        // Written beside the file and then renamed, so a crash cannot leave half a file.
        let staged = p.with_extension("json.new");
        let written = p
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&staged, serde_json::to_string_pretty(self)?))
            .and_then(|()| std::fs::rename(&staged, &p));
        if let Err(e) = written {
            eprintln!("settings: could not save {}: {e}", p.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_saved_with_server_settings_still_loads() -> Result<(), serde_json::Error> {
        let old = r#"{"server_url":"https://example.invalid","theme":"light","favorites":[{"id":"1","name":"x"}],"recent_filters":["mono"]}"#;
        let st: Settings = serde_json::from_str(old)?;
        assert_eq!(st.theme, "light");
        assert_eq!(st.recent_filters, ["mono"]);
        assert!(st.favorite_filters.is_empty() && st.effects.is_off() && st.saved_looks.is_empty());
        Ok(())
    }

    #[test]
    fn saved_settings_come_back_as_they_were() {
        let Some(file) = path() else { panic!("the tests have a settings path") };
        let mut st = Settings::default();
        st.theme = "light".into();
        st.recent_filters = vec!["mono".into()];
        st.save();
        assert!(file.exists(), "the file lands on disk");
        let back = read(&file);
        assert_eq!(back.theme, "light");
        assert_eq!(back.recent_filters, ["mono"]);
    }

    #[test]
    fn fx_keys_saved_before_the_favorite_list_still_load_as_favorites() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("kaleido-settings-fx-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("settings.json");
        std::fs::write(&file, r#"{"fx_keys":["fx-flash","","fx-moire"]}"#)?;
        let st = read(&file);
        assert_eq!(st.favorite_fx, ["fx-flash", "fx-moire"]);
        assert_eq!(crate::burst::key_of(&st.fx_keys, "fx-flash"), Some('1'));
        assert_eq!(crate::burst::key_of(&st.fx_keys, "fx-moire"), Some('3'));
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn keys_picked_by_hand_before_ordering_became_the_order_of_the_favorites() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("kaleido-settings-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("settings.json");
        std::fs::write(&file, r#"{"hotkeys":[["mono",2],["sepia",1]],"favorite_filters":["mono","vhs","sepia"]}"#)?;
        let st = read(&file);
        // sepia was on 1, mono on 2, vhs had no key: sepia, mono, then the rest as it was.
        assert_eq!(st.favorite_filters, ["sepia", "mono", "vhs"]);
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn the_others_wear_the_look_of_the_person_until_they_get_their_own() -> Result<(), serde_json::Error> {
        use crate::captions::{Arrange, Speaker};
        // Saved before the others had a look of their own.
        let mut st: Settings = serde_json::from_str(r#"{"captions_style":"news"}"#)?;
        assert_eq!((st.telop_style(Speaker::Me), st.telop_style(Speaker::Others)), ("news", "news"));
        assert_eq!(st.captions_arrange, Arrange::Order);
        st.set_telop_style(Speaker::Me, "cinema");
        assert_eq!(st.telop_style(Speaker::Others), "cinema", "still following");
        st.set_telop_style(Speaker::Others, "pop");
        st.set_telop_style(Speaker::Me, "gold");
        assert_eq!((st.telop_style(Speaker::Me), st.telop_style(Speaker::Others)), ("gold", "pop"));
        Ok(())
    }

    #[test]
    fn erasing_forgets_the_file_and_a_missing_one_is_no_error() {
        let Some(file) = path() else { panic!("the tests have a settings path") };
        Settings::default().save();
        assert!(file.exists());
        Settings::erase_saved();
        assert!(!file.exists(), "the file is forgotten");
        Settings::erase_saved(); // already gone: quietly nothing
        assert!(!file.exists());
    }

    #[test]
    fn a_broken_file_is_kept_aside() -> Result<(), std::io::Error> {
        let dir = std::env::temp_dir().join(format!("kaleido-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("settings.json");
        std::fs::write(&file, "{ not json")?;
        assert_eq!(read(&file).theme, "dark");
        assert_eq!(std::fs::read_to_string(dir.join("settings.json.unreadable"))?, "{ not json");
        std::fs::remove_dir_all(&dir)
    }
}

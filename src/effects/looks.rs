//! Ready-made make-up looks, the touch-up strengths, and the looks the person saved.

use super::{Background, Effects};
use serde::{Deserialize, Serialize};

/// Skin smoothing, dark circles and whites of the eyes.
pub const TOUCH_UPS: [(&str, [f32; 3]); 3] = [("Off", [0.0, 0.0, 0.0]), ("Subtle", [0.35, 0.3, 0.25]), ("Smooth", [0.7, 0.55, 0.45])];

/// name, [smooth, brighten, under eye, bright eyes], [lips, blush, shadow, liner, lashes, brows],
/// then the lip, blush and shadow colours.
type Recipe = (&'static str, [f32; 4], [f32; 6], [[u8; 3]; 3]);

const RECIPES: [Recipe; 12] = [
    ("Natural", [0.45, 0.2, 0.35, 0.25], [0.3, 0.25, 0.2, 0.0, 0.25, 0.2], [[196, 92, 98], [232, 128, 128], [160, 112, 92]]),
    ("Fresh", [0.45, 0.35, 0.4, 0.45], [0.4, 0.35, 0.2, 0.15, 0.3, 0.2], [[222, 90, 112], [244, 130, 146], [200, 140, 128]]),
    ("Office", [0.55, 0.25, 0.5, 0.35], [0.35, 0.2, 0.35, 0.45, 0.35, 0.45], [[170, 84, 86], [214, 120, 110], [128, 94, 80]]),
    ("Peach", [0.5, 0.3, 0.4, 0.3], [0.55, 0.5, 0.45, 0.2, 0.4, 0.2], [[232, 112, 92], [250, 148, 112], [214, 134, 100]]),
    ("Coral", [0.5, 0.3, 0.4, 0.3], [0.7, 0.4, 0.4, 0.3, 0.4, 0.25], [[235, 86, 80], [245, 124, 106], [188, 110, 90]]),
    ("Rose", [0.55, 0.3, 0.4, 0.3], [0.6, 0.45, 0.5, 0.35, 0.5, 0.25], [[196, 62, 100], [232, 106, 132], [180, 98, 112]]),
    ("Berry", [0.55, 0.2, 0.4, 0.3], [0.75, 0.35, 0.55, 0.45, 0.55, 0.35], [[146, 36, 82], [196, 80, 118], [128, 64, 96]]),
    ("Mauve", [0.55, 0.2, 0.4, 0.3], [0.55, 0.35, 0.6, 0.4, 0.5, 0.3], [[162, 80, 112], [198, 112, 136], [132, 92, 118]]),
    ("Bronze", [0.5, 0.15, 0.35, 0.3], [0.45, 0.4, 0.65, 0.5, 0.55, 0.4], [[168, 88, 66], [204, 122, 84], [150, 98, 52]]),
    ("Smoky", [0.55, 0.15, 0.45, 0.4], [0.35, 0.2, 0.85, 0.85, 0.75, 0.45], [[164, 92, 92], [198, 122, 118], [74, 66, 74]]),
    ("Classic Red", [0.6, 0.3, 0.45, 0.35], [0.9, 0.2, 0.2, 0.75, 0.6, 0.4], [[188, 24, 36], [222, 110, 108], [176, 130, 108]]),
    ("Glam", [0.7, 0.4, 0.55, 0.5], [0.75, 0.45, 0.7, 0.8, 0.9, 0.5], [[190, 46, 92], [236, 112, 140], [120, 78, 122]]),
];

impl Effects {
    fn from_recipe((_, skin, makeup, colours): &Recipe, background: Background) -> Effects {
        let [smooth, brighten, under_eye, bright_eyes] = *skin;
        let [lips, blush, shadow, liner, lashes, brows] = *makeup;
        let [lip_colour, blush_colour, shadow_colour] = *colours;
        Effects { smooth, brighten, under_eye, bright_eyes, lips, blush, shadow, liner, lashes, brows, lip_colour, blush_colour, shadow_colour, background }
    }

    /// Whether the face settings are equal; the background is not part of a ready-made look.
    pub fn same_face(&self, other: &Effects) -> bool {
        Effects { background: Background::Keep, ..self.clone() } == Effects { background: Background::Keep, ..other.clone() }
    }
}

/// The ready-made looks, keeping the given background.
pub fn ready_made(background: &Background) -> impl Iterator<Item = (&'static str, Effects)> {
    RECIPES.iter().map(move |r| (r.0, Effects::from_recipe(r, background.clone())))
}

/// The name of the ready-made look the face settings equal, "Custom" for any other make-up,
/// "None" when the face is left alone.
pub fn face_name(fx: &Effects) -> &'static str {
    if !fx.touches_face() {
        return "None";
    }
    ready_made(&fx.background).find(|(_, look)| look.same_face(fx)).map_or("Custom", |(name, _)| name)
}

/// A face look the person saved (only the face part of `effects` is used).
#[derive(Clone, Serialize, Deserialize, Default, PartialEq, Debug)]
#[serde(default)]
pub struct SavedLook {
    pub name: String,
    pub effects: Effects,
    pub favorite: bool,
}

/// `wanted`, numbered if another saved look already has that name; "My look N" when empty.
pub fn free_name(saved: &[SavedLook], wanted: &str) -> String {
    let taken = |name: &str| saved.iter().any(|l| l.name == name);
    let wanted = wanted.trim();
    if !wanted.is_empty() && !taken(wanted) {
        return wanted.to_string();
    }
    let base = if wanted.is_empty() { "My look" } else { wanted };
    (1..).map(|n| format!("{base} {n}")).find(|n| !taken(n)).unwrap_or_else(|| base.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_have_different_names_and_settings_in_range() {
        let looks: Vec<_> = ready_made(&Background::Blur).collect();
        for (i, (name, fx)) in looks.iter().enumerate() {
            assert!(looks.iter().skip(i + 1).all(|(n, other)| n != name && !other.same_face(fx)), "{name}");
            assert!(fx.strengths().iter().all(|v| (0.0..=1.0).contains(v)), "{name}");
            assert_eq!(fx.background, Background::Blur);
        }
    }

    #[test]
    fn the_face_is_named_after_the_look_it_equals() {
        let (name, mut fx) = ready_made(&Background::Scene("library".into())).nth(3).unwrap_or(("", Effects::default()));
        assert_eq!(face_name(&fx), name);
        fx.liner = 0.99;
        assert_eq!(face_name(&fx), "Custom");
        assert_eq!(face_name(&Effects::default()), "None");
    }

    #[test]
    fn saved_names_never_collide() {
        let saved = |name: &str| SavedLook { name: name.into(), ..Default::default() };
        assert_eq!(free_name(&[], "  "), "My look 1");
        assert_eq!(free_name(&[saved("My look 1")], ""), "My look 2");
        assert_eq!(free_name(&[], " Work "), "Work");
        assert_eq!(free_name(&[saved("Work")], "Work"), "Work 1");
    }

    #[test]
    fn a_saved_look_survives_being_written_and_read() -> Result<(), serde_json::Error> {
        let fx = ready_made(&Background::Scene("library".into())).nth(3).map(|(_, f)| f).unwrap_or_default();
        let look = SavedLook { name: "x".into(), effects: fx, favorite: true };
        assert_eq!(serde_json::from_str::<SavedLook>(&serde_json::to_string(&look)?)?, look);
        Ok(())
    }
}

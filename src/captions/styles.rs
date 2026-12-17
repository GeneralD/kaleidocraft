//! The looks a telop can have. A look is only data: the font, the colour of the letters, an
//! optional band behind them, up to two edges around them and a shadow or glow. The system
//! draws it (`captions/mac.rs`).
//!
//! Fonts are named by PostScript name and come with macOS (some are downloaded on first use);
//! a Mac that does not have one draws that look in the system font instead.

/// One look. Colours are `0xRRGGBBAA`; every size is a part of the font size.
#[derive(Clone, Copy)]
pub struct Style {
    pub id: &'static str,
    pub name: &'static str,
    /// What it looks like, in words, for the card's tooltip.
    pub detail: &'static str,
    /// The PostScript name of the font; empty is the system font.
    pub font: &'static str,
    pub text: u32,
    /// The band behind the letters; no alpha, no band.
    pub band: u32,
    /// The edge around the letters; no alpha or no width, no edge. The width counts across the
    /// line, half of it outside the letters.
    pub outline: u32,
    pub outline_ratio: f32,
    /// A second edge outside the first one, wider than it.
    pub outer: u32,
    pub outer_ratio: f32,
    /// A shadow behind the letters, or a glow when it is not moved down; no alpha, no shadow.
    pub shadow: u32,
    pub shadow_blur: f32,
    pub shadow_down: f32,
}

/// A white system-font look with nothing added: each look names only what differs.
const BARE: Style = Style {
    id: "",
    name: "",
    detail: "",
    font: "",
    text: 0xFFFFFFFF,
    band: 0,
    outline: 0,
    outline_ratio: 0.0,
    outer: 0,
    outer_ratio: 0.0,
    shadow: 0,
    shadow_blur: 0.0,
    shadow_down: 0.0,
};

/// The looks without a band come first: they leave the picture in view.
pub const STYLES: [Style; 18] = [
    Style { id: "variety", name: "Variety", detail: "Bold yellow letters with a black edge, like a TV show", font: "HiraginoSans-W8", text: 0xFFE600FF, outline: 0x000000FF, outline_ratio: 0.22, ..BARE },
    Style { id: "splash", name: "Splash", detail: "Yellow letters with a red and a white edge and a shadow", font: "HiraginoSans-W9", text: 0xFFE600FF, outline: 0xE8112DFF, outline_ratio: 0.2, outer: 0xFFFFFFFF, outer_ratio: 0.44, shadow: 0x000000B0, shadow_blur: 0.06, shadow_down: 0.07, ..BARE },
    Style { id: "pop", name: "Pop", detail: "Round white letters with a pink edge", font: "HiraMaruProN-W4", outline: 0xFF4D7DFF, outline_ratio: 0.26, ..BARE },
    Style { id: "candy", name: "Candy", detail: "Pink letters with a white and a sky-blue edge", font: "ToppanBunkyuGothicPr6N-DB", text: 0xFF7EB6FF, outline: 0xFFFFFFFF, outline_ratio: 0.2, outer: 0x4FB8F5FF, outer_ratio: 0.42, shadow: 0x00000050, shadow_blur: 0.05, shadow_down: 0.05, ..BARE },
    Style { id: "neon", name: "Neon", detail: "Pale letters with a cyan edge that glows", font: "HiraginoSans-W6", text: 0xE8FFFFFF, outline: 0x00E5FFFF, outline_ratio: 0.12, shadow: 0x00E5FFFF, shadow_blur: 0.5, ..BARE },
    Style { id: "mint", name: "Mint", detail: "Round mint-green letters with a deep teal edge", font: "TsukuARdGothic-Bold", text: 0x7CFFCBFF, outline: 0x0B4F4AFF, outline_ratio: 0.24, ..BARE },
    Style { id: "sunset", name: "Sunset", detail: "Orange letters with a purple edge and a shadow", font: "HiraginoSans-W8", text: 0xFF9F1CFF, outline: 0x3A0CA3FF, outline_ratio: 0.22, shadow: 0x00000090, shadow_blur: 0.05, shadow_down: 0.06, ..BARE },
    Style { id: "lime", name: "Lime", detail: "Heavy lime-green letters with a black edge", font: "ToppanBunkyuMidashiGothicStdN-ExtraBold", text: 0xB6FF00FF, outline: 0x000000FF, outline_ratio: 0.24, ..BARE },
    Style { id: "sakura", name: "Sakura", detail: "Handwritten pale-pink letters with a deep pink edge", font: "Klee-Demibold", text: 0xFFD6E3FF, outline: 0xE0457BFF, outline_ratio: 0.22, ..BARE },
    Style { id: "ice", name: "Ice", detail: "White letters with a light-blue edge and a cold glow", font: "HiraMaruProN-W4", outline: 0x29B6F6FF, outline_ratio: 0.24, shadow: 0x8FDBFFFF, shadow_blur: 0.3, ..BARE },
    Style { id: "horror", name: "Horror", detail: "Dark red serif letters with a black edge and a blood glow", font: "YuMin-Extrabold", text: 0xD32F2FFF, outline: 0x000000FF, outline_ratio: 0.16, shadow: 0x8B0000FF, shadow_blur: 0.32, ..BARE },
    Style { id: "gold", name: "Gold", detail: "Gold serif letters with a brown edge and a shadow", font: "YuMin-Extrabold", text: 0xFFD54AFF, outline: 0x6B4200FF, outline_ratio: 0.2, shadow: 0x000000A0, shadow_blur: 0.05, shadow_down: 0.06, ..BARE },
    Style { id: "textbook", name: "Textbook", detail: "Cream letters in a schoolbook face with a brown edge", font: "YuKyo-Bold", text: 0xFFF3B0FF, outline: 0x6B3E26FF, outline_ratio: 0.2, shadow: 0xF2994ACC, shadow_blur: 0.0, shadow_down: 0.07, ..BARE },
    Style { id: "cinema", name: "Cinema", detail: "White letters with a thin dark edge, like film subtitles", font: "HiraginoSans-W6", outline: 0x000000FF, outline_ratio: 0.2, ..BARE },
    Style { id: "classic", name: "Classic", detail: "White letters on a dark band", band: 0x0000009E, ..BARE },
    Style { id: "documentary", name: "Documentary", detail: "Serif letters on a black band", font: "HiraMinProN-W6", band: 0x000000C0, ..BARE },
    Style { id: "news", name: "News", detail: "White letters on a blue band", font: "HiraginoSans-W6", band: 0x1E40AFE6, ..BARE },
    Style { id: "highlighter", name: "Highlighter", detail: "Black letters on a yellow band, like a marker", font: "YuGo-Bold", text: 0x111111FF, band: 0xFFE066F2, ..BARE },
];

/// The look with this id; the first one for a name nobody knows (a setting from another version).
pub fn style_of(id: &str) -> &'static Style {
    STYLES.iter().find(|s| s.id == id).unwrap_or(&STYLES[0])
}

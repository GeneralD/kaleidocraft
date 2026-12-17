//! The looks a telop can have. A look is only data: the font, the colour of the letters, the
//! band behind them and the edge around them. The system draws it (`captions/mac.rs`).

/// One look. Colours are `0xRRGGBBAA`.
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
    /// The edge around the letters; no alpha or no width, no edge.
    pub outline: u32,
    /// The width of that edge as a part of the font size, half of it outside the letters.
    pub outline_ratio: f32,
}

pub const STYLES: [Style; 6] = [
    Style { id: "classic", name: "Classic", detail: "White letters on a dark band", font: "", text: 0xFFFFFFFF, band: 0x0000009E, outline: 0, outline_ratio: 0.0 },
    Style { id: "variety", name: "Variety", detail: "Bold yellow letters with a black edge, like a TV show", font: "HiraginoSans-W8", text: 0xFFE600FF, band: 0, outline: 0x000000FF, outline_ratio: 0.22 },
    Style { id: "pop", name: "Pop", detail: "Round white letters with a pink edge", font: "HiraMaruProN-W4", text: 0xFFFFFFFF, band: 0, outline: 0xFF4D7DFF, outline_ratio: 0.26 },
    Style { id: "cinema", name: "Cinema", detail: "White letters with a thin dark edge, like film subtitles", font: "HiraginoSans-W6", text: 0xFFFFFFFF, band: 0, outline: 0x000000FF, outline_ratio: 0.2 },
    Style { id: "documentary", name: "Documentary", detail: "Serif letters on a black band", font: "HiraMinProN-W6", text: 0xFFFFFFFF, band: 0x000000C0, outline: 0, outline_ratio: 0.0 },
    Style { id: "news", name: "News", detail: "White letters on a blue band", font: "HiraginoSans-W6", text: 0xFFFFFFFF, band: 0x1E40AFE6, outline: 0, outline_ratio: 0.0 },
];

/// The look with this id; the first one for a name nobody knows (a setting from another version).
pub fn style_of(id: &str) -> &'static Style {
    STYLES.iter().find(|s| s.id == id).unwrap_or(&STYLES[0])
}

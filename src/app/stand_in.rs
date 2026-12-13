//! A sample portrait (made with AI, not a real person) that stands in while no camera runs, so
//! that filters, backgrounds and looks can be tried first.

use std::sync::OnceLock;

const PORTRAIT: &[u8] = include_bytes!("../../assets/sample/model.jpg");

/// Width, height and packed RGB.
type Picture = (usize, usize, Vec<u8>);

fn decoded(width: u32) -> Picture {
    match image::load_from_memory(PORTRAIT) {
        Ok(full) => {
            let fitted = full.thumbnail(width, width).to_rgb8();
            (fitted.width() as usize, fitted.height() as usize, fitted.into_raw())
        }
        Err(e) => {
            eprintln!("sample portrait: {e}");
            (1, 1, vec![0; 3])
        }
    }
}

/// For the preview.
pub(super) fn large() -> &'static Picture {
    static LARGE: OnceLock<Picture> = OnceLock::new();
    LARGE.get_or_init(|| decoded(1280))
}

/// For the filter cards.
pub(super) fn small() -> &'static Picture {
    static SMALL: OnceLock<Picture> = OnceLock::new();
    SMALL.get_or_init(|| decoded(192))
}

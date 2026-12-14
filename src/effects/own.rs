//! The pictures the person added, from a file or from the net, kept next to the settings file.

use std::io::Write;
use std::path::{Path, PathBuf};

/// Where they are kept.
pub fn own_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("kaleidocraft").join("backgrounds")
}

/// A name from a settings file edited by hand must not reach outside `own_dir`.
pub(super) fn is_bare_name(name: &str) -> bool {
    Path::new(name).file_name() == Some(name.as_ref())
}

/// The file names of the pictures the person added, oldest first.
pub fn own_pictures() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(own_dir())
        .map(|dir| dir.filter_map(|entry| entry.ok()).map(|entry| entry.file_name().to_string_lossy().into_owned()).filter(|name| name.ends_with(".jpg")).collect())
        .unwrap_or_default();
    names.sort();
    names
}

/// Ask for a picture with the macOS file dialog; `None` when it was cancelled.
pub fn choose_picture() -> Option<PathBuf> {
    let script = r#"POSIX path of (choose file with prompt "Choose a picture for the background" of type {"public.image"})"#;
    let out = std::process::Command::new("osascript").args(["-e", script]).output().ok()?;
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !path.is_empty()).then(|| PathBuf::from(path))
}

/// Copy a picture into `own_dir()` as a 1280×720 JPEG; returns its file name.
pub fn keep_picture(from: &Path) -> Result<String, String> {
    keep(image::open(from).map_err(|e| format!("Can't read that picture: {e}"))?, "")
}

/// The same for a picture that arrived as the bytes of a file; `tag` ends its name, so that it
/// can be told where it came from.
pub fn keep_bytes(bytes: &[u8], tag: &str) -> Result<String, String> {
    keep(decoded(bytes)?, tag)
}

/// Read a picture nobody has checked: one claiming a huge size is refused before room is made.
pub fn decoded(bytes: &[u8]) -> Result<image::DynamicImage, String> {
    let fail = |e: &dyn std::fmt::Display| format!("Can't read that picture: {e}");
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| fail(&e))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    // Room for an 8K picture with transparency, and not much more.
    limits.max_alloc = Some(192 << 20);
    reader.limits(limits);
    reader.decode().map_err(|e| fail(&e))
}

fn keep(picture: image::DynamicImage, tag: &str) -> Result<String, String> {
    let small = filled(&picture, 1280, 720);
    std::fs::create_dir_all(own_dir()).map_err(|e| format!("Can't make the folder: {e}"))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let name = format!("own-{stamp}{tag}.jpg");
    write_whole(&small, &own_dir().join(&name)).map_err(|e| format!("Can't save the picture: {e}"))?;
    Ok(name)
}

/// The middle of `picture` in the shape asked for, at that size. It is cut before it is scaled:
/// scaling first would need gigabytes for a picture that is very long and thin.
pub fn filled(picture: &image::DynamicImage, width: u32, height: u32) -> image::RgbImage {
    let (w, h) = (u64::from(picture.width()), u64::from(picture.height()));
    let (across, down) = (u64::from(width), u64::from(height));
    let cut_w = (h * across / down).clamp(1, w.max(1)) as u32;
    let cut_h = (w * down / across).clamp(1, h.max(1)) as u32;
    let cut = picture.crop_imm((picture.width() - cut_w) / 2, (picture.height() - cut_h) / 2, cut_w, cut_h);
    cut.resize_exact(width, height, image::imageops::FilterType::Triangle).to_rgb8()
}

/// Write beside `to` and move into place, so that a half-written picture is never listed.
fn write_whole(picture: &image::RgbImage, to: &Path) -> Result<(), image::ImageError> {
    let part = to.with_extension("part");
    let written = (|| {
        let mut out = std::io::BufWriter::new(std::fs::File::create(&part)?);
        picture.write_to(&mut out, image::ImageFormat::Jpeg)?;
        // Dropping the writer would swallow a failure to write the last piece.
        out.flush()?;
        Ok(std::fs::rename(&part, to)?)
    })();
    if written.is_err() {
        // There may be nothing to remove; the first error is the one to report.
        std::fs::remove_file(&part).ok();
    }
    written
}

/// Throw away a picture the person added; one that is gone already is not an error. The file the
/// person chose it from is not touched.
pub fn remove_picture(name: &str) -> Result<(), String> {
    if !is_bare_name(name) {
        return Err(format!("Not one of your pictures: {name}"));
    }
    match std::fs::remove_file(own_dir().join(name)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Can't delete the picture: {e}")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_thin_picture_is_cut_before_it_is_scaled() {
        let thin = image::DynamicImage::ImageRgb8(image::RgbImage::new(12_000, 1));
        assert_eq!(filled(&thin, 1280, 720).dimensions(), (1280, 720));
        // The middle is what is kept: red at both sides of a wide picture does not show.
        let wide = image::RgbImage::from_fn(400, 90, |x, _| image::Rgb(if (100..300).contains(&x) { [0, 255, 0] } else { [255, 0, 0] }));
        let cut = filled(&image::DynamicImage::ImageRgb8(wide), 160, 90);
        assert_eq!((cut.get_pixel(0, 45).0, cut.get_pixel(159, 45).0), ([0, 255, 0], [0, 255, 0]));
    }

    #[test]
    fn a_picture_is_written_whole_or_not_at_all() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("kaleidocraft-own-{}", std::process::id()));
        // A folder where the picture should go makes the last step fail.
        let taken = dir.join("taken.jpg");
        std::fs::create_dir_all(&taken)?;
        let picture = image::RgbImage::new(4, 4);
        assert!(write_whole(&picture, &taken).is_err());
        write_whole(&picture, &dir.join("fine.jpg"))?;
        let mut left: Vec<_> = std::fs::read_dir(&dir)?.filter_map(|e| e.ok()).map(|e| e.file_name()).collect();
        left.sort();
        std::fs::remove_dir_all(&dir)?;
        assert_eq!(left, ["fine.jpg", "taken.jpg"]);
        Ok(())
    }
}

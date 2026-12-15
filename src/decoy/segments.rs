//! Reading a clip a piece at a time: each piece is decoded by its own `ffmpeg`, starting at a key
//! picture, so that no more than a piece or two ever sits in memory, whatever the length.

use super::{FPS, SEGMENT};
use crate::recorder::ffmpeg_path;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Where the pictures of a clip come from, a piece of [`SEGMENT`] pictures at a time.
pub trait Segments: Send + Sync {
    /// The pictures of piece `k` (fewer at the end of the clip), each `width * height * 3` bytes.
    fn segment(&self, k: usize) -> Result<Vec<Vec<u8>>, String>;
}

/// A clip in a video file.
pub struct Video {
    pub path: PathBuf,
    pub width: usize,
    pub height: usize,
    pub frames: usize,
}

/// How many pictures piece `k` of a clip of `frames` pictures holds.
pub fn segment_len(frames: usize, k: usize) -> usize {
    frames.saturating_sub(k * SEGMENT).min(SEGMENT)
}

/// The `ffmpeg` arguments that decode `count` pictures from picture number `first` as raw RGB.
pub fn decode_args(path: &std::path::Path, first: usize, count: usize) -> Vec<String> {
    let seconds = first as f64 / f64::from(FPS);
    ["-hide_banner", "-loglevel", "error", "-ss"]
        .map(String::from)
        .into_iter()
        .chain([format!("{seconds:.6}"), "-i".into(), path.display().to_string(), "-frames:v".into(), count.to_string()])
        .chain(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"].map(String::from))
        .collect()
}

/// Cut raw RGB into pictures of `size` bytes; a part picture at the end is dropped.
pub fn pictures(raw: &[u8], size: usize) -> Vec<Vec<u8>> {
    if size == 0 { vec![] } else { raw.chunks_exact(size).map(<[u8]>::to_vec).collect() }
}

impl Segments for Video {
    fn segment(&self, k: usize) -> Result<Vec<Vec<u8>>, String> {
        let count = segment_len(self.frames, k);
        let size = self.width * self.height * 3;
        let ffmpeg = ffmpeg_path().ok_or("ffmpeg was not found")?;
        let mut child = Command::new(ffmpeg)
            .args(decode_args(&self.path, k * SEGMENT, count))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Could not start ffmpeg: {e}"))?;
        let mut raw = Vec::with_capacity(size * count);
        let read = child.stdout.take().map_or(Ok(0), |out| out.take((size * count) as u64).read_to_end(&mut raw));
        let status = child.wait();
        read.map_err(|e| format!("Could not read the clip: {e}"))?;
        let status = status.map_err(|e| e.to_string())?;
        let found = pictures(&raw, size);
        // A piece that came up short because ffmpeg failed half way is not a piece that was read.
        if !status.success() && found.len() < count {
            return Err(format!("The clip could not be read to the end ({status})"));
        }
        if found.is_empty() { Err("The clip could not be read".into()) } else { Ok(found) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recorder::Recorder;

    #[test]
    fn the_last_piece_is_the_short_one() {
        assert_eq!([0, 1, 2, 3].map(|k| segment_len(40, k)), [15, 15, 10, 0]);
        assert_eq!(segment_len(0, 0), 0);
    }

    #[test]
    fn the_decode_starts_where_the_piece_starts() {
        let args = decode_args(std::path::Path::new("/tmp/a b.mp4"), 45, 15);
        let at = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
        assert_eq!(at("-ss").as_deref(), Some("1.500000"));
        assert_eq!(at("-i").as_deref(), Some("/tmp/a b.mp4"));
        assert_eq!(at("-frames:v").as_deref(), Some("15"));
        assert_eq!(args.last().map(String::as_str), Some("-"));
    }

    #[test]
    fn raw_bytes_are_cut_into_whole_pictures() {
        assert_eq!(pictures(&[1, 2, 3, 4, 5], 2), [vec![1, 2], vec![3, 4]]);
        assert!(pictures(&[1, 2], 0).is_empty());
    }

    /// Record `count` flat pictures whose brightness grows with the number, then read pieces back.
    #[test]
    fn a_recorded_clip_is_read_back_piece_by_piece_in_order() -> Result<(), Box<dyn std::error::Error>> {
        if ffmpeg_path().is_none() {
            return Ok(());
        }
        let (w, h, count) = (320usize, 240usize, 40usize);
        let path = std::env::temp_dir().join(format!("kaleido-segments-{}.mp4", std::process::id()));
        let rec = Recorder::start_at(path.clone(), w, h, FPS, false, Some(SEGMENT as u32))?;
        // Only the pictures the writer took are in the file, so those are counted.
        let mut taken = 0;
        for i in 0..count {
            // Level 0 is the brightest at the start, so a taken picture is told by its number.
            // A picture the writer has no room for is offered again, so that every one is taken
            // however slowly it drains; the retries only end a hang.
            let picture = vec![(i * 6) as u8; w * h * 3];
            for _ in 0..200 {
                if rec.push(&picture, w, h) {
                    taken += 1;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        let path = rec.finish()?;
        let video = Video { path: path.clone(), width: w, height: h, frames: taken };
        // The brightness at the middle of a picture, per picture of each piece.
        let level = |k: usize| -> Result<Vec<u8>, String> { Ok(video.segment(k)?.iter().map(|p| p[(w * h / 2) * 3]).collect()) };
        let (first, last) = (level(0)?, level(2)?);
        std::fs::remove_file(&path)?;
        assert!(taken >= 30, "the writer took {taken}");
        assert!(first.len() == SEGMENT && first.windows(2).all(|p| p[0] <= p[1]), "{first:?}");
        assert_eq!(last.len(), segment_len(taken, 2), "{last:?}");
        assert!(last[0] > first[first.len() - 1], "the last piece comes after the first: {first:?} {last:?}");
        Ok(())
    }

    #[test]
    fn a_missing_file_is_an_error_not_an_empty_clip() {
        if ffmpeg_path().is_none() {
            return;
        }
        let video = Video { path: "/nonexistent/clip.mp4".into(), width: 8, height: 8, frames: 5 };
        assert!(video.segment(0).is_err());
    }
}

//! Video recording: pictures are piped to a separate `ffmpeg` program that writes an .mp4.
//! The camera thread only does a non-blocking hand-off, so a slow disk can never freeze the
//! camera; if the writer falls behind, pictures are dropped instead.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::thread::JoinHandle;

pub struct Recorder {
    tx: Option<SyncSender<Vec<u8>>>,
    child: Child,
    writer: Option<JoinHandle<()>>,
    pub path: PathBuf,
    pub width: usize,
    pub height: usize,
    pub started: std::time::Instant,
    /// Whether the video is turned in the mirror: fixed when it began, whatever the setting says later.
    pub mirror: bool,
}

/// Where ffmpeg lives. A program opened from Finder gets a short PATH, so check the usual places.
pub fn ffmpeg_path() -> Option<PathBuf> {
    ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg", "/usr/bin/ffmpeg"]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.exists())
        .or_else(|| {
            let out = Command::new("/usr/bin/which").arg("ffmpeg").output().ok()?;
            let s = String::from_utf8(out.stdout).ok()?;
            let p = PathBuf::from(s.trim());
            (!s.trim().is_empty() && p.exists()).then_some(p)
        })
}

#[cfg(test)]
fn video_base() -> PathBuf {
    // The tests keep theirs apart from the person's — and from one another's: the harness
    // runs each test on its own thread, and video names only have seconds in them, so two
    // tests recording in the same second would otherwise pick the same file.
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    thread_local! {
        static DIR: PathBuf = {
            let dir = std::env::temp_dir().join(format!("kaleidocraft-test-{}-video-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            let _ = std::fs::remove_dir_all(&dir);
            dir
        };
    }
    DIR.with(|d| d.clone())
}

#[cfg(not(test))]
fn video_base() -> PathBuf {
    dirs::video_dir().unwrap_or_else(std::env::temp_dir)
}

pub fn video_dir() -> PathBuf {
    video_base().join("KaleidoCraft Video")
}

fn encoder_args() -> Vec<&'static str> {
    if cfg!(target_os = "macos") {
        vec!["-c:v", "h264_videotoolbox", "-b:v", "10M"]
    } else {
        vec!["-c:v", "libx264", "-preset", "veryfast", "-crf", "20"]
    }
}

impl Recorder {
    pub fn start(width: usize, height: usize, fps: u32, mirror: bool, name: &str) -> Result<Recorder, String> {
        Self::start_at(video_dir().join(name), width, height, fps, mirror, None)
    }

    /// Record to `path`. With `keyframe_gap`, a picture that can be decoded alone comes that often,
    /// so that a piece of the video can be played without the rest.
    pub fn start_at(path: PathBuf, width: usize, height: usize, fps: u32, mirror: bool, keyframe_gap: Option<u32>) -> Result<Recorder, String> {
        let ffmpeg = ffmpeg_path().ok_or("ffmpeg was not found. Install it (for example `brew install ffmpeg`) to record video.")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create the video folder: {e}"))?;
        }
        let mut vf = String::from("scale=trunc(iw/2)*2:trunc(ih/2)*2");
        if mirror {
            vf = format!("hflip,{vf}");
        }
        let mut child = Command::new(ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-video_size"])
            .arg(format!("{width}x{height}"))
            .args(["-framerate", &fps.to_string(), "-i", "-", "-vf", &vf])
            .args(encoder_args())
            .args(keyframe_gap.into_iter().flat_map(|gap| ["-g".to_string(), gap.to_string()]))
            .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"])
            .arg(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Could not start ffmpeg: {e}"))?;
        let mut stdin = child.stdin.take().ok_or("Could not open the ffmpeg input")?;
        let (tx, rx) = sync_channel::<Vec<u8>>(4);
        let writer = std::thread::spawn(move || {
            while let Ok(buf) = rx.recv() {
                if stdin.write_all(&buf).is_err() {
                    break;
                }
            }
        });
        Ok(Recorder { tx: Some(tx), child, writer: Some(writer), path, width, height, started: std::time::Instant::now(), mirror })
    }

    /// Hand over one picture without waiting. Wrong-sized pictures are skipped, and so is one the
    /// writer is too far behind to take. Says whether it was taken.
    pub fn push(&self, rgb: &[u8], w: usize, h: usize) -> bool {
        if w != self.width || h != self.height {
            return false;
        }
        self.tx.as_ref().is_some_and(|tx| tx.try_send(rgb.to_vec()).is_ok())
    }

    /// Close the input and wait until ffmpeg has finished the file.
    pub fn finish(mut self) -> Result<PathBuf, String> {
        drop(self.tx.take());
        if let Some(w) = self.writer.take() {
            let _ = w.join();
        }
        let status = self.child.wait().map_err(|e| e.to_string())?;
        if status.success() && Path::new(&self.path).exists() {
            Ok(self.path.clone())
        } else {
            Err("ffmpeg could not finish the video".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_a_playable_mp4() -> Result<(), Box<dyn std::error::Error>> {
        if ffmpeg_path().is_none() {
            return Ok(());
        }
        let rec = Recorder::start(321, 241, 30, false, "kaleidocraft-selftest.mp4")?;
        for i in 0..45u8 {
            let frame = vec![i.wrapping_mul(5); 321 * 241 * 3];
            rec.push(&frame, 321, 241);
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        let path = rec.finish()?;
        let size = std::fs::metadata(&path)?.len();
        std::fs::remove_file(&path)?;
        assert!(size > 1000);
        Ok(())
    }
}

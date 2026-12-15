//! The clips on disk: one video and one small picture each, and an index that says which are
//! starred. Newest first. Clips the person did not star give way to newer ones.

use super::FPS;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The width of the small picture on a clip's card.
const THUMB_WIDTH: u32 = 320;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Clip {
    /// Also the name of its files.
    pub id: String,
    /// When it was recorded, in seconds since 1970.
    pub recorded_at: u64,
    pub frames: u64,
    pub width: usize,
    pub height: usize,
    pub bytes: u64,
    #[serde(default)]
    pub starred: bool,
}

impl Clip {
    pub fn seconds(&self) -> f64 {
        self.frames as f64 / f64::from(FPS)
    }
}

pub struct Store {
    dir: PathBuf,
    clips: Vec<Clip>,
}

#[cfg(test)]
fn base() -> PathBuf {
    // The tests keep theirs apart from the person's.
    std::env::temp_dir().join(format!("kaleidocraft-test-{}", std::process::id()))
}

#[cfg(not(test))]
fn base() -> PathBuf {
    dirs::data_dir().unwrap_or_else(std::env::temp_dir)
}

/// Where the clips live: not with the videos the person records, so that those stay theirs.
pub fn default_dir() -> PathBuf {
    base().join("kaleidocraft").join("decoy")
}

fn index_path(dir: &Path) -> PathBuf {
    dir.join("clips.json")
}

/// Remove the videos and thumbnails no listed clip owns: what a recording that was cut short by
/// quitting leaves behind. The index is the only truth about what is a clip.
fn sweep_orphans(dir: &std::path::Path, clips: &[Clip]) {
    let Ok(files) = std::fs::read_dir(dir) else { return };
    files
        .flatten()
        .map(|f| f.path())
        .filter(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("mp4" | "jpg")))
        .filter(|p| !clips.iter().any(|c| p.file_stem().and_then(|s| s.to_str()) == Some(c.id.as_str())))
        .for_each(|p| {
            if let Err(e) = std::fs::remove_file(&p) {
                eprintln!("decoy: could not remove {}: {e}", p.display());
            }
        });
}

impl Store {
    /// The clips in `dir`. A clip whose video is gone is forgotten; an index that cannot be read
    /// is kept aside, not overwritten, because the videos are still there to be recovered.
    pub fn open(dir: PathBuf) -> Store {
        let file = index_path(&dir);
        let read = std::fs::read_to_string(&file).map(|text| serde_json::from_str::<Vec<Clip>>(&text).map_err(|e| e.to_string()));
        // Only an index that is absent or was read can say which files are strays: from one that could
        // not be read, nothing is known, and the videos are what recovery needs.
        // An index kept aside earlier still means the videos are waiting for recovery, on this
        // launch and on every one after it, until the person deals with it.
        let recovering = file.with_extension("json.unreadable").exists();
        let trusted = !recovering
            && match &read {
                Err(e) => e.kind() == std::io::ErrorKind::NotFound,
                Ok(parsed) => parsed.is_ok(),
            };
        let listed = match read {
            Err(_) => vec![],
            Ok(Ok(clips)) => clips,
            Ok(Err(why)) => {
                let aside = file.with_extension("json.unreadable");
                eprintln!("decoy: {why}; the index is kept as {}", aside.display());
                if let Err(e) = std::fs::rename(&file, &aside) {
                    eprintln!("decoy: could not move it aside: {e}");
                }
                vec![]
            }
        };
        let clips: Vec<Clip> = listed.into_iter().filter(|c| dir.join(format!("{}.mp4", c.id)).exists()).collect();
        if trusted {
            sweep_orphans(&dir, &clips);
        }
        Store { dir, clips }
    }

    pub fn clips(&self) -> &[Clip] {
        &self.clips
    }

    pub fn clip(&self, id: &str) -> Option<&Clip> {
        self.clips.iter().find(|c| c.id == id)
    }

    pub fn video(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.mp4"))
    }

    pub fn thumb(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.jpg"))
    }

    /// A name not yet taken by a clip, for a recording that starts at `now`.
    pub fn new_id(&self, now: u64) -> String {
        let taken = |id: &str| self.clip(id).is_some() || self.video(id).exists();
        let first = format!("decoy-{now}");
        std::iter::once(first.clone()).chain((2..1000).map(|n| format!("decoy-{now}-{n}"))).find(|id| !taken(id)).unwrap_or(first)
    }

    fn save(&self) -> Result<(), String> {
        let text = serde_json::to_string_pretty(&self.clips).map_err(|e| e.to_string())?;
        let staged = index_path(&self.dir).with_extension("json.new");
        std::fs::create_dir_all(&self.dir)
            .and_then(|()| std::fs::write(&staged, text))
            .and_then(|()| std::fs::rename(&staged, index_path(&self.dir)))
            .map_err(|e| format!("Can't save the clip list: {e}"))
    }

    /// Take a finished recording in and make room: of the clips without a star, the `keep` newest
    /// (by when they were recorded, not by when their encoding finished) stay, and never fewer
    /// than one. `playing` is never removed. Gives the ids that went. The list on disk is
    /// written first: if that fails, nothing changes and no video is removed.
    pub fn add(&mut self, clip: Clip, thumb: Option<image::RgbImage>, keep: usize, playing: Option<&str>) -> Result<Vec<String>, String> {
        if let Some(small) = thumb {
            let height = (small.height() * THUMB_WIDTH / small.width().max(1)).max(1);
            let small = image::imageops::resize(&small, THUMB_WIDTH, height, image::imageops::FilterType::Triangle);
            if let Err(e) = small.save(self.thumb(&clip.id)) {
                eprintln!("decoy: no picture for the card: {e}");
            }
        }
        let before = self.clips.clone();
        let id = clip.id.clone();
        self.clips.insert(0, clip);
        // Newest first by recording time; a clip recorded in the same second as another keeps the
        // order it came in (the sort is stable and the new one went in first).
        self.clips.sort_by_key(|c| std::cmp::Reverse(c.recorded_at));
        let doomed: Vec<String> = self.clips.iter().filter(|c| !c.starred && Some(c.id.as_str()) != playing).skip(keep.max(1)).map(|c| c.id.clone()).collect();
        self.clips.retain(|c| !doomed.contains(&c.id));
        if let Err(why) = self.save() {
            self.clips = before;
            self.remove_files(&id).ok();
            return Err(why);
        }
        doomed.iter().for_each(|gone| {
            self.remove_files(gone).ok();
        });
        Ok(doomed)
    }

    /// Remove a clip's video and thumbnail; a file that is already gone is fine. The first
    /// failure is given back, and the other file is still tried.
    fn remove_files(&self, id: &str) -> Result<(), String> {
        // Both are tried, whatever the first one does.
        let tried: Vec<Result<(), String>> = [self.video(id), self.thumb(id)]
            .iter()
            .map(|file| match std::fs::remove_file(file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    eprintln!("decoy: could not remove {}: {e}", file.display());
                    Err(format!("Can't remove {}: {e}", file.display()))
                }
                _ => Ok(()),
            })
            .collect();
        tried.into_iter().collect()
    }

    /// Take a clip off the list (written first) and then its files. A clip whose video could not
    /// be removed is off the list all the same; it is swept up when the app next starts.
    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        let before = self.clips.clone();
        self.clips.retain(|c| c.id != id);
        if let Err(why) = self.save() {
            self.clips = before;
            return Err(why);
        }
        self.remove_files(id).map_err(|why| format!("{why}. It is off the list and will be removed when the app starts again."))
    }

    /// Give the clip a star, or take it away. The new state, or `None` for a clip not listed.
    pub fn toggle_star(&mut self, id: &str) -> Result<Option<bool>, String> {
        let Some(clip) = self.clips.iter_mut().find(|c| c.id == id) else { return Ok(None) };
        clip.starred = !clip.starred;
        let now = clip.starred;
        self.save().map(|()| Some(now)).inspect_err(|_| {
            if let Some(c) = self.clips.iter_mut().find(|c| c.id == id) {
                c.starred = !now;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kaleido-decoy-{name}-{}", std::process::id()));
        // A fresh start: an earlier run may have left files.
        std::fs::remove_dir_all(&dir).ok();
        dir
    }

    fn clip(id: &str, at: u64, starred: bool) -> Clip {
        Clip { id: id.into(), recorded_at: at, frames: 90, width: 640, height: 360, bytes: 1000, starred }
    }

    /// A store holding `ids` (oldest first), each with a video file.
    fn stocked(name: &str, ids: &[(&str, bool)]) -> Result<Store, String> {
        let mut store = Store::open(temp(name));
        std::fs::create_dir_all(&store.dir).map_err(|e| e.to_string())?;
        for (at, (id, starred)) in (1u64..).zip(ids) {
            std::fs::write(store.video(id), b"video").map_err(|e| e.to_string())?;
            store.add(clip(id, at, *starred), None, 100, None)?;
        }
        Ok(store)
    }

    fn ids(store: &Store) -> Vec<&str> {
        store.clips().iter().map(|c| c.id.as_str()).collect()
    }

    #[test]
    fn a_clip_that_finishes_late_does_not_count_as_the_newest() -> Result<(), Box<dyn std::error::Error>> {
        let mut store = stocked("late", &[("b", false)])?;
        std::fs::write(store.video("a"), b"video")?;
        // `a` was recorded before `b` (time 1 < 2) but its encoding finished after, and room is for one.
        store.add(clip("a", 0, false), None, 1, None)?;
        assert_eq!(ids(&store), vec!["b"], "the older recording is the one that goes");
        assert!(!store.video("a").exists() && store.video("b").exists());
        Ok(())
    }

    #[test]
    fn a_limit_of_zero_still_keeps_the_new_clip() -> Result<(), Box<dyn std::error::Error>> {
        let mut store = stocked("zero", &[("a", false)])?;
        std::fs::write(store.video("b"), b"video")?;
        store.add(clip("b", 9, false), None, 0, None)?;
        assert_eq!(ids(&store), vec!["b"]);
        Ok(())
    }

    #[test]
    fn media_set_aside_for_recovery_is_kept_on_every_launch_until_the_index_is_dealt_with() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("recover-twice");
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("clips.json"), b"{ not json")?;
        std::fs::write(dir.join("precious.mp4"), b"video")?;
        drop(Store::open(dir.clone()));
        assert!(dir.join("clips.json.unreadable").exists());
        // The second launch finds no index at all, which alone would call the video a stray.
        drop(Store::open(dir.clone()));
        assert!(dir.join("precious.mp4").exists(), "still there to be recovered");
        Ok(())
    }

    #[test]
    fn a_failed_save_leaves_the_list_and_the_videos_as_they_were() -> Result<(), Box<dyn std::error::Error>> {
        let mut store = stocked("save-fails", &[("a", false)])?;
        // The index cannot be written when its staging name is taken by a directory.
        std::fs::create_dir(index_path(&store.dir).with_extension("json.new"))?;
        std::fs::write(store.video("b"), b"video")?;
        assert!(store.add(clip("b", 9, false), None, 1, None).is_err());
        assert_eq!(ids(&store), vec!["a"], "the list is as it was");
        assert!(store.video("a").exists(), "the old clip was not destroyed for one that was not saved");
        assert!(store.delete("a").is_err());
        assert_eq!(ids(&store), vec!["a"]);
        assert!(store.video("a").exists());
        assert!(store.toggle_star("a").is_err());
        assert!(!store.clips()[0].starred, "the star is as it was");
        Ok(())
    }

    #[test]
    fn files_no_clip_owns_are_swept_when_the_store_opens() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("sweep");
        let mut store = Store::open(dir.clone());
        std::fs::create_dir_all(&dir)?;
        std::fs::write(store.video("kept"), b"video")?;
        store.add(clip("kept", 1, false), None, 10, None)?;
        // What a recording cut short by quitting leaves, and a stray thumbnail.
        std::fs::write(dir.join("cut-short.mp4"), b"half")?;
        std::fs::write(dir.join("cut-short.jpg"), b"thumb")?;
        std::fs::write(dir.join("notes.txt"), b"not ours to remove")?;
        let reopened = Store::open(dir.clone());
        assert_eq!(reopened.clips().len(), 1);
        assert!(reopened.video("kept").exists() && dir.join("notes.txt").exists());
        assert!(!dir.join("cut-short.mp4").exists() && !dir.join("cut-short.jpg").exists());
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn clips_are_listed_newest_first_and_survive_a_restart() -> Result<(), String> {
        let store = stocked("order", &[("a", false), ("b", true)])?;
        assert_eq!(ids(&store), ["b", "a"]);
        let again = Store::open(store.dir.clone());
        assert_eq!(again.clips(), store.clips());
        assert_eq!(again.clip("b").map(|c| c.seconds()), Some(3.0));
        std::fs::remove_dir_all(&store.dir).map_err(|e| e.to_string())
    }

    #[test]
    fn clips_without_a_star_give_way_to_newer_ones_but_starred_and_playing_stay() -> Result<(), String> {
        // Oldest first: newest first they read c, b, a, star.
        let mut store = stocked("prune", &[("star", true), ("a", false), ("b", false), ("c", false)])?;
        std::fs::write(store.video("new"), b"video").map_err(|e| e.to_string())?;
        // Two plain clips stay; `a` is playing and is not counted, nor removed.
        let gone = store.add(clip("new", 9, false), None, 2, Some("a"))?;
        assert_eq!(gone, ["b"]);
        assert_eq!(ids(&store), ["new", "c", "a", "star"]);
        assert!(!store.video("b").exists(), "its files are gone too");
        std::fs::remove_dir_all(&store.dir).map_err(|e| e.to_string())
    }

    #[test]
    fn stars_are_given_and_taken_and_deleting_twice_is_fine() -> Result<(), String> {
        let mut store = stocked("star", &[("a", false)])?;
        assert_eq!(store.toggle_star("a")?, Some(true));
        assert_eq!(Store::open(store.dir.clone()).clip("a").map(|c| c.starred), Some(true));
        assert_eq!(store.toggle_star("a")?, Some(false));
        assert_eq!(store.toggle_star("nope")?, None);
        store.delete("a")?;
        store.delete("a")?;
        assert!(store.clips().is_empty());
        std::fs::remove_dir_all(&store.dir).map_err(|e| e.to_string())
    }

    #[test]
    fn a_clip_whose_video_is_gone_is_forgotten_and_a_broken_index_is_kept_aside() -> Result<(), String> {
        let store = stocked("gone", &[("a", false), ("b", false)])?;
        std::fs::remove_file(store.video("a")).map_err(|e| e.to_string())?;
        assert_eq!(ids(&Store::open(store.dir.clone())), ["b"]);
        std::fs::write(store.thumb("b"), b"jpg").map_err(|e| e.to_string())?;
        std::fs::write(index_path(&store.dir), "{ not json").map_err(|e| e.to_string())?;
        assert!(Store::open(store.dir.clone()).clips().is_empty());
        assert_eq!(std::fs::read_to_string(store.dir.join("clips.json.unreadable")).map_err(|e| e.to_string())?, "{ not json");
        assert!(store.video("b").exists() && store.thumb("b").exists(), "what recovery needs is not swept away with the index");
        std::fs::remove_dir_all(&store.dir).map_err(|e| e.to_string())
    }

    #[test]
    fn a_new_name_is_never_one_that_is_taken() -> Result<(), String> {
        let store = stocked("names", &[("decoy-5", false)])?;
        assert_eq!(store.new_id(6), "decoy-6");
        assert_eq!(store.new_id(5), "decoy-5-2");
        std::fs::remove_dir_all(&store.dir).map_err(|e| e.to_string())
    }

    #[test]
    fn the_card_picture_is_saved_small() -> Result<(), String> {
        let mut store = stocked("thumb", &[])?;
        std::fs::create_dir_all(&store.dir).map_err(|e| e.to_string())?;
        std::fs::write(store.video("t"), b"video").map_err(|e| e.to_string())?;
        store.add(clip("t", 1, false), Some(image::RgbImage::new(1280, 720)), 5, None)?;
        let small = image::open(store.thumb("t")).map_err(|e| e.to_string())?;
        assert_eq!((small.width(), small.height()), (320, 180));
        std::fs::remove_dir_all(&store.dir).map_err(|e| e.to_string())
    }
}

//! Playing a clip: a thread that works out which picture is due, keeps the next piece of the clip
//! ready before it is needed, and leaves the newest picture for the window to send.

use super::segments::{Segments, segment_len};
use super::{PlayMode, SEGMENT, frame_index};
use crate::camera::Frame;
use crate::mailbox::locked;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How far ahead of the picture on screen the next piece is asked for: about a piece's time.
const LOOK_AHEAD: u64 = SEGMENT as u64;

/// What a clip is made of.
#[derive(Clone, Copy, Debug)]
pub struct Info {
    pub width: usize,
    pub height: usize,
    pub frames: usize,
    pub fps: u32,
}

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Playing,
    /// A clip that plays once has been shown to its end.
    Ended,
    Failed(String),
}

struct Shared {
    newest: Mutex<Option<Frame>>,
    state: Mutex<State>,
    mode: Mutex<PlayMode>,
    stop: AtomicBool,
}

pub struct Player {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

type Piece = Vec<Vec<u8>>;

/// The pieces of the clip in memory: the one on screen and the one asked for ahead.
struct Cache {
    source: Arc<dyn Segments>,
    frames: usize,
    loaded: HashMap<usize, Piece>,
    asked: Option<(usize, Receiver<Result<Piece, String>>)>,
    /// The piece asked for last, which stays when the one on screen changes.
    ahead: Option<usize>,
    /// Why a piece could not be read, kept until playing needs that very piece.
    failed: HashMap<usize, String>,
}

impl Cache {
    fn new(source: Arc<dyn Segments>, frames: usize) -> Self {
        Cache {
            source,
            frames,
            loaded: HashMap::new(),
            asked: None,
            ahead: None,
            failed: HashMap::new(),
        }
    }

    /// Take in the piece asked for, if it has come. With `wait` naming that piece, until it has come.
    fn settle(&mut self, wait: usize) -> Result<(), String> {
        let Some((k, answer)) = self.asked.take() else {
            return Ok(());
        };
        let arrived = match answer.try_recv() {
            Ok(piece) => Some(piece),
            Err(TryRecvError::Empty) if k == wait => Some(
                answer
                    .recv()
                    .unwrap_or_else(|_| Err("The clip stopped loading".into())),
            ),
            Err(TryRecvError::Empty) => {
                self.asked = Some((k, answer));
                None
            }
            Err(TryRecvError::Disconnected) => Some(Err("The clip stopped loading".into())),
        };
        // A piece that failed to load is the playing's problem only once it is the one on screen:
        // until then the pictures before it can still be shown.
        match arrived {
            Some(Ok(piece)) => {
                self.loaded.insert(k, piece);
            }
            Some(Err(why)) => {
                self.failed.insert(k, why);
            }
            None => {}
        }
        Ok(())
    }

    /// Start loading the piece that holds picture `index`, unless it is here or on its way.
    fn ask_for(&mut self, index: usize) {
        let k = index / SEGMENT;
        self.ahead = Some(k);
        if self.loaded.contains_key(&k) || self.asked.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let source = self.source.clone();
        std::thread::spawn(move || {
            // Nobody may be waiting any more when it is done.
            tx.send(source.segment(k)).ok();
        });
        self.asked = Some((k, rx));
    }

    /// Picture `index` of the clip.
    fn picture(&mut self, index: usize) -> Result<&[u8], String> {
        let k = index / SEGMENT;
        self.settle(k)?;
        if let Some(why) = self.failed.remove(&k) {
            return Err(why);
        }
        if !self.loaded.contains_key(&k) {
            let piece = self.source.segment(k)?;
            self.loaded.insert(k, piece);
        }
        let keep = self.ahead;
        self.loaded.retain(|at, _| *at == k || Some(*at) == keep);
        let piece = self.loaded.get(&k).ok_or("The clip has no such piece")?;
        // A piece that came up short is held at its last picture.
        let within = (index % SEGMENT)
            .min(segment_len(self.frames, k).saturating_sub(1))
            .min(piece.len().saturating_sub(1));
        piece
            .get(within)
            .map(Vec::as_slice)
            .ok_or_else(|| "The clip has no such picture".to_string())
    }
}

fn run(shared: &Shared, source: Arc<dyn Segments>, info: Info, wake: &dyn Fn()) {
    let fps = f64::from(info.fps.max(1));
    let mut cache = Cache::new(source, info.frames);
    let mut mode = *locked(&shared.mode);
    let mut began = Instant::now();
    let mut shown: Option<usize> = None;
    let fail = |why: String| *locked(&shared.state) = State::Failed(why);
    while !shared.stop.load(Ordering::Relaxed) {
        let wanted = *locked(&shared.mode);
        if wanted != mode {
            // A new mode carries on from the picture on screen: every mode starts forwards.
            mode = wanted;
            let passed = Duration::from_secs_f64(shown.unwrap_or(0) as f64 / fps);
            began = Instant::now()
                .checked_sub(passed)
                .unwrap_or_else(Instant::now);
        }
        let tick = (began.elapsed().as_secs_f64() * fps) as u64;
        // A clip played once always shows its last picture before it ends, even when this thread
        // woke up late and the clock has already run past it.
        let last = info.frames.checked_sub(1);
        let owed = (mode == PlayMode::Once && shown != last).then_some(last).flatten();
        let Some(index) = frame_index(mode, info.frames, tick).or(owed) else {
            *locked(&shared.state) = State::Ended;
            return;
        };
        if let Some(ahead) = frame_index(mode, info.frames, tick + LOOK_AHEAD) {
            cache.ask_for(ahead);
        }
        if shown != Some(index) {
            let asked = Instant::now();
            let picture = cache.picture(index);
            // Time spent waiting for a piece is not playing time: the clock stands still meanwhile,
            // so no picture after the wait is skipped (and a clip played once still shows its last).
            began += asked.elapsed();
            match picture {
                Ok(rgb) => {
                    *locked(&shared.newest) = Some(Frame {
                        width: info.width,
                        height: info.height,
                        rgb: rgb.to_vec(),
                    })
                }
                Err(why) => return fail(why),
            }
            shown = Some(index);
            wake();
        }
        let next = Duration::from_secs_f64((tick + 1) as f64 / fps);
        std::thread::sleep(
            next.saturating_sub(began.elapsed())
                .max(Duration::from_millis(1)),
        );
    }
}

impl Player {
    /// Play from the first picture. `wake` is called whenever there is a new picture to take.
    pub fn start(
        source: Arc<dyn Segments>,
        info: Info,
        mode: PlayMode,
        wake: impl Fn() + Send + 'static,
    ) -> Player {
        let shared = Arc::new(Shared {
            newest: Mutex::new(None),
            state: Mutex::new(State::Playing),
            mode: Mutex::new(mode),
            stop: AtomicBool::new(false),
        });
        let inner = shared.clone();
        let thread = std::thread::spawn(move || run(&inner, source, info, &wake));
        Player {
            shared,
            thread: Some(thread),
        }
    }

    /// The newest picture, if there is one that has not been taken yet.
    pub fn take(&self) -> Option<Frame> {
        locked(&self.shared.newest).take()
    }

    pub fn state(&self) -> State {
        locked(&self.shared.state).clone()
    }

    /// Change how it plays; it carries on from the picture on screen.
    pub fn set_mode(&self, mode: PlayMode) {
        *locked(&self.shared.mode) = mode;
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if self.thread.take().is_some_and(|t| t.join().is_err()) {
            eprintln!("decoy: the playing thread stopped unexpectedly");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// A clip whose picture number `n` is the byte `n` repeated; the pieces asked for are noted.
    struct Scripted {
        frames: usize,
        asked: Mutex<Vec<usize>>,
        fail_from: Option<usize>,
        delay: Duration,
    }

    impl Scripted {
        fn new(frames: usize) -> Arc<Scripted> {
            Arc::new(Scripted {
                frames,
                asked: Mutex::new(vec![]),
                fail_from: None,
                delay: Duration::ZERO,
            })
        }
    }

    impl Segments for Scripted {
        fn segment(&self, k: usize) -> Result<Piece, String> {
            locked(&self.asked).push(k);
            std::thread::sleep(self.delay);
            if self.fail_from.is_some_and(|from| k >= from) {
                return Err("broken piece".into());
            }
            Ok((0..segment_len(self.frames, k))
                .map(|i| vec![(k * SEGMENT + i) as u8; 6])
                .collect())
        }
    }

    fn info(frames: usize) -> Info {
        Info {
            width: 2,
            height: 1,
            frames,
            fps: 400,
        }
    }

    /// The picture numbers a player gives over `time`, in the order taken.
    fn shown(player: &Player, time: Duration) -> Vec<u8> {
        let end = Instant::now() + time;
        let mut seen = vec![];
        while Instant::now() < end {
            if let Some(frame) = player.take() {
                seen.push(frame.rgb[0]);
            }
            std::thread::sleep(Duration::from_micros(300));
        }
        seen
    }

    /// The picture numbers taken until the player is no longer playing, however slow the machine
    /// is (the wait is long only to end a hang), plus the one left when it stopped.
    fn shown_to_the_end(player: &Player) -> Vec<u8> {
        let end = Instant::now() + Duration::from_secs(20);
        let mut seen = vec![];
        while Instant::now() < end && player.state() == State::Playing {
            seen.extend(player.take().map(|f| f.rgb[0]));
            std::thread::sleep(Duration::from_micros(300));
        }
        seen.extend(player.take().map(|f| f.rgb[0]));
        seen
    }

    #[test]
    fn a_clip_played_once_shows_its_pictures_in_order_and_ends() {
        let player = Player::start(Scripted::new(40), info(40), PlayMode::Once, || {});
        let seen = shown_to_the_end(&player);
        assert_eq!(player.state(), State::Ended);
        // One replaced before it is taken may be missed, but none is seen twice or out of order,
        // and the first and the last are seen.
        assert!(seen.windows(2).all(|p| p[0] < p[1]), "{seen:?}");
        assert_eq!(
            (seen.first(), seen.last()),
            (Some(&0), Some(&39)),
            "{seen:?}"
        );
    }

    #[test]
    fn a_failed_prefetch_waits_until_playing_needs_that_piece() {
        let source = Arc::new(Scripted {
            frames: 40,
            asked: Mutex::new(vec![]),
            fail_from: Some(1),
            delay: Duration::ZERO,
        });
        let mut cache = Cache::new(source.clone(), 40);
        cache.ask_for(SEGMENT);
        while !locked(&source.asked).contains(&1) {
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(50));
        assert!(cache.picture(0).is_ok(), "the readable piece still plays");
        assert_eq!(cache.picture(SEGMENT).err().as_deref(), Some("broken piece"));
    }

    #[test]
    fn ping_pong_turns_at_the_end_and_asks_again_instead_of_keeping_pieces() {
        let source = Scripted::new(20);
        let player = Player::start(source.clone(), info(20), PlayMode::PingPong, || {});
        let seen = shown(&player, Duration::from_millis(250));
        assert_eq!(player.state(), State::Playing);
        // The turning picture itself may fall between two looks on a busy machine, so the turn is
        // told by the sequence: up to near the end, and then down again.
        let top = seen.iter().copied().max().unwrap_or(0);
        assert!(
            top >= 15 && seen.iter().skip_while(|n| **n != top).any(|n| *n < top),
            "it went up and came back: {seen:?}"
        );
        let asked = locked(&source.asked).clone();
        assert!(asked.contains(&0) && asked.contains(&1), "{asked:?}");
        assert!(asked.len() > 2, "{asked:?}");
    }

    #[test]
    fn a_piece_that_cannot_be_read_stops_the_playing_with_the_reason() {
        let source = Arc::new(Scripted {
            frames: 40,
            asked: Mutex::new(vec![]),
            fail_from: Some(1),
            delay: Duration::ZERO,
        });
        let player = Player::start(source, info(40), PlayMode::Loop, || {});
        shown_to_the_end(&player);
        assert_eq!(player.state(), State::Failed("broken piece".into()));
    }

    #[test]
    fn the_mode_can_change_while_playing_and_it_carries_on_from_there() {
        let player = Player::start(Scripted::new(30), info(30), PlayMode::Loop, || {});
        shown(&player, Duration::from_millis(30));
        player.set_mode(PlayMode::Once);
        shown_to_the_end(&player);
        assert_eq!(
            player.state(),
            State::Ended,
            "Once ends the clip it was playing"
        );
    }

    #[test]
    fn a_slow_piece_is_waited_for_not_skipped() {
        let source = Arc::new(Scripted {
            frames: 30,
            asked: Mutex::new(vec![]),
            fail_from: None,
            delay: Duration::from_millis(30),
        });
        let player = Player::start(source, info(30), PlayMode::Once, || {});
        let seen = shown_to_the_end(&player);
        assert_eq!(seen.last(), Some(&29), "{seen:?}");
    }

    #[test]
    fn the_window_is_woken_for_each_new_picture_and_dropping_stops_the_thread() {
        let woken = Arc::new(AtomicUsize::new(0));
        let counter = woken.clone();
        let player = Player::start(Scripted::new(10), info(10), PlayMode::Loop, move || {
            counter.fetch_add(1, Ordering::Relaxed);
        });
        // Until ten pictures have come, however slow the machine is (the limit only ends a hang).
        let limit = Instant::now() + Duration::from_secs(20);
        while woken.load(Ordering::Relaxed) < 10 && Instant::now() < limit {
            player.take();
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(player);
        let after = woken.load(Ordering::Relaxed);
        assert!(after >= 10, "{after}");
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(
            woken.load(Ordering::Relaxed),
            after,
            "nothing is sent after the end"
        );
    }

    #[test]
    fn an_empty_clip_ends_at_once() {
        let player = Player::start(Scripted::new(0), info(0), PlayMode::PingPong, || {});
        shown(&player, Duration::from_millis(50));
        assert_eq!(player.state(), State::Ended);
    }
}

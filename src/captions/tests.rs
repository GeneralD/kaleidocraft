use super::styles::STYLES;
use super::*;
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) type Shared<T> = Rc<RefCell<T>>;

/// Captions driven by a script and drawing a plain 8 × 4 band, for tests of the app around them.
pub(crate) fn scripted(available: bool) -> (Captions, Shared<Script>) {
    let rig = rig(available, false);
    (rig.captions, rig.script)
}

/// The same, with the id of the look of every drawing.
pub(crate) fn scripted_with_looks(available: bool) -> (Captions, Shared<Script>, Shared<Vec<String>>) {
    let rig = rig(available, false);
    (rig.captions, rig.script, rig.styles)
}

/// A recognizer that says what it is told to, and remembers how it was driven.
#[derive(Default)]
pub(crate) struct Script {
    pub(crate) available: bool,
    pub(crate) queued: Vec<Heard>,
    pub(crate) status: String,
    pub(crate) started: u32,
    pub(crate) stopped: u32,
    pub(crate) locales: Vec<String>,
    pub(crate) sources: Vec<Source>,
    pub(crate) refusing: Option<String>,
    /// What this Mac reports of its languages.
    pub(crate) mac: Mac,
}

struct Scripted(Shared<Script>);

impl Hearing for Scripted {
    fn available(&self) -> bool {
        self.0.borrow().available
    }
    fn languages(&self) -> Mac {
        self.0.borrow().mac.clone()
    }
    fn start(&mut self, locale: &str, source: Source) -> Result<(), String> {
        let mut script = self.0.borrow_mut();
        script.started += 1;
        script.locales.push(locale.to_string());
        script.sources.push(source);
        script.refusing.clone().map_or(Ok(()), Err)
    }
    fn stop(&mut self) {
        self.0.borrow_mut().stopped += 1;
    }
    fn poll(&mut self) -> Vec<Heard> {
        std::mem::take(&mut self.0.borrow_mut().queued)
    }
    fn status(&mut self) -> String {
        self.0.borrow().status.clone()
    }
}

/// Draws every text as a solid white band of a fixed size, and counts the drawings.
struct Band {
    size: (usize, usize),
    drawn: Shared<Vec<String>>,
    /// The id of the look of every drawing.
    styles: Shared<Vec<String>>,
    nothing: bool,
}

impl Painter for Band {
    fn paint(&self, text: &str, _max_width: usize, _font_px: usize, style: &Style) -> Option<Bitmap> {
        self.drawn.borrow_mut().push(text.to_string());
        self.styles.borrow_mut().push(style.id.to_string());
        (!self.nothing).then(|| Bitmap {
            width: self.size.0,
            height: self.size.1,
            rgba: vec![255; self.size.0 * self.size.1 * 4],
        })
    }
}

struct Rig {
    captions: Captions,
    script: Shared<Script>,
    drawn: Shared<Vec<String>>,
    styles: Shared<Vec<String>>,
}

fn rig(available: bool, nothing: bool) -> Rig {
    let script = Rc::new(RefCell::new(Script {
        available,
        status: "listening".into(),
        ..Script::default()
    }));
    let drawn = Rc::new(RefCell::new(vec![]));
    let styles = Rc::new(RefCell::new(vec![]));
    let captions = Captions::new(
        Box::new(Scripted(script.clone())),
        Box::new(Band {
            size: (8, 4),
            drawn: drawn.clone(),
            styles: styles.clone(),
            nothing,
        }),
    );
    Rig {
        captions,
        script,
        drawn,
        styles,
    }
}

/// The person says `text` (heard through the microphone).
fn say(rig: &Rig, text: &str, done: bool) {
    say_as(rig, Speaker::Me, text, done);
}

/// `speaker` says `text`.
fn say_as(rig: &Rig, speaker: Speaker, text: &str, done: bool) {
    rig.script.borrow_mut().queued.push(Heard {
        text: text.into(),
        done,
        speaker,
    });
}

fn black(width: usize, height: usize) -> Vec<u8> {
    vec![0; width * height * 3]
}

fn lit(rgb: &[u8]) -> usize {
    rgb.iter().filter(|&&v| v != 0).count()
}

#[test]
fn the_status_line_becomes_a_state() {
    assert_eq!(parsed_status("listening"), State::Listening);
    assert_eq!(
        parsed_status("preparing:Downloading the speech model"),
        State::Preparing("Downloading the speech model".into())
    );
    assert_eq!(
        parsed_status("error:Microphone access is off."),
        State::Failed("Microphone access is off.".into())
    );
    assert_eq!(parsed_status("idle"), State::Preparing("Starting".into()));
    // The reason may itself hold a colon.
    assert_eq!(
        parsed_status("error:Could not start: no input"),
        State::Failed("Could not start: no input".into())
    );
}

#[test]
fn a_decimal_point_is_not_a_sentence_end() {
    let long = format!("{}。合計は12.50ドルです。ありがとうございました。", "あ".repeat(60));
    assert_eq!(tail(&long), "合計は12.50ドルです。ありがとうございました。");
    // Cut in front of the number's own point, the whole number is still kept together.
    let money = format!("{}合計は12.50ドルです", "あ".repeat(60));
    assert!(tail(&money).contains("12.50"));
}

#[test]
fn a_short_text_is_shown_whole() {
    assert_eq!(tail("  こんにちは。  "), "こんにちは。");
    assert_eq!(tail(""), "");
}

#[test]
fn a_long_text_keeps_its_end_and_starts_at_a_sentence() {
    let long = format!(
        "{}。今日はいい天気ですね。会議を始めましょう。",
        "あ".repeat(60)
    );
    let shown = tail(&long);
    assert!(shown.chars().count() <= MAX_CHARS);
    assert_eq!(shown, "今日はいい天気ですね。会議を始めましょう。");
}

#[test]
fn a_long_text_without_a_sentence_end_is_cut_at_the_limit() {
    let long = "あ".repeat(100);
    let shown = tail(&long);
    assert_eq!(shown.chars().count(), MAX_CHARS);
}

#[test]
fn a_sentence_end_at_the_very_end_does_not_empty_the_telop() {
    let long = format!("{}。", "あ".repeat(80));
    assert_eq!(tail(&long).chars().count(), MAX_CHARS);
}

#[test]
fn it_listens_only_while_on() {
    let mut rig = rig(true, false);
    assert_eq!(rig.captions.state(), State::Off);
    rig.captions.set_on(true);
    rig.captions.set_on(true);
    assert!(rig.captions.is_on());
    assert_eq!(
        (rig.script.borrow().started, rig.script.borrow().stopped),
        (1, 0)
    );
    assert_eq!(rig.captions.state(), State::Listening);
    rig.captions.set_on(false);
    rig.captions.set_on(false);
    assert_eq!(
        (rig.script.borrow().started, rig.script.borrow().stopped),
        (1, 1)
    );
    assert_eq!(rig.captions.state(), State::Off);
}

#[test]
fn the_language_is_given_at_the_start_and_a_change_restarts() {
    let mut rig = rig(true, false);
    rig.captions.set_locale("ja-JP");
    rig.captions.set_locale("ja-JP");
    assert_eq!(rig.script.borrow().started, 0);
    rig.captions.set_on(true);
    rig.captions.set_locale("ja-JP");
    assert_eq!(rig.script.borrow().started, 1);
    rig.captions.set_locale("en-US");
    assert_eq!((rig.script.borrow().started, rig.script.borrow().stopped), (2, 1));
    assert_eq!(rig.script.borrow().locales, ["ja-JP", "en-US"]);
}

#[test]
fn a_refused_start_is_said_and_cleared_when_it_works_or_stops() {
    let mut rig = rig(true, false);
    rig.script.borrow_mut().refusing = Some("the language is not valid".into());
    rig.captions.set_on(true);
    assert_eq!(rig.captions.state(), State::Failed("the language is not valid".into()));
    rig.script.borrow_mut().refusing = None;
    rig.captions.set_locale("ja-JP");
    assert_eq!(rig.captions.state(), State::Listening);
    rig.script.borrow_mut().refusing = Some("again".into());
    rig.captions.set_locale("en-US");
    assert_eq!(rig.captions.state(), State::Failed("again".into()));
    rig.captions.set_on(false);
    assert_eq!(rig.captions.state(), State::Off);
}

#[test]
fn a_new_picture_height_draws_again_at_its_own_font_size() {
    let mut rig = rig(true, false);
    rig.captions.set_on(true);
    let now = Instant::now();
    say(&rig, "hello", false);
    rig.captions.pump(now);
    rig.captions.over(&mut black(40, 40), 40, 40, now, false);
    rig.captions.over(&mut black(40, 40), 40, 40, now, false);
    assert_eq!(rig.drawn.borrow().len(), 1);
    // The same width and text, but a taller picture asks for a bigger font.
    rig.captions.over(&mut black(40, 1000), 40, 1000, now, false);
    assert_eq!(rig.drawn.borrow().len(), 2);
}

#[test]
fn without_a_recognizer_it_cannot_be_switched_on() {
    let mut rig = rig(false, false);
    assert!(!rig.captions.available());
    rig.captions.set_on(true);
    assert!(!rig.captions.is_on());
    assert_eq!(rig.script.borrow().started, 0);
}

#[test]
fn words_appear_and_go_after_the_hold() {
    let mut rig = rig(true, false);
    rig.captions.set_on(true);
    let start = Instant::now();
    say(&rig, "こんにちは", false);
    assert!(rig.captions.pump(start));
    let mut rgb = black(40, 40);
    rig.captions.over(&mut rgb, 40, 40, start + HOLD / 2, false);
    assert!(lit(&rgb) > 0);
    let mut later = black(40, 40);
    rig.captions.over(&mut later, 40, 40, start + HOLD, false);
    assert_eq!(lit(&later), 0);
}

#[test]
fn newer_words_replace_older_and_restart_the_hold() {
    let mut rig = rig(true, false);
    rig.captions.set_on(true);
    let start = Instant::now();
    say(&rig, "one", true);
    rig.captions.pump(start);
    say(&rig, "two", false);
    rig.captions.pump(start + HOLD / 2 + HOLD / 4);
    let mut rgb = black(40, 40);
    rig.captions.over(&mut rgb, 40, 40, start + HOLD + HOLD / 4, false);
    assert!(lit(&rgb) > 0);
    assert_eq!(rig.drawn.borrow().as_slice(), ["two"]);
}

#[test]
fn nothing_heard_means_nothing_drawn() {
    let mut rig = rig(true, false);
    rig.captions.set_on(true);
    assert!(!rig.captions.pump(Instant::now()));
    let mut rgb = black(40, 40);
    rig.captions.over(&mut rgb, 40, 40, Instant::now(), false);
    assert_eq!(lit(&rgb), 0);
    assert!(rig.drawn.borrow().is_empty());
}

#[test]
fn blank_words_draw_nothing() {
    let mut rig = rig(true, false);
    rig.captions.set_on(true);
    say(&rig, "   ", false);
    let now = Instant::now();
    rig.captions.pump(now);
    let mut rgb = black(40, 40);
    rig.captions.over(&mut rgb, 40, 40, now, false);
    assert_eq!(lit(&rgb), 0);
}

#[test]
fn the_same_words_are_drawn_once_and_a_new_width_draws_again() {
    let mut rig = rig(true, false);
    rig.captions.set_on(true);
    let now = Instant::now();
    say(&rig, "hello", false);
    rig.captions.pump(now);
    (0..3).for_each(|_| rig.captions.over(&mut black(40, 40), 40, 40, now, false));
    assert_eq!(rig.drawn.borrow().len(), 1);
    rig.captions.over(&mut black(60, 40), 60, 40, now, false);
    assert_eq!(rig.drawn.borrow().len(), 2);
}

#[test]
fn a_text_the_painter_cannot_draw_leaves_the_picture_alone() {
    let mut rig = rig(true, true);
    rig.captions.set_on(true);
    let now = Instant::now();
    say(&rig, "hello", false);
    rig.captions.pump(now);
    let mut rgb = black(40, 40);
    rig.captions.over(&mut rgb, 40, 40, now, false);
    rig.captions.over(&mut rgb, 40, 40, now, false);
    assert_eq!(lit(&rgb), 0);
    // The failed drawing is not tried again for every picture.
    assert_eq!(rig.drawn.borrow().len(), 1);
}

#[test]
fn switching_off_clears_the_words() {
    let mut rig = rig(true, false);
    rig.captions.set_on(true);
    let now = Instant::now();
    say(&rig, "hello", false);
    rig.captions.pump(now);
    rig.captions.set_on(false);
    rig.captions.set_on(true);
    let mut rgb = black(40, 40);
    rig.captions.over(&mut rgb, 40, 40, now, false);
    assert_eq!(lit(&rgb), 0);
}

#[test]
fn nothing_is_taken_in_while_off() {
    let mut rig = rig(true, false);
    say(&rig, "hello", false);
    assert!(!rig.captions.pump(Instant::now()));
}

#[test]
fn the_band_sits_at_the_bottom_centre() {
    let mut rgb = black(20, 40);
    let band = Bitmap {
        width: 8,
        height: 4,
        rgba: vec![255; 8 * 4 * 4],
    };
    blend(&mut rgb, 20, 40, &band, false);
    let rows: Vec<usize> = (0..40)
        .filter(|y| lit(&rgb[y * 60..(y + 1) * 60]) > 0)
        .collect();
    // 40 / 20 = 2 rows of margin below the band.
    assert_eq!(rows, vec![34, 35, 36, 37]);
    let columns: Vec<usize> = (0..20).filter(|x| rgb[(34 * 20 + x) * 3] > 0).collect();
    assert_eq!(columns, (6..14).collect::<Vec<_>>());
}

#[test]
fn a_mirrored_picture_gets_reversed_letters() {
    // Opaque white on the left half of the band, nothing on the right half.
    let rgba: Vec<u8> = (0..4).flat_map(|_| (0..8).flat_map(|x| if x < 4 { [255; 4] } else { [0; 4] })).collect();
    let band = Bitmap { width: 8, height: 4, rgba };
    let columns = |mirrored| {
        let mut rgb = black(20, 40);
        blend(&mut rgb, 20, 40, &band, mirrored);
        (0..20).filter(|x| rgb[(34 * 20 + x) * 3] > 0).collect::<Vec<_>>()
    };
    assert_eq!(columns(false), (6..10).collect::<Vec<_>>());
    assert_eq!(columns(true), (10..14).collect::<Vec<_>>());
}

#[test]
fn it_says_whether_words_are_on_screen() {
    let mut rig = rig(true, false);
    let now = Instant::now();
    assert!(!rig.captions.showing(now));
    rig.captions.set_on(true);
    assert!(!rig.captions.showing(now));
    say(&rig, "hello", false);
    rig.captions.pump(now);
    assert!(rig.captions.showing(now));
    assert!(!rig.captions.showing(now + HOLD));
    rig.captions.set_on(false);
    assert!(!rig.captions.showing(now));
}

#[test]
fn a_decimal_point_at_the_cut_stays_a_decimal_point() {
    // The kept part begins exactly at the point of 12.50.
    let text = format!("{}12.50{}", "あ".repeat(10), "い".repeat(53));
    assert_eq!(text.chars().count(), 12 + 3 + 53);
    assert!(tail(&text).starts_with(".50"));
}

#[test]
fn a_run_of_end_marks_and_closing_brackets_is_skipped_whole() {
    let a = format!("{}です！？次の文です", "あ".repeat(60));
    assert_eq!(tail(&a), "次の文です");
    let b = format!("{}です！」次の文です", "あ".repeat(60));
    assert_eq!(tail(&b), "次の文です");
    let c = format!("{}です...次の文です", "あ".repeat(60));
    assert_eq!(tail(&c), "次の文です");
}

#[test]
fn half_clear_pixels_let_the_picture_through() {
    let mut rgb = vec![200; 3];
    // Premultiplied: black at half strength, then white at half strength.
    blend(
        &mut rgb,
        1,
        1,
        &Bitmap {
            width: 1,
            height: 1,
            rgba: vec![0, 0, 0, 128],
        },
        false,
    );
    assert_eq!(rgb, vec![99; 3]);
    blend(
        &mut rgb,
        1,
        1,
        &Bitmap {
            width: 1,
            height: 1,
            rgba: vec![128, 128, 128, 128],
        },
        false,
    );
    assert_eq!(rgb, vec![177; 3]);
}

#[test]
fn a_clear_pixel_changes_nothing_and_a_white_one_cannot_overflow() {
    let mut rgb = vec![250; 3];
    blend(
        &mut rgb,
        1,
        1,
        &Bitmap {
            width: 1,
            height: 1,
            rgba: vec![0; 4],
        },
        false,
    );
    assert_eq!(rgb, vec![250; 3]);
    blend(
        &mut rgb,
        1,
        1,
        &Bitmap {
            width: 1,
            height: 1,
            rgba: vec![255, 255, 255, 255],
        },
        false,
    );
    assert_eq!(rgb, vec![255; 3]);
}

#[test]
fn a_band_wider_than_the_picture_is_cut_at_both_sides() {
    let mut rgb = black(4, 40);
    let wide = Bitmap {
        width: 10,
        height: 2,
        rgba: vec![255; 10 * 2 * 4],
    };
    blend(&mut rgb, 4, 40, &wide, false);
    assert_eq!(lit(&rgb), 4 * 2 * 3);
}

#[test]
fn a_band_taller_than_the_picture_is_cut() {
    let mut rgb = black(4, 4);
    blend(
        &mut rgb,
        4,
        4,
        &Bitmap {
            width: 4,
            height: 9,
            rgba: vec![255; 4 * 9 * 4],
        },
        false,
    );
    assert_eq!(lit(&rgb), 4 * 4 * 3);
}

#[test]
fn a_picture_or_band_that_does_not_add_up_is_left_alone() {
    let mut rgb = black(4, 4);
    blend(
        &mut rgb,
        4,
        5,
        &Bitmap {
            width: 1,
            height: 1,
            rgba: vec![255; 4],
        },
        false,
    );
    blend(
        &mut rgb,
        4,
        4,
        &Bitmap {
            width: 1,
            height: 1,
            rgba: vec![255; 3],
        },
        false,
    );
    blend(
        &mut rgb,
        4,
        4,
        &Bitmap {
            width: 0,
            height: 0,
            rgba: vec![],
        },
        false,
    );
    assert_eq!(lit(&rgb), 0);
}

fn shown_once(rig: &mut Rig, now: Instant) {
    rig.captions.over(&mut black(40, 40), 40, 40, now, false);
}

#[test]
fn the_telop_is_drawn_in_the_chosen_look_and_a_new_look_redraws_it() {
    let mut rig = rig(true, false);
    let now = Instant::now();
    rig.captions.set_on(true);
    say(&rig, "hello", false);
    rig.captions.pump(now);
    shown_once(&mut rig, now);
    shown_once(&mut rig, now);
    assert_eq!(*rig.styles.borrow(), [STYLES[0].id], "drawn once while nothing changes");
    rig.captions.set_style(Speaker::Me, "news");
    shown_once(&mut rig, now);
    assert_eq!(*rig.styles.borrow(), [STYLES[0].id, "news"]);
}

#[test]
fn a_look_nobody_knows_is_the_first_look() {
    assert_eq!(style_of("no-such-look").id, STYLES[0].id);
    assert_eq!(style_of("").id, STYLES[0].id);
    assert_eq!(style_of("news").id, "news");
}

#[test]
fn every_look_has_its_own_id_and_a_name_to_show() {
    let ids: std::collections::HashSet<_> = STYLES.iter().map(|s| s.id).collect();
    assert_eq!(ids.len(), STYLES.len());
    assert!(STYLES.iter().all(|s| !s.name.is_empty() && !s.detail.is_empty()));
    // A look has to show something: letters that are not clear.
    assert!(STYLES.iter().all(|s| s.text & 0xFF > 0));
}

#[test]
fn a_sample_is_the_picture_with_the_text_on_it_and_leaves_the_picture_alone() {
    let rig = rig(true, false);
    let plain = black(64, 48);
    let drawn = rig.captions.sample(&STYLES[1], "hello", plain.clone(), 64, 48);
    assert_ne!(drawn, plain);
    assert_eq!(*rig.styles.borrow(), [STYLES[1].id]);
    assert!(plain.iter().all(|&v| v == 0));
}

fn columns_lit(rgb: &[u8], width: usize, row: usize) -> Vec<usize> {
    (0..width).filter(|x| rgb[(row * width + x) * 3] > 0).collect()
}

#[test]
fn the_default_layout_is_what_the_telop_always_did() {
    let layout = Layout::default();
    assert_eq!((layout.mode, layout.width_pct, layout.align), (Mode::Subtitle, 90, Align::Center));
    assert_eq!(layout.region(100), (5, 90));
}

#[test]
fn a_range_is_kept_inside_the_limits_and_placed_by_its_side() {
    let at = |width_pct, align| Layout { width_pct, align, ..Layout::default() }.region(100);
    assert_eq!(at(50, Align::Left), (0, 50));
    assert_eq!(at(50, Align::Center), (25, 50));
    assert_eq!(at(50, Align::Right), (50, 50));
    assert_eq!(at(0, Align::Left), (0, 20), "never narrower than the least");
    assert_eq!(at(250, Align::Right), (0, 100), "never wider than the picture");
}

#[test]
fn the_text_is_wrapped_to_the_range_and_a_narrower_range_draws_again() {
    let mut rig = rig(true, false);
    let wraps = Rc::new(RefCell::new(vec![]));
    rig.captions.painter = Box::new(Wraps(wraps.clone()));
    rig.captions.set_on(true);
    say(&rig, "hello", false);
    let now = Instant::now();
    rig.captions.pump(now);
    rig.captions.set_layout(Layout { width_pct: 50, ..Layout::default() });
    rig.captions.over(&mut black(200, 100), 200, 100, now, false);
    rig.captions.over(&mut black(200, 100), 200, 100, now, false);
    rig.captions.set_layout(Layout { width_pct: 30, ..Layout::default() });
    rig.captions.over(&mut black(200, 100), 200, 100, now, false);
    assert_eq!(*wraps.borrow(), [100, 60]);
}

/// Remembers the width every drawing was wrapped to.
struct Wraps(Shared<Vec<usize>>);

impl Painter for Wraps {
    fn paint(&self, _: &str, max_width: usize, _: usize, _: &Style) -> Option<Bitmap> {
        self.0.borrow_mut().push(max_width);
        Some(Bitmap { width: 8, height: 4, rgba: vec![255; 8 * 4 * 4] })
    }
}

#[test]
fn the_subtitle_sits_at_the_side_the_range_names_and_a_mirror_swaps_the_sides() {
    let place = |align, mirrored| {
        let mut rig = rig(true, false);
        rig.captions.set_on(true);
        say(&rig, "hi", false);
        let now = Instant::now();
        rig.captions.pump(now);
        rig.captions.set_layout(Layout { width_pct: 50, align, ..Layout::default() });
        let mut rgb = black(100, 40);
        rig.captions.over(&mut rgb, 100, 40, now, mirrored);
        columns_lit(&rgb, 100, 40 - 4 - 2)
    };
    assert_eq!(place(Align::Left, false), (0..8).collect::<Vec<_>>());
    assert_eq!(place(Align::Right, false), (92..100).collect::<Vec<_>>());
    assert_eq!(place(Align::Left, true), (92..100).collect::<Vec<_>>(), "the mirror puts the left side of the picture on the right of the data");
    assert_eq!(place(Align::Right, true), (0..8).collect::<Vec<_>>());
}

#[test]
fn a_settled_sentence_crosses_the_picture_from_right_to_left_in_its_own_row() {
    let mut rig = rig(true, false);
    rig.captions.set_on(true);
    rig.captions.set_layout(Layout { mode: Mode::Scroll, ..Layout::default() });
    let start = Instant::now();
    say(&rig, "first", true);
    rig.captions.pump(start);
    assert!(rig.captions.showing(start));
    // The first drawing gives it a row and sets it off.
    rig.captions.over(&mut black(200, 100), 200, 100, start, false);
    let mut seen = |at: Duration| {
        let mut rgb = black(200, 100);
        rig.captions.over(&mut rgb, 200, 100, start + at, false);
        (0..100).flat_map(|row| columns_lit(&rgb, 200, row)).collect::<Vec<_>>()
    };
    // Just born: at the right edge of the range; later: further left; at the end: gone.
    let early = seen(Duration::from_millis(100));
    let later = seen(Duration::from_secs(3));
    assert!(!early.is_empty() && !later.is_empty());
    assert!(later.iter().max() < early.iter().min(), "{early:?} then {later:?}");
    assert!(seen(Duration::from_secs(60)).is_empty());
    assert!(!rig.captions.showing(start + Duration::from_secs(60)));
}

#[test]
fn only_settled_sentences_scroll_and_each_gets_a_row_of_its_own() {
    let mut rig = rig(true, false);
    rig.captions.set_on(true);
    rig.captions.set_layout(Layout { mode: Mode::Scroll, ..Layout::default() });
    let start = Instant::now();
    say(&rig, "still being said", false);
    rig.captions.pump(start);
    assert!(!rig.captions.showing(start), "a sentence that may still change does not scroll");
    say(&rig, "one", true);
    say(&rig, "two", true);
    rig.captions.pump(start);
    rig.captions.over(&mut black(200, 100), 200, 100, start, false);
    let mut rgb = black(200, 100);
    rig.captions.over(&mut rgb, 200, 100, start + Duration::from_millis(500), false);
    let rows: Vec<usize> = (0..100).filter(|&row| !columns_lit(&rgb, 200, row).is_empty()).collect();
    assert_eq!(rows.len(), 8, "two bands of four rows that do not overlap: {rows:?}");
}

#[test]
fn comments_keep_to_the_range_and_start_at_its_right_edge() {
    let mut rig = rig(true, false);
    rig.captions.set_on(true);
    rig.captions.set_layout(Layout { mode: Mode::Scroll, width_pct: 50, align: Align::Left, ..Layout::default() });
    let start = Instant::now();
    say(&rig, "x", true);
    rig.captions.pump(start);
    (0..60).for_each(|tenth| {
        let mut rgb = black(200, 100);
        rig.captions.over(&mut rgb, 200, 100, start + Duration::from_millis(tenth * 100), false);
        let beyond = (0..100).flat_map(|row| columns_lit(&rgb, 200, row)).filter(|&x| x >= 100).count();
        assert_eq!(beyond, 0, "at {tenth}");
    });
}

#[test]
fn a_comment_that_cannot_be_drawn_is_dropped_and_switching_off_clears_them() {
    let mut rig = rig(true, true);
    rig.captions.set_on(true);
    rig.captions.set_layout(Layout { mode: Mode::Scroll, ..Layout::default() });
    let now = Instant::now();
    say(&rig, "nothing", true);
    rig.captions.pump(now);
    rig.captions.over(&mut black(200, 100), 200, 100, now, false);
    assert!(!rig.captions.showing(now));
    let mut rig = self::rig(true, false);
    rig.captions.set_on(true);
    rig.captions.set_layout(Layout { mode: Mode::Scroll, ..Layout::default() });
    say(&rig, "bye", true);
    rig.captions.pump(now);
    rig.captions.set_on(false);
    assert!(!rig.captions.showing(now));
}

#[test]
fn what_is_listened_to_is_given_at_the_start_and_a_change_restarts() {
    let mut rig = rig(true, false);
    rig.captions.set_on(true);
    rig.captions.set_source(Source::Others);
    rig.captions.set_source(Source::Others);
    rig.captions.set_source(Source::Both);
    let script = rig.script.borrow();
    assert_eq!(script.sources, [Source::Mic, Source::Others, Source::Both]);
    assert_eq!(script.stopped, 2, "each change stops the old listening");
}

#[test]
fn a_source_chosen_while_off_is_used_at_the_next_start() {
    let mut rig = rig(true, false);
    rig.captions.set_source(Source::Others);
    assert_eq!(rig.script.borrow().started, 0);
    rig.captions.set_on(true);
    assert_eq!(rig.script.borrow().sources, [Source::Others]);
}

fn scrolling(rig: &mut Rig, width_pct: u8) {
    rig.captions.set_on(true);
    rig.captions.set_layout(Layout { mode: Mode::Scroll, width_pct, ..Layout::default() });
}

/// The leftmost lit column of the whole picture.
fn leftmost(rig: &mut Rig, width: usize, at: Instant) -> Option<usize> {
    let mut rgb = black(width, 100);
    rig.captions.over(&mut rgb, width, 100, at, false);
    (0..100).flat_map(|row| columns_lit(&rgb, width, row)).min()
}

#[test]
fn a_comment_moves_at_the_speed_of_the_range_even_when_the_range_changes() {
    let mut rig = rig(true, false);
    scrolling(&mut rig, 50);
    let start = Instant::now();
    say(&rig, "x", true);
    rig.captions.pump(start);
    rig.captions.over(&mut black(200, 100), 200, 100, start, false);
    let at = |s: f32| start + Duration::from_secs_f32(s);
    // A range of 100 pixels is crossed in six seconds.
    let (a, b) = (leftmost(&mut rig, 200, at(2.0)).expect("on screen"), leftmost(&mut rig, 200, at(3.0)).expect("on screen"));
    assert!((16..=17).contains(&(a - b)), "{a} then {b}");
    // The range doubles: the same comment now moves twice as fast, as a new comment would.
    rig.captions.set_layout(Layout { mode: Mode::Scroll, width_pct: 100, ..Layout::default() });
    let (c, d) = (leftmost(&mut rig, 200, at(3.0)).expect("on screen"), leftmost(&mut rig, 200, at(4.0)).expect("on screen"));
    assert!((33..=34).contains(&(c - d)), "{c} then {d}");
}

#[test]
fn a_comment_that_waited_too_long_is_not_brought_back_by_the_next_drawing() {
    let mut rig = rig(true, false);
    scrolling(&mut rig, 100);
    let start = Instant::now();
    say(&rig, "late", true);
    rig.captions.pump(start);
    let later = start + UNSEEN + Duration::from_secs(1);
    assert!(!rig.captions.showing(later));
    assert_eq!(leftmost(&mut rig, 200, later), None, "nothing comes on after showing said no");
    assert!(!rig.captions.showing(start + Duration::from_secs(1)), "and it is gone for good");
}

#[test]
fn a_comment_waits_for_a_free_row_and_starts_when_there_is_one() {
    let mut rig = rig(true, false);
    scrolling(&mut rig, 100);
    let start = Instant::now();
    // 100 pixels high at the font size of this height: 85 pixels of rows, 28 a row, three rows.
    (0..5).for_each(|n| say(&rig, &format!("c{n}"), true));
    rig.captions.pump(start);
    rig.captions.over(&mut black(200, 100), 200, 100, start, false);
    let mut shown = |at: Instant| {
        let mut rgb = black(200, 100);
        rig.captions.over(&mut rgb, 200, 100, at, false);
        lit(&rgb) / 3 / (8 * 4)
    };
    assert_eq!(shown(start + Duration::from_millis(500)), 3, "three rows are used and no row is shared");
    // Once the first ones have moved on, the others get their turn.
    shown(start + Duration::from_secs(2));
    assert_eq!(shown(start + Duration::from_millis(2500)), 5);
}

#[test]
fn rows_are_as_far_apart_as_one_line_whatever_the_height_of_a_picture() {
    // 100 pixels high: rows start five pixels down, a full stride (twice the font, 28 pixels)
    // apart. Which rows two comments get is left to chance, so a few runs are looked at.
    let tops: Vec<(usize, usize)> = (0..8)
        .map(|seed| {
            let mut rig = rig(true, false);
            scrolling(&mut rig, 100);
            rig.captions.reseed(seed);
            let start = Instant::now();
            say(&rig, "one", true);
            say(&rig, "two", true);
            rig.captions.pump(start);
            rig.captions.over(&mut black(200, 100), 200, 100, start, false);
            let mut rgb = black(200, 100);
            rig.captions.over(&mut rgb, 200, 100, start + Duration::from_millis(500), false);
            let rows: Vec<usize> = (0..100).filter(|&row| !columns_lit(&rgb, 200, row).is_empty()).collect();
            (rows[0], rows[4])
        })
        .collect();
    assert!(tops.iter().all(|&(a, b)| [a, b].iter().all(|top| [5, 33, 61].contains(top)) && a != b), "{tops:?}");
    assert!(tops.iter().any(|&(a, b)| b - a == 28), "neighbouring rows are one stride apart: {tops:?}");
}

#[test]
fn another_source_does_not_inherit_the_words_of_the_old_one() {
    let mut rig = rig(true, false);
    rig.captions.set_on(true);
    let now = Instant::now();
    say(&rig, "heard from the speakers", false);
    rig.captions.pump(now);
    assert!(rig.captions.showing(now));
    rig.captions.set_source(Source::Mic);
    rig.captions.set_source(Source::Others);
    assert!(!rig.captions.showing(now));
}

#[test]
fn one_source_failing_while_another_listens_is_a_partial_state() {
    assert_eq!(parsed_status("partial:microphone denied"), State::Partial("microphone denied".into()));
}

#[test]
fn a_sample_is_laid_out_in_the_range_and_on_the_side_that_are_set() {
    let rig = rig(true, false);
    let place = |align| {
        let mut rig = self::rig(true, false);
        rig.captions.set_layout(Layout { width_pct: 50, align, ..Layout::default() });
        let rgb = rig.captions.sample(style_of("classic"), "x", black(100, 40), 100, 40);
        columns_lit(&rgb, 100, 40 - 4 - 2)
    };
    drop(rig);
    assert_eq!(place(Align::Left), (0..8).collect::<Vec<_>>());
    assert_eq!(place(Align::Right), (92..100).collect::<Vec<_>>());
}

mod echo;
mod language;
mod speakers;

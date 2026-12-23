//! Two speakers: each on screen in its own look, stacked as chosen, and their comments at
//! random heights.

use super::*;

/// Draws a text as a white band two pixels wide for every character and four high, so that a
/// band on the picture tells whose words it is; and records every drawing with its look.
struct Sized {
    drawn: Shared<Vec<(String, String)>>,
}

impl Painter for Sized {
    fn paint(&self, text: &str, _: usize, _: usize, style: &Style) -> Option<Bitmap> {
        self.drawn.borrow_mut().push((text.to_string(), style.id.to_string()));
        let width = text.chars().count() * 2;
        Some(Bitmap {
            width,
            height: 4,
            rgba: vec![255; width * 4 * 4],
        })
    }
}

/// Captions listening to both speakers, switched on.
struct Duo {
    captions: Captions,
    script: Shared<Script>,
    /// Every drawing: the text and the id of its look.
    drawn: Shared<Vec<(String, String)>>,
}

fn duo(layout: Layout) -> Duo {
    let script = Rc::new(RefCell::new(Script {
        available: true,
        status: "listening".into(),
        ..Script::default()
    }));
    let drawn = Rc::new(RefCell::new(vec![]));
    let mut captions = Captions::new(
        Box::new(Scripted(script.clone())),
        Box::new(Sized {
            drawn: drawn.clone(),
        }),
    );
    captions.set_source(Source::Both);
    captions.set_layout(layout);
    captions.set_on(true);
    Duo {
        captions,
        script,
        drawn,
    }
}

fn arranged(arrange: Arrange) -> Duo {
    duo(Layout {
        arrange,
        ..Layout::default()
    })
}

impl Duo {
    /// `speaker` says `text`, heard at `now`.
    fn says(&mut self, speaker: Speaker, text: &str, done: bool, now: Instant) {
        self.script.borrow_mut().queued.push(Heard {
            text: text.into(),
            done,
            speaker,
        });
        self.captions.pump(now);
    }

    /// The bands on a 100 × 40 picture at `now`, top first: the row each starts at and how wide
    /// it is. At this height a single subtitle starts at row 34 and one above it at row 26.
    fn bands(&mut self, now: Instant) -> Vec<(usize, usize)> {
        let mut rgb = black(100, 40);
        self.captions.over(&mut rgb, 100, 40, now, false);
        let rows: Vec<(usize, usize)> = (0..40)
            .map(|row| (row, columns_lit(&rgb, 100, row).len()))
            .filter(|&(_, n)| n > 0)
            .collect();
        rows.iter()
            .filter(|&&(row, n)| !rows.contains(&(row.wrapping_sub(1), n)))
            .copied()
            .collect()
    }
}

fn after(start: Instant, seconds: f32) -> Instant {
    start + Duration::from_secs_f32(seconds)
}

// "me" is a band 4 pixels wide, "others" one 12 pixels wide.
const ME: &str = "me";
const OTHERS: &str = "others";

#[test]
fn both_are_on_screen_at_once_and_new_words_of_one_do_not_replace_the_other() {
    let mut duo = arranged(Arrange::Order);
    let start = Instant::now();
    duo.says(Speaker::Others, OTHERS, false, start);
    duo.says(Speaker::Me, ME, false, after(start, 1.0));
    assert_eq!(duo.bands(after(start, 1.0)), [(26, 12), (34, 4)]);
    duo.says(Speaker::Me, "me me", false, after(start, 1.5));
    assert_eq!(
        duo.bands(after(start, 1.5)),
        [(26, 12), (34, 10)],
        "the others keep their words"
    );
    assert!(duo.captions.showing(after(start, 1.5)));
}

#[test]
fn in_order_the_one_who_began_first_is_above_and_a_new_sentence_goes_below() {
    let mut duo = arranged(Arrange::Order);
    let start = Instant::now();
    duo.says(Speaker::Others, OTHERS, false, start);
    duo.says(Speaker::Me, ME, false, after(start, 1.0));
    duo.says(Speaker::Others, OTHERS, true, after(start, 1.5));
    assert_eq!(
        duo.bands(after(start, 1.5)),
        [(26, 12), (34, 4)],
        "settling a sentence does not move it"
    );
    duo.says(Speaker::Others, OTHERS, false, after(start, 2.0));
    assert_eq!(
        duo.bands(after(start, 2.0)),
        [(26, 4), (34, 12)],
        "the next sentence of the others began after mine"
    );
}

#[test]
fn a_fixed_arrangement_keeps_its_order_whoever_began_first() {
    [
        (Arrange::OthersAbove, [(26, 12), (34, 4)]),
        (Arrange::MeAbove, [(26, 4), (34, 12)]),
    ]
    .into_iter()
    .for_each(|(arrange, expected)| {
        [Speaker::Me, Speaker::Others]
            .into_iter()
            .for_each(|first| {
                let mut duo = arranged(arrange);
                let start = Instant::now();
                let second = if first == Speaker::Me {
                    Speaker::Others
                } else {
                    Speaker::Me
                };
                let text = |s: Speaker| if s == Speaker::Me { ME } else { OTHERS };
                duo.says(first, text(first), false, start);
                duo.says(second, text(second), false, after(start, 1.0));
                assert_eq!(
                    duo.bands(after(start, 1.0)),
                    expected,
                    "{arrange:?}, {first:?} first"
                );
            });
    });
}

#[test]
fn latest_shows_only_the_one_who_began_last() {
    let mut duo = arranged(Arrange::Latest);
    let start = Instant::now();
    duo.says(Speaker::Me, ME, false, start);
    duo.says(Speaker::Others, OTHERS, false, after(start, 1.0));
    assert_eq!(duo.bands(after(start, 1.0)), [(34, 12)]);
    duo.says(Speaker::Me, ME, false, after(start, 2.0));
    assert_eq!(
        duo.bands(after(start, 2.0)),
        [(34, 12)],
        "more of the sentence I began earlier does not take over"
    );
    duo.says(Speaker::Me, ME, true, after(start, 2.5));
    duo.says(Speaker::Me, "me me", false, after(start, 3.0));
    assert_eq!(
        duo.bands(after(start, 3.0)),
        [(34, 10)],
        "a new sentence of mine replaces theirs"
    );
}

#[test]
fn one_left_alone_sits_where_a_single_subtitle_does() {
    let mut duo = arranged(Arrange::Order);
    let start = Instant::now();
    duo.says(Speaker::Others, OTHERS, false, start);
    duo.says(Speaker::Me, ME, false, after(start, 1.0));
    duo.says(Speaker::Me, "me me", false, after(start, 3.5));
    // The others' words go four seconds after they were heard.
    assert_eq!(duo.bands(after(start, 4.5)), [(34, 10)]);
}

#[test]
fn each_speaker_is_drawn_in_its_own_look_in_both_modes() {
    [Mode::Subtitle, Mode::Scroll].into_iter().for_each(|mode| {
        let mut duo = duo(Layout {
            mode,
            ..Layout::default()
        });
        duo.captions.set_style(Speaker::Me, "news");
        duo.captions.set_style(Speaker::Others, "cinema");
        let start = Instant::now();
        duo.says(Speaker::Me, ME, true, start);
        duo.says(Speaker::Others, OTHERS, true, start);
        duo.captions
            .over(&mut black(200, 100), 200, 100, start, false);
        let mut drawn = duo.drawn.borrow().clone();
        drawn.sort();
        assert_eq!(drawn, looks(&[(ME, "news"), (OTHERS, "cinema")]), "{mode:?}");
    });
}

#[test]
fn listening_to_one_speaker_draws_it_in_its_own_look() {
    let mut duo = arranged(Arrange::Order);
    duo.captions.set_source(Source::Others);
    duo.captions.set_style(Speaker::Me, "news");
    duo.captions.set_style(Speaker::Others, "cinema");
    let start = Instant::now();
    duo.says(Speaker::Others, OTHERS, false, start);
    assert!(duo.captions.showing(start), "what the others say alone is a telop too");
    assert_eq!(duo.bands(start), [(34, 12)]);
    assert_eq!(*duo.drawn.borrow(), looks(&[(OTHERS, "cinema")]));
}

/// Texts with the ids of their looks, as `Duo::drawn` keeps them.
fn looks(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|&(text, look)| (text.to_string(), look.to_string())).collect()
}

#[test]
fn the_comments_of_the_others_alone_are_a_telop_in_their_look() {
    let mut duo = duo(Layout {
        mode: Mode::Scroll,
        ..Layout::default()
    });
    duo.captions.set_source(Source::Others);
    duo.captions.set_style(Speaker::Me, "news");
    duo.captions.set_style(Speaker::Others, "cinema");
    let start = Instant::now();
    duo.says(Speaker::Others, OTHERS, true, start);
    assert!(duo.captions.showing(start));
    duo.captions.over(&mut black(200, 100), 200, 100, start, false);
    assert_eq!(*duo.drawn.borrow(), looks(&[(OTHERS, "cinema")]));
}

/// The lit pixels of the comments on a 200 × 100 picture one second after they set off: a
/// comment of mine is 16 of them, one of the others 48.
fn comment_pixels(duo: &mut Duo, start: Instant) -> usize {
    duo.captions.over(&mut black(200, 100), 200, 100, start, false);
    let mut rgb = black(200, 100);
    duo.captions.over(&mut rgb, 200, 100, after(start, 1.0), false);
    lit(&rgb) / 3
}

#[test]
fn a_change_of_source_keeps_the_comments_of_who_is_still_listened_to_and_only_those() {
    [(Source::Mic, 16), (Source::Others, 48)].into_iter().for_each(|(kept, pixels)| {
        let mut duo = duo(Layout {
            mode: Mode::Scroll,
            ..Layout::default()
        });
        let start = Instant::now();
        duo.says(Speaker::Me, ME, true, start);
        duo.says(Speaker::Others, OTHERS, true, start);
        duo.captions.set_source(kept);
        assert!(duo.captions.showing(start), "{kept:?}");
        assert_eq!(comment_pixels(&mut duo, start), pixels, "{kept:?}");
    });
}

#[test]
fn words_after_the_old_ones_went_begin_anew_and_go_below_in_order() {
    let mut duo = arranged(Arrange::Order);
    let start = Instant::now();
    duo.says(Speaker::Others, OTHERS, false, start);
    duo.says(Speaker::Me, ME, false, after(start, 1.0));
    duo.says(Speaker::Me, ME, false, after(start, 3.5));
    // The others' words went at four seconds; mine, begun at one, are still being said.
    duo.says(Speaker::Others, OTHERS, false, after(start, 5.0));
    assert_eq!(duo.bands(after(start, 5.0)), [(26, 4), (34, 12)]);
}

#[test]
fn the_upper_subtitle_keeps_to_the_range_and_its_side_and_turns_in_the_mirror() {
    let place = |align, mirrored| {
        let mut duo = duo(Layout {
            width_pct: 50,
            align,
            ..Layout::default()
        });
        let start = Instant::now();
        duo.says(Speaker::Others, OTHERS, false, start);
        duo.says(Speaker::Me, ME, false, after(start, 1.0));
        let mut rgb = black(100, 40);
        duo.captions.over(&mut rgb, 100, 40, after(start, 1.0), mirrored);
        (columns_lit(&rgb, 100, 26), columns_lit(&rgb, 100, 34))
    };
    assert_eq!(place(Align::Left, false), ((0..12).collect(), (0..4).collect()));
    assert_eq!(place(Align::Right, false), ((88..100).collect(), (96..100).collect()));
    assert_eq!(place(Align::Left, true), ((88..100).collect(), (96..100).collect()), "the mirror turns both");
}

#[test]
fn a_subtitle_that_would_run_off_the_top_is_left_out() {
    let mut duo = arranged(Arrange::Order);
    let start = Instant::now();
    duo.says(Speaker::Others, OTHERS, false, start);
    duo.says(Speaker::Me, ME, false, after(start, 1.0));
    // Ten rows: the lower one fits from row 6, the one above it would start at row -2 and show
    // only its last two rows.
    let mut rgb = black(100, 10);
    duo.captions.over(&mut rgb, 100, 10, after(start, 1.0), false);
    let rows: Vec<usize> = (0..10).filter(|&row| !columns_lit(&rgb, 100, row).is_empty()).collect();
    assert_eq!(rows, [6, 7, 8, 9], "no half of the upper one at the top");
    assert_eq!(columns_lit(&rgb, 100, 6).len(), 4, "only mine, which began later and sits below");
}

#[test]
fn a_change_of_source_says_whether_someone_is_no_longer_listened_to() {
    let mut duo = duo(Layout::default());
    assert!(!duo.captions.set_source(Source::Both), "no change");
    assert!(duo.captions.set_source(Source::Mic), "the others went");
    assert!(!duo.captions.set_source(Source::Both), "the others came back, nobody went");
    assert!(duo.captions.set_source(Source::Others), "the person went");
}

#[test]
fn the_number_the_recognizer_hands_over_says_who_spoke() {
    assert_eq!(Speaker::from_code(0), Speaker::Me);
    assert_eq!(Speaker::from_code(1), Speaker::Others);
    assert_eq!(Speaker::from_code(7), Speaker::Me, "a number nobody knows is the microphone");
}

#[test]
fn a_change_of_source_keeps_the_words_of_who_is_still_listened_to() {
    let mut duo = arranged(Arrange::Order);
    let start = Instant::now();
    duo.says(Speaker::Others, OTHERS, true, start);
    duo.says(Speaker::Me, ME, false, start);
    duo.captions.set_source(Source::Mic);
    assert_eq!(duo.bands(start), [(34, 4)], "my words stay, theirs go");
    duo.captions.set_source(Source::Others);
    assert!(
        !duo.captions.showing(start),
        "and mine go when only the others are listened to"
    );
    duo.captions.set_layout(Layout {
        mode: Mode::Scroll,
        ..Layout::default()
    });
    assert!(
        !duo.captions.showing(start),
        "their settled sentence went with them"
    );
}

#[test]
fn comments_come_in_at_random_heights_a_row_apart() {
    // 100 pixels high: rows start five pixels down, 28 apart, and there are three.
    let tops: Vec<usize> = (0..24)
        .filter_map(|seed| {
            let mut duo = duo(Layout {
                mode: Mode::Scroll,
                ..Layout::default()
            });
            duo.captions.reseed(seed);
            let start = Instant::now();
            duo.says(
                if seed % 2 == 0 {
                    Speaker::Me
                } else {
                    Speaker::Others
                },
                "x",
                true,
                start,
            );
            duo.captions
                .over(&mut black(200, 100), 200, 100, start, false);
            let mut rgb = black(200, 100);
            duo.captions
                .over(&mut rgb, 200, 100, after(start, 0.5), false);
            (0..100).find(|&row| !columns_lit(&rgb, 200, row).is_empty())
        })
        .collect();
    assert_eq!(tops.len(), 24, "every comment came on");
    assert!(tops.iter().all(|top| [5, 33, 61].contains(top)), "{tops:?}");
    assert!(
        [5, 33, 61].iter().all(|row| tops.contains(row)),
        "every row is used by some comment: {tops:?}"
    );
}

#[test]
fn who_began_first_is_told_by_the_piece_the_words_began_with() {
    assert_eq!(
        Arrange::Order.stacked(&[(Speaker::Me, 2), (Speaker::Others, 1)]),
        [Speaker::Others, Speaker::Me]
    );
    assert_eq!(
        Arrange::Latest.stacked(&[(Speaker::Others, 1), (Speaker::Me, 2)]),
        [Speaker::Me]
    );
    assert_eq!(
        Arrange::OthersAbove.stacked(&[(Speaker::Me, 1)]),
        [Speaker::Me],
        "one alone is one alone"
    );
}

#[test]
fn of_words_handed_over_at_once_the_ones_heard_first_began_first() {
    // One poll brings the words of the others and then the person's, at one moment.
    [
        (Arrange::Order, vec![(26, 12), (34, 4)]),
        (Arrange::Latest, vec![(34, 4)]),
    ]
    .into_iter()
    .for_each(|(arrange, bands)| {
        let mut duo = arranged(arrange);
        let start = Instant::now();
        duo.script.borrow_mut().queued.extend([
            Heard {
                text: OTHERS.into(),
                done: false,
                speaker: Speaker::Others,
            },
            Heard {
                text: ME.into(),
                done: false,
                speaker: Speaker::Me,
            },
        ]);
        duo.captions.pump(start);
        assert_eq!(duo.bands(start), bands, "{arrange:?}");
    });
}

#[test]
fn the_arrangements_are_kept_in_the_settings_by_these_names() -> Result<(), serde_json::Error> {
    let names: Vec<String> = Arrange::ALL
        .iter()
        .map(serde_json::to_string)
        .collect::<Result<_, _>>()?;
    assert_eq!(
        names,
        [
            "\"order\"",
            "\"others_above\"",
            "\"me_above\"",
            "\"latest\""
        ]
    );
    Ok(())
}

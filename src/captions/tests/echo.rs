//! The echo: the microphone takes up what the others say from the sound this Mac plays, and the
//! recognizer writes it down again as the person's own words. Judged by the text and the time only.

use super::*;
use crate::captions::echo::{KEPT, Settled, copied_from, copies, same_time};
use std::time::Duration;

const OTHERS: &str =
    "来週の打ち合わせは火曜日の午後3時からです。資料は金曜日までに共有してください。";
/// The same sentence as the microphone wrote it down: other spacing, punctuation and a word wrong.
const LEAK: &str = "来週の合わせは火曜日の午後 3時からです。資料は金曜日までに共有してください";

fn duet(layout: Layout) -> Rig {
    let mut rig = rig(true, false);
    rig.captions.set_source(Source::Both);
    rig.captions.set_layout(layout);
    rig.captions.set_on(true);
    rig
}

/// Who has words on screen at `now`, top first.
fn speakers_on(captions: &Captions, now: Instant) -> Vec<Speaker> {
    captions
        .telop
        .stacked(now, captions.layout.arrange)
        .into_iter()
        .map(|(speaker, _)| speaker)
        .collect()
}

#[test]
fn a_sentence_leaked_with_other_spacing_and_punctuation_is_a_copy() {
    assert!(copies(LEAK, OTHERS));
}

#[test]
fn a_leaked_start_with_a_word_added_is_a_copy() {
    assert!(copies("来週の打ち合わせはうん。", OTHERS));
}

#[test]
fn a_leaked_tail_with_one_word_misheard_is_a_copy() {
    assert!(copies(
        "料金曜日までに共有してください",
        "資料は金曜日までに共有してください"
    ));
}

#[test]
fn katakana_and_hiragana_of_the_same_word_are_the_same() {
    assert!(copies("ありがとうございます", "アリガトウゴザイマス"));
}

#[test]
fn a_backchannel_is_never_a_copy_however_much_of_it_the_others_said() {
    assert!(!copies(
        "うん",
        "うん、いいですね。来週の打ち合わせは火曜日でいいですか"
    ));
    assert!(!copies(
        "ええ、そうですね",
        "ええ、そうですね、では火曜日にしましょう"
    ));
}

#[test]
fn a_short_partial_of_a_leak_is_a_copy() {
    assert!(copies("料金曜日ま", OTHERS));
    assert!(copies("料金曜日まで", OTHERS));
}

#[test]
fn a_copy_spanning_two_of_the_others_sentences_is_found() -> Result<(), Box<dyn std::error::Error>>
{
    let now = Instant::now();
    let mut settled = Settled::default();
    settled.settle("来週の打ち合わせは火曜日の午後3時からです。", now);
    settled.settle("資料は金曜日までに共有してください。", now);
    assert!(!copies(LEAK, "来週の打ち合わせは火曜日の午後3時からです。"));
    assert!(!copies(LEAK, "資料は金曜日までに共有してください。"));
    assert!(copied_from(LEAK, now, &settled, None));
    Ok(())
}

#[test]
fn double_talk_is_kept_against_two_of_the_others_sentences()
-> Result<(), Box<dyn std::error::Error>> {
    let now = Instant::now();
    let mut settled = Settled::default();
    settled.settle("来週の打ち合わせは火曜日の午後3時からです。", now);
    settled.settle("資料は金曜日までに共有してください。", now);
    assert!(!copied_from("飯はカレーにしようと", now, &settled, None));
    assert!(!copied_from(
        "ういいね。いいね。いえーイエイ",
        now,
        &settled,
        None
    ));
    Ok(())
}

#[test]
fn a_backchannel_is_never_a_copy_even_when_it_is_a_whole_word_of_the_others() {
    assert!(!copies(
        "いいですね",
        "来週の打ち合わせはいいですね、火曜日で"
    ));
    assert!(!copies(
        "ええそうですね",
        "ええ、そうですね、では火曜日にしましょう"
    ));
}

#[test]
fn words_about_something_else_are_not_copies() {
    assert!(!copies("飯はカレーにしようと", OTHERS));
    assert!(!copies("ういいね。いいね。いえーイエイ", OTHERS));
    assert!(!copies(
        "明日は雨が降りそうですね",
        "来週の打ち合わせは火曜日でいいですか"
    ));
}

#[test]
fn words_are_about_the_same_time_within_eight_seconds_only() {
    let now = Instant::now();
    assert!(same_time(now, now + Duration::from_secs(8)));
    assert!(same_time(now + Duration::from_secs(8), now));
    assert!(!same_time(now, now + Duration::from_secs(9)));
}

#[test]
fn only_the_last_settled_sentences_are_kept_to_be_copied_from() {
    let now = Instant::now();
    let mut settled = Settled::default();
    (0..KEPT + 3).for_each(|n| settled.settle(&format!("文{n}"), now));
    assert_eq!(settled.about(now).count(), KEPT);
    assert_eq!(settled.about(now).next(), Some("文3"));
}

#[test]
fn the_person_is_not_shown_saying_what_the_others_just_said() {
    let mut rig = duet(Layout::default());
    let now = Instant::now();
    say_as(&rig, Speaker::Others, OTHERS, true);
    rig.captions.pump(now);
    say(&rig, LEAK, false);
    rig.captions.pump(now + Duration::from_secs(1));
    assert_eq!(
        speakers_on(&rig.captions, now + Duration::from_secs(1)),
        [Speaker::Others]
    );
}

#[test]
fn a_leak_that_came_first_goes_once_the_others_say_it() {
    let mut rig = duet(Layout::default());
    let now = Instant::now();
    say(&rig, LEAK, false);
    rig.captions.pump(now);
    assert_eq!(speakers_on(&rig.captions, now), [Speaker::Me]);
    say_as(&rig, Speaker::Others, OTHERS, true);
    rig.captions.pump(now + Duration::from_secs(1));
    assert_eq!(
        speakers_on(&rig.captions, now + Duration::from_secs(1)),
        [Speaker::Others]
    );
}

#[test]
fn growing_volatile_text_is_judged_at_every_step() {
    let mut rig = duet(Layout::default());
    let now = Instant::now();
    say_as(&rig, Speaker::Others, "来週の打ち合わせは", false);
    say(&rig, "来週の合わせは火曜日の午後", false);
    rig.captions.pump(now);
    assert!(
        speakers_on(&rig.captions, now).contains(&Speaker::Me),
        "a few words are not yet a copy"
    );
    rig.script.borrow_mut().queued.clear();
    say_as(
        &rig,
        Speaker::Others,
        "来週の打ち合わせは火曜日の午後3時からです",
        false,
    );
    say(&rig, "来週の合わせは火曜日の午後3時からです", false);
    rig.captions.pump(now + Duration::from_millis(500));
    assert_eq!(
        speakers_on(&rig.captions, now + Duration::from_millis(500)),
        [Speaker::Others]
    );
}

#[test]
fn under_latest_only_the_others_stay_when_the_leak_comes_last() {
    let mut rig = duet(Layout {
        arrange: Arrange::Latest,
        ..Layout::default()
    });
    let now = Instant::now();
    say_as(&rig, Speaker::Others, OTHERS, true);
    rig.captions.pump(now);
    say(&rig, LEAK, false);
    rig.captions.pump(now + Duration::from_secs(1));
    assert_eq!(
        speakers_on(&rig.captions, now + Duration::from_secs(1)),
        [Speaker::Others]
    );
}

#[test]
fn under_latest_only_the_others_stay_when_the_leak_comes_first() {
    let mut rig = duet(Layout {
        arrange: Arrange::Latest,
        ..Layout::default()
    });
    let now = Instant::now();
    say(&rig, LEAK, false);
    rig.captions.pump(now);
    say_as(&rig, Speaker::Others, OTHERS, true);
    rig.captions.pump(now + Duration::from_secs(1));
    assert_eq!(
        speakers_on(&rig.captions, now + Duration::from_secs(1)),
        [Speaker::Others]
    );
}

#[test]
fn a_repeat_said_long_after_the_others_is_kept() {
    let mut rig = duet(Layout::default());
    let now = Instant::now();
    say_as(&rig, Speaker::Others, OTHERS, true);
    rig.captions.pump(now);
    say(&rig, LEAK, false);
    let later = now + Duration::from_secs(30);
    rig.captions.pump(later);
    assert!(speakers_on(&rig.captions, later).contains(&Speaker::Me));
}

#[test]
fn a_backchannel_inside_the_others_words_is_kept() {
    let mut rig = duet(Layout::default());
    let now = Instant::now();
    say_as(
        &rig,
        Speaker::Others,
        "うん、いいですね。来週の打ち合わせは火曜日でいいですか",
        true,
    );
    rig.captions.pump(now);
    say(&rig, "うん", true);
    rig.captions.pump(now + Duration::from_secs(1));
    assert!(speakers_on(&rig.captions, now + Duration::from_secs(1)).contains(&Speaker::Me));
}

#[test]
fn double_talk_at_the_same_time_is_kept() {
    let mut rig = duet(Layout::default());
    let now = Instant::now();
    say_as(
        &rig,
        Speaker::Others,
        "来週の合わせは火曜日の資料は金曜日までに共有してください。",
        true,
    );
    rig.captions.pump(now);
    say(&rig, "飯はカレーにしようと", false);
    rig.captions.pump(now + Duration::from_secs(1));
    assert_eq!(
        speakers_on(&rig.captions, now + Duration::from_secs(1)),
        [Speaker::Others, Speaker::Me]
    );
    say(&rig, "ういいね。いいね。いえーイエイ", false);
    rig.captions.pump(now + Duration::from_secs(2));
    assert!(speakers_on(&rig.captions, now + Duration::from_secs(2)).contains(&Speaker::Me));
}

#[test]
fn the_others_are_forgotten_when_they_are_no_longer_listened_to() {
    let mut rig = duet(Layout::default());
    let now = Instant::now();
    say_as(&rig, Speaker::Others, OTHERS, true);
    rig.captions.pump(now);
    rig.captions.set_source(Source::Mic);
    rig.captions.set_source(Source::Both);
    say(&rig, LEAK, false);
    rig.captions.pump(now + Duration::from_secs(1));
    assert!(speakers_on(&rig.captions, now + Duration::from_secs(1)).contains(&Speaker::Me));
}

#[test]
fn a_leaked_comment_is_taken_back_when_the_others_say_it() {
    let mut rig = duet(Layout {
        mode: Mode::Scroll,
        ..Layout::default()
    });
    let now = Instant::now();
    say(&rig, LEAK, true);
    rig.captions.pump(now);
    assert_eq!(
        rig.captions
            .telop
            .comments
            .iter()
            .map(|c| c.speaker)
            .collect::<Vec<_>>(),
        [Speaker::Me]
    );
    say_as(&rig, Speaker::Others, OTHERS, true);
    rig.captions.pump(now + Duration::from_secs(1));
    assert_eq!(
        rig.captions
            .telop
            .comments
            .iter()
            .map(|c| c.speaker)
            .collect::<Vec<_>>(),
        [Speaker::Others]
    );
}

#[test]
fn a_leak_that_settles_after_the_others_adds_no_comment() {
    let mut rig = duet(Layout {
        mode: Mode::Scroll,
        ..Layout::default()
    });
    let now = Instant::now();
    say_as(&rig, Speaker::Others, OTHERS, true);
    rig.captions.pump(now);
    say(&rig, LEAK, true);
    rig.captions.pump(now + Duration::from_secs(1));
    assert_eq!(
        rig.captions
            .telop
            .comments
            .iter()
            .map(|c| c.speaker)
            .collect::<Vec<_>>(),
        [Speaker::Others]
    );
}

/// The words of the comments that would be drawn.
fn comments_on(captions: &Captions) -> Vec<&str> {
    let telop = &captions.telop;
    telop
        .comments
        .iter()
        .filter(|c| !telop.hidden(c))
        .map(|c| c.text.as_str())
        .collect()
}

#[test]
fn a_stale_partial_of_the_others_takes_nothing_back_when_they_settle() {
    let mut rig = duet(Layout::default());
    let now = Instant::now();
    say(&rig, "次の角を左に曲がって", true);
    rig.captions.pump(now);
    say_as(&rig, Speaker::Others, "次の角を左に曲がって", false);
    rig.captions.pump(now);
    say_as(&rig, Speaker::Others, "やっぱり真っすぐ進みます", true);
    rig.captions.pump(now + Duration::from_secs(1));
    assert!(comments_on(&rig.captions).contains(&"次の角を左に曲がって"));
}

#[test]
fn a_comment_hidden_by_a_partial_of_the_others_comes_back_when_it_is_corrected() {
    let mut rig = duet(Layout::default());
    let now = Instant::now();
    say_as(&rig, Speaker::Others, "次の角を左に曲がって", false);
    rig.captions.pump(now);
    say(&rig, "次の角を左に曲がって", true);
    rig.captions.pump(now);
    assert!(comments_on(&rig.captions).is_empty());
    say_as(&rig, Speaker::Others, "やっぱり真っすぐ進みます", true);
    rig.captions.pump(now + Duration::from_secs(1));
    assert!(comments_on(&rig.captions).contains(&"次の角を左に曲がって"));
}

#[test]
fn a_comment_that_starts_to_cross_later_keeps_the_time_it_was_heard() {
    let mut rig = duet(Layout::default());
    let now = Instant::now();
    say(&rig, OTHERS, true);
    rig.captions.pump(now);
    // As drawing does when the comment gets its row.
    rig.captions.telop.comments[0].born = now + Duration::from_secs(4);
    say_as(&rig, Speaker::Others, OTHERS, true);
    rig.captions.pump(now + Duration::from_secs(9));
    assert_eq!(comments_on(&rig.captions), [OTHERS, OTHERS]);
}

#[test]
fn several_backchannels_in_a_row_are_never_a_copy() {
    let said = "そう、そうですね、ですね";
    assert!(!copies(said, said));
}

#[test]
fn a_hidden_comment_takes_no_row() {
    let mut rig = duet(Layout {
        mode: Mode::Scroll,
        ..Layout::default()
    });
    let now = Instant::now();
    say_as(&rig, Speaker::Others, "次の角を左に曲がって", false);
    say(&rig, "次の角を左に曲がって", true);
    rig.captions.pump(now);
    rig.captions
        .over(&mut black(200, 100), 200, 100, now, false);
    assert!(rig.captions.telop.comments.iter().all(|c| c.lane.is_none()));
}

/// The telop in scroll mode, with the person and the others listened to.
fn scrolling() -> Rig {
    duet(Layout {
        mode: Mode::Scroll,
        ..Layout::default()
    })
}

/// The comment of `text` as it is kept now.
fn kept_comment<'a>(captions: &'a Captions, text: &str) -> Result<&'a Comment, Box<dyn std::error::Error>> {
    captions
        .telop
        .comments
        .iter()
        .find(|c| c.text == text)
        .ok_or_else(|| format!("no comment for {text:?}").into())
}

/// One frame of the picture, drawn at `now`.
fn frame(captions: &mut Captions, now: Instant) {
    captions.over(&mut black(200, 100), 200, 100, now, false);
}

const TURN: &str = "次の角を左に曲がって";
const STRAIGHT: &str = "やっぱり真っすぐ進みます";

#[test]
fn a_comment_hidden_by_a_partial_is_restored_by_a_late_correction_after_frames()
-> Result<(), Box<dyn std::error::Error>> {
    let mut rig = scrolling();
    let now = Instant::now();
    say_as(&rig, Speaker::Others, TURN, false);
    say(&rig, TURN, true);
    rig.captions.pump(now);
    [1, 4, 8, 11].into_iter().for_each(|s| {
        let at = now + Duration::from_secs(s);
        rig.captions.pump(at);
        frame(&mut rig.captions, at);
    });
    assert!(comments_on(&rig.captions).is_empty());
    let later = now + Duration::from_secs(13);
    say_as(&rig, Speaker::Others, STRAIGHT, true);
    rig.captions.pump(later);
    frame(&mut rig.captions, later);
    assert!(kept_comment(&rig.captions, TURN)?.lane.is_some());
    assert!(comments_on(&rig.captions).contains(&TURN));
    Ok(())
}

#[test]
fn a_comment_hidden_by_a_partial_is_restored_when_no_frame_is_drawn_meanwhile()
-> Result<(), Box<dyn std::error::Error>> {
    let mut rig = scrolling();
    let now = Instant::now();
    say_as(&rig, Speaker::Others, TURN, false);
    say(&rig, TURN, true);
    rig.captions.pump(now);
    // Every comment is hidden, so nothing is drawn: only the pumps run while the partial stays.
    [4, 8, 11].into_iter().for_each(|s| {
        rig.captions.pump(now + Duration::from_secs(s));
    });
    assert!(!rig.captions.showing(now + Duration::from_secs(11)));
    let later = now + Duration::from_secs(13);
    say_as(&rig, Speaker::Others, STRAIGHT, true);
    rig.captions.pump(later);
    frame(&mut rig.captions, later);
    assert!(comments_on(&rig.captions).contains(&TURN));
    Ok(())
}

#[test]
fn a_visible_comment_hidden_by_a_late_partial_gives_up_its_row_and_starts_over_when_restored()
-> Result<(), Box<dyn std::error::Error>> {
    let mut rig = scrolling();
    let now = Instant::now();
    say(&rig, TURN, true);
    rig.captions.pump(now);
    frame(&mut rig.captions, now);
    assert!(kept_comment(&rig.captions, TURN)?.lane.is_some());
    let partial = now + Duration::from_secs(3);
    say_as(&rig, Speaker::Others, TURN, false);
    rig.captions.pump(partial);
    frame(&mut rig.captions, partial);
    assert!(kept_comment(&rig.captions, TURN)?.lane.is_none());
    assert!(comments_on(&rig.captions).is_empty());
    let back = now + Duration::from_secs(5);
    say_as(&rig, Speaker::Others, STRAIGHT, true);
    rig.captions.pump(back);
    frame(&mut rig.captions, back);
    let restored = kept_comment(&rig.captions, TURN)?;
    assert!(restored.lane.is_some());
    assert_eq!(restored.born, back, "it starts over at the right edge");
    assert_eq!(restored.heard, now, "the time its words were heard does not move");
    assert!(comments_on(&rig.captions).contains(&TURN));
    Ok(())
}

#[test]
fn a_hidden_comment_comes_back_when_the_correction_is_within_the_bound()
-> Result<(), Box<dyn std::error::Error>> {
    let mut rig = scrolling();
    let now = Instant::now();
    say_as(&rig, Speaker::Others, TURN, false);
    say(&rig, TURN, true);
    rig.captions.pump(now);
    rig.captions.pump(now + Duration::from_secs(10));
    let later = now + Duration::from_secs(20);
    say_as(&rig, Speaker::Others, STRAIGHT, true);
    rig.captions.pump(later);
    frame(&mut rig.captions, later);
    assert!(comments_on(&rig.captions).contains(&TURN));
    Ok(())
}

#[test]
fn a_hidden_comment_is_dropped_past_the_bound_so_a_late_correction_cannot_bring_it_back()
-> Result<(), Box<dyn std::error::Error>> {
    let mut rig = scrolling();
    let now = Instant::now();
    say_as(&rig, Speaker::Others, TURN, false);
    say(&rig, TURN, true);
    rig.captions.pump(now);
    let stale = now + Duration::from_secs(60);
    rig.captions.pump(stale);
    assert!(rig.captions.telop.comments.iter().all(|c| c.text != TURN));
    let later = now + Duration::from_secs(61);
    say_as(&rig, Speaker::Others, STRAIGHT, true);
    rig.captions.pump(later);
    frame(&mut rig.captions, later);
    assert!(!comments_on(&rig.captions).contains(&TURN));
    Ok(())
}

#[test]
fn a_hidden_comment_stays_gone_when_the_others_settle_the_same_words_late() {
    let mut rig = scrolling();
    let now = Instant::now();
    say_as(&rig, Speaker::Others, TURN, false);
    say(&rig, TURN, true);
    rig.captions.pump(now);
    // The same words again, long after the window, first still partial and then settled.
    let late = now + Duration::from_secs(20);
    say_as(&rig, Speaker::Others, TURN, false);
    rig.captions.pump(late);
    assert_eq!(comments_on(&rig.captions), Vec::<&str>::new());
    say_as(&rig, Speaker::Others, TURN, true);
    rig.captions.pump(late + Duration::from_secs(1));
    assert_eq!(comments_on(&rig.captions), [TURN], "only the others' comment");
    assert!(
        rig.captions
            .telop
            .comments
            .iter()
            .all(|c| c.speaker == Speaker::Others)
    );
}

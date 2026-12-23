//! The telop of two speakers in the app: whose look the Telop tab chooses, the switch between
//! the person and the others, how their subtitles are stacked, and what the side panel says.
//! Listening to one of them, only that one's look is there to choose.

use super::App;
use crate::captions::styles::{STYLES, style_of};
use crate::captions::{Arrange, Layout, Mode, Source, Speaker};
use eframe::egui;

/// What an arrangement is called on the tab, and what it does.
fn arrange_label(arrange: Arrange) -> (&'static str, &'static str) {
    match arrange {
        Arrange::Order => (
            "Speaking order",
            "Who began speaking first is on top, who began later below",
        ),
        Arrange::OthersAbove => (
            "Other people on top",
            "Other people always on top, you always below",
        ),
        Arrange::MeAbove => ("Me on top", "You always on top, other people always below"),
        Arrange::Latest => (
            "Latest only",
            "Only the one who began speaking last; the other's words go",
        ),
    }
}

impl App {
    /// The speakers the telop shows: who is listened to.
    fn telop_speakers(&self) -> &'static [Speaker] {
        self.settings.captions_source.speakers()
    }

    /// Whose look the Telop tab chooses: the only one listened to, or the one picked with the
    /// switch while both are.
    pub(super) fn telop_speaker(&self) -> Speaker {
        let speakers = self.telop_speakers();
        speakers
            .iter()
            .copied()
            .find(|&s| s == self.telop_for)
            .or_else(|| speakers.first().copied())
            .unwrap_or_default()
    }

    /// The look `speaker` is shown in, or `None` while the telop is off.
    fn telop_look_of(&self, speaker: Speaker) -> Option<usize> {
        let id = style_of(self.settings.telop_style(speaker)).id;
        self.settings
            .captions
            .then(|| STYLES.iter().position(|s| s.id == id))
            .flatten()
    }

    /// The look in use for the speaker the tab chooses for, or `None` while the telop is off.
    pub(super) fn telop_look(&self) -> Option<usize> {
        self.telop_look_of(self.telop_speaker())
    }

    /// How the telop is laid out, as the settings say.
    pub(super) fn caption_layout(&self) -> Layout {
        Layout {
            mode: self.settings.captions_mode,
            width_pct: self.settings.captions_width,
            align: self.settings.captions_align,
            arrange: self.settings.captions_arrange,
        }
    }

    /// What the side panel says about the telop: the look, or the look of each speaker (the
    /// person's first, as on the switch) when they wear different ones.
    pub(super) fn telop_name(&self) -> String {
        let names: Vec<&str> = self
            .telop_speakers()
            .iter()
            .filter_map(|&s| self.telop_look_of(s))
            .map(|at| STYLES[at].name)
            .collect();
        match names.as_slice() {
            [] => "None".to_string(),
            [me, others] if me != others => format!("{me} · {others}"),
            [name, ..] => name.to_string(),
        }
    }

    /// The looks on the picture that can be kept as favorites, each with what its heart says:
    /// one heart for one look, one for each speaker when they wear different looks.
    pub(super) fn telop_hearts(&self) -> Vec<(&'static str, &'static str)> {
        let looks: Vec<&'static str> = self
            .telop_speakers()
            .iter()
            .filter_map(|&s| self.telop_look_of(s))
            .map(|at| STYLES[at].id)
            .collect();
        match looks.as_slice() {
            [] => vec![],
            [me, others] if me != others => vec![
                (*me, "Favorite my telop"),
                (*others, "Favorite other people's telop"),
            ],
            [id, ..] => vec![(*id, "Favorite telop")],
        }
    }

    /// What the tab asks for, by who is listened to. While other people only borrow the
    /// person's look, a click on a card gives them that look rather than taking the telop off,
    /// so only Off is said to stop it.
    pub(super) fn telop_hint(&self) -> String {
        let pick = match self.settings.captions_source {
            Source::Mic => "Pick a look to show what you say as a telop on the picture",
            Source::Others => "Pick a look to show what other people say as a telop on the picture",
            Source::Both => {
                "Pick a look for what you say and one for what other people say: Whose look says which a card sets"
            }
        };
        let stop = if self.telop_borrowed() {
            "pick Off to stop"
        } else {
            "click it again, or pick Off, to stop"
        };
        format!("{pick} · {stop}")
    }

    /// The switch between the person and the others, while both are listened to.
    pub(super) fn telop_speaker_switch(&mut self, ui: &mut egui::Ui) {
        if self.telop_speakers().len() < 2 {
            return;
        }
        let chosen = self.telop_speaker();
        ui.horizontal(|ui| {
            ui.label("Whose look");
            [(Speaker::Me, "Me"), (Speaker::Others, "Other people")]
                .into_iter()
                .for_each(|(speaker, label)| {
                    if ui.selectable_label(chosen == speaker, label).clicked() {
                        self.telop_for = speaker;
                    }
                });
        });
    }

    /// Other people are chosen for and still wear the person's look, so a card gives them a
    /// look of their own, even the one they are seen in, rather than taking the telop off.
    pub(super) fn telop_borrowed(&self) -> bool {
        self.telop_speakers().len() > 1
            && self.telop_speaker() == Speaker::Others
            && self.settings.captions_style_others.is_empty()
    }

    /// How the subtitles of the two speakers are stacked, for the subtitle of both.
    pub(super) fn telop_arrange(&mut self, ui: &mut egui::Ui) {
        if self.telop_speakers().len() < 2 || self.settings.captions_mode != Mode::Subtitle {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Stack");
            Arrange::ALL.into_iter().for_each(|arrange| {
                let (label, detail) = arrange_label(arrange);
                if ui
                    .selectable_label(self.settings.captions_arrange == arrange, label)
                    .on_hover_text(detail)
                    .clicked()
                {
                    self.settings.captions_arrange = arrange;
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::captions::styles::STYLES;
    use crate::captions::{Arrange, Heard, Mode, Source, Speaker};
    use egui_kittest::kittest::Queryable;

    fn test_app() -> crate::app::App {
        crate::app::test_window(|_, _| {}).into_state()
    }

    fn both() -> crate::app::App {
        let mut app = test_app();
        app.settings.captions_source = Source::Both;
        app
    }

    #[test]
    fn listening_to_one_speaker_chooses_the_look_of_that_one_only() {
        let mut app = test_app();
        app.settings.captions_source = Source::Others;
        app.telop_for = Speaker::Me;
        assert_eq!(
            app.telop_speaker(),
            Speaker::Others,
            "the switch is not there, whatever it was left at"
        );
        app.choose_telop(Some(2));
        assert_eq!(app.settings.captions_style_others, STYLES[2].id);
        assert_eq!(app.settings.captions_style, "", "my look is untouched");
        app.settings.captions_source = Source::Mic;
        app.choose_telop(Some(4));
        assert_eq!(
            (
                app.settings.captions_style.as_str(),
                app.settings.captions_style_others.as_str()
            ),
            (STYLES[4].id, STYLES[2].id)
        );
    }

    #[test]
    fn with_both_the_switch_says_whose_look_a_card_chooses() {
        let mut app = both();
        app.choose_telop(Some(3));
        assert_eq!(
            app.telop_look_of(Speaker::Others),
            Some(3),
            "the others wear my look until they get their own"
        );
        app.telop_for = Speaker::Others;
        app.choose_telop(Some(5));
        assert_eq!(
            (
                app.telop_look_of(Speaker::Me),
                app.telop_look_of(Speaker::Others)
            ),
            (Some(3), Some(5))
        );
        assert_eq!(
            app.telop_look(),
            Some(5),
            "the cards show the look of the one chosen for"
        );
        app.choose_telop(None);
        assert_eq!(
            (
                app.telop_look_of(Speaker::Me),
                app.telop_look_of(Speaker::Others)
            ),
            (None, None),
            "Off is off for both"
        );
    }

    #[test]
    fn the_side_panel_names_each_look_only_when_they_differ() {
        let mut app = both();
        assert_eq!(app.telop_name(), "None");
        app.choose_telop(Some(0));
        assert_eq!(app.telop_name(), STYLES[0].name);
        assert_eq!(app.telop_hearts(), [(STYLES[0].id, "Favorite telop")]);
        app.telop_for = Speaker::Others;
        app.choose_telop(Some(1));
        assert_eq!(
            app.telop_name(),
            format!("{} · {}", STYLES[0].name, STYLES[1].name)
        );
        assert_eq!(
            app.telop_hearts(),
            [
                (STYLES[0].id, "Favorite my telop"),
                (STYLES[1].id, "Favorite other people's telop")
            ]
        );
        app.settings.captions_source = Source::Others;
        assert_eq!(
            app.telop_name(),
            STYLES[1].name,
            "one listened to: one name"
        );
    }

    #[test]
    fn the_tab_asks_for_the_look_of_who_is_listened_to() {
        let mut app = test_app();
        let hints: Vec<String> = [Source::Mic, Source::Others, Source::Both]
            .into_iter()
            .map(|source| {
                app.settings.captions_source = source;
                app.telop_hint()
            })
            .collect();
        assert!(
            hints[0].contains("what you say")
                && hints[1].contains("what other people say")
                && hints[2].contains("Whose look"),
            "{hints:?}"
        );
    }

    #[test]
    fn while_other_people_borrow_the_look_only_off_is_said_to_stop_the_telop() {
        let mut app = both();
        app.use_telop(Some(3));
        assert!(
            app.telop_hint()
                .ends_with("click it again, or pick Off, to stop"),
            "choosing for me"
        );
        app.telop_for = Speaker::Others;
        assert!(
            app.telop_hint().ends_with(" · pick Off to stop"),
            "a click would give them my look"
        );
        app.use_telop(Some(3));
        assert!(
            app.telop_hint()
                .ends_with("click it again, or pick Off, to stop"),
            "the look is theirs now"
        );
    }

    #[test]
    fn a_card_dresses_other_people_in_the_look_they_borrow_and_only_then_takes_it_off() {
        let mut app = both();
        app.use_telop(Some(3));
        app.telop_for = Speaker::Others;
        assert_eq!(app.telop_look(), Some(3), "they are seen in my look");
        app.use_telop(Some(3));
        assert!(app.settings.captions, "the telop stays on");
        assert_eq!(
            app.settings.captions_style_others, STYLES[3].id,
            "the look is theirs now"
        );
        app.use_telop(Some(1));
        assert_eq!(
            app.telop_look_of(Speaker::Me),
            Some(3),
            "and no longer follows mine"
        );
        app.use_telop(Some(1));
        assert!(
            !app.settings.captions,
            "a look of their own, clicked again, takes the telop off"
        );
    }

    #[test]
    fn listening_to_other_people_only_the_look_in_use_clicked_again_takes_the_telop_off() {
        let mut app = test_app();
        app.settings.captions_source = Source::Others;
        app.use_telop(Some(2));
        assert_eq!(app.settings.captions_style_others, STYLES[2].id);
        app.settings.captions_style_others.clear();
        app.settings.captions_style = STYLES[2].id.into();
        app.use_telop(Some(2));
        assert!(
            !app.settings.captions,
            "the borrowing is not seen with one source, so nothing is pinned"
        );
    }

    #[test]
    fn resetting_chooses_for_the_person_again() {
        let mut app = both();
        app.telop_for = Speaker::Others;
        app.reset(&eframe::egui::Context::default());
        app.settings.captions_source = Source::Both;
        assert_eq!(app.telop_speaker(), Speaker::Me);
    }

    /// A window of the Telop tab over recognition that is there, listening to `source`.
    fn telop_window(source: Source, mode: Mode) -> egui_kittest::Harness<'static, crate::app::App> {
        let mut window = crate::app::test_window(|ui, app| app.telop_tab(ui));
        let (captions, _) = crate::captions::tests::scripted(true);
        window.state_mut().captions = captions;
        window.state_mut().settings.captions_source = source;
        window.state_mut().settings.captions_mode = mode;
        window.step();
        window
    }

    #[test]
    fn the_switch_and_the_stacking_are_there_only_for_both() {
        [
            (Source::Mic, Mode::Subtitle, false, false),
            (Source::Others, Mode::Subtitle, false, false),
            (Source::Both, Mode::Scroll, true, false),
            (Source::Both, Mode::Subtitle, true, true),
        ]
        .into_iter()
        .for_each(|(source, mode, switch, stack)| {
            let window = telop_window(source, mode);
            assert_eq!(
                window.query_by_label("Whose look").is_some(),
                switch,
                "{source:?} {mode:?}"
            );
            assert_eq!(
                window.query_by_label("Stack").is_some(),
                stack,
                "{source:?} {mode:?}"
            );
        });
    }

    #[test]
    fn a_click_on_the_switch_and_then_on_a_card_dresses_the_others()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut window = telop_window(Source::Both, Mode::Subtitle);
        window.get_by_label("Other people").click();
        window.step();
        (0..2 + STYLES.len()).for_each(|_| window.step());
        window
            .get_all_by_label(STYLES[2].name)
            .next()
            .ok_or("a card")?
            .click();
        window.step();
        assert_eq!(window.state().settings.captions_style_others, STYLES[2].id);
        assert_eq!(window.state().settings.captions_style, "");
        Ok(())
    }

    #[test]
    fn a_click_on_an_arrangement_keeps_it() {
        let mut window = telop_window(Source::Both, Mode::Subtitle);
        window.get_by_label("Latest only").click();
        window.step();
        assert_eq!(window.state().settings.captions_arrange, Arrange::Latest);
        assert!(window.state().unsaved, "written once the pointer is up");
    }

    #[test]
    fn each_speaker_reaches_the_painter_in_its_look_and_the_chosen_stacking() {
        let mut app = both();
        let (captions, script, looks) = crate::captions::tests::scripted_with_looks(true);
        app.captions = captions;
        app.settings.captions = true;
        app.settings.set_telop_style(Speaker::Me, "news");
        app.settings.set_telop_style(Speaker::Others, "cinema");
        let draw = |app: &mut crate::app::App| {
            looks.borrow_mut().clear();
            app.pump_captions();
            app.captions.over(
                &mut vec![0u8; 64 * 48 * 3],
                64,
                48,
                std::time::Instant::now(),
                false,
            );
            let mut drawn = looks.borrow().clone();
            drawn.sort();
            drawn
        };
        script.borrow_mut().queued.extend([
            Heard {
                text: "hi".into(),
                done: false,
                speaker: Speaker::Me,
            },
            Heard {
                text: "yo".into(),
                done: false,
                speaker: Speaker::Others,
            },
        ]);
        assert_eq!(draw(&mut app), ["cinema", "news"]);
        // Only the latest: in the one batch other people were heard after the person, so they began later.
        app.settings.captions_arrange = Arrange::Latest;
        script.borrow_mut().queued.push(Heard {
            text: "hi there".into(),
            done: false,
            speaker: Speaker::Me,
        });
        assert_eq!(
            draw(&mut app),
            Vec::<String>::new(),
            "nothing changed on screen, so nothing is drawn again"
        );
        app.settings.set_telop_style(Speaker::Others, "pop");
        assert_eq!(
            draw(&mut app),
            ["pop"],
            "other people began later, so only they are on screen"
        );
    }
}

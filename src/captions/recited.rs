//! A stand-in for the recognizer in screenshots: it says the same lines over and over, so that
//! they stay on the picture however long the window takes, and never listens to anything.

use super::{Captions, Heard, Hearing, Source};

/// Says its lines while it is started: the first from the first poll on, each next one from the
/// poll after, so that the speakers begin one after the other.
struct Recited {
    lines: Vec<Heard>,
    said: usize,
}

impl Hearing for Recited {
    fn available(&self) -> bool {
        true
    }
    fn start(&mut self, _: &str, _: Source) -> Result<(), String> {
        self.said = 0;
        Ok(())
    }
    fn stop(&mut self) {}
    fn poll(&mut self) -> Vec<Heard> {
        self.said = (self.said + 1).min(self.lines.len());
        self.lines[..self.said].to_vec()
    }
    fn status(&mut self) -> String {
        "listening".into()
    }
}

impl Captions {
    /// Captions that say `lines` (never settled, so that they stay put) in the system font, for screenshots.
    pub fn recited(lines: Vec<Heard>) -> Self {
        let painter = Self::system().painter;
        Self::new(Box::new(Recited { lines, said: 0 }), painter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::captions::Speaker;

    fn line(text: &str, speaker: Speaker) -> Heard {
        Heard {
            text: text.into(),
            done: false,
            speaker,
        }
    }

    #[test]
    fn the_lines_come_one_poll_after_another_and_are_said_again_and_again() {
        let mut recited = Recited {
            lines: vec![line("a", Speaker::Others), line("b", Speaker::Me)],
            said: 0,
        };
        assert!(recited.available());
        assert_eq!(recited.start("", Source::Both), Ok(()));
        assert_eq!(recited.poll(), [line("a", Speaker::Others)]);
        assert_eq!(
            recited.poll(),
            [line("a", Speaker::Others), line("b", Speaker::Me)]
        );
        assert_eq!(recited.poll().len(), 2, "and so on");
        assert_eq!(recited.status(), "listening");
        recited.stop();
        assert_eq!(recited.start("", Source::Both), Ok(()));
        assert_eq!(recited.poll().len(), 1, "a new start begins again");
    }
}

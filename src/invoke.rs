//! What the command line and the environment ask of the window: parsed apart from the
//! entry point, so the answers are testable and `main` is nothing but wiring.

/// What the command line asked for. Parsed apart from `main` so the answers are testable:
/// `--reset` forgets the settings first, `--screenshot <path>` drives the window for a picture.
pub(crate) struct Invocation {
    pub(crate) reset: bool,
    pub(crate) screenshot: Option<String>,
}

pub(crate) fn invocation(args: &[String]) -> Invocation {
    Invocation { reset: args.iter().any(|a| a == "--reset"), screenshot: args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1).cloned()) }
}

/// KALEIDOCRAFT_WINDOW=1000x1500 opens a taller window (handy for screenshots of long lists).
pub(crate) fn window_size(asked: Option<&str>) -> [f32; 2] {
    asked
        .and_then(|v| v.split_once('x').and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?])))
        .filter(|size| size.iter().all(|d| d.is_finite() && *d > 0.0))
        .unwrap_or([1000.0, 660.0])
}


#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn the_command_line_is_read_once() {
        let plain = invocation(&args(&["kaleidocraft"]));
        assert!(!plain.reset && plain.screenshot.is_none());
        let shot = invocation(&args(&["kaleidocraft", "--screenshot", "/tmp/a.png", "--reset"]));
        assert!(shot.reset);
        assert_eq!(shot.screenshot.as_deref(), Some("/tmp/a.png"));
        // A flag at the very end has no path after it: no screenshot.
        assert!(invocation(&args(&["kaleidocraft", "--screenshot"])).screenshot.is_none());
    }

    #[test]
    fn the_window_size_answer_is_a_pair_or_the_default() {
        assert_eq!(window_size(None), [1000.0, 660.0]);
        assert_eq!(window_size(Some("1000x1500")), [1000.0, 1500.0]);
        for broken in ["", "1000", "x1500", "1000x", "widex1500", "1000xtall", "1000x1500x3", "0x660", "1000x0", "-5x100", "1000x-3", "NaNx100", "1000xNaN", "infx100", "1000x-inf"] {
            assert_eq!(window_size(Some(broken)), [1000.0, 660.0], "{broken:?} is not a size");
        }
    }

}

//! "Same as this Mac": the language the empty setting stands for.

use super::*;
use crate::captions::language::{Mac, Preferred, parsed, resolved, same_as_mac};

fn mac(region: &str, preferred: &[(&str, &str)]) -> Mac {
    Mac {
        region: region.into(),
        preferred: preferred
            .iter()
            .map(|&(tag, home)| Preferred {
                tag: tag.into(),
                home: home.into(),
            })
            .collect(),
    }
}

/// This Mac as the settings of the person's Mac show it: set to Japan, preferring English then Japanese.
fn japan_mac() -> Mac {
    mac("JP", &[("en-JP", "US"), ("ja-JP", "JP")])
}

#[test]
fn the_first_preferred_language_of_this_region_is_the_one_meant() {
    assert_eq!(same_as_mac(&japan_mac()), Some("ja-JP"));
}

#[test]
fn a_region_tag_on_a_language_does_not_make_it_this_region() {
    assert_eq!(same_as_mac(&mac("JP", &[("en-JP", "US")])), None);
}

#[test]
fn a_first_language_of_this_region_is_the_one_meant_without_a_change() {
    assert_eq!(same_as_mac(&mac("JP", &[("ja-JP", "JP")])), Some("ja-JP"));
}

#[test]
fn a_first_language_written_for_another_region_keeps_the_macs_own_language() {
    assert_eq!(
        resolved("", &mac("US", &[("ja-JP", "JP"), ("en-US", "US")])),
        ""
    );
    assert_eq!(
        resolved("", &mac("JP", &[("en-US", "US"), ("ja-JP", "JP")])),
        ""
    );
}

#[test]
fn no_preferred_language_of_this_region_keeps_the_macs_own_language() {
    assert_eq!(resolved("", &mac("JP", &[("en-JP", "US")])), "");
}

#[test]
fn an_explicit_language_is_never_overridden() {
    assert_eq!(resolved("en-US", &japan_mac()), "en-US");
}

#[test]
fn a_mac_without_a_region_matches_nothing() {
    assert_eq!(same_as_mac(&mac("", &[("ja-JP", "")])), None);
}

#[test]
fn the_report_of_this_mac_is_read_line_by_line() {
    assert_eq!(
        parsed("region\tJP\npreferred\ten-JP\tUS\npreferred\tja-JP\tJP\n"),
        japan_mac()
    );
}

#[test]
fn lines_that_are_not_understood_are_ignored() {
    assert_eq!(
        parsed("hello\npreferred\tja-JP\nregion\tJP\textra\nregion\tJP\npreferred\tja-JP\tJP"),
        mac("JP", &[("ja-JP", "JP")])
    );
}

#[test]
fn an_empty_report_is_no_mac_at_all() {
    assert_eq!(parsed(""), Mac::default());
}

#[test]
fn the_empty_setting_listens_in_the_language_of_this_mac() {
    let (mut captions, script) = scripted(true);
    script.borrow_mut().mac = japan_mac();
    captions.set_on(true);
    assert_eq!(script.borrow().locales, ["ja-JP"]);
}

#[test]
fn an_explicit_setting_is_what_the_recognizer_gets() {
    let (mut captions, script) = scripted(true);
    script.borrow_mut().mac = japan_mac();
    captions.set_locale("en-US");
    captions.set_on(true);
    assert_eq!(script.borrow().locales, ["en-US"]);
}

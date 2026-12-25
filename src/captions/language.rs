//! The language "Same as this Mac" stands for. The Swift side reports what this Mac says of its
//! languages; the choice is made here, so it can be tested without a Mac.

/// A language this Mac prefers: its tag ("ja-JP") and the region that language is most likely
/// spoken in ("JP"), which is not the region the tag itself names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preferred {
    pub tag: String,
    pub home: String,
}

/// What this Mac says of its languages: the region it is set to, and the languages it prefers,
/// first choice first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mac {
    pub region: String,
    pub preferred: Vec<Preferred>,
}

/// Reads the report of `kc_captions_languages`: one tab-separated line per fact, `region<TAB>JP`
/// once and `preferred<TAB>ja-JP<TAB>JP` per language in order. Lines that are not understood are
/// left out.
#[cfg(any(target_os = "macos", test))]
pub fn parsed(report: &str) -> Mac {
    report
        .lines()
        .map(|line| line.split('\t').collect::<Vec<&str>>())
        .fold(Mac::default(), |mac, fields| match fields.as_slice() {
            ["region", region] => Mac {
                region: region.to_string(),
                ..mac
            },
            ["preferred", tag, home] => Mac {
                preferred: mac
                    .preferred
                    .iter()
                    .cloned()
                    .chain([Preferred {
                        tag: tag.to_string(),
                        home: home.to_string(),
                    }])
                    .collect(),
                ..mac
            },
            _ => mac,
        })
}

/// The tag of the first preferred language whose home region is the region this Mac is set to, but
/// only when the Mac's first language is itself written with that region ("en-JP" on a Mac set to
/// Japan, where English is most likely spoken in the US). A Mac whose first language is written for
/// another region keeps its own language, as does a Mac without a region.
pub fn same_as_mac(mac: &Mac) -> Option<&str> {
    let first_written_here = mac
        .preferred
        .first()
        .is_some_and(|first| region_written_in(&first.tag) == Some(mac.region.as_str()));
    if mac.region.is_empty() || !first_written_here {
        return None;
    }
    mac.preferred
        .iter()
        .find(|language| language.home == mac.region)
        .map(|language| language.tag.as_str())
}

/// The region a tag names after its language and script: "JP" in "ja-JP" and in "zh-Hant-TW".
fn region_written_in(tag: &str) -> Option<&str> {
    tag.split('-').skip(1).last()
}

/// The locale to listen in: `chosen` when one is set, otherwise the one "Same as this Mac" stands
/// for. Empty when neither applies, which means the Mac's own language.
pub fn resolved(chosen: &str, mac: &Mac) -> String {
    if !chosen.is_empty() {
        return chosen.to_string();
    }
    same_as_mac(mac).unwrap_or_default().to_string()
}

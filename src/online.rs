//! Pictures from Wallhaven (<https://wallhaven.cc>): only its "general" ones marked safe for work, so
//! neither anime nor pictures of people. Each still belongs to whoever owns it. Nothing is sent until
//! the person searches.

use serde::Deserialize;
use std::sync::LazyLock;
use std::time::Duration;

const API: &str = "https://wallhaven.cc/api/v1/search";
/// What the servers are told is asking: no name, no address.
const AGENT: &str = concat!("desktop-camera-app/", env!("CARGO_PKG_VERSION"));
const MOST_LIST: u64 = 2 << 20;
const MOST_PREVIEW: u64 = 4 << 20;
const MOST_PICTURE: u64 = 40 << 20;
const QUICK: Duration = Duration::from_secs(20);
const SLOW: Duration = Duration::from_secs(90);

#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct Found {
    pub id: String,
    /// The picture itself.
    pub path: String,
    /// Width and height, as in "1920x1080".
    pub resolution: String,
    pub thumbs: Thumbs,
    /// "general", "anime" or "people"; missing counts as none of them.
    #[serde(default)]
    pub category: String,
    /// "sfw", "sketchy" or "nsfw"; missing counts as none of them.
    #[serde(default)]
    pub purity: String,
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct Thumbs {
    /// A small copy in the picture's own shape.
    pub original: String,
}

impl Found {
    /// Width and height, when the server wrote them as it should.
    pub fn size(&self) -> Option<(u32, u32)> {
        let (width, height) = self.resolution.split_once('x')?;
        Some((width.parse().ok()?, height.parse().ok()?))
    }

    /// Wide (16:9, give or take 1%) and at least 1920×1080, as asked for.
    fn wide_enough(&self) -> bool {
        self.size().is_some_and(|(w, h)| w >= 1920 && h >= 1080 && (u64::from(w) * 9).abs_diff(u64::from(h) * 16) * 100 <= u64::from(h) * 16)
    }

    /// The answer is not taken on trust: the id goes into a file name, only Wallhaven's own
    /// picture servers are asked for pictures, and what the search asked for is checked again.
    fn sound(&self) -> bool {
        let id = !self.id.is_empty() && self.id.len() <= 16 && self.id.bytes().all(|b| b.is_ascii_alphanumeric());
        let asked = self.category == "general" && self.purity == "sfw" && self.wide_enough();
        id && asked && self.path.starts_with("https://w.wallhaven.cc/") && self.thumbs.original.starts_with("https://th.wallhaven.cc/")
    }
}

#[derive(Deserialize, Debug)]
pub struct Page {
    pub data: Vec<Found>,
    pub meta: Meta,
}

#[derive(Deserialize, Debug)]
pub struct Meta {
    pub last_page: usize,
}

fn said(error: ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(429) => "Too many searches for now. Try again later.".into(),
        ureq::Error::StatusCode(code) => format!("The picture server answered {code}."),
        other => {
            // The detail can carry a long address from the server, so it is not shown.
            eprintln!("online: {other}");
            "Can't reach the picture server.".into()
        }
    }
}

/// Seconds to wait each time a server says it was asked too often.
const PAUSES: [u64; 3] = [1, 2, 4];

/// Ask, and after each "too many requests" wait as long as `pauses` says and ask again.
fn patiently<T>(mut ask: impl FnMut() -> Result<T, ureq::Error>, pauses: &[u64]) -> Result<T, ureq::Error> {
    match (ask(), pauses) {
        (Err(ureq::Error::StatusCode(429)), [first, rest @ ..]) => {
            std::thread::sleep(Duration::from_secs(*first));
            patiently(ask, rest)
        }
        (answer, _) => answer,
    }
}

/// Fetch an `https` address, giving up after `wait` or past `most` bytes.
fn fetched(address: &str, query: &[(&str, &str)], wait: Duration, most: u64) -> Result<Vec<u8>, String> {
    // One for all requests, so that a connection serves the next picture too.
    static CALLER: LazyLock<ureq::Agent> = LazyLock::new(|| ureq::Agent::config_builder().https_only(true).max_redirects(0).user_agent(AGENT).build().into());
    let ask = || query.iter().fold(CALLER.get(address), |request, (key, value)| request.query(key, value)).config().timeout_global(Some(wait)).build().call();
    let mut answer = patiently(ask, &PAUSES).map_err(said)?;
    // A redirect is not followed: it could lead anywhere.
    if !answer.status().is_success() {
        return Err(format!("The picture server answered {}.", answer.status().as_u16()));
    }
    answer.body_mut().with_config().limit(most).read_to_vec().map_err(said)
}

fn page(json: &[u8]) -> Result<Page, String> {
    let mut read: Page = serde_json::from_slice(json).map_err(|e| format!("The picture server sent something unreadable: {e}"))?;
    read.data.retain(Found::sound);
    Ok(read)
}

/// Wide pictures of at least 1920×1080 for these words; `number` counts from 1.
pub fn search(words: &str, number: usize) -> Result<Page, String> {
    let number = number.to_string();
    // The digits switch on, in turn: general, anime, people — and safe, sketchy, unsafe.
    let query = [("q", words), ("categories", "100"), ("purity", "100"), ("ratios", "16x9"), ("atleast", "1920x1080"), ("page", &number)];
    page(&fetched(API, &query, QUICK, MOST_LIST)?)
}

/// The small copy to show in the list.
pub fn preview(found: &Found) -> Result<Vec<u8>, String> {
    fetched(&found.thumbs.original, &[], QUICK, MOST_PREVIEW)
}

/// The picture to keep.
pub fn picture(found: &Found) -> Result<Vec<u8>, String> {
    fetched(&found.path, &[], SLOW, MOST_PICTURE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One entry of an answer.
    fn entry(id: &str, path: &str, resolution: &str, small: &str) -> String {
        sorted_entry(id, path, resolution, small, r#""category":"general","purity":"sfw","#)
    }

    /// One entry with its own category and purity fields (`kind` ends in a comma, or is empty).
    fn sorted_entry(id: &str, path: &str, resolution: &str, small: &str, kind: &str) -> String {
        format!(r#"{{"id":"{id}","path":"{path}","resolution":"{resolution}",{kind}"thumbs":{{"large":"l","original":"{small}"}}}}"#)
    }

    #[test]
    fn a_page_keeps_only_what_can_be_trusted() -> Result<(), String> {
        let (full, small) = ("https://w.wallhaven.cc/a.jpg", "https://th.wallhaven.cc/a.jpg");
        let entries = [
            entry("a1", full, "1920x1080", small),
            entry("../b", full, "1920x1080", small),
            entry("c", "https://example.com/a.jpg", "1920x1080", small),
            entry("d", full, "1920x1080", "https://th.wallhaven.cc.example.com/a.jpg"),
            entry("e", full, "very large", small),
            sorted_entry("f", full, "1920x1080", small, r#""category":"anime","purity":"sfw","#),
            sorted_entry("g", full, "1920x1080", small, r#""category":"general","purity":"sketchy","#),
            sorted_entry("h", full, "1920x1080", small, ""),
            entry("i", full, "1280x720", small),
            entry("j", full, "2560x1920", small),
            entry("k2", full, "3840x2160", small),
        ];
        let read = page(format!(r#"{{"data":[{}],"meta":{{"last_page":7,"total":150}}}}"#, entries.join(",")).as_bytes())?;
        assert_eq!(read.meta.last_page, 7);
        assert_eq!(read.data.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["a1", "k2"]);
        assert_eq!(read.data[0].size(), Some((1920, 1080)));
        Ok(())
    }

    #[test]
    fn something_else_than_a_page_is_an_error() {
        assert!(page(b"<html>").is_err());
        assert!(page(br#"{"detail":"no"}"#).is_err());
    }

    /// How often a server answering these statuses in turn is asked.
    fn asked(statuses: &[u16]) -> (usize, bool) {
        let mut count = 0;
        let ask = || {
            count += 1;
            statuses.get(count - 1).map_or(Ok(()), |code| Err(ureq::Error::StatusCode(*code)))
        };
        let answered = patiently(ask, &[0, 0, 0]).is_ok();
        (count, answered)
    }

    #[test]
    fn only_too_many_requests_is_asked_again_and_not_for_ever() {
        assert_eq!(asked(&[]), (1, true));
        assert_eq!(asked(&[429, 429]), (3, true));
        assert_eq!(asked(&[429, 429, 429, 429, 429]), (4, false));
        assert_eq!(asked(&[424]), (1, false));
    }

    #[test]
    #[ignore = "asks the real servers"]
    fn a_picture_found_online_can_be_read() -> Result<(), String> {
        let found = search("mountain lake", 1)?.data.into_iter().next().ok_or("nothing found")?;
        let small = crate::effects::decoded(&preview(&found).map_err(|e| format!("preview: {e}"))?)?;
        let full = crate::effects::decoded(&picture(&found).map_err(|e| format!("picture of {}: {e}", found.path))?)?;
        assert!(small.width() >= 200 && full.width() >= 1920, "{} and {}", small.width(), full.width());
        Ok(())
    }

    #[test]
    fn an_address_without_https_is_not_fetched() {
        assert!(fetched("http://example.com/a.jpg", &[], QUICK, 10).is_err());
    }
}

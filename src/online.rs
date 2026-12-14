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

    /// The answer is not taken on trust: the id goes into a file name, only the server's own
    /// picture hosts are asked for pictures, and what the search asked for is checked again.
    fn sound(&self, server: &Server) -> bool {
        let id = !self.id.is_empty() && self.id.len() <= 16 && self.id.bytes().all(|b| b.is_ascii_alphanumeric());
        let asked = self.category == "general" && self.purity == "sfw" && self.wide_enough();
        id && asked && self.path.starts_with(&server.pictures) && self.thumbs.original.starts_with(&server.thumbs)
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

/// How the servers are asked: a redirect is not followed, since it could lead anywhere.
fn caller(https_only: bool) -> ureq::Agent {
    ureq::Agent::config_builder().https_only(https_only).max_redirects(0).user_agent(AGENT).build().into()
}

/// Who is asked for pictures: Wallhaven, or a stand-in in the tests. An answer naming pictures
/// anywhere but its own hosts is not taken.
#[derive(Clone)]
pub struct Server {
    agent: ureq::Agent,
    api: String,
    /// Where the pictures are, and where their small copies are.
    pictures: String,
    thumbs: String,
}

impl Server {
    pub fn wallhaven() -> Self {
        // One for all requests, so that a connection serves the next picture too.
        static CALLER: LazyLock<ureq::Agent> = LazyLock::new(|| caller(true));
        Server { agent: CALLER.clone(), api: API.into(), pictures: "https://w.wallhaven.cc/".into(), thumbs: "https://th.wallhaven.cc/".into() }
    }

    /// Fetch an address, giving up after `wait` or past `most` bytes.
    fn fetched(&self, address: &str, query: &[(&str, &str)], wait: Duration, most: u64) -> Result<Vec<u8>, String> {
        let ask = || query.iter().fold(self.agent.get(address), |request, (key, value)| request.query(key, value)).config().timeout_global(Some(wait)).build().call();
        let mut answer = patiently(ask, &PAUSES).map_err(said)?;
        if !answer.status().is_success() {
            return Err(format!("The picture server answered {}.", answer.status().as_u16()));
        }
        answer.body_mut().with_config().limit(most).read_to_vec().map_err(said)
    }

    fn page(&self, json: &[u8]) -> Result<Page, String> {
        let mut read: Page = serde_json::from_slice(json).map_err(|e| format!("The picture server sent something unreadable: {e}"))?;
        read.data.retain(|found| found.sound(self));
        Ok(read)
    }

    /// Wide pictures of at least 1920×1080 for these words; `number` counts from 1.
    pub fn search(&self, words: &str, number: usize) -> Result<Page, String> {
        let number = number.to_string();
        // The digits switch on, in turn: general, anime, people — and safe, sketchy, unsafe.
        let query = [("q", words), ("categories", "100"), ("purity", "100"), ("ratios", "16x9"), ("atleast", "1920x1080"), ("page", &number)];
        self.page(&self.fetched(&self.api, &query, QUICK, MOST_LIST)?)
    }

    /// The small copy to show in the list.
    pub fn preview(&self, found: &Found) -> Result<Vec<u8>, String> {
        self.fetched(&found.thumbs.original, &[], QUICK, MOST_PREVIEW)
    }

    /// The picture to keep.
    pub fn picture(&self, found: &Found) -> Result<Vec<u8>, String> {
        self.fetched(&found.path, &[], SLOW, MOST_PICTURE)
    }
}

/// A server on this machine for the tests, answering each address with what `answer` says.
#[cfg(test)]
pub mod stand_in {
    use super::{Found, Server, Thumbs, caller};
    use std::io::{BufRead, BufReader, Write};

    /// `answer` gets the server and the path and query asked for, and returns the status and body.
    pub fn server(answer: impl Fn(&Server, &str) -> (u16, Vec<u8>) + Send + 'static) -> std::io::Result<Server> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        let base = format!("http://{}", listener.local_addr()?);
        let server = Server { agent: caller(false), api: format!("{base}/api"), pictures: format!("{base}/full/"), thumbs: format!("{base}/th/") };
        let asked_of = server.clone();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().filter_map(Result::ok) {
                let mut head = BufReader::new(&stream).lines().map_while(Result::ok).take_while(|line| !line.is_empty());
                let asked = head.next().and_then(|line| line.split(' ').nth(1).map(String::from)).unwrap_or_default();
                head.for_each(drop);
                let (status, body) = answer(&asked_of, &asked);
                let start = format!("HTTP/1.1 {status} Answer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                // A test that is over may hang up first.
                stream.write_all(start.as_bytes()).and_then(|()| stream.write_all(&body)).ok();
            }
        });
        Ok(server)
    }

    /// A picture this server would list.
    pub fn found(server: &Server, id: &str) -> Found {
        let (path, original) = (format!("{}{id}.jpg", server.pictures), format!("{}{id}.jpg", server.thumbs));
        Found { id: id.into(), path, resolution: "1920x1080".into(), thumbs: Thumbs { original }, category: "general".into(), purity: "sfw".into() }
    }

    /// The answer to a search listing `found`, out of `last_page` pages.
    pub fn page(found: &[Found], last_page: usize) -> Vec<u8> {
        let entry = |f: &Found| serde_json::json!({ "id": f.id, "path": f.path, "resolution": f.resolution, "category": f.category, "purity": f.purity, "thumbs": { "original": f.thumbs.original } });
        serde_json::json!({ "data": found.iter().map(entry).collect::<Vec<_>>(), "meta": { "last_page": last_page } }).to_string().into_bytes()
    }

    /// A small grey JPEG.
    pub fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(width, height, image::Rgb([90, 90, 90])).write_to(&mut bytes, image::ImageFormat::Jpeg).ok();
        bytes.into_inner()
    }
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
        let read = Server::wallhaven().page(format!(r#"{{"data":[{}],"meta":{{"last_page":7,"total":150}}}}"#, entries.join(",")).as_bytes())?;
        assert_eq!(read.meta.last_page, 7);
        assert_eq!(read.data.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["a1", "k2"]);
        assert_eq!(read.data[0].size(), Some((1920, 1080)));
        Ok(())
    }

    #[test]
    fn something_else_than_a_page_is_an_error() {
        assert!(Server::wallhaven().page(b"<html>").is_err());
        assert!(Server::wallhaven().page(br#"{"detail":"no"}"#).is_err());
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

    // Never run when coverage is measured, so not counted there either.
    #[cfg(not(coverage))]
    #[test]
    #[ignore = "asks the real servers"]
    fn a_picture_found_online_can_be_read() -> Result<(), String> {
        let wallhaven = Server::wallhaven();
        let found = wallhaven.search("mountain lake", 1)?.data.into_iter().next().ok_or("nothing found")?;
        let small = crate::effects::decoded(&wallhaven.preview(&found).map_err(|e| format!("preview: {e}"))?)?;
        let full = crate::effects::decoded(&wallhaven.picture(&found).map_err(|e| format!("picture of {}: {e}", found.path))?)?;
        assert!(small.width() >= 200 && full.width() >= 1920, "{} and {}", small.width(), full.width());
        Ok(())
    }

    #[test]
    fn an_address_without_https_is_not_fetched() {
        assert!(Server::wallhaven().fetched("http://example.com/a.jpg", &[], QUICK, 10).is_err());
    }

    #[test]
    fn a_search_asks_for_safe_wide_pictures_and_lists_what_came() -> Result<(), Box<dyn std::error::Error>> {
        let (send, asked) = std::sync::mpsc::channel();
        let server = stand_in::server(move |_, path| {
            send.send(path.to_string()).ok();
            (200, br#"{"data":[],"meta":{"last_page":3}}"#.to_vec())
        })?;
        let page = server.search("blue sea", 2)?;
        assert_eq!((page.data.len(), page.meta.last_page), (0, 3));
        let asked = asked.recv()?;
        for part in ["q=blue%20sea", "categories=100", "purity=100", "ratios=16x9", "atleast=1920x1080", "page=2"] {
            assert!(asked.contains(part), "{part} in {asked}");
        }
        Ok(())
    }

    #[test]
    fn a_picture_and_its_small_copy_are_fetched_from_where_the_answer_says() -> Result<(), Box<dyn std::error::Error>> {
        let server = stand_in::server(|_, path| (200, path.as_bytes().to_vec()))?;
        let found = stand_in::found(&server, "a1");
        assert_eq!((server.preview(&found)?, server.picture(&found)?), (b"/th/a1.jpg".to_vec(), b"/full/a1.jpg".to_vec()));
        Ok(())
    }

    #[test]
    fn a_failed_or_redirected_answer_or_one_too_long_is_an_error() -> Result<(), Box<dyn std::error::Error>> {
        let server = stand_in::server(|_, path| match path {
            "/th/moved.jpg" => (302, vec![]),
            "/th/huge.jpg" => (200, vec![0; MOST_PREVIEW as usize + 1]),
            _ => (404, vec![]),
        })?;
        let answer = |id| server.preview(&stand_in::found(&server, id)).expect_err("not a picture");
        assert_eq!(answer("moved"), "The picture server answered 302.");
        assert_eq!(answer("gone"), "The picture server answered 404.");
        assert_eq!(answer("huge"), "Can't reach the picture server.");
        Ok(())
    }

    #[test]
    fn a_server_that_is_not_there_is_said_plainly() -> Result<(), Box<dyn std::error::Error>> {
        // The port of a server that has just gone away.
        let gone = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?;
        let server = Server { api: format!("http://{gone}/api"), ..stand_in::server(|_, _| (200, vec![]))? };
        assert_eq!(server.search("sea", 1).expect_err("nobody answers"), "Can't reach the picture server.");
        assert_eq!(said(ureq::Error::StatusCode(429)), "Too many searches for now. Try again later.");
        Ok(())
    }
}

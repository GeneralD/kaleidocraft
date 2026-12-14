//! Looking for backgrounds on Wallhaven, under the Background tab's "Online" chip. A picture that
//! is picked is kept with the person's own, so it stays without a network and can be deleted.

use super::cards::{Card, Picked, SCENE_SHAPE, card, gap, grid, picture_area};
use super::gallery::list;
use super::{App, Tab};
use crate::effects::{self, Background};
use crate::online::{Found, Page, Server};
use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::Arc;

/// The chip that opens the search.
pub(super) const ONLINE_KIND: &str = "online";
/// The servers' small copies are 300 wide.
const PREVIEW_PIXELS: [usize; 2] = [300, 169];
/// The most pages listed for one search, so the small pictures do not pile up without end.
const MOST_PAGES: usize = 10;

enum Answer {
    /// Which search asked, the page number, and what came.
    Page(usize, usize, Result<Page, String>),
    Preview(usize, String, Result<egui::ColorImage, String>),
    /// The name the picture picked was saved under.
    Picture(Result<String, String>),
}

pub(super) struct Online {
    /// What is typed in the field.
    words: String,
    /// The words of the pictures listed.
    asked: String,
    found: Vec<Found>,
    page: usize,
    pages: usize,
    searching: bool,
    error: Option<String>,
    /// `None`: there is no small picture to show. A missing entry is still on its way.
    previews: HashMap<String, Option<egui::TextureHandle>>,
    /// The picture being fetched, and the background there was when it was picked; `None` once
    /// the person has chosen a background since.
    taking: Option<(String, Option<Background>)>,
    /// Counts the searches, so that answers to an earlier one are dropped.
    search: Arc<AtomicUsize>,
    send: Sender<Answer>,
    answers: Receiver<Answer>,
    /// Who is asked.
    pub(super) server: Server,
}

impl Default for Online {
    fn default() -> Self {
        let (send, answers) = channel();
        let (words, asked, error) = Default::default();
        let (found, previews, search) = Default::default();
        Online { words, asked, found, page: 0, pages: 0, searching: false, error, previews, taking: None, search, send, answers, server: Server::wallhaven() }
    }
}

/// The small picture of a card, cut to its shape. Runs off the window's thread.
fn small(server: &Server, found: &Found) -> Result<egui::ColorImage, String> {
    let picture = effects::decoded(&server.preview(found)?)?;
    let cut = effects::filled(&picture, PREVIEW_PIXELS[0] as u32, PREVIEW_PIXELS[1] as u32);
    Ok(egui::ColorImage::from_rgb(PREVIEW_PIXELS, cut.as_raw()))
}

/// The pictures have no titles; their size tells them apart better than their ids do.
fn card_name(found: &Found) -> String {
    found.size().map_or_else(|| "Picture".to_string(), |(width, height)| format!("{width} × {height}"))
}

/// How the name of a saved picture ends, so that it is known again after a restart.
fn tag(id: &str) -> String {
    format!("-wh-{id}")
}

/// The file of `saved` that holds the picture `id`.
fn kept_among<'a>(saved: &'a [String], id: &str) -> Option<&'a String> {
    let ending = format!("{}.jpg", tag(id));
    saved.iter().find(|name| name.ends_with(&ending))
}

impl Online {
    /// Start over with what is typed; nothing happens while the field is blank.
    pub(super) fn start(&mut self, ctx: &egui::Context) {
        let words = self.words.trim();
        if words.is_empty() {
            return;
        }
        self.asked = words.to_string();
        self.search.fetch_add(1, Ordering::SeqCst);
        self.found.clear();
        self.previews.clear();
        (self.page, self.pages) = (0, 0);
        self.request(ctx, 1);
    }

    /// The screenshot mode types the words itself.
    pub(super) fn type_and_start(&mut self, ctx: &egui::Context, words: String) {
        self.words = words;
        self.start(ctx);
    }

    /// Fetch one page and then its small pictures, without holding the window up.
    fn request(&mut self, ctx: &egui::Context, number: usize) {
        self.searching = true;
        self.error = None;
        let (words, send, ctx, current, server) = (self.asked.clone(), self.send.clone(), ctx.clone(), self.search.clone(), self.server.clone());
        let search = current.load(Ordering::SeqCst);
        // A later page can bring a picture again; its small copy is here already.
        let mut known: HashSet<String> = self.found.iter().map(|f| f.id.clone()).collect();
        std::thread::spawn(move || {
            let page = server.search(&words, number);
            let mut results = page.as_ref().map(|p| p.data.clone()).unwrap_or_default();
            results.retain(|f| known.insert(f.id.clone()));
            let tell = |answer| {
                // The window may be gone by now; then there is nobody to tell.
                let _ = send.send(answer);
                ctx.request_repaint();
            };
            tell(Answer::Page(search, number, page));
            // One after another, to stay well within what the server allows.
            let still_wanted = results.iter().take_while(|_| current.load(Ordering::SeqCst) == search);
            still_wanted.for_each(|found| tell(Answer::Preview(search, found.id.clone(), small(&server, found))));
        });
    }

    fn take(&mut self, ctx: &egui::Context, found: Found, before: Background) {
        self.taking = Some((found.id.clone(), Some(before)));
        let (send, ctx, server) = (self.send.clone(), ctx.clone(), self.server.clone());
        std::thread::spawn(move || {
            let saved = server.picture(&found).and_then(|bytes| effects::keep_bytes(&bytes, &tag(&found.id)));
            let _ = send.send(Answer::Picture(saved));
            ctx.request_repaint();
        });
    }

    fn page_arrived(&mut self, search: usize, number: usize, page: Result<Page, String>) {
        if search != self.search.load(Ordering::SeqCst) {
            return;
        }
        self.searching = false;
        match page {
            Ok(page) => {
                (self.page, self.pages) = (number, page.meta.last_page);
                // A picture can move to the next page between two requests; list it once.
                let mut known: HashSet<String> = self.found.iter().map(|f| f.id.clone()).collect();
                let fresh: Vec<Found> = page.data.into_iter().filter(|f| known.insert(f.id.clone())).collect();
                self.found.extend(fresh);
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// What to make the background after a picture was saved: it, unless the person has chosen
    /// another one while it was on its way.
    fn picture_arrived(&mut self, name: &str, now: &Background) -> Option<Background> {
        let (_, before) = self.taking.take()?;
        (before.as_ref() == Some(now)).then(|| Background::Own(name.to_string()))
    }

    /// The person chose a background: a picture still on its way must not replace it.
    pub(super) fn chosen_meanwhile(&mut self) {
        if let Some((_, before)) = self.taking.as_mut() {
            *before = None;
        }
    }

    /// Whether anything asked for has not come yet.
    pub(super) fn busy(&self) -> bool {
        self.searching || self.taking.is_some() || self.found.iter().any(|f| !self.previews.contains_key(&f.id))
    }
}

impl App {
    /// Take in what the searching threads have sent, whichever tab is shown.
    pub(super) fn online_answers(&mut self, ctx: &egui::Context) {
        while let Ok(answer) = self.online.answers.try_recv() {
            match answer {
                Answer::Page(search, number, page) => self.online.page_arrived(search, number, page),
                Answer::Preview(search, id, picture) => {
                    if search == self.online.search.load(Ordering::SeqCst) {
                        let loaded = picture.map_err(|e| eprintln!("preview {id}: {e}")).ok().map(|p| ctx.load_texture(id.clone(), p, egui::TextureOptions::LINEAR));
                        self.online.previews.insert(id, loaded);
                    }
                }
                Answer::Picture(Ok(name)) => {
                    if let Some(chosen) = self.online.picture_arrived(&name, &self.settings.effects.background) {
                        self.settings.effects.background = chosen;
                        self.unsaved = true;
                    }
                    self.say("Saved to My pictures");
                }
                Answer::Picture(Err(e)) => {
                    self.online.taking = None;
                    self.say_error(e);
                }
            }
        }
    }

    /// Every background the person picks goes through here, so a picture still on its way
    /// never replaces it.
    pub(super) fn choose_background(&mut self, chosen: Background) {
        self.settings.effects.background = chosen;
        self.online.chosen_meanwhile();
        self.unsaved = true;
    }

    fn pick(&mut self, ctx: &egui::Context, found: Found, kept: Option<String>) {
        let now = self.settings.effects.background.clone();
        match kept {
            Some(name) => {
                // As on the other cards, a click on the background in use takes it off.
                let own = Background::Own(name);
                self.choose_background(if now == own { Background::Keep } else { own });
            }
            // One picture at a time.
            None if self.online.taking.is_none() => self.online.take(ctx, found, now),
            None => self.say("Still saving the last picture"),
        }
    }

    fn search_field(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let wide = (ui.available_width() - 90.0).max(120.0);
            let field = ui.add(egui::TextEdit::singleline(&mut self.online.words).hint_text("Search free pictures, e.g. mountain lake").desired_width(wide));
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if entered {
                // Enter leaves a one-line field; the next words are typed there too.
                field.request_focus();
            }
            if ui.button("Search").clicked() || entered {
                self.online.start(ui.ctx());
                self.to_top = Some(Tab::Background);
            }
        });
        ui.weak("Your search words are sent to wallhaven.cc. Pictures marked safe for work only.");
        ui.weak("Each picture belongs to its owner.");
        ui.add_space(8.0);
    }

    fn found_cards(&mut self, ui: &mut egui::Ui) {
        let picture_size = Some(picture_area(grid(ui).1, SCENE_SHAPE));
        let mut chosen = None;
        let saved = effects::own_pictures();
        ui.horizontal_wrapped(|ui| {
            gap(ui);
            for found in &self.online.found {
                let fetching = self.online.taking.as_ref().is_some_and(|(id, _)| *id == found.id);
                let picture = match self.online.previews.get(&found.id) {
                    _ if fetching => Err("Saving…"),
                    Some(Some(texture)) => Ok(texture),
                    Some(None) => Err("No preview"),
                    None => Err("…"),
                };
                let name = card_name(found);
                let kept = kept_among(&saved, &found.id);
                let on = kept.is_some_and(|f| self.settings.effects.background == Background::Own(f.clone()));
                let shown = Card { name: &name, on, picture: Some(picture), picture_size, ..Card::default() };
                if let Some(Picked::Use) = card(ui, egui::Id::unique(("online", &found.id)), shown) {
                    chosen = Some((found.clone(), kept.cloned()));
                }
            }
        });
        if let Some((found, kept)) = chosen {
            self.pick(ui.ctx(), found, kept);
        }
    }

    pub(super) fn online_panel(&mut self, ui: &mut egui::Ui) {
        self.search_field(ui);
        list(Tab::Background, &mut self.to_top).show(ui, |ui| {
            self.found_cards(ui);
            if let Some(error) = &self.online.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            // A page can come back empty once its pictures are checked, while later ones still hold some.
            let more = self.online.page < self.online.pages.min(MOST_PAGES);
            let nothing = !self.online.asked.is_empty() && self.online.found.is_empty() && self.online.error.is_none() && !more;
            if self.online.searching {
                ui.spinner();
            } else if nothing {
                ui.label(format!("Nothing found for “{}”.", self.online.asked));
            } else if more && !self.online.busy() && ui.button("More results").clicked() {
                self.online.request(ui.ctx(), self.online.page + 1);
            }
            ui.add_space(12.0);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online::{Meta, Thumbs, stand_in};
    use crate::settings::Settings;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use std::time::Duration;

    fn found(id: &str) -> Found {
        Found { id: id.into(), path: String::new(), resolution: "1920x1080".into(), thumbs: Thumbs { original: String::new() }, category: "general".into(), purity: "sfw".into() }
    }

    fn page(ids: &[&str]) -> Result<Page, String> {
        Ok(Page { data: ids.iter().map(|id| found(id)).collect(), meta: Meta { last_page: 3 } })
    }

    #[test]
    fn pages_add_up_and_list_a_picture_once() {
        let mut online = Online { searching: true, ..Online::default() };
        online.page_arrived(0, 1, page(&["a", "b", "a"]));
        online.page_arrived(0, 2, page(&["b", "c"]));
        assert_eq!(online.found.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        assert_eq!((online.page, online.pages, online.searching), (2, 3, false));
        assert!(online.busy(), "the small pictures are still on their way");
    }

    #[test]
    fn an_answer_to_an_earlier_search_is_dropped() {
        let mut online = Online { searching: true, ..Online::default() };
        online.search.store(2, Ordering::SeqCst);
        online.page_arrived(1, 1, page(&["a"]));
        assert!(online.found.is_empty() && online.searching);
    }

    #[test]
    fn a_saved_picture_is_used_unless_another_was_chosen_meanwhile() {
        let mut online = Online { taking: Some(("a".into(), Some(Background::Keep))), ..Online::default() };
        assert_eq!(online.picture_arrived("own-1.jpg", &Background::Keep), Some(Background::Own("own-1.jpg".into())));
        online.taking = Some(("b".into(), Some(Background::Keep)));
        assert_eq!(online.picture_arrived("own-2.jpg", &Background::Blur), None);
        assert!(online.taking.is_none());
        // Chosen and then undone: the same background as before, yet a choice was made.
        online.taking = Some(("c".into(), Some(Background::Keep)));
        online.chosen_meanwhile();
        assert_eq!(online.picture_arrived("own-3.jpg", &Background::Keep), None);
    }

    #[test]
    fn a_picture_is_named_by_its_size() {
        assert_eq!(card_name(&found("a")), "1920 × 1080");
    }

    /// The window asking `server`, drawn as under the Online chip.
    fn online_window(server: Server) -> Harness<'static, App> {
        let mut window = crate::app::test_window(|ui, app| {
            app.online_answers(ui.ctx());
            app.online_panel(ui);
        });
        window.state_mut().online.server = server;
        window
    }

    /// Draws until `done` holds; `false` after five seconds without.
    fn until(window: &mut Harness<'_, App>, done: impl Fn(&App) -> bool) -> bool {
        (0..500).any(|_| {
            window.step();
            done(window.state()) || {
                std::thread::sleep(Duration::from_millis(10));
                false
            }
        })
    }

    /// Two pages for any search, `first` and then `second`; every picture opens, "slow" ones after
    /// a while, "nopic" ones have no small copy, and a search for "broken" fails.
    fn pictures(first: &'static [&'static str], second: &'static [&'static str]) -> std::io::Result<Server> {
        stand_in::server(move |server, path| {
            let listed = |ids: &[&str]| stand_in::page(&ids.iter().map(|id| stand_in::found(server, id)).collect::<Vec<_>>(), 2);
            match path {
                _ if path.contains("q=broken") => (404, vec![]),
                _ if path.starts_with("/api") && path.contains("page=2") => (200, listed(second)),
                _ if path.starts_with("/api") => (200, listed(first)),
                _ if path.starts_with("/th/") && path.contains("nopic") => (404, vec![]),
                _ if path.contains("slow") => {
                    std::thread::sleep(Duration::from_millis(500));
                    (200, stand_in::jpeg(64, 36))
                }
                _ => (200, stand_in::jpeg(64, 36)),
            }
        })
    }

    fn cards(window: &Harness<'_, App>) -> usize {
        window.query_all_by_label("1920 × 1080").count()
    }

    fn click_card(window: &mut Harness<'_, App>, n: usize) -> Result<(), String> {
        window.get_all_by_label("1920 × 1080").nth(n).ok_or(format!("card {n}"))?.click();
        window.step();
        Ok(())
    }

    #[test]
    fn a_search_lists_pictures_page_by_page_and_a_click_keeps_one() -> Result<(), Box<dyn std::error::Error>> {
        let mut window = online_window(pictures(&["sea1", "sea2slow"], &["sea3nopic"])?);
        window.state_mut().online.words = "sea".into();
        window.step();
        window.get_by_label("Search").click();
        assert!(until(&mut window, |app| app.online.found.len() == 2 && !app.online.busy()));
        assert!(window.state().online.previews.values().all(Option::is_some));
        assert_eq!(cards(&window), 2);
        window.get_by_label("More results").click();
        assert!(until(&mut window, |app| app.online.found.len() == 3 && !app.online.busy()));
        assert!(window.state().online.previews.get("sea3nopic").is_some_and(Option::is_none));
        window.step();
        assert!(window.query_by_label("More results").is_none(), "the last page is listed");
        // The first card is saved and used; a second click takes it off again.
        click_card(&mut window, 0)?;
        assert!(until(&mut window, |app| app.online.taking.is_none()));
        let used = window.state().settings.effects.background.clone();
        assert!(matches!(&used, Background::Own(name) if name.ends_with("-wh-sea1.jpg")), "{used:?}");
        assert!(window.state().messages.texts().contains(&"Saved to My pictures"));
        click_card(&mut window, 0)?;
        assert_eq!(window.state().settings.effects.background, Background::Keep);
        // One picture at a time; and one chosen while another is saved stays in use.
        click_card(&mut window, 1)?;
        click_card(&mut window, 2)?;
        assert!(window.state().messages.texts().contains(&"Still saving the last picture"));
        click_card(&mut window, 0)?;
        assert!(until(&mut window, |app| app.online.taking.is_none()));
        assert!(matches!(&window.state().settings.effects.background, Background::Own(name) if name.ends_with("-wh-sea1.jpg")));
        assert!(effects::own_pictures().iter().any(|name| name.ends_with("-wh-sea2slow.jpg")));
        for name in effects::own_pictures().iter().filter(|name| name.contains("-wh-sea")) {
            effects::remove_picture(name)?;
        }
        Ok(())
    }

    #[test]
    fn an_empty_page_offers_the_next_and_the_last_says_nothing_was_found() -> Result<(), Box<dyn std::error::Error>> {
        let mut window = online_window(pictures(&[], &[])?);
        window.state_mut().online.words = "  empty ".into();
        window.step();
        window.get_by_label("Search").click();
        window.step();
        assert!(window.state().online.searching);
        assert!(until(&mut window, |app| !app.online.searching));
        window.step();
        assert!(window.query_by_label_contains("Nothing found").is_none());
        window.get_by_label("More results").click();
        assert!(until(&mut window, |app| app.online.page == 2));
        window.step();
        window.get_by_label("Nothing found for “empty”.");
        Ok(())
    }

    #[test]
    fn enter_in_the_field_searches_and_a_failure_is_shown() -> Result<(), Box<dyn std::error::Error>> {
        let mut window = online_window(pictures(&[], &[])?);
        // Nothing is asked while the field is blank.
        window.get_by_label("Search").click();
        window.step();
        assert!(window.state().online.asked.is_empty());
        window.state_mut().online.words = "broken".into();
        window.get_by_role(egui::accesskit::Role::TextInput).focus();
        window.step();
        window.key_press(egui::Key::Enter);
        window.step();
        assert!(until(&mut window, |app| app.online.error.is_some()));
        window.step();
        window.get_by_label("The picture server answered 404.");
        Ok(())
    }

    #[test]
    fn a_failed_save_is_said_and_late_small_pictures_are_dropped() -> Result<(), Box<dyn std::error::Error>> {
        let ctx = egui::Context::default();
        let mut app = App::with(&ctx, Settings::default(), None);
        app.online.taking = Some(("a".into(), Some(Background::Keep)));
        app.online.send.send(Answer::Picture(Err("disk full".into())))?;
        app.online.send.send(Answer::Preview(7, "old".into(), Err("late".into())))?;
        app.online_answers(&ctx);
        assert!(app.online.taking.is_none() && app.online.previews.is_empty());
        assert_eq!(app.messages.texts(), ["disk full"]);
        Ok(())
    }

    #[test]
    fn a_saved_picture_is_known_by_the_end_of_its_name() {
        let saved = ["own-1.jpg".to_string(), format!("own-2{}.jpg", tag("abc"))];
        assert_eq!(kept_among(&saved, "abc"), Some(&saved[1]));
        assert_eq!((kept_among(&saved, "bc"), kept_among(&saved, "1")), (None, None));
    }
}

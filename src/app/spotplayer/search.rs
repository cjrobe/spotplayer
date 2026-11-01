//! Search (slice 11, locked mockups 07–10): the title bar's search field, the dropdown of
//! suggestions under it, and the results page.
//!
//! Typing opens the dropdown. It tells songs, albums and artists apart (an album shows its
//! record peeking out of the sleeve, an artist a round picture): the best match first, then
//! albums, songs and artists, five at most. Nothing is highlighted until ↓; ↓/↑ move the
//! highlight, Enter opens what's highlighted, or with nothing highlighted shows all results (the
//! Enter hint sits beside See all results only then). Esc, a click elsewhere or opening something
//! closes it. Nothing in search touches playback, except a double-click on a song in the results.
//!
//! Requests: the dropdown asks only once typing pauses (`DEBOUNCE`), so typing fast never queues
//! requests for queries already typed past; Spotify's search lane drops a queued search when a
//! newer one comes, and only the answer to the query sent last is shown (`App::search_pending`).
//! While the answer for what's typed is on its way, the dropdown keeps the earlier suggestions that
//! still match it, never another query's results as this one's.
//!
//! The results page keeps its own copy of its query's results, so typing a new query over it
//! doesn't change it until Enter.

use std::time::{Duration, Instant};

use egui::{pos2, vec2, CornerRadius, Id, Key, Modifiers, Rect, Sense, Stroke, Ui};
use serde_json::{json, Value};

use super::super::theme::sp;
use super::super::{search_key, Action, App, Page, PlayTarget, SEARCH_ID, SEARCH_KEEP};
use super::artists::type_label;
use super::icons::{self, Icon};
use super::{base, clock, hand, FS_HEAD, FS_PAGE, FS_ROW, FS_SMALL, PAD, match_range, regular, semibold, text, text_end, text_match, text_width, Focus, MenuPlay, RowAct, RowClick};
use crate::api::Req;
use crate::model::SearchResult;

/// How long typing has to pause before the dropdown asks for suggestions.
const DEBOUNCE: Duration = Duration::from_millis(150);
// The dropdown at the menus' scale (18e): 40-tall two-line rows, a 28 cover, 12-point titles.
const DROP_W: f32 = 340.0;
const DROP_ROW: f32 = 40.0;
const SEE_ALL_H: f32 = 34.0;
const SUGGESTIONS: usize = 5;
/// The results page: what the All view shows of each kind before Show all.
const ALL_SONGS: usize = 4;
const ALL_ALBUMS: usize = 3;
const ALL_ARTISTS: usize = 4;
const ALL_PLAYLISTS: usize = 4;
/// Songs: a cover of the setting's size (`list_cover()`, 18f) with 6 above and below.
fn song_cover() -> f32 {
    super::list_cover()
}
fn song_row() -> f32 {
    super::list_cover() + 12.0
}
/// Albums and playlists: Other releases' rows.
const RELEASE_ROW: f32 = 40.0;
const RELEASE_COVER: f32 = 32.0;
const ARTIST_ROW: f32 = 36.0;
/// From the top of the page to the first section (title and pills above it).
const SECTIONS_Y: f32 = 64.0;
/// A section's heading, down to the line under it.
const HEADING: f32 = 22.0;
/// After a section's rows: its Show all line and the gap to the next heading.
const SECTION_END: f32 = 30.0;

/// The type pills over the results.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Kind {
    #[default]
    All,
    Songs,
    Albums,
    Artists,
    Playlists,
}

impl Kind {
    const PILLS: [Kind; 5] = [Kind::All, Kind::Songs, Kind::Albums, Kind::Artists, Kind::Playlists];

    fn label(self) -> &'static str {
        match self {
            Kind::All => "All",
            Kind::Songs => "Songs",
            Kind::Albums => "Albums",
            Kind::Artists => "Artists",
            Kind::Playlists => "Playlists",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum What {
    Song,
    Album,
    Artist,
}

/// One row of the dropdown.
#[derive(Clone, Debug)]
struct Suggestion {
    what: What,
    id: String,
    uri: String,
    title: String,
    sub: String,
    /// A song's length.
    time: String,
    image: Option<String>,
}

/// What the dropdown shows for the text in the field.
enum Shown {
    NoMatches,
    /// Suggestions (possibly none yet), then See all results.
    List(Vec<Suggestion>),
}

#[derive(Default)]
pub struct SearchState {
    /// The dropdown is open.
    open: bool,
    highlight: Option<usize>,
    /// The field's text as of the last frame: a change is typing.
    last_text: String,
    /// When the text last changed, while the suggestions for it haven't been asked for.
    typed_at: Option<Instant>,
    /// Which list had the focus before the dropdown took it.
    focus_before: Option<Focus>,
    /// Suggestions built from the results for `sugg_key` (a `search_key`), and whether those
    /// results had nothing at all.
    sugg_key: Option<String>,
    sugg: Vec<Suggestion>,
    sugg_none: bool,
    field: Option<Rect>,
    /// The dropdown as last drawn: a click on it keeps it open while the field lets go.
    drop_rect: Option<Rect>,
    /// The results page: its query, its copy of the results, the pill, the selected song.
    page_query: String,
    page_result: Option<(String, SearchResult)>,
    kind: Kind,
    sel: Option<String>,
}

impl SearchState {
    /// Enter (or See all results): the results page shows `q`.
    pub fn show_results(&mut self, q: &str) {
        if search_key(q) != search_key(&self.page_query) {
            self.kind = Kind::All;
            self.sel = None;
        }
        self.page_query = q.to_string();
        self.close();
    }

    fn close(&mut self) {
        self.open = false;
        self.highlight = None;
        self.typed_at = None;
    }

    pub fn control_state(&self) -> Value {
        json!({
            "open": self.open,
            "last_text": self.last_text,
            "typed": self.typed_at.is_some(),
            "highlight": self.highlight,
            "suggestions": self.sugg.iter().map(|s| json!([format!("{:?}", s.what), s.title])).collect::<Vec<_>>(),
            "suggestions_for": self.sugg_key,
            "page_query": self.page_query,
            "page_loaded": self.page_result.is_some(),
            "kind": self.kind.label(),
        })
    }
}

/// The dropdown's rows from one query's results: the best match first (an artist or album named
/// exactly what was typed, otherwise the top song), then albums, songs and artists. Two songs, two
/// albums and an artist, topped up from songs, then albums, then artists when a kind has fewer.
fn suggestions(r: &SearchResult, q: &str) -> Vec<Suggestion> {
    let songs: Vec<_> = r.tracks.iter().flat_map(|p| p.items.iter()).filter(|t| !t.uri.is_empty()).collect();
    let albums: Vec<_> = r.albums.iter().flat_map(|p| p.items.iter().flatten()).filter(|a| a.id.is_some()).collect();
    let artists: Vec<_> = r.artists.iter().flat_map(|p| p.items.iter().flatten()).filter(|a| !a.id.is_empty()).collect();
    let key = search_key(q);
    let lead = if let Some(i) = artists.iter().position(|a| search_key(&a.name) == key) {
        Some((What::Artist, i))
    } else if let Some(i) = albums.iter().position(|a| search_key(&a.name) == key) {
        Some((What::Album, i))
    } else if !songs.is_empty() {
        Some((What::Song, 0))
    } else if !albums.is_empty() {
        Some((What::Album, 0))
    } else if !artists.is_empty() {
        Some((What::Artist, 0))
    } else {
        None
    };
    let have = [songs.len(), albums.len(), artists.len()];
    let mut quota = [2.min(have[0]), 2.min(have[1]), 1.min(have[2])];
    'top_up: while quota.iter().sum::<usize>() < SUGGESTIONS {
        for k in 0..3 {
            if quota[k] < have[k] {
                quota[k] += 1;
                continue 'top_up;
            }
        }
        break;
    }
    // Each kind's picks, the lead first when it's of that kind.
    let picks = |what: What, k: usize| -> Vec<usize> {
        let first = lead.filter(|(w, _)| *w == what).map(|(_, i)| i);
        first.into_iter().chain((0..have[k]).filter(|i| Some(*i) != first)).take(quota[k]).collect()
    };
    let song = |i: usize| {
        let t = songs[i];
        Suggestion {
            what: What::Song,
            id: t.id.clone().unwrap_or_default(),
            uri: t.uri.clone(),
            title: t.name.clone(),
            sub: ["Song".to_string(), t.artists_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "),
            time: clock(t.duration_ms),
            image: t.cover(300).map(str::to_string),
        }
    };
    let album = |i: usize| {
        let a = albums[i];
        Suggestion {
            what: What::Album,
            id: a.id.clone().unwrap_or_default(),
            uri: a.uri.clone().unwrap_or_default(),
            title: a.name.clone(),
            sub: [type_label(a).to_string(), a.artists_str(), a.year().to_string()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "),
            time: String::new(),
            image: a.cover(300).map(str::to_string),
        }
    };
    let artist = |i: usize| {
        let a = artists[i];
        Suggestion { what: What::Artist, id: a.id.clone(), uri: a.uri.clone(), title: a.name.clone(), sub: "Artist".into(), time: String::new(), image: a.cover(160).map(str::to_string) }
    };
    let make = |what: What, i: usize| match what {
        What::Song => song(i),
        What::Album => album(i),
        What::Artist => artist(i),
    };
    let mut out: Vec<Suggestion> = lead.map(|(w, i)| make(w, i)).into_iter().collect();
    for (what, k) in [(What::Album, 1), (What::Song, 0), (What::Artist, 2)] {
        for i in picks(what, k) {
            if lead != Some((what, i)) {
                out.push(make(what, i));
            }
        }
    }
    out
}

fn nothing_found(r: &SearchResult) -> bool {
    r.tracks.as_ref().is_none_or(|p| p.items.is_empty())
        && r.albums.as_ref().is_none_or(|p| p.items.iter().all(Option::is_none))
        && r.artists.as_ref().is_none_or(|p| p.items.iter().all(Option::is_none))
        && r.playlists.as_ref().is_none_or(|p| p.items.iter().all(Option::is_none))
}

fn is_link(q: &str) -> bool {
    q.contains("open.spotify.com/") || q.starts_with("spotify:")
}

impl App {
    // ------------------------------------------------------------------------------ field

    /// The title bar's search field: typing, ↓/↑/Enter for the dropdown, the clear button.
    pub(super) fn sp_search_field(&mut self, ui: &mut Ui, field: Rect) {
        let p = ui.painter().clone();
        let ctx = ui.ctx().clone();
        let id = Id::new(SEARCH_ID);
        self.sp.search.field = Some(field);
        // The dropdown's keys, before the text edit sees them (it would move its cursor).
        let (down, up, enter) = if ctx.memory(|m| m.has_focus(id)) {
            ui.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowDown), i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::Enter)))
        } else {
            (false, false, false)
        };

        let was_focused = ctx.memory(|m| m.has_focus(id));
        p.rect_filled(field, CornerRadius::same(3), sp::SEARCH_FIELD);
        if was_focused {
            p.rect_stroke(field, CornerRadius::same(3), Stroke::new(1.0, sp::SEARCH_FIELD_FOCUS), egui::StrokeKind::Inside);
        }
        let inner = Rect::from_min_max(pos2(field.min.x + 10.0, field.min.y + 2.0), pos2(field.max.x - 28.0, field.max.y - 2.0));
        let edit = egui::TextEdit::singleline(&mut self.search_query)
            .id(id)
            .frame(egui::Frame::NONE)
            .font(regular(12.5))
            .text_color(sp::TEXT)
            .hint_text(egui::RichText::new("Search songs, albums, artists").font(regular(12.5)).color(sp::TEXT_TERTIARY))
            .vertical_align(egui::Align::Center)
            .desired_width(inner.width());
        let resp = ui.put(inner, edit);
        if self.focus_search {
            resp.request_focus();
            self.focus_search = false;
        }
        // The memory, not `resp.has_focus()`: that also asks for window focus, which a scripted
        // run on a hidden desktop never has.
        let focused = ctx.memory(|m| m.has_focus(id));
        let q = self.search_query.trim().to_string();

        // Typing opens the dropdown and (once it pauses) asks for suggestions.
        if self.search_query != self.sp.search.last_text {
            self.sp.search.last_text = self.search_query.clone();
            self.sp.search.highlight = None;
            if q.is_empty() {
                self.sp.search.close();
            } else if focused {
                self.sp.search.open = true;
                self.sp.search.typed_at = Some(Instant::now());
            }
        }
        if resp.clicked() && !q.is_empty() {
            self.sp.search.open = true;
        }
        if let Some(at) = self.sp.search.typed_at {
            let left = DEBOUNCE.saturating_sub(at.elapsed());
            if left.is_zero() {
                self.sp.search.typed_at = None;
                self.sp_search_suggest(&q);
            } else {
                ctx.request_repaint_after(left);
            }
        }

        // ↓ opens the dropdown or moves the highlight down; ↑ moves it up, off the top to none.
        if focused && (down || up || enter) {
            let n = match self.sp_search_shown(&q) {
                Shown::List(v) => v.len(),
                Shown::NoMatches => 0,
            };
            let st = &mut self.sp.search;
            if down {
                if !st.open {
                    st.open = !q.is_empty();
                } else if n > 0 {
                    st.highlight = Some(st.highlight.map_or(0, |h| (h + 1).min(n - 1)));
                }
            }
            if up && st.open {
                st.highlight = match st.highlight {
                    Some(h) if h > 0 => Some(h - 1),
                    _ => None,
                };
            }
            if enter {
                let pick = match (st.open, st.highlight, self.sp_search_shown(&q)) {
                    (true, Some(h), Shown::List(v)) => v.get(h).cloned(),
                    _ => None,
                };
                match pick {
                    Some(s) => self.sp_search_open(&s),
                    None if !q.is_empty() => self.run_search(),
                    None => {}
                }
                ctx.memory_mut(|m| m.surrender_focus(id));
                self.sp.search.close();
            }
        }

        // Closed when the field lets go, unless the press or click is on the dropdown itself.
        if self.sp.search.open && !ctx.memory(|m| m.has_focus(id)) {
            let on_drop = self.sp.search.drop_rect.is_some_and(|r| {
                ctx.input(|i| (i.pointer.any_down() || i.pointer.any_released()) && i.pointer.interact_pos().is_some_and(|p| r.contains(p)))
            });
            if !on_drop {
                self.sp.search.close();
            }
        }
        // While it's open, the page and the queue keep their selections in gray.
        if self.sp.search.open && self.sp.focus != Focus::Search {
            self.sp.search.focus_before = Some(self.sp.focus);
            self.sp.focus = Focus::Search;
        } else if !self.sp.search.open && self.sp.focus == Focus::Search {
            self.sp.focus = self.sp.search.focus_before.take().unwrap_or_default();
        }

        let icon_c = pos2(field.max.x - 16.0, field.center().y);
        if self.search_query.is_empty() {
            icons::paint(&p, Icon::Search, icon_c, 0.85, sp::ICON_DIM);
        } else {
            let x = ui.interact(Rect::from_center_size(icon_c, vec2(20.0, 20.0)), Id::new("sp_search_clear"), Sense::click());
            hand(&x);
            icons::paint(&p, Icon::Close, icon_c, 0.7, if x.hovered() { sp::TEXT } else { sp::ICON_DIM });
            if x.clicked() {
                self.search_query.clear();
            }
        }
    }

    /// Asks for the suggestions for `q`, unless they're already shown, cached or on their way.
    fn sp_search_suggest(&mut self, q: &str) {
        if q.is_empty() || is_link(q) || !self.logged_in() {
            return;
        }
        let key = search_key(q);
        if self.search_result_for.as_deref().map(search_key).as_deref() == Some(key.as_str()) {
            return;
        }
        if let Some(c) = self.search_cache.get_mut(&key) {
            if c.at.elapsed() < SEARCH_KEEP {
                c.used = Instant::now();
                self.search_result = Some(c.result.clone());
                self.search_result_for = Some(q.to_string());
                return;
            }
        }
        if self.search_pending.as_deref() == Some(q) {
            return;
        }
        self.search_refreshing.clear();
        self.search_retry = None;
        self.search_retries = 0;
        self.search_loading = true;
        self.search_pending = Some(q.to_string());
        self.api.send(Req::Search(q.to_string()));
    }

    /// What the dropdown shows for `q`: its own suggestions once they've come, until then the
    /// earlier ones that still match what's typed.
    fn sp_search_shown(&mut self, q: &str) -> Shown {
        if let (Some(f), Some(r)) = (&self.search_result_for, &self.search_result) {
            let k = search_key(f);
            if self.sp.search.sugg_key.as_deref() != Some(k.as_str()) {
                self.sp.search.sugg = suggestions(r, f);
                self.sp.search.sugg_none = nothing_found(r);
                self.sp.search.sugg_key = Some(k);
            }
        }
        let st = &self.sp.search;
        if st.sugg_key.as_deref() == Some(search_key(q).as_str()) {
            if st.sugg_none {
                return Shown::NoMatches;
            }
            return Shown::List(st.sugg.clone());
        }
        Shown::List(st.sugg.iter().filter(|s| match_range(&s.title, q).is_some()).cloned().collect())
    }

    /// Opens a suggestion: a song's page, an album, an artist's page. Never plays.
    fn sp_search_open(&mut self, s: &Suggestion) {
        if s.id.is_empty() {
            return;
        }
        self.go(match s.what {
            What::Song => Page::Track(s.id.clone()),
            What::Album => Page::Album(s.id.clone()),
            What::Artist => Page::Artist(s.id.clone()),
        });
    }

    // ------------------------------------------------------------------------------ dropdown

    pub(super) fn sp_search_dropdown(&mut self, ctx: &egui::Context) {
        let Some(field) = self.sp.search.field.filter(|_| self.sp.search.open) else {
            self.sp.search.drop_rect = None;
            return;
        };
        let q = self.search_query.trim().to_string();
        let shown = self.sp_search_shown(&q);
        let h = match &shown {
            Shown::NoMatches => 56.0,
            Shown::List(v) if v.is_empty() => SEE_ALL_H,
            Shown::List(v) => 6.0 + v.len() as f32 * DROP_ROW + 1.0 + SEE_ALL_H,
        };
        let at = pos2(field.min.x, field.max.y + 5.0);
        let now_uri = self.player.now.as_ref().map(|n| n.uri.clone());
        let highlight = self.sp.search.highlight;
        let mut pick: Option<Suggestion> = None;
        let mut see_all = false;
        let area = egui::Area::new(Id::new("sp_search_dropdown")).order(egui::Order::Foreground).fixed_pos(at).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(DROP_W, h), Sense::hover());
            let p = ui.painter().clone();
            let (x, y, w) = (rect.min.x, rect.min.y, rect.width());
            for (n, c) in sp::POPUP_SHADOW.iter().enumerate() {
                let n = n as f32;
                p.rect_filled(Rect::from_min_size(pos2(x - 2.0 + n, y + 2.0 + n), vec2(w + 4.0 - 2.0 * n, h + 2.0)), CornerRadius::same(4), *c);
            }
            p.rect_filled(rect, CornerRadius::same(3), sp::SURFACE_POPUP);
            p.rect_stroke(rect, CornerRadius::same(3), Stroke::new(1.0, sp::POPUP_EDGE), egui::StrokeKind::Inside);
            let list = match shown {
                Shown::NoMatches => {
                    text(&p, x + 13.0, y + 23.0, &format!("Nothing matches “{q}”"), regular(12.0), sp::TEXT, w - 26.0);
                    text(&p, x + 13.0, y + 40.0, "Check the spelling, or try fewer words.", regular(10.5), sp::TEXT_SECONDARY, w - 26.0);
                    return;
                }
                Shown::List(v) => v,
            };
            let mut yy = y + 3.0;
            for (n, s) in list.iter().enumerate() {
                let row = Rect::from_min_size(pos2(x + 3.0, yy), vec2(w - 6.0, DROP_ROW));
                let resp = ui.interact(row, Id::new(("sp_suggestion", n)), Sense::click());
                hand(&resp);
                let on = highlight == Some(n);
                if on {
                    p.rect_filled(row, CornerRadius::same(2), sp::ACCENT_SELECTION);
                } else if resp.hovered() {
                    p.rect_filled(row, CornerRadius::same(2), sp::MENU_HOVER);
                }
                let cs = 28.0;
                let cov = Rect::from_min_size(pos2(x + 9.0, yy + 6.0), vec2(cs, cs));
                match s.what {
                    What::Song => self.cover_in(ui, s.image.as_deref(), cov, 0),
                    What::Album => {
                        // The record peeking out of its sleeve: an album can't pass for a song.
                        let r = cs * 0.47;
                        let c = pos2(cov.min.x + cs * 0.78, cov.center().y);
                        p.circle(c, r, sp::SLEEVE_DISC, Stroke::new(0.8, sp::SLEEVE_EDGE));
                        p.circle_stroke(c, r * 0.62, Stroke::new(0.8, sp::SLEEVE_GROOVE));
                        self.cover_in(ui, s.image.as_deref(), cov, 0);
                    }
                    What::Artist => self.sp_artist_badge(ui, s.image.as_deref(), &s.title, pos2(x + 23.0, yy + DROP_ROW / 2.0), 14.0),
                }
                let playing = s.what == What::Song && now_uri.as_deref() == Some(s.uri.as_str());
                let title_c = if playing { sp::accent_playing() } else if on { sp::SELECTION_TEXT } else { sp::TEXT };
                let room = w - 50.0 - if s.time.is_empty() { 12.0 } else { 52.0 };
                text_match(&p, x + 50.0, yy + 17.5, &s.title, &q, 12.0, title_c, room);
                text(&p, x + 50.0, yy + 31.0, &s.sub, regular(10.0), if on { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_SECONDARY }, room);
                if !s.time.is_empty() {
                    let c = if playing { sp::accent_playing() } else if on { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_TERTIARY };
                    text_end(&p, x + w - 11.0, yy + 24.0, &s.time, regular(10.0), c);
                }
                if resp.clicked() {
                    pick = Some(s.clone());
                }
                yy += DROP_ROW;
            }
            if list.is_empty() {
                yy = y;
            } else {
                yy += 3.0;
                p.rect_filled(Rect::from_min_size(pos2(x + 1.0, yy), vec2(w - 2.0, 1.0)), CornerRadius::ZERO, sp::POPUP_LINE);
            }
            let row = Rect::from_min_max(pos2(x + 1.0, yy + 1.0), pos2(x + w - 1.0, (yy + SEE_ALL_H).min(rect.max.y - 1.0)));
            let resp = ui.interact(row, Id::new("sp_search_see_all"), Sense::click());
            hand(&resp);
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(2), sp::MENU_HOVER);
            }
            icons::paint(&p, Icon::Search, pos2(x + 23.0, yy + SEE_ALL_H / 2.0), 0.6, sp::TEXT_SECONDARY);
            text(&p, x + 50.0, base(yy, SEE_ALL_H, 11.0), &format!("See all results for “{q}”"), regular(11.0), sp::TEXT_SECONDARY, w - 50.0 - 52.0);
            // Enter means See all results only while nothing is highlighted.
            if highlight.is_none() {
                let hint = Rect::from_min_size(pos2(x + w - 44.0, yy + 9.0), vec2(34.0, 16.0));
                p.rect_filled(hint, CornerRadius::same(2), sp::CHIP);
                let tw = text_width(&p, "Enter", regular(9.0));
                text(&p, hint.center().x - tw / 2.0, base(hint.min.y, 16.0, 9.0), "Enter", regular(9.0), sp::TEXT_SECONDARY, 34.0);
            }
            see_all = resp.clicked();
        });
        self.sp.search.drop_rect = Some(area.response.rect);
        if pick.is_some() || see_all {
            ctx.memory_mut(|m| m.surrender_focus(Id::new(SEARCH_ID)));
            match pick {
                Some(s) => self.sp_search_open(&s),
                None => self.run_search(),
            }
            self.sp.search.close();
        }
    }

    // ------------------------------------------------------------------------------ results page

    /// `Page::Search`: all results for the query last searched with Enter (mockups 09 and 10).
    pub(in crate::app) fn sp_search_page(&mut self, ui: &mut Ui, rect: Rect) {
        let q = self.sp.search.page_query.clone();
        let left = rect.min.x + PAD;
        if q.is_empty() {
            text(ui.painter(), left, rect.min.y + 28.0, "Search for songs, albums and artists in the field above.", regular(FS_ROW), sp::TEXT_TERTIARY, rect.width() - 2.0 * PAD);
            return;
        }
        let key = search_key(&q);
        if self.sp.search.page_result.as_ref().map(|(k, _)| k) != Some(&key) && self.search_result_for.as_deref().map(search_key).as_deref() == Some(key.as_str()) {
            self.sp.search.page_result = self.search_result.clone().map(|r| (key.clone(), r));
        }
        let result = self.sp.search.page_result.take().filter(|(k, _)| *k == key).map(|(_, r)| r);
        let waiting = result.is_none() && self.search_pending.as_deref().map(search_key).as_deref() == Some(key.as_str());
        let kind = self.sp.search.kind;

        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        child.set_clip_rect(rect);
        let mut retry = false;
        egui::ScrollArea::vertical().id_salt(("sp_search", key.as_str(), kind.label())).auto_shrink([false, false]).show_viewport(&mut child, |ui, vp| {
            let o = ui.max_rect().min;
            let height = self.sp_search_results(ui, o, vp, &q, result.as_ref(), waiting, &mut retry);
            ui.set_min_height(height);
        });
        if let Some(r) = result {
            self.sp.search.page_result = Some((key, r));
        }
        if retry {
            self.search_query = q;
            self.run_search();
        }
    }

    /// Draws the results (or their placeholders) at `o`; returns the content's height.
    #[allow(clippy::too_many_arguments)]
    fn sp_search_results(&mut self, ui: &mut Ui, o: egui::Pos2, vp: Rect, q: &str, result: Option<&SearchResult>, waiting: bool, retry: &mut bool) -> f32 {
        let p = ui.painter().clone();
        let width = ui.max_rect().width();
        let cov_x = PAD;
        let rx = width - PAD;
        let vis = |y0: f32, y1: f32| y1 >= vp.min.y && y0 <= vp.max.y;
        let kind = self.sp.search.kind;

        text(&p, o.x + cov_x, o.y + 24.0, &format!("Results for “{q}”"), regular(FS_PAGE), sp::TEXT, rx - cov_x);
        let mut x = o.x + cov_x;
        for k in Kind::PILLS {
            let lw = text_width(&p, k.label(), regular(FS_SMALL));
            let pill = Rect::from_min_size(pos2(x, o.y + 34.0), vec2(lw + 18.0, 18.0));
            let resp = ui.interact(pill, Id::new(("sp_search_pill", k.label())), Sense::click());
            hand(&resp);
            let on = kind == k;
            p.rect_filled(pill, CornerRadius::same(9), if on { sp::PILL_ON } else { sp::PILL });
            text(&p, pill.min.x + 9.0, base(pill.min.y, 18.0, FS_SMALL), k.label(), regular(FS_SMALL), if on { sp::PILL_TEXT_ON } else { sp::PILL_TEXT }, lw + 2.0);
            if resp.clicked() {
                self.sp.search.kind = k;
            }
            x = pill.max.x + 6.0;
        }

        // Columns of the song rows: Title after the cover and the playing gutter, then Artist and
        // Album 260 and 430 parts in of 672 across what's left before the time (the shares the
        // mockup drew before 18e, kept as the page's width changes).
        let c_title = cov_x + song_cover() + 26.0;
        let col_time = rx - 24.0;
        let span = (col_time - 40.0 - c_title).max(210.0);
        let c_artist = c_title + span * (260.0 / 672.0);
        let c_album = c_artist + span * (170.0 / 672.0);
        let tx = cov_x + RELEASE_COVER + 12.0;
        let mut y = SECTIONS_Y;
        let heading = |y: f32, label: &str| {
            if vis(o.y + y, o.y + y + HEADING) {
                text(&p, o.x + cov_x, o.y + y + 13.0, label, semibold(FS_HEAD), sp::TEXT, 300.0);
                p.rect_filled(Rect::from_min_max(pos2(o.x + cov_x, o.y + y + 21.0), pos2(o.x + rx, o.y + y + 22.0)), CornerRadius::ZERO, sp::LINE);
            }
        };
        let line = |y: f32| p.rect_filled(Rect::from_min_max(pos2(o.x + cov_x, o.y + y), pos2(o.x + rx, o.y + y + 1.0)), CornerRadius::ZERO, sp::LINE);
        let bar = |x: f32, y: f32, w: f32| p.rect_filled(Rect::from_min_size(pos2(o.x + x, o.y + y), vec2(w, 7.0)), CornerRadius::same(2), sp::PLACEHOLDER);

        let Some(r) = result else {
            if waiting {
                // Loading: the All view's shape, in quiet placeholders.
                heading(y, "Songs");
                y += HEADING;
                for (k, tw) in [110.0, 106.0, 124.0, 96.0].into_iter().enumerate() {
                    let ry = y + k as f32 * song_row();
                    p.rect_filled(Rect::from_min_size(pos2(o.x + cov_x, o.y + ry + 6.0), vec2(song_cover(), song_cover())), CornerRadius::same(2), sp::FIELD);
                    bar(c_title, ry + 13.5, tw);
                    bar(c_artist, ry + 13.5, 63.0);
                    bar(c_album, ry + 13.5, 77.0);
                    bar(col_time - 6.0, ry + 13.5, 21.0);
                    line(ry + song_row());
                }
                y += 4.0 * song_row() + SECTION_END;
                heading(y, "Albums");
                y += HEADING;
                for k in 0..3 {
                    let ry = y + k as f32 * RELEASE_ROW;
                    p.rect_filled(Rect::from_min_size(pos2(o.x + cov_x, o.y + ry + 4.0), vec2(RELEASE_COVER, RELEASE_COVER)), CornerRadius::same(2), sp::FIELD);
                    bar(tx, ry + 11.0, 105.0);
                    bar(tx, ry + 25.0, 147.0);
                    line(ry + RELEASE_ROW);
                }
                y += 3.0 * RELEASE_ROW + SECTION_END;
                heading(y, "Artists");
                y += HEADING;
                for k in 0..2 {
                    let ry = y + k as f32 * ARTIST_ROW;
                    p.circle_filled(pos2(o.x + cov_x + 16.0, o.y + ry + 18.0), 14.0, sp::FIELD);
                    bar(tx, ry + 15.0, 84.0);
                    line(ry + ARTIST_ROW);
                }
                return y + 2.0 * ARTIST_ROW + 16.0;
            }
            let t = text(&p, o.x + cov_x, o.y + SECTIONS_Y + 13.0, &format!("Couldn't search for “{q}”."), regular(FS_ROW), sp::TEXT_TERTIARY, 500.0);
            let b = text(&p, t.max.x + 7.0, o.y + SECTIONS_Y + 13.0, "Retry", regular(FS_ROW), sp::TEXT, 120.0);
            let resp = ui.interact(b.expand(4.0), Id::new("sp_search_retry"), Sense::click());
            hand(&resp);
            *retry = resp.clicked();
            return SECTIONS_Y + 28.0;
        };

        let songs: Vec<_> = r.tracks.iter().flat_map(|p| p.items.iter()).filter(|t| !t.uri.is_empty()).collect();
        let albums: Vec<_> = r.albums.iter().flat_map(|p| p.items.iter().flatten()).filter(|a| a.id.is_some()).collect();
        let artists: Vec<_> = r.artists.iter().flat_map(|p| p.items.iter().flatten()).filter(|a| !a.id.is_empty()).collect();
        let playlists: Vec<_> = r.playlists.iter().flat_map(|p| p.items.iter().flatten()).filter(|p| !p.id.is_empty()).collect();
        let all = kind == Kind::All;
        let shown = |k: Kind, n: usize, cap: usize| if all { n.min(cap) } else if kind == k { n } else { 0 };
        let n_songs = shown(Kind::Songs, songs.len(), ALL_SONGS);
        let n_albums = shown(Kind::Albums, albums.len(), ALL_ALBUMS);
        let n_artists = shown(Kind::Artists, artists.len(), ALL_ARTISTS);
        let n_playlists = shown(Kind::Playlists, playlists.len(), ALL_PLAYLISTS);
        if n_songs + n_albums + n_artists + n_playlists == 0 {
            let what = match kind {
                Kind::All => "Nothing",
                Kind::Songs => "No songs",
                Kind::Albums => "No albums",
                Kind::Artists => "No artists",
                Kind::Playlists => "No playlists",
            };
            text(&p, o.x + cov_x, o.y + SECTIONS_Y + 13.0, &format!("{what} matches “{q}”."), regular(FS_ROW), sp::TEXT_TERTIARY, rx - cov_x);
            return SECTIONS_Y + 28.0;
        }
        let now_uri = self.player.now.as_ref().map(|n| n.uri.clone());
        let focus = self.sp.focus;
        let mut show_all: Option<Kind> = None;
        let mut go: Option<Page> = None;
        let mut save: Option<(String, bool)> = None;
        let mut picked: Option<(usize, RowClick)> = None;
        // Show all under a section of the All view, when it has more than it shows.
        let mut more = |ui: &mut Ui, y: f32, x: f32, k: Kind, label: &str, n: usize, total: usize| {
            if all && total > n && vis(o.y + y, o.y + y + SECTION_END) {
                let t = text(&p, o.x + x, o.y + y + 16.0, label, regular(FS_ROW), sp::TEXT_SECONDARY, 300.0);
                icons::paint(&p, Icon::ChevronDown, pos2(t.max.x + 8.0, o.y + y + 12.5), 0.75, sp::TEXT_SECONDARY);
                let resp = ui.interact(Rect::from_min_max(t.min - vec2(3.0, 3.0), pos2(t.max.x + 12.0, t.max.y + 3.0)), Id::new(("sp_search_more", label)), Sense::click());
                hand(&resp);
                if resp.clicked() {
                    show_all = Some(k);
                }
            }
        };

        if n_songs > 0 {
            heading(y, "Songs");
            y += HEADING;
            for (i, t) in songs.iter().take(n_songs).enumerate() {
                let ry = y + i as f32 * song_row();
                if !vis(o.y + ry, o.y + ry + song_row()) {
                    continue;
                }
                let row = Rect::from_min_max(pos2(o.x + cov_x + song_cover() + 6.0, o.y + ry + 3.0), pos2(o.x + rx, o.y + ry + song_row() - 3.0));
                let resp = ui.interact(row, Id::new(("sp_search_song", i, &t.uri)), Sense::click());
                let sel = self.sp.search.sel.as_deref() == Some(t.uri.as_str()) || self.sp.picks.has("search", i);
                if sel {
                    p.rect_filled(row, CornerRadius::same(2), if focus == Focus::Page { sp::ACCENT_SELECTION } else { sp::SELECTION_INACTIVE });
                }
                self.song_row_hover(ui, &p, row, row, sel, false);
                let st = sel && focus == Focus::Page;
                let second = if st { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_SECONDARY };
                let playing = now_uri.as_deref() == Some(t.uri.as_str());
                self.cover_in(ui, t.cover(300), Rect::from_min_size(pos2(o.x + cov_x, o.y + ry + 6.0), vec2(song_cover(), song_cover())), 0);
                if playing {
                    icons::paint(&p, Icon::Speaker, pos2(o.x + cov_x + song_cover() + 13.0, o.y + ry + song_row() / 2.0), 0.6, sp::accent_playing());
                }
                let by = base(o.y + ry, song_row(), FS_ROW);
                let title_c = if playing { sp::accent_playing() } else if st { sp::SELECTION_TEXT } else { sp::TEXT };
                text_match(&p, o.x + c_title, by, &t.name, q, FS_ROW, title_c, c_artist - c_title - 12.0);
                text(&p, o.x + c_artist, by, &t.artists_str(), regular(FS_ROW), second, c_album - c_artist - 12.0);
                text(&p, o.x + c_album, by, t.album_name(), regular(FS_ROW), second, col_time - c_album - 40.0);
                if t.id.as_ref().is_some_and(|id| self.liked_set.contains(id)) {
                    icons::paint(&p, Icon::Heart, pos2(o.x + col_time - 22.0, o.y + ry + song_row() / 2.0), 0.6, sp::accent_liked());
                }
                text_end(&p, o.x + col_time + 16.0, by, &clock(t.duration_ms), regular(FS_ROW), if playing { sp::accent_playing() } else { second });
                line(ry + song_row());
                if let Some(click) = self.song_click(&resp) {
                    picked = Some((i, click));
                }
                hand(&resp);
            }
            y += n_songs as f32 * song_row();
            if all {
                more(ui, y, c_title, Kind::Songs, "Show all songs", n_songs, songs.len());
                y += SECTION_END;
            }
        }

        if n_albums > 0 {
            heading(y, "Albums");
            y += HEADING;
            for (i, a) in albums.iter().take(n_albums).enumerate() {
                let ry = y + i as f32 * RELEASE_ROW;
                if !vis(o.y + ry, o.y + ry + RELEASE_ROW) {
                    continue;
                }
                let id = a.id.clone().unwrap_or_default();
                let row = Rect::from_min_max(pos2(o.x + cov_x, o.y + ry + 3.0), pos2(o.x + rx - 28.0, o.y + ry + RELEASE_ROW - 3.0));
                let resp = ui.interact(row, Id::new(("sp_search_album", &id)), Sense::click());
                hand(&resp);
                self.cover_in(ui, a.cover(300), Rect::from_min_size(pos2(o.x + cov_x, o.y + ry + 4.0), vec2(RELEASE_COVER, RELEASE_COVER)), 0);
                text_match(&p, o.x + tx, o.y + ry + 17.5, &a.name, q, FS_ROW, sp::TEXT, rx - tx - 40.0);
                let sub: Vec<String> = [type_label(a).to_string(), a.artists_str(), a.year().to_string()].into_iter().filter(|s| !s.is_empty()).collect();
                text(&p, o.x + tx, o.y + ry + 31.0, &sub.join(" · "), regular(FS_ROW), sp::TEXT_SECONDARY, rx - tx - 40.0);
                // + saves it; the check says it's in your library (a click takes it out).
                let saved = self.saved_albums.iter().any(|s| s.id == id);
                let c = pos2(o.x + rx - 10.0, o.y + ry + RELEASE_ROW / 2.0);
                let b = ui.interact(Rect::from_center_size(c, vec2(20.0, 20.0)), Id::new(("sp_search_save", &id)), Sense::click());
                hand(&b);
                if saved {
                    p.circle(c, 8.0, sp::SAVED_FILL, Stroke::new(1.0, sp::SAVE_RING));
                    icons::paint(&p, Icon::Check, c, 0.7, sp::SAVED_CHECK);
                } else {
                    p.circle_stroke(c, 8.0, Stroke::new(1.0, if b.hovered() { sp::SAVE_PLUS } else { sp::SAVE_RING }));
                    icons::paint(&p, Icon::Plus, c, 0.5, sp::SAVE_PLUS);
                }
                line(ry + RELEASE_ROW);
                if b.clicked() {
                    // Its facts go where Other releases keeps them, so it joins Saved albums at once.
                    self.sp.artists.refs.entry(id.clone()).or_insert_with(|| (*a).clone());
                    save = Some((id, !saved));
                } else if resp.clicked() {
                    go = Some(Page::Album(id));
                }
            }
            y += n_albums as f32 * RELEASE_ROW;
            if all {
                more(ui, y, tx, Kind::Albums, "Show all albums", n_albums, albums.len());
                y += SECTION_END;
            }
        }

        if n_artists > 0 {
            heading(y, "Artists");
            y += HEADING;
            for (i, a) in artists.iter().take(n_artists).enumerate() {
                let ry = y + i as f32 * ARTIST_ROW;
                if !vis(o.y + ry, o.y + ry + ARTIST_ROW) {
                    continue;
                }
                let row = Rect::from_min_max(pos2(o.x + cov_x, o.y + ry + 2.0), pos2(o.x + rx, o.y + ry + ARTIST_ROW - 2.0));
                let resp = ui.interact(row, Id::new(("sp_search_artist", &a.id)), Sense::click());
                hand(&resp);
                self.sp_artist_badge(ui, a.cover(160), &a.name, pos2(o.x + cov_x + 16.0, o.y + ry + 18.0), 14.0);
                text_match(&p, o.x + tx, o.y + ry + 16.0, &a.name, q, FS_ROW, sp::TEXT, rx - tx - 12.0);
                text(&p, o.x + tx, o.y + ry + 29.0, "Artist", regular(FS_ROW), sp::TEXT_SECONDARY, 200.0);
                line(ry + ARTIST_ROW);
                if resp.clicked() {
                    go = Some(Page::Artist(a.id.clone()));
                }
            }
            y += n_artists as f32 * ARTIST_ROW;
            if all {
                more(ui, y, tx, Kind::Artists, "Show all artists", n_artists, artists.len());
                y += SECTION_END;
            }
        }

        if n_playlists > 0 {
            heading(y, "Playlists");
            y += HEADING;
            for (i, pl) in playlists.iter().take(n_playlists).enumerate() {
                let ry = y + i as f32 * RELEASE_ROW;
                if !vis(o.y + ry, o.y + ry + RELEASE_ROW) {
                    continue;
                }
                let row = Rect::from_min_max(pos2(o.x + cov_x, o.y + ry + 3.0), pos2(o.x + rx, o.y + ry + RELEASE_ROW - 3.0));
                let resp = ui.interact(row, Id::new(("sp_search_playlist", &pl.id)), Sense::click());
                hand(&resp);
                self.cover_in(ui, pl.cover(300), Rect::from_min_size(pos2(o.x + cov_x, o.y + ry + 4.0), vec2(RELEASE_COVER, RELEASE_COVER)), 0);
                text_match(&p, o.x + tx, o.y + ry + 17.5, &pl.name, q, FS_ROW, sp::TEXT, rx - tx - 12.0);
                let sub: Vec<&str> = ["Playlist", pl.owner_name()].into_iter().filter(|s| !s.is_empty()).collect();
                text(&p, o.x + tx, o.y + ry + 31.0, &sub.join(" · "), regular(FS_ROW), sp::TEXT_SECONDARY, rx - tx - 12.0);
                line(ry + RELEASE_ROW);
                if resp.clicked() {
                    go = Some(Page::Playlist(pl.id.clone()));
                }
            }
            y += n_playlists as f32 * RELEASE_ROW;
            if all {
                more(ui, y, tx, Kind::Playlists, "Show all playlists", n_playlists, playlists.len());
                y += SECTION_END;
            }
        }

        // A double-click (a click in single-click mode) plays the song from its album (the album is
        // what's playing from then).
        if let Some((i, click)) = picked {
            let t = songs[i].clone();
            self.sp.focus = Focus::Page;
            let shuffle = self.player.shuffle;
            let target = match t.album.as_ref().and_then(|a| a.uri.clone()).filter(|u| !u.is_empty()) {
                Some(uri) => PlayTarget::Context { uri, track_uri: Some(t.uri.clone()), index: None, shuffle },
                None => PlayTarget::Tracks { uris: vec![t.uri.clone()], index: Some(0), shuffle, context: None },
            };
            let all: Vec<String> = songs.iter().take(n_songs).map(|t| t.uri.clone()).collect();
            let act = self.sp_row_click("search", i, &t.uri, click, move |_| all);
            match act {
                RowAct::Keep => {}
                RowAct::Deselect => {
                    if self.sp.search.sel.as_deref() == Some(t.uri.as_str()) {
                        self.sp.search.sel = None;
                    }
                }
                _ => self.sp.search.sel = Some(t.uri.clone()),
            }
            match act {
                RowAct::Play => self.actions.push(Action::Play(target)),
                RowAct::Menu(at) => {
                    let ctx = ui.ctx().clone();
                    self.sp_open_track_menu(&ctx, at, "search", t, Some(MenuPlay::Target(target)));
                }
                _ => {}
            }
        }
        if let Some(k) = show_all {
            self.sp.search.kind = k;
        }
        if let Some((id, on)) = save {
            self.actions.push(Action::SaveAlbum(id, on));
        }
        if let Some(page) = go {
            self.go(page);
        }
        y + if all { 0.0 } else { PAD }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AlbumRef, Artist, Paging, Track};

    fn result(songs: &[&str], albums: &[&str], artists: &[&str]) -> SearchResult {
        let tracks = songs.iter().enumerate().map(|(i, n)| Track { id: Some(format!("t{i}")), uri: format!("spotify:track:t{i}"), name: n.to_string(), ..Default::default() }).collect::<Vec<_>>();
        let albums = albums.iter().enumerate().map(|(i, n)| Some(AlbumRef { id: Some(format!("a{i}")), name: n.to_string(), ..Default::default() })).collect::<Vec<_>>();
        let artists = artists.iter().enumerate().map(|(i, n)| Some(Artist { id: format!("r{i}"), name: n.to_string(), ..Default::default() })).collect::<Vec<_>>();
        SearchResult {
            tracks: Some(Paging { total: tracks.len() as u32, items: tracks, next: None }),
            albums: Some(Paging { total: albums.len() as u32, items: albums, next: None }),
            artists: Some(Paging { total: artists.len() as u32, items: artists, next: None }),
            ..Default::default()
        }
    }

    fn order(s: &[Suggestion]) -> Vec<(What, &str)> {
        s.iter().map(|s| (s.what, s.title.as_str())).collect()
    }

    #[test]
    fn top_song_then_albums_songs_artist() {
        let r = result(&["Harbor Lights", "Harbor Wall", "Harbor Lights (Live)"], &["Harbor Lights", "Live at Harbor Hall", "Harbor Songs"], &["Harborline", "Harbor & Pine"]);
        assert_eq!(
            order(&suggestions(&r, "harbor")),
            vec![(What::Song, "Harbor Lights"), (What::Album, "Harbor Lights"), (What::Album, "Live at Harbor Hall"), (What::Song, "Harbor Wall"), (What::Artist, "Harborline")]
        );
    }

    #[test]
    fn exact_artist_leads_and_kinds_top_up() {
        let r = result(&["Okonkwo"], &[], &["Okon", "Okonomi", "Okon Trio"]);
        assert_eq!(order(&suggestions(&r, "okon")), vec![(What::Artist, "Okon"), (What::Song, "Okonkwo"), (What::Artist, "Okonomi"), (What::Artist, "Okon Trio")]);
    }

    #[test]
    fn match_is_case_insensitive_and_char_safe() {
        assert_eq!(match_range("Live at Harbor Hall", "harbor"), Some((8, 14)));
        assert_eq!(match_range("Maré Baixa", "RÉ b"), Some((2, 7)));
        assert_eq!(match_range("Harbor", "harbors"), None);
        assert_eq!(match_range("Harbor", "  "), None);
    }
}

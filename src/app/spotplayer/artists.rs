//! Artists (slice 10, locked mockups 04, 05 and 06). Your library is saved artists plus saved
//! albums, so the Artists page is the combined index (followed artists and everyone on a saved
//! album, "The" ignored) beside the page of the artist picked in it. Under the index's filter
//! (18b, mockups 39 and 40): a sort as Albums' (Name, Recently added: the newest of their saved
//! albums or liked songs, Most liked songs, Most albums; ties by name) and Followed, which keeps
//! only the artists you follow. The count is what the list shows.
//!
//! - Liked songs by the artist, most recently liked first: five, then Show all under the last.
//! - Saved albums: the Albums page's bands, with a smaller sleeve and without the artist's name.
//! - Other releases: everything else of theirs (albums, singles and EPs, compilations, albums
//!   they appear on), with type pills and Newest/Oldest. A click opens a release in place.
//!
//! Requests stay lazy and few, for artists with hundreds of releases: the discography is one
//! request (ids by group) sent when Other releases comes within a screen of the view; the
//! releases' names, covers and dates come in batches of up to 20, one batch in flight, for the
//! rows nearest the view; a release's songs only when it's opened; artist pictures in the index
//! in batches for the rows in view. Each group of the discography is newest first, so the page
//! merges them by date as far as the dates are known, and the rest wait as placeholders: rows
//! already placed never move when a batch arrives.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use egui::{pos2, vec2, CornerRadius, Id, Pos2, Rect, Sense, Ui};

use super::super::theme::sp;
use super::super::{Action, App, Page, PlayTarget, LIKED};
use super::albums::{band_height, BandFacts, BandOwner, BandStyle};
use super::icons::{self, Icon};
use super::{clock, hand, regular, semibold, text, text_end, text_width, Focus, MenuPlay, RowAct, RowClick};
use crate::api::Req;
use crate::model::{Album, AlbumRef, ReleaseGroups, Track};

const INDEX_W: f32 = 236.0;
/// From the index's top to its list: title, filter, then the sort and Followed (39).
const INDEX_TOP: f32 = 114.0;
const INDEX_ROW: f32 = 40.0;
/// The artist's own header, at the top of the page (it scrolls away).
const HEADER: f32 = 92.0;
/// The bar that keeps the artist named once the header has scrolled away.
const STICKY: f32 = 52.0;
/// Liked songs shown before Show all.
const LIKED_FIRST: usize = 5;
const LIKED_COVER: f32 = 40.0;
const LIKED_ROW: f32 = 32.0;
const LIKED_PAD: f32 = 6.0;
const BAND_COVER: f32 = 120.0;
const RELEASE_ROW: f32 = 72.0;
const RELEASE_COVER: f32 = 56.0;
const TRACK_ROW: f32 = 28.0;
/// Releases per metadata request.
const BATCH: usize = 20;
/// Artist pictures per request, for the index.
const THUMBS: usize = 50;
/// A batch that never answered stops blocking the next one after this long.
const STALE: Duration = Duration::from_secs(10);

/// The type pills over Other releases.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Kind {
    #[default]
    All,
    Albums,
    Singles,
    Compilations,
    AppearsOn,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Kind::All => "All",
            Kind::Albums => "Albums",
            Kind::Singles => "Singles and EPs",
            Kind::Compilations => "Compilations",
            Kind::AppearsOn => "Appears on",
        }
    }
    /// The discography groups this pill shows (0 albums, 1 singles and EPs, 2 compilations,
    /// 3 appears on).
    fn groups(self) -> &'static [usize] {
        match self {
            Kind::All => &[0, 1, 2, 3],
            Kind::Albums => &[0],
            Kind::Singles => &[1],
            Kind::Compilations => &[2],
            Kind::AppearsOn => &[3],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Order {
    #[default]
    Newest,
    Oldest,
}

impl Order {
    fn label(self) -> &'static str {
        match self {
            Order::Newest => "Newest",
            Order::Oldest => "Oldest",
        }
    }
}

/// How the index is sorted (39). Ties fall back to Name.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum IndexSort {
    /// "The" ignored.
    #[default]
    Name,
    /// The newest of their saved albums or liked songs first.
    Recent,
    /// Most liked songs.
    Liked,
    /// Most saved albums.
    Albums,
}

impl IndexSort {
    pub(in crate::app) const ALL: [IndexSort; 4] = [IndexSort::Name, IndexSort::Recent, IndexSort::Liked, IndexSort::Albums];

    pub(in crate::app) fn label(self) -> &'static str {
        match self {
            IndexSort::Name => "Name",
            IndexSort::Recent => "Recently added",
            IndexSort::Liked => "Most liked songs",
            IndexSort::Albums => "Most albums",
        }
    }
}

/// What's selected on the artist page (one blue band at most).
#[derive(Clone, PartialEq, Debug)]
enum Sel {
    /// A liked song, by its uri.
    Liked(String),
    /// A song in a saved album's band: (album id, index).
    Band(String, usize),
    /// A release's header in Other releases.
    Release(String),
    /// A song in a release opened in place: (album id, index).
    Track(String, usize),
}

struct IndexEntry {
    id: String,
    name: String,
    /// Saved albums by them.
    albums: usize,
    /// A picture already known from the followed-artists list.
    image: Option<String>,
    followed: bool,
    /// Their liked songs, and the newest date among those and their saved albums (`IndexStats`).
    liked: usize,
    newest: String,
}

/// Per artist: liked songs and the newest date added, from Liked Songs and the saved albums.
fn index_stats(liked: &[Track], saved: &[Album]) -> HashMap<String, (usize, String)> {
    let mut out: HashMap<String, (usize, String)> = HashMap::new();
    for t in liked {
        for a in &t.artists {
            let Some(id) = a.id.as_ref() else { continue };
            let e = out.entry(id.clone()).or_default();
            e.0 += 1;
            if let Some(d) = t.added_at.as_deref().filter(|d| *d > e.1.as_str()) {
                e.1 = d.to_string();
            }
        }
    }
    for al in saved {
        let Some(d) = al.added_at.as_deref() else { continue };
        for a in &al.artists {
            let Some(id) = a.id.as_ref() else { continue };
            let e = out.entry(id.clone()).or_default();
            if d > e.1.as_str() {
                e.1 = d.to_string();
            }
        }
    }
    out
}

/// The index rows shown, in order: `order` is the index in name order; the filter (lowercase),
/// Followed, then the sort, which is stable, so ties keep name order.
fn index_order(index: &[IndexEntry], filter: &str, followed: bool, sort: IndexSort) -> Vec<usize> {
    let mut shown: Vec<usize> = (0..index.len())
        .filter(|&i| (!followed || index[i].followed) && (filter.is_empty() || index[i].name.to_lowercase().contains(filter)))
        .collect();
    match sort {
        IndexSort::Name => {}
        IndexSort::Recent => shown.sort_by(|&a, &b| index[b].newest.cmp(&index[a].newest)),
        IndexSort::Liked => shown.sort_by_key(|&i| std::cmp::Reverse(index[i].liked)),
        IndexSort::Albums => shown.sort_by_key(|&i| std::cmp::Reverse(index[i].albums)),
    }
    shown
}

#[derive(Default)]
pub struct ArtistsState {
    /// The artist the Artists page shows: the last one opened.
    pub current: Option<String>,
    pub filter: String,
    /// The index's sort and Followed (39, 40), kept while the app runs as Albums keeps its sort.
    pub sort: IndexSort,
    pub followed_only: bool,
    sort_menu: bool,
    index: Vec<IndexEntry>,
    index_key: (usize, usize, String, String),
    /// What the liked counts and dates were worked out from: (index key, Liked Songs' gen, length).
    stats_key: ((usize, usize, String, String), u64, usize),
    /// Indices into `index` that pass the filter and Followed, in the sort's order.
    shown: Vec<usize>,
    shown_key: (String, usize, bool, IndexSort, u64),
    /// Bumped whenever the stats change, so `shown` is sorted again.
    stats_gen: u64,
    /// The artist pictures batch in flight: when it went, and its first id.
    thumbs_at: Option<(Instant, String)>,

    /// Whose page the state below belongs to: opening another artist starts it fresh.
    page_artist: String,
    liked_open: bool,
    sel: Option<Sel>,
    pub kind: Kind,
    pub order: Order,
    order_menu: bool,
    /// The release opened in place.
    open: Option<String>,
    /// A release's right-click menu: (release id, where).
    menu: Option<(String, Pos2)>,
    /// Scroll the artist page here on the next frame (control channel).
    pub scroll_to: Option<f32>,

    /// Discographies by artist id, as they arrive.
    pub discography: HashMap<String, ReleaseGroups>,
    /// Artists whose discography failed to load (Retry asks again).
    pub discography_failed: HashSet<String>,
    /// Releases' names, covers, dates and types, as their batches arrive.
    pub refs: HashMap<String, AlbumRef>,
    /// Releases a batch asked for and didn't get back: left out of the list.
    pub refs_missing: HashSet<String>,
    /// Releases asked for, so none is asked for twice.
    refs_asked: HashSet<String>,
    /// The release batch in flight.
    refs_at: Option<Instant>,

    /// The artist's liked songs (indices into Liked Songs) and their count per album, and what
    /// they were worked out from.
    liked: Vec<usize>,
    liked_by_album: HashMap<String, usize>,
    liked_key: (String, u64, usize),
    /// The artist's saved albums (indices into the saved albums), newest first.
    saved: Vec<usize>,
    saved_key: (String, usize, String),
    /// Other releases in the order shown: (group, id), as far as the dates are known, then how
    /// many still wait for theirs; and the next unplaced position in each group.
    rows: Vec<(usize, String)>,
    pending: usize,
    cursors: Vec<(usize, usize)>,
    rows_key: (String, Kind, Order, usize, usize, usize, bool),
}

impl ArtistsState {
    pub fn band_selected(&self, album: &str, i: usize) -> bool {
        matches!(&self.sel, Some(Sel::Band(a, k)) if a == album && *k == i)
    }

    pub fn unselect(&mut self) {
        self.sel = None;
    }

    pub fn select_band(&mut self, album: &str, i: usize) {
        self.sel = Some(Sel::Band(album.to_string(), i));
    }

    /// A release batch answered (or failed): the next one can go; on failure, its releases can
    /// be asked for again.
    pub fn refs_done(&mut self, ids: &[String], ok: bool) {
        self.refs_at = None;
        for id in ids {
            if !ok {
                self.refs_asked.remove(id);
            } else if !self.refs.contains_key(id) {
                self.refs_missing.insert(id.clone());
            }
        }
    }

    /// An artist pictures batch answered: if it was the index's, the next one can go.
    pub fn thumbs_done(&mut self, ids: &[String]) {
        if self.thumbs_at.as_ref().is_some_and(|(_, first)| ids.first() == Some(first)) {
            self.thumbs_at = None;
        }
    }
}

/// The discography groups (each newest first) merged into one list in `order`, as far as the
/// dates are known: it stops where a group's next release has no date yet. Returns the rows
/// placed, as (group, id), and each group's next unplaced position, as (group, position).
/// Releases in `skip` (saved, or that never came back) are left out. Ties keep group order.
fn merge(groups: &[(usize, Vec<&str>)], date: impl Fn(&str) -> Option<String>, order: Order) -> (Vec<(usize, String)>, Vec<(usize, usize)>) {
    // Oldest first walks each group from its end.
    let seqs: Vec<(usize, Vec<&str>)> = groups
        .iter()
        .map(|(g, ids)| (*g, if order == Order::Oldest { ids.iter().rev().copied().collect() } else { ids.clone() }))
        .collect();
    let mut at = vec![0usize; seqs.len()];
    let mut out = Vec::new();
    loop {
        let mut best: Option<(usize, String)> = None;
        for (k, (_, ids)) in seqs.iter().enumerate() {
            let Some(id) = ids.get(at[k]) else { continue };
            let Some(d) = date(id) else {
                return (out, seqs.iter().enumerate().map(|(k, (g, _))| (*g, at[k])).collect());
            };
            let better = match &best {
                None => true,
                Some((_, bd)) => match order {
                    Order::Newest => d > *bd,
                    Order::Oldest => d < *bd,
                },
            };
            if better {
                best = Some((k, d));
            }
        }
        let Some((k, _)) = best else { break };
        out.push((seqs[k].0, seqs[k].1[at[k]].to_string()));
        at[k] += 1;
    }
    (out, seqs.iter().enumerate().map(|(k, (g, _))| (*g, at[k])).collect())
}

/// "The Lantern Fleet" → "LF": the initials a missing picture shows.
pub(super) fn initials(name: &str) -> String {
    name.split_whitespace().filter(|w| *w != "The" && *w != "&").take(2).filter_map(|w| w.chars().next()).flat_map(char::to_uppercase).collect()
}

/// "the lantern fleet" → "lantern fleet": index order ignores "The".
fn sort_name(name: &str) -> String {
    let n = name.to_lowercase();
    n.strip_prefix("the ").map(str::to_string).unwrap_or(n)
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The release's type as the sub-line says it.
pub(super) fn type_label(r: &AlbumRef) -> &'static str {
    match r.album_type.as_deref() {
        Some("single") => "Single",
        Some("ep") => "EP",
        Some("compilation") => "Compilation",
        _ => "Album",
    }
}

pub(super) fn album_from_ref(r: &AlbumRef) -> Album {
    let id = r.id.clone().unwrap_or_default();
    Album {
        uri: r.uri.clone().unwrap_or_else(|| format!("spotify:album:{id}")),
        id,
        name: r.name.clone(),
        images: r.images.clone(),
        artists: r.artists.clone(),
        release_date: r.release_date.clone(),
        total_tracks: r.total_tracks,
        album_type: r.album_type.clone(),
        ..Default::default()
    }
}

/// Where the page's parts sit, in content coordinates (from the top of the scrolled content).
struct Layout {
    liked_y: Option<f32>,
    /// Liked runs: (first, count, y), indices into the shown liked songs.
    liked_runs: Vec<(usize, usize, f32)>,
    show_all_y: Option<f32>,
    saved_y: Option<f32>,
    /// Bands: (index into saved albums, y, height).
    bands: Vec<(usize, f32, f32)>,
    releases_y: Option<f32>,
    /// Release rows: (y, height), the placed ones then the placeholders.
    rows: Vec<(f32, f32)>,
    height: f32,
}

impl App {
    /// The Artists page (`Page::Artists`, the last artist opened) and an artist's page
    /// (`Page::Artist`): the index at the left, the artist's page beside it.
    pub(in crate::app) fn sp_artists(&mut self, ui: &mut Ui, rect: Rect) {
        self.request_once("albums", Req::SavedAlbums);
        self.request_once(LIKED, Req::Liked);
        self.sp_artist_index_build();
        let artist = match self.page().clone() {
            Page::Artist(id) => Some(id),
            _ => self.sp.artists.current.clone().or_else(|| self.sp.artists.index.first().map(|e| e.id.clone())),
        };
        if let Some(id) = &artist {
            self.sp.artists.current = Some(id.clone());
        }
        let index = Rect::from_min_max(rect.min, pos2(rect.min.x + INDEX_W, rect.max.y));
        self.sp_artist_index(ui, index, artist.as_deref());
        let page = Rect::from_min_max(pos2(index.max.x + 1.0, rect.min.y), rect.max);
        match artist {
            Some(id) => self.sp_artist_page(ui, page, &id),
            None => {
                let msg = if self.artists_loaded || !self.saved_albums.is_empty() { "Artists you follow and the artists of your saved albums show up here." } else { "" };
                text(ui.painter(), page.min.x + 24.0, page.min.y + 40.0, msg, regular(13.0), sp::TEXT_TERTIARY, page.width() - 48.0);
            }
        }
    }

    /// The artist's name as the crumb and the page say it.
    pub(in crate::app) fn sp_artist_name(&self, id: &str) -> Option<String> {
        self.sp
            .artists
            .index
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.name.clone())
            .or_else(|| self.artists.get(id).and_then(|a| a.artist.as_ref()).map(|a| a.name.clone()))
            .or_else(|| self.artist_views.get(id).map(|v| v.name.clone()))
    }

    // ------------------------------------------------------------------------------ index

    /// Followed artists plus everyone on a saved album, "The" ignored, worked out again only
    /// when either list changes.
    fn sp_artist_index_build(&mut self) {
        let key = (
            self.followed_artists.len(),
            self.saved_albums.len(),
            self.followed_artists.first().map(|a| a.id.clone()).unwrap_or_default(),
            self.saved_albums.first().map(|a| a.id.clone()).unwrap_or_default(),
        );
        if key == self.sp.artists.index_key {
            return;
        }
        let mut by_id: HashMap<String, IndexEntry> = HashMap::new();
        for a in &self.followed_artists {
            by_id.insert(
                a.id.clone(),
                IndexEntry { id: a.id.clone(), name: a.name.clone(), albums: 0, image: a.cover(160).map(str::to_string), followed: true, liked: 0, newest: String::new() },
            );
        }
        for al in &self.saved_albums {
            for r in &al.artists {
                let Some(id) = r.id.as_ref() else { continue };
                by_id
                    .entry(id.clone())
                    .or_insert_with(|| IndexEntry { id: id.clone(), name: r.name.clone(), albums: 0, image: None, followed: false, liked: 0, newest: String::new() })
                    .albums += 1;
            }
        }
        let mut index: Vec<IndexEntry> = by_id.into_values().collect();
        index.sort_by_cached_key(|e| (sort_name(&e.name), e.id.clone()));
        self.sp.artists.index = index;
        self.sp.artists.index_key = key;
        self.sp.artists.shown_key = (String::new(), usize::MAX, false, IndexSort::Name, u64::MAX);
    }

    /// Liked songs and the newest date added per artist in the index, worked out again only when
    /// the index or Liked Songs changes, and only while a sort needs them.
    fn sp_artist_index_stats(&mut self) {
        if !matches!(self.sp.artists.sort, IndexSort::Recent | IndexSort::Liked) {
            return;
        }
        let (gen, len) = self.lists.get(LIKED).map(|l| (l.gen, l.tracks.len())).unwrap_or((0, 0));
        let key = (self.sp.artists.index_key.clone(), gen, len);
        if key == self.sp.artists.stats_key {
            return;
        }
        let empty = Vec::new();
        let liked = self.lists.get(LIKED).map(|l| &l.tracks).unwrap_or(&empty);
        let stats = index_stats(liked, &self.saved_albums);
        for e in &mut self.sp.artists.index {
            let (n, newest) = stats.get(&e.id).cloned().unwrap_or_default();
            e.liked = n;
            e.newest = newest;
        }
        self.sp.artists.stats_key = key;
        self.sp.artists.stats_gen += 1;
    }

    /// The index's state for the control channel: sort, Followed, how many it shows and the first few.
    pub(in crate::app) fn artists_control_state(&self) -> serde_json::Value {
        let st = &self.sp.artists;
        serde_json::json!({
            "sort": st.sort.label(),
            "followed": st.followed_only,
            "count": st.shown.len(),
            "first": st.shown.iter().take(8).map(|&i| st.index[i].name.clone()).collect::<Vec<_>>(),
            "menu": st.sort_menu,
        })
    }

    fn sp_artist_picture(&self, id: &str) -> Option<String> {
        self.sp
            .artists
            .index
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| e.image.clone())
            .or_else(|| self.artists.get(id).and_then(|a| a.artist.as_ref()).and_then(|a| a.cover(160)).map(str::to_string))
    }

    /// A round artist picture, or their initials while it hasn't come.
    pub(super) fn sp_artist_badge(&mut self, ui: &mut Ui, url: Option<&str>, name: &str, c: Pos2, r: f32) {
        let rect = Rect::from_center_size(c, vec2(r * 2.0, r * 2.0));
        match url {
            Some(u) => self.cover_in(ui, Some(u), rect, r as u8),
            None => {
                let p = ui.painter();
                p.circle_filled(c, r, sp::SURFACE_CELL);
                let s = initials(name);
                let size = (r * 0.8).min(12.0);
                let w = text_width(p, &s, semibold(size));
                text(p, c.x - w / 2.0, c.y + size * 0.37, &s, semibold(size), sp::TEXT_SECONDARY, r * 2.0);
            }
        }
    }

    fn sp_artist_index(&mut self, ui: &mut Ui, col: Rect, current: Option<&str>) {
        let p = ui.painter().clone();
        p.rect_filled(col, CornerRadius::ZERO, sp::SURFACE_INDEX);
        p.rect_filled(Rect::from_min_size(pos2(col.max.x, col.min.y), vec2(1.0, col.height())), CornerRadius::ZERO, sp::DIVIDER);
        let x = col.min.x;
        let top = col.min.y;
        // Filtered and sorted once per change of the filter, Followed, the sort or the index.
        self.sp_artist_index_stats();
        let f = self.sp.artists.filter.trim().to_lowercase();
        let st = &self.sp.artists;
        let skey = (f.clone(), st.index.len(), st.followed_only, st.sort, st.stats_gen);
        if skey != st.shown_key {
            self.sp.artists.shown = index_order(&st.index, &f, st.followed_only, st.sort);
            self.sp.artists.shown_key = skey;
        }
        let title = text(&p, x + 18.0, top + 32.0, "Artists", regular(18.0), sp::TEXT, 120.0);
        text(&p, title.max.x + 14.0, top + 32.0, &super::thousands(self.sp.artists.shown.len()), regular(12.5), sp::TEXT_SECONDARY, 80.0);
        let field = Rect::from_min_size(pos2(x + 14.0, top + 46.0), vec2(INDEX_W - 28.0, 26.0));
        p.rect_filled(field, CornerRadius::same(3), sp::INDEX_FIELD);
        let inner = Rect::from_min_max(pos2(field.min.x + 12.0, field.min.y + 2.0), pos2(field.max.x - 28.0, field.max.y - 2.0));
        let edit = egui::TextEdit::singleline(&mut self.sp.artists.filter)
            .id(Id::new("sp_artists_filter"))
            .frame(egui::Frame::NONE)
            .font(regular(12.5))
            .text_color(sp::TEXT)
            .hint_text(egui::RichText::new("Filter artists").color(sp::TEXT_TERTIARY))
            .vertical_align(egui::Align::Center)
            .desired_width(inner.width());
        ui.put(inner, edit);
        icons::paint(&p, Icon::Search, pos2(field.max.x - 16.0, field.center().y), 0.8, sp::ICON_DIM);

        // The sort (as Albums': the value and a chevron) and Followed, a flat toggle lit gray.
        let row_y = top + 80.0;
        let sort_label = self.sp.artists.sort.label();
        let sw = text_width(&p, sort_label, regular(12.5));
        let sort_rect = Rect::from_min_max(pos2(x + 14.0, row_y), pos2(x + 18.0 + sw + 18.0, row_y + 26.0));
        let sresp = ui.interact(sort_rect, Id::new("sp_artists_sort"), Sense::click());
        hand(&sresp);
        text(&p, x + 18.0, row_y + 17.5, sort_label, regular(12.5), sp::TEXT, INDEX_W);
        icons::paint(&p, Icon::ChevronDown, pos2(x + 18.0 + sw + 10.0, row_y + 13.0), 1.0, sp::TEXT_SECONDARY);
        if sresp.clicked() {
            self.sp.artists.sort_menu = !self.sp.artists.sort_menu;
        }
        let fw = text_width(&p, "Followed", regular(12.5)) + 22.0;
        let fol = Rect::from_min_size(pos2(x + INDEX_W - 14.0 - fw, row_y), vec2(fw, 26.0));
        let fresp = ui.interact(fol, Id::new("sp_artists_followed"), Sense::click());
        hand(&fresp);
        let on = self.sp.artists.followed_only;
        p.rect_filled(fol, CornerRadius::same(3), if on { sp::TOGGLE_ON } else { sp::INDEX_FIELD });
        let lw = text_width(&p, "Followed", regular(12.5));
        text(&p, fol.center().x - lw / 2.0, row_y + 17.5, "Followed", regular(12.5), if on || fresp.hovered() { sp::TEXT } else { sp::TEXT_SECONDARY }, fw);
        if fresp.clicked() {
            self.sp.artists.followed_only = !on;
        }
        let playing = self.player.now.as_ref().and_then(|n| n.artists.first()).and_then(|(_, id)| id.clone());
        let list = Rect::from_min_max(pos2(x, top + INDEX_TOP), col.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        child.set_clip_rect(list);
        let n = self.sp.artists.shown.len();
        let sort = self.sp.artists.sort;
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical().id_salt("sp_artist_index").auto_shrink([false, false]).show_viewport(&mut child, |ui, vp| {
            ui.set_min_height(n as f32 * INDEX_ROW);
            let origin = ui.max_rect().min;
            let first = (vp.min.y / INDEX_ROW).floor().max(0.0) as usize;
            let last = ((vp.max.y / INDEX_ROW).ceil() as usize).min(n);
            // Pictures for the rows in view and a screen around them, nearest first.
            let near_first = first.saturating_sub(last - first);
            let near_last = (last + (last - first)).min(n);
            let mut missing: Vec<(usize, String)> = Vec::new();
            for k in near_first..near_last {
                let e = &self.sp.artists.index[self.sp.artists.shown[k]];
                if e.image.is_none() && self.artists.get(&e.id).and_then(|a| a.artist.as_ref()).is_none_or(|a| a.images.is_empty()) && !self.requested.contains(&format!("artistmeta:{}", e.id)) {
                    let d = if k >= first && k < last { 0 } else { k.abs_diff((first + last) / 2) };
                    missing.push((d, e.id.clone()));
                }
            }
            self.sp_request_thumbs(missing);
            for k in first..last {
                let i = self.sp.artists.shown[k];
                let (id, name, albums, image, liked) = {
                    let e = &self.sp.artists.index[i];
                    (e.id.clone(), e.name.clone(), e.albums, e.image.clone(), e.liked)
                };
                let row = Rect::from_min_size(pos2(origin.x, origin.y + k as f32 * INDEX_ROW), vec2(INDEX_W, INDEX_ROW));
                let resp = ui.interact(row, Id::new(("sp_artist_index_row", &id)), Sense::click());
                let on = current == Some(id.as_str());
                let p = ui.painter().clone();
                if on {
                    p.rect_filled(row, CornerRadius::ZERO, sp::SELECTION_INACTIVE);
                } else if resp.hovered() {
                    p.rect_filled(row, CornerRadius::ZERO, sp::SURFACE_CELL);
                }
                hand(&resp);
                let pic = image.or_else(|| self.artists.get(&id).and_then(|a| a.artist.as_ref()).and_then(|a| a.cover(160)).map(str::to_string));
                self.sp_artist_badge(ui, pic.as_deref(), &name, pos2(row.min.x + 32.0, row.min.y + 20.0), 15.0);
                let is_playing = playing.as_deref() == Some(id.as_str());
                text(&p, row.min.x + 56.0, row.min.y + 19.0, &name, regular(13.5), sp::TEXT, INDEX_W - if is_playing { 90.0 } else { 70.0 });
                let sub = match (sort, liked) {
                    // Sorted by liked songs, the line says how many.
                    (IndexSort::Liked, n) if n > 0 => plural(n, "liked song", "liked songs"),
                    _ if albums > 0 => plural(albums, "album", "albums"),
                    _ => "Following".into(),
                };
                text(&p, row.min.x + 56.0, row.min.y + 34.0, &sub, regular(11.5), if on { sp::TEXT_SECONDARY } else { sp::TEXT_TERTIARY }, INDEX_W - 70.0);
                if is_playing {
                    icons::paint(&p, Icon::Speaker, pos2(row.max.x - 20.0, row.center().y), 0.75, sp::accent_playing());
                }
                if resp.clicked() {
                    open = Some(id);
                }
            }
            if n == 0 && !self.sp.artists.index.is_empty() {
                let msg = if self.sp.artists.followed_only && self.sp.artists.filter.trim().is_empty() { "You don't follow any artists." } else { "No artists match." };
                text(ui.painter(), origin.x + 18.0, origin.y + 24.0, msg, regular(13.0), sp::TEXT_TERTIARY, INDEX_W - 30.0);
            }
        });
        if self.sp.artists.sort_menu {
            self.sp_artist_sort_menu(ui, sort_rect);
        }
        if let Some(id) = open {
            self.sp.artists.current = Some(id.clone());
            self.go(Page::Artist(id));
        }
    }

    /// Asks for the nearest missing artist pictures in one batch, if the last one answered.
    fn sp_request_thumbs(&mut self, mut missing: Vec<(usize, String)>) {
        if missing.is_empty() || self.sp.artists.thumbs_at.as_ref().is_some_and(|(t, _)| t.elapsed() < STALE) || !self.logged_in() {
            return;
        }
        missing.sort_by_key(|(d, _)| *d);
        let batch: Vec<String> = missing.into_iter().map(|(_, id)| id).take(THUMBS).collect();
        for id in &batch {
            self.requested.insert(format!("artistmeta:{id}"));
        }
        self.sp.artists.thumbs_at = Some((Instant::now(), batch[0].clone()));
        self.api.send(Req::ArtistThumbs(batch));
    }

    // ------------------------------------------------------------------------------ page data

    /// The artist's liked songs and saved albums, worked out again only when they could have
    /// changed; and Other releases in the order shown.
    fn sp_artist_data(&mut self, id: &str) {
        let st = &mut self.sp.artists;
        if st.page_artist != id {
            st.page_artist = id.to_string();
            st.liked_open = false;
            st.sel = None;
            st.kind = Kind::All;
            st.order = Order::Newest;
            st.order_menu = false;
            st.open = None;
            st.menu = None;
        }
        let (gen, len) = self.lists.get(LIKED).map(|l| (l.gen, l.tracks.len())).unwrap_or((0, 0));
        let lkey = (id.to_string(), gen, len);
        if lkey != self.sp.artists.liked_key {
            let mut liked = Vec::new();
            let mut by_album: HashMap<String, usize> = HashMap::new();
            if let Some(l) = self.lists.get(LIKED) {
                for (i, t) in l.tracks.iter().enumerate() {
                    if t.artists.iter().any(|a| a.id.as_deref() == Some(id)) {
                        liked.push(i);
                        if let Some(aid) = t.album.as_ref().and_then(|a| a.id.clone()) {
                            *by_album.entry(aid).or_insert(0) += 1;
                        }
                    }
                }
            }
            self.sp.artists.liked = liked;
            self.sp.artists.liked_by_album = by_album;
            self.sp.artists.liked_key = lkey;
        }
        let skey = (id.to_string(), self.saved_albums.len(), self.saved_albums.first().map(|a| a.id.clone()).unwrap_or_default());
        if skey != self.sp.artists.saved_key {
            let mut saved: Vec<usize> = (0..self.saved_albums.len()).filter(|&i| self.saved_albums[i].artists.iter().any(|a| a.id.as_deref() == Some(id))).collect();
            saved.sort_by(|&a, &b| self.saved_albums[b].release_date.cmp(&self.saved_albums[a].release_date));
            self.sp.artists.saved = saved;
            self.sp.artists.saved_key = skey;
        }
        let st = &self.sp.artists;
        let has = st.discography.contains_key(id);
        let rkey = (id.to_string(), st.kind, st.order, st.refs.len(), st.refs_missing.len(), self.saved_albums.len(), has);
        if rkey != st.rows_key {
            let saved: HashSet<&str> = self.saved_albums.iter().map(|a| a.id.as_str()).collect();
            let (rows, cursors, pending) = match st.discography.get(id) {
                Some(d) => {
                    let all = [&d.albums, &d.singles, &d.compilations, &d.appears_on];
                    let groups: Vec<(usize, Vec<&str>)> = st
                        .kind
                        .groups()
                        .iter()
                        .map(|&g| (g, all[g].iter().map(String::as_str).filter(|r| !saved.contains(r) && !st.refs_missing.contains(*r)).collect()))
                        .collect();
                    let total: usize = groups.iter().map(|(_, ids)| ids.len()).sum();
                    // One group is in order already (Spotify lists it newest first): every row is
                    // placed at once, and its facts come as it nears the view.
                    let (rows, cursors) = if groups.len() == 1 {
                        merge(&groups, |_| Some(String::new()), st.order)
                    } else {
                        merge(&groups, |r| st.refs.get(r).map(|a| a.release_date.clone().unwrap_or_default()), st.order)
                    };
                    let pending = total - rows.len();
                    (rows, cursors, pending)
                }
                None => (Vec::new(), Vec::new(), 0),
            };
            let st = &mut self.sp.artists;
            st.rows = rows;
            st.cursors = cursors;
            st.pending = pending;
            st.rows_key = rkey;
        }
    }

    /// The discography groups for the current pill, without the saved releases.
    fn sp_release_group(&self, id: &str, g: usize) -> Vec<String> {
        let Some(d) = self.sp.artists.discography.get(id) else { return Vec::new() };
        let all = [&d.albums, &d.singles, &d.compilations, &d.appears_on];
        all[g].iter().filter(|r| !self.saved_albums.iter().any(|a| &a.id == *r) && !self.sp.artists.refs_missing.contains(*r)).cloned().collect()
    }

    /// Pill counts: (kind, releases), for the kinds that have any.
    fn sp_release_counts(&self, id: &str) -> Vec<(Kind, usize)> {
        let Some(d) = self.sp.artists.discography.get(id) else { return Vec::new() };
        let saved: HashSet<&str> = self.saved_albums.iter().map(|a| a.id.as_str()).collect();
        let n = |v: &Vec<String>| v.iter().filter(|r| !saved.contains(r.as_str()) && !self.sp.artists.refs_missing.contains(*r)).count();
        let counts = [n(&d.albums), n(&d.singles), n(&d.compilations), n(&d.appears_on)];
        let mut out = vec![(Kind::All, counts.iter().sum())];
        for (k, c) in [Kind::Albums, Kind::Singles, Kind::Compilations, Kind::AppearsOn].into_iter().zip(counts) {
            if c > 0 {
                out.push((k, c));
            }
        }
        out
    }

    /// Songs in a release: its loaded track list, or its song count until then.
    fn sp_release_songs(&self, id: &str) -> usize {
        self.albums
            .get(id)
            .and_then(|a| a.tracks.as_ref().map(|t| t.items.len()))
            .or_else(|| self.sp.artists.refs.get(id).and_then(|r| r.total_tracks.map(|n| n as usize)))
            .unwrap_or(0)
    }

    fn sp_artist_layout(&self, liked_shown: usize) -> Layout {
        let st = &self.sp.artists;
        let mut y = HEADER;
        let mut l = Layout { liked_y: None, liked_runs: Vec::new(), show_all_y: None, saved_y: None, bands: Vec::new(), releases_y: None, rows: Vec::new(), height: 0.0 };
        if !st.liked.is_empty() {
            l.liked_y = Some(y);
            y += 33.0;
            let tracks = self.lists.get(LIKED).map(|l| &l.tracks);
            let album = |k: usize| tracks.and_then(|t| t.get(st.liked[k])).and_then(|t| t.album.as_ref()).and_then(|a| a.id.as_deref());
            let mut k = 0;
            while k < liked_shown {
                let a = album(k);
                let mut end = k + 1;
                while a.is_some() && end < liked_shown && album(end) == a {
                    end += 1;
                }
                l.liked_runs.push((k, end - k, y));
                y += (((end - k) as f32) * LIKED_ROW).max(LIKED_COVER) + LIKED_PAD * 2.0;
                k = end;
            }
            if st.liked.len() > LIKED_FIRST {
                l.show_all_y = Some(y);
                y += 34.0;
            }
            y += 22.0;
        }
        if !st.saved.is_empty() {
            l.saved_y = Some(y);
            y += 24.0;
            for &i in &st.saved {
                let h = band_height(self.sp_album_song_count(&self.saved_albums[i]), BAND_COVER);
                l.bands.push((i, y, h));
                y += h;
            }
            y += 14.0;
        }
        // Left out once it's known there's nothing of theirs outside your library.
        let has_releases = st.discography.contains_key(&st.page_artist) && (!st.rows.is_empty() || st.pending > 0);
        let failed = st.discography_failed.contains(&st.page_artist);
        if !st.discography.contains_key(&st.page_artist) || has_releases || failed {
            l.releases_y = Some(y);
            y += 72.0;
            for (_, id) in &st.rows {
                let extra = if st.open.as_deref() == Some(id.as_str()) { self.sp_release_songs(id) as f32 * TRACK_ROW + 10.0 } else { 0.0 };
                l.rows.push((y, RELEASE_ROW + extra));
                y += RELEASE_ROW + extra;
            }
            for _ in 0..st.pending {
                l.rows.push((y, RELEASE_ROW));
                y += RELEASE_ROW;
            }
            if l.rows.is_empty() {
                y += 40.0;
            }
        }
        l.height = y + 24.0;
        l
    }

    // ------------------------------------------------------------------------------ page

    fn sp_artist_page(&mut self, ui: &mut Ui, page: Rect, id: &str) {
        self.sp_artist_data(id);
        let name = self.sp_artist_name(id).unwrap_or_else(|| "Artist".into());
        let pic = self.sp_artist_picture(id);
        if pic.is_none() && !self.requested.contains(&format!("artistmeta:{id}")) {
            self.request_artist_thumbs(vec![id.to_string()]);
        }
        let liked_shown = if self.sp.artists.liked_open { self.sp.artists.liked.len() } else { self.sp.artists.liked.len().min(LIKED_FIRST) };
        let layout = self.sp_artist_layout(liked_shown);
        let w = page.width();
        let (cov_x, rx) = (24.0, w - 24.0);

        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(page));
        child.set_clip_rect(page);
        let mut area = egui::ScrollArea::vertical().id_salt(("sp_artist_page", id)).auto_shrink([false, false]);
        if let Some(y) = self.sp.artists.scroll_to.take() {
            area = area.vertical_scroll_offset(y);
        }
        let mut play: Option<PlayTarget> = None;
        let out = area.show_viewport(&mut child, |ui, vp| {
            ui.set_min_height(layout.height);
            let o = ui.max_rect().min;
            let near = vp.expand2(vec2(0.0, vp.height()));
            let vis = |y0: f32, y1: f32| y1 >= vp.min.y && y0 <= vp.max.y;

            // Header: picture, name, what you have of theirs; Play and Shuffle.
            if vis(0.0, HEADER) {
                self.sp_artist_badge(ui, pic.as_deref(), &name, pos2(o.x + cov_x + 22.0, o.y + 44.0), 24.0);
                let p = ui.painter().clone();
                let (bplay, bshuffle) = (Rect::from_min_size(pos2(o.x + rx - 154.0, o.y + 26.0), vec2(64.0, 28.0)), Rect::from_min_size(pos2(o.x + rx - 84.0, o.y + 26.0), vec2(84.0, 28.0)));
                text(&p, o.x + cov_x + 58.0, o.y + 40.0, &name, regular(21.0), sp::TEXT, bplay.min.x - o.x - cov_x - 74.0);
                let mut facts = Vec::new();
                if self.followed_artists.iter().any(|a| a.id == id) {
                    facts.push("Following".to_string());
                }
                if !self.sp.artists.saved.is_empty() {
                    facts.push(plural(self.sp.artists.saved.len(), "saved album", "saved albums"));
                }
                if !self.sp.artists.liked.is_empty() {
                    facts.push(plural(self.sp.artists.liked.len(), "liked song", "liked songs"));
                }
                text(&p, o.x + cov_x + 58.0, o.y + 61.0, &facts.join("  ·  "), regular(12.5), sp::TEXT_SECONDARY, bplay.min.x - o.x - cov_x - 74.0);
                if let Some(t) = self.sp_artist_buttons(ui, bplay, bshuffle, id, "header") {
                    play = Some(t);
                }
            }

            if let Some(t) = self.sp_artist_liked(ui, o, vp, &layout, id, (cov_x, rx)) {
                play = Some(t);
            }

            // Saved albums: the Albums page's bands.
            if let Some(sy) = layout.saved_y {
                if vis(sy, sy + 24.0) {
                    text(ui.painter(), o.x + cov_x, o.y + sy + 18.0, "Saved albums", semibold(14.5), sp::TEXT, 300.0);
                }
                let style = BandStyle { cover: BAND_COVER, facts: BandFacts::Artist, owner: BandOwner::Artist };
                let mut missing = Vec::new();
                for (k, &(i, by, h)) in layout.bands.iter().enumerate() {
                    if by + h >= near.min.y && by <= near.max.y && !self.albums.contains_key(&self.saved_albums[i].id) {
                        let d = if vis(by, by + h) { 0.0 } else { (by + h / 2.0 - vp.center().y).abs() };
                        missing.push((d, self.saved_albums[i].id.clone()));
                    }
                    if vis(by, by + h) {
                        let album = self.saved_albums[i].clone();
                        // A line under each band, the last one too when Other releases follows.
                        let line = k + 1 < layout.bands.len() || layout.releases_y.is_some();
                        self.sp_album_band(ui, &album, pos2(o.x, o.y + by), (cov_x, cov_x + BAND_COVER + 22.0, rx), line, style);
                    }
                }
                self.sp_request_albums(missing);
            }

            if let Some(ry) = layout.releases_y {
                // The discography is asked for once Other releases is within a screen.
                if ry <= near.max.y && !self.sp.artists.discography_failed.contains(id) {
                    self.request_once(&format!("sp_releases:{id}"), Req::ArtistReleases(id.to_string()));
                }
                if let Some(t) = self.sp_artist_releases(ui, o, vp, &layout, id, (cov_x, rx)) {
                    play = Some(t);
                }
            }
        });
        let offset = out.state.offset.y;

        // Once the header has scrolled away, a bar keeps the artist named, with Play and Shuffle.
        if offset >= 40.0 {
            let bar = Rect::from_min_size(page.min, vec2(w, STICKY));
            // Takes the pointer from the rows scrolled under it.
            ui.interact(bar, Id::new("sp_artist_sticky"), Sense::click());
            let p = ui.painter().clone();
            p.rect_filled(bar, CornerRadius::ZERO, sp::SURFACE_MAIN);
            p.rect_filled(Rect::from_min_size(pos2(bar.min.x, bar.max.y), vec2(w, 1.0)), CornerRadius::ZERO, sp::LINE);
            self.sp_artist_badge(ui, pic.as_deref(), &name, pos2(bar.min.x + 38.0, bar.min.y + 26.0), 14.0);
            let (bplay, bshuffle) = (Rect::from_min_size(pos2(bar.min.x + rx - 154.0, bar.min.y + 12.0), vec2(64.0, 28.0)), Rect::from_min_size(pos2(bar.min.x + rx - 84.0, bar.min.y + 12.0), vec2(84.0, 28.0)));
            text(&p, bar.min.x + 62.0, bar.min.y + 32.0, &name, regular(16.0), sp::TEXT, bplay.min.x - bar.min.x - 78.0);
            if let Some(t) = self.sp_artist_buttons(ui, bplay, bshuffle, id, "sticky") {
                play = Some(t);
            }
        }
        if let Some(t) = play {
            self.play(t);
        }
        self.sp_release_menu(ui);
    }

    /// Play and Shuffle: the artist as the context.
    fn sp_artist_buttons(&mut self, ui: &mut Ui, bplay: Rect, bshuffle: Rect, id: &str, salt: &str) -> Option<PlayTarget> {
        let p = ui.painter().clone();
        let mut out = None;
        for (b, label, icon, shuffled) in [(bplay, "Play", Icon::Play, false), (bshuffle, "Shuffle", Icon::Shuffle, true)] {
            let resp = ui.interact(b, Id::new(("sp_artist_play", salt, shuffled)), Sense::click());
            hand(&resp);
            p.rect_filled(b, CornerRadius::same(2), if resp.hovered() { sp::TOGGLE_ON } else { sp::CHIP });
            icons::paint(&p, icon, pos2(b.min.x + 17.0, b.min.y + 14.0), 0.8, sp::TEXT);
            text(&p, b.min.x + 32.0, b.min.y + 18.5, label, regular(12.5), sp::TEXT, b.width() - 34.0);
            if resp.clicked() {
                out = Some(PlayTarget::Context { uri: format!("spotify:artist:{id}"), track_uri: None, index: None, shuffle: shuffled });
            }
        }
        out
    }

    /// Liked songs: runs of one album share a 40px cover (as in a playlist), the album and year
    /// said once; then Show all.
    fn sp_artist_liked(&mut self, ui: &mut Ui, o: Pos2, vp: Rect, layout: &Layout, id: &str, cols: (f32, f32)) -> Option<PlayTarget> {
        let ly = layout.liked_y?;
        let (cov_x, rx) = cols;
        let vis = |y0: f32, y1: f32| y1 >= vp.min.y && y0 <= vp.max.y;
        let p = ui.painter().clone();
        let total = self.sp.artists.liked.len();
        if vis(ly, ly + 33.0) {
            let h = text(&p, o.x + cov_x, o.y + ly + 20.0, "Liked songs", semibold(14.5), sp::TEXT, 200.0);
            text(&p, h.max.x + 12.0, o.y + ly + 20.0, &super::thousands(total), regular(12.5), sp::TEXT_SECONDARY, 80.0);
            p.rect_filled(Rect::from_min_max(pos2(o.x + cov_x, o.y + ly + 32.0), pos2(o.x + rx, o.y + ly + 33.0)), CornerRadius::ZERO, sp::LINE);
        }
        let gutter = cov_x + LIKED_COVER + 20.0;
        let c_title = cov_x + LIKED_COVER + 40.0;
        let c_album = cov_x + LIKED_COVER + 270.0;
        let col_time = rx - 34.0;
        let now_uri = self.player.now.as_ref().map(|n| n.uri.clone());
        let focus = self.sp.focus;
        let mut clicked: Option<(usize, RowClick)> = None;
        let mut open_album: Option<String> = None;
        let list = format!("aliked:{id}");
        for &(start, n, ry) in &layout.liked_runs {
            let inner = (n as f32 * LIKED_ROW).max(LIKED_COVER);
            if !vis(ry, ry + inner + LIKED_PAD * 2.0 + 1.0) {
                continue;
            }
            let tracks: Vec<Track> = (start..start + n).filter_map(|k| self.lists.get(LIKED).and_then(|l| l.tracks.get(self.sp.artists.liked[k])).cloned()).collect();
            let Some(first) = tracks.first() else { continue };
            let cov = Rect::from_min_size(pos2(o.x + cov_x, o.y + ry + LIKED_PAD), vec2(LIKED_COVER, LIKED_COVER));
            self.cover_in(ui, first.cover(300), cov, 0);
            let cresp = ui.interact(cov, Id::new(("sp_artist_liked_cover", start)), Sense::click());
            hand(&cresp);
            if cresp.clicked() {
                open_album = first.album.as_ref().and_then(|a| a.id.clone());
            }
            let mut ty = o.y + ry + LIKED_PAD + (inner - n as f32 * LIKED_ROW) / 2.0;
            for (j, t) in tracks.iter().enumerate() {
                let row = Rect::from_min_max(pos2(o.x + gutter - 12.0, ty), pos2(o.x + rx, ty + LIKED_ROW));
                let resp = ui.interact(row, Id::new(("sp_artist_liked_row", start + j)), Sense::click());
                let playing = now_uri.as_deref() == Some(t.uri.as_str());
                let sel = self.sp.artists.sel == Some(Sel::Liked(t.uri.clone())) || self.sp.picks.has(&list, start + j);
                let band = Rect::from_min_max(pos2(row.min.x, ty + 2.0), pos2(row.max.x, ty + LIKED_ROW - 2.0));
                if sel {
                    p.rect_filled(band, CornerRadius::same(2), if focus == Focus::Page { sp::ACCENT_SELECTION } else { sp::SELECTION_INACTIVE });
                }
                self.song_row_hover(ui, &p, row, band, sel, false);
                let sel_text = sel && focus == Focus::Page;
                let second = if sel_text { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_SECONDARY };
                let base = ty + 20.5;
                if j == 0 {
                    let a = t.album.as_ref();
                    let label = match a.map(|a| a.year()).unwrap_or("") {
                        "" => t.album_name().to_string(),
                        y => format!("{}  ·  {y}", t.album_name()),
                    };
                    text(&p, o.x + c_album, base, &label, regular(12.5), second, col_time - c_album - 46.0);
                }
                if playing {
                    icons::paint(&p, Icon::Speaker, pos2(o.x + gutter, ty + LIKED_ROW / 2.0), 0.8, sp::accent_playing());
                }
                let title_c = if playing { sp::accent_playing() } else if sel_text { sp::SELECTION_TEXT } else { sp::TEXT };
                text(&p, o.x + c_title, base, &t.name, regular(13.5), title_c, c_album - c_title - 16.0);
                // Every song here is liked: no heart, as on Liked Songs.
                text_end(&p, o.x + col_time + 22.0, base, &clock(t.duration_ms), regular(12.5), if playing { sp::accent_playing() } else { second });
                if let Some(click) = self.song_click(&resp) {
                    clicked = Some((start + j, click));
                }
                ty += LIKED_ROW;
            }
            let line = o.y + ry + inner + LIKED_PAD * 2.0;
            p.rect_filled(Rect::from_min_max(pos2(o.x + cov_x, line), pos2(o.x + rx, line + 1.0)), CornerRadius::ZERO, sp::LINE);
        }
        // Show all, under the last song, lined up with the titles.
        if let Some(sy) = layout.show_all_y {
            if vis(sy, sy + 34.0) {
                let open = self.sp.artists.liked_open;
                let label = if open { "Show less".to_string() } else { format!("Show all {}", super::thousands(total)) };
                let r = text(&p, o.x + c_title, o.y + sy + 24.0, &label, regular(12.5), sp::TEXT_SECONDARY, 200.0);
                icons::paint(&p, if open { Icon::ChevronUp } else { Icon::ChevronDown }, pos2(r.max.x + 10.0, o.y + sy + 20.0), 1.0, sp::TEXT_SECONDARY);
                let resp = ui.interact(Rect::from_min_max(pos2(r.min.x - 4.0, o.y + sy + 8.0), pos2(r.max.x + 20.0, o.y + sy + 30.0)), Id::new(("sp_artist_show_all", id)), Sense::click());
                hand(&resp);
                if resp.clicked() {
                    self.sp.artists.liked_open = !open;
                }
            }
        }
        if let Some(a) = open_album {
            self.go(Page::Album(a));
        }
        let (k, click) = clicked?;
        self.sp.focus = Focus::Page;
        let uris: Vec<String> = self.sp.artists.liked.iter().filter_map(|&i| self.lists.get(LIKED).and_then(|l| l.tracks.get(i)).map(|t| t.uri.clone())).collect();
        let uri = uris.get(k).cloned()?;
        let all = uris.clone();
        let act = self.sp_row_click(&list, k, &uri, click, move |_| all);
        let target = PlayTarget::Tracks { uris, index: Some(k as u32), shuffle: self.player.shuffle, context: None };
        match act {
            RowAct::Keep => {}
            RowAct::Deselect => {
                if self.sp.artists.sel == Some(Sel::Liked(uri.clone())) {
                    self.sp.artists.sel = None;
                }
            }
            _ => self.sp.artists.sel = Some(Sel::Liked(uri.clone())),
        }
        match act {
            RowAct::Play => Some(target),
            RowAct::Menu(at) => {
                let track = self.sp.artists.liked.get(k).and_then(|&i| self.lists.get(LIKED).and_then(|l| l.tracks.get(i))).cloned()?;
                let ctx = ui.ctx().clone();
                self.sp_open_track_menu(&ctx, at, &list, track, Some(MenuPlay::Target(target)));
                None
            }
            _ => None,
        }
    }

    /// Other releases: heading, pills, and the releases, each opening in place.
    fn sp_artist_releases(&mut self, ui: &mut Ui, o: Pos2, vp: Rect, layout: &Layout, id: &str, cols: (f32, f32)) -> Option<PlayTarget> {
        let ry = layout.releases_y?;
        let (cov_x, rx) = cols;
        let vis = |y0: f32, y1: f32| y1 >= vp.min.y && y0 <= vp.max.y;
        let p = ui.painter().clone();
        if vis(ry, ry + 72.0) {
            let h = text(&p, o.x + cov_x, o.y + ry + 18.0, "Other releases", semibold(14.5), sp::TEXT, 200.0);
            text(&p, h.max.x + 22.0, o.y + ry + 18.0, "not in your library", regular(12.5), sp::TEXT_TERTIARY, 200.0);
            // Newest / Oldest.
            let label = self.sp.artists.order.label();
            let lw = text_width(&p, label, regular(12.5));
            let button = Rect::from_min_max(pos2(o.x + rx - 16.0 - lw - 4.0, o.y + ry + 2.0), pos2(o.x + rx + 4.0, o.y + ry + 26.0));
            let resp = ui.interact(button, Id::new(("sp_artist_order", id)), Sense::click());
            hand(&resp);
            text_end(&p, o.x + rx - 16.0, o.y + ry + 18.0, label, regular(12.5), sp::TEXT);
            icons::paint(&p, Icon::ChevronDown, pos2(o.x + rx - 4.0, o.y + ry + 14.0), 1.0, sp::TEXT_SECONDARY);
            if resp.clicked() {
                self.sp.artists.order_menu = !self.sp.artists.order_menu;
            }
            if self.sp.artists.order_menu {
                self.sp_artist_order_menu(ui, button);
            }
            // Type pills, with their counts.
            let mut x = o.x + cov_x;
            for (kind, count) in self.sp_release_counts(id) {
                let on = self.sp.artists.kind == kind;
                let lw = text_width(&p, kind.label(), regular(12.5));
                let cs = count.to_string();
                let cw = text_width(&p, &cs, regular(12.0));
                let pill = Rect::from_min_size(pos2(x, o.y + ry + 32.0), vec2(11.0 + lw + 12.0 + cw + 11.0, 26.0));
                let resp = ui.interact(pill, Id::new(("sp_artist_pill", kind.label())), Sense::click());
                hand(&resp);
                p.rect_filled(pill, CornerRadius::same(13), if on { sp::PILL_ON } else { sp::PILL });
                text(&p, pill.min.x + 11.0, pill.min.y + 17.5, kind.label(), regular(12.5), if on { sp::PILL_TEXT_ON } else { sp::PILL_TEXT }, lw + 2.0);
                text_end(&p, pill.max.x - 11.0, pill.min.y + 17.5, &cs, regular(12.0), if on { sp::PILL_TEXT } else { sp::TEXT_TERTIARY });
                if resp.clicked() {
                    self.sp.artists.kind = kind;
                }
                x = pill.max.x + 8.0;
            }
            p.rect_filled(Rect::from_min_max(pos2(o.x + cov_x, o.y + ry + 72.0), pos2(o.x + rx, o.y + ry + 73.0)), CornerRadius::ZERO, sp::LINE);
        }
        if layout.rows.is_empty() {
            let failed = self.sp.artists.discography_failed.contains(id);
            let (msg, retry) = if failed {
                ("Couldn't load their other releases.", true)
            } else {
                ("", false)
            };
            let r = text(&p, o.x + cov_x, o.y + ry + 100.0, msg, regular(13.0), sp::TEXT_TERTIARY, 400.0);
            if retry {
                let b = text(&p, r.max.x + 10.0, o.y + ry + 100.0, "Retry", regular(13.0), sp::TEXT, 120.0);
                let resp = ui.interact(b.expand(4.0), Id::new(("sp_artist_retry", id)), Sense::click());
                hand(&resp);
                if resp.clicked() {
                    self.sp.artists.discography_failed.remove(id);
                    self.requested.remove(&format!("sp_releases:{id}"));
                }
            }
            return None;
        }

        // Releases near the view that still wait for their facts. Merged groups: ask for the next
        // ones of each group (round the groups, so the merge can go on). One group: the rows
        // nearest the view. One batch at a time either way.
        let near = vp.expand2(vec2(0.0, vp.height()));
        let placed = self.sp.artists.rows.len();
        if self.sp.artists.kind == Kind::All {
            if layout.rows.iter().skip(placed).any(|(y, h)| y + h >= near.min.y && *y <= near.max.y) {
                self.sp_request_releases(id);
            }
        } else {
            let a = layout.rows.partition_point(|(y, h)| y + h < near.min.y);
            let b = layout.rows.partition_point(|(y, _)| *y <= near.max.y);
            let mut missing: Vec<(f32, String)> = (a..b.min(placed))
                .filter_map(|k| {
                    let rid = &self.sp.artists.rows[k].1;
                    let (y, h) = layout.rows[k];
                    (!self.sp.artists.refs.contains_key(rid) && !self.sp.artists.refs_asked.contains(rid)).then(|| ((y + h / 2.0 - vp.center().y).abs(), rid.clone()))
                })
                .collect();
            missing.sort_by(|x, y| x.0.total_cmp(&y.0));
            self.sp_send_releases(missing.into_iter().map(|(_, r)| r).take(BATCH).collect());
        }

        let tx = cov_x + RELEASE_COVER + 18.0;
        let col_time = rx - 34.0;
        let now_uri = self.player.now.as_ref().map(|n| n.uri.clone());
        let focus = self.sp.focus;
        let first = layout.rows.partition_point(|(y, h)| y + h < vp.min.y);
        let last = layout.rows.partition_point(|(y, _)| *y <= vp.max.y);
        let mut toggle: Option<String> = None;
        let mut save: Option<String> = None;
        let mut play = None;
        for k in first..last {
            let (y0, h) = layout.rows[k];
            let y = o.y + y0;
            let Some((group, rid)) = self.sp.artists.rows.get(k).cloned() else {
                // Not here yet: a quiet placeholder.
                p.rect_filled(Rect::from_min_size(pos2(o.x + cov_x, y + 8.0), vec2(RELEASE_COVER, RELEASE_COVER)), CornerRadius::ZERO, sp::FIELD);
                p.rect_filled(Rect::from_min_size(pos2(o.x + tx, y + 20.0), vec2(120.0 + (k * 37 % 90) as f32, 10.0)), CornerRadius::same(3), sp::FIELD);
                p.rect_filled(Rect::from_min_size(pos2(o.x + tx, y + 42.0), vec2(90.0, 8.0)), CornerRadius::same(3), sp::FIELD);
                p.rect_filled(Rect::from_min_max(pos2(o.x + cov_x, y + h), pos2(o.x + rx, y + h + 1.0)), CornerRadius::ZERO, sp::LINE);
                continue;
            };
            let Some(r) = self.sp.artists.refs.get(&rid).cloned() else {
                p.rect_filled(Rect::from_min_size(pos2(o.x + cov_x, y + 8.0), vec2(RELEASE_COVER, RELEASE_COVER)), CornerRadius::ZERO, sp::FIELD);
                p.rect_filled(Rect::from_min_size(pos2(o.x + tx, y + 20.0), vec2(120.0 + (k * 37 % 90) as f32, 10.0)), CornerRadius::same(3), sp::FIELD);
                p.rect_filled(Rect::from_min_size(pos2(o.x + tx, y + 42.0), vec2(90.0, 8.0)), CornerRadius::same(3), sp::FIELD);
                p.rect_filled(Rect::from_min_max(pos2(o.x + cov_x, y + h), pos2(o.x + rx, y + h + 1.0)), CornerRadius::ZERO, sp::LINE);
                continue;
            };
            let open = self.sp.artists.open.as_deref() == Some(rid.as_str());
            let sel = self.sp.artists.sel == Some(Sel::Release(rid.clone()));
            let sel_text = sel && focus == Focus::Page;
            let head = Rect::from_min_max(pos2(o.x + cov_x - 8.0, y + 4.0), pos2(o.x + rx, y + RELEASE_ROW - 4.0));
            if open {
                p.rect_filled(Rect::from_min_max(pos2(o.x + cov_x - 8.0, y + 4.0), pos2(o.x + rx, y + h)), CornerRadius::same(2), sp::RELEASE_OPEN);
            }
            if sel {
                p.rect_filled(head, CornerRadius::same(2), if focus == Focus::Page { sp::ACCENT_SELECTION } else { sp::SELECTION_INACTIVE });
            }
            let resp = ui.interact(head, Id::new(("sp_release", &rid)), Sense::click());
            let cov = Rect::from_min_size(pos2(o.x + cov_x, y + (RELEASE_ROW - RELEASE_COVER) / 2.0), vec2(RELEASE_COVER, RELEASE_COVER));
            self.cover_in(ui, r.cover(300), cov, 0);
            let icon_c = if sel_text { sp::SELECTION_ICON } else { sp::TEXT_SECONDARY };
            let title = text(&p, o.x + tx, y + 31.0, &r.name, regular(14.0), if sel_text { sp::SELECTION_TEXT } else { sp::TEXT }, rx - tx - 170.0);
            icons::paint(&p, if open { Icon::ChevronDown } else { Icon::ChevronRight }, pos2(title.max.x + 14.0, y + 26.5), 1.0, icon_c);
            let songs = r.total_tracks.unwrap_or(0) as usize;
            let sub = if group == 3 {
                [Some("Appears on".to_string()), Some(r.artists_str()).filter(|s| !s.is_empty()), Some(r.year().to_string()).filter(|s| !s.is_empty())]
            } else {
                [Some(type_label(&r).to_string()), Some(r.year().to_string()).filter(|s| !s.is_empty()), (songs > 0).then(|| plural(songs, "song", "songs"))]
            };
            let sub: Vec<String> = sub.into_iter().flatten().collect();
            text(&p, o.x + tx, y + 50.0, &sub.join("  ·  "), regular(12.5), if sel_text { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_SECONDARY }, rx - tx - 170.0);
            let liked = self.sp.artists.liked_by_album.get(&rid).copied().unwrap_or(0);
            if liked > 0 {
                let second = if sel_text { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_TERTIARY };
                icons::paint(&p, Icon::Heart, pos2(o.x + rx - 118.0, y + RELEASE_ROW / 2.0), 0.7, sp::accent_liked());
                text(&p, o.x + rx - 106.0, y + RELEASE_ROW / 2.0 + 4.5, &format!("{liked} liked"), regular(12.0), second, 80.0);
            }
            // + saves the release.
            let plus_c = pos2(o.x + rx - 18.0, y + RELEASE_ROW / 2.0);
            let plus = ui.interact(Rect::from_center_size(plus_c, vec2(28.0, 28.0)), Id::new(("sp_release_save", &rid)), Sense::click());
            hand(&plus);
            p.circle_stroke(plus_c, 12.0, egui::Stroke::new(1.4, if sel_text { sp::SELECTION_ICON } else if plus.hovered() { sp::SAVE_PLUS } else { sp::SAVE_RING }));
            icons::paint(&p, Icon::Plus, plus_c, 0.75, if sel_text { sp::SELECTION_ICON } else { sp::SAVE_PLUS });
            if plus.clicked() {
                save = Some(rid.clone());
            } else if resp.clicked() {
                toggle = Some(rid.clone());
            }
            if resp.secondary_clicked() {
                self.sp.artists.menu = resp.interact_pointer_pos().map(|at| (rid.clone(), at));
            }
            hand(&resp);

            // Opened: its songs under the header text, as a saved album's.
            if open {
                let tracks: Vec<Track> = self.albums.get(&rid).and_then(|a| a.tracks.as_ref()).map(|t| t.items.clone()).unwrap_or_default();
                if tracks.is_empty() {
                    self.request_once(&format!("album:{rid}"), Req::Album(rid.clone()));
                }
                let uri = r.uri.clone().unwrap_or_else(|| format!("spotify:album:{rid}"));
                let mut ty = y + RELEASE_ROW;
                for (i, t) in tracks.iter().enumerate() {
                    if ty > o.y + vp.max.y {
                        break;
                    }
                    let row = Rect::from_min_max(pos2(o.x + tx - 8.0, ty), pos2(o.x + rx, ty + TRACK_ROW));
                    if ty + TRACK_ROW >= o.y + vp.min.y {
                        let tresp = ui.interact(row, Id::new(("sp_release_track", &rid, i)), Sense::click());
                        let playing = now_uri.as_deref() == Some(t.uri.as_str());
                        let rel_list = format!("rel:{rid}");
                        let tsel = self.sp.artists.sel == Some(Sel::Track(rid.clone(), i)) || self.sp.picks.has(&rel_list, i);
                        if tsel {
                            p.rect_filled(row, CornerRadius::same(2), if focus == Focus::Page { sp::ACCENT_SELECTION } else { sp::SELECTION_INACTIVE });
                        }
                        self.song_row_hover(ui, &p, row, row, tsel, false);
                        let st = tsel && focus == Focus::Page;
                        if playing {
                            icons::paint(&p, Icon::Speaker, pos2(row.min.x + 18.0, ty + TRACK_ROW / 2.0), 0.8, sp::accent_playing());
                        } else {
                            text(&p, o.x + tx + 4.0, ty + 18.5, &(i + 1).to_string(), regular(12.0), if st { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_TERTIARY }, 26.0);
                        }
                        text(&p, o.x + tx + 32.0, ty + 18.5, &t.name, regular(13.5), if playing { sp::accent_playing() } else if st { sp::SELECTION_TEXT } else { sp::TEXT }, col_time - tx - 120.0);
                        if t.id.as_ref().is_some_and(|tid| self.liked_set.contains(tid)) {
                            icons::paint(&p, Icon::Heart, pos2(o.x + col_time - 34.0, ty + TRACK_ROW / 2.0), 0.75, sp::accent_liked());
                        }
                        text_end(&p, o.x + col_time + 22.0, ty + 18.5, &clock(t.duration_ms), regular(12.5), if playing { sp::accent_playing() } else if st { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_SECONDARY });
                        if let Some(click) = self.song_click(&tresp) {
                            let target = PlayTarget::Context { uri: uri.clone(), track_uri: Some(t.uri.clone()), index: Some(i as u32), shuffle: self.player.shuffle };
                            let all: Vec<String> = tracks.iter().map(|t| t.uri.clone()).collect();
                            let act = self.sp_row_click(&rel_list, i, &t.uri, click, move |_| all);
                            self.sp.focus = Focus::Page;
                            match act {
                                RowAct::Keep => {}
                                RowAct::Deselect => {
                                    if self.sp.artists.sel == Some(Sel::Track(rid.clone(), i)) {
                                        self.sp.artists.sel = None;
                                    }
                                }
                                _ => self.sp.artists.sel = Some(Sel::Track(rid.clone(), i)),
                            }
                            match act {
                                RowAct::Play => play = Some(target),
                                RowAct::Menu(at) => {
                                    let ctx = ui.ctx().clone();
                                    self.sp_open_track_menu(&ctx, at, &rel_list, super::menu::with_album(t, &rid), Some(MenuPlay::Target(target)));
                                }
                                _ => {}
                            }
                        }
                    }
                    ty += TRACK_ROW;
                }
                if tracks.is_empty() {
                    for k in 0..self.sp_release_songs(&rid).min(30) {
                        let ty = y + RELEASE_ROW + k as f32 * TRACK_ROW;
                        p.rect_filled(Rect::from_min_size(pos2(o.x + tx + 32.0, ty + 10.0), vec2(120.0 + (k * 37 % 90) as f32, 9.0)), CornerRadius::same(3), sp::FIELD);
                    }
                }
            }
            p.rect_filled(Rect::from_min_max(pos2(o.x + cov_x, y + h), pos2(o.x + rx, y + h + 1.0)), CornerRadius::ZERO, sp::LINE);
        }
        if let Some(rid) = toggle {
            self.sp.focus = Focus::Page;
            let st = &mut self.sp.artists;
            st.open = if st.open.as_deref() == Some(rid.as_str()) { None } else { Some(rid.clone()) };
            st.sel = Some(Sel::Release(rid));
        }
        if let Some(rid) = save {
            self.actions.push(Action::SaveAlbum(rid, true));
        }
        play
    }

    /// Asks for the facts of the releases the merge needs next, one batch at a time: from each
    /// group in turn, the next ones not asked for yet.
    fn sp_request_releases(&mut self, id: &str) {
        if self.sp.artists.refs_at.is_some_and(|t| t.elapsed() < STALE) || !self.logged_in() {
            return;
        }
        let cursors = self.sp.artists.cursors.clone();
        let order = self.sp.artists.order;
        let mut queues: Vec<Vec<String>> = cursors
            .iter()
            .map(|&(g, at)| {
                let mut ids = self.sp_release_group(id, g);
                if order == Order::Oldest {
                    ids.reverse();
                }
                ids.into_iter().skip(at).filter(|r| !self.sp.artists.refs.contains_key(r) && !self.sp.artists.refs_asked.contains(r)).collect()
            })
            .collect();
        let mut batch: Vec<String> = Vec::new();
        let mut i = 0;
        while batch.len() < BATCH && queues.iter().any(|q| !q.is_empty()) {
            let k = i % queues.len();
            if !queues[k].is_empty() {
                batch.push(queues[k].remove(0));
            }
            i += 1;
        }
        self.sp_send_releases(batch);
    }

    fn sp_send_releases(&mut self, batch: Vec<String>) {
        if batch.is_empty() || self.sp.artists.refs_at.is_some_and(|t| t.elapsed() < STALE) || !self.logged_in() {
            return;
        }
        for r in &batch {
            self.sp.artists.refs_asked.insert(r.clone());
        }
        self.sp.artists.refs_at = Some(Instant::now());
        self.api.send(Req::ReleaseRefs(batch));
    }

    /// The index's sort menu (39), as Albums' sort menu.
    fn sp_artist_sort_menu(&mut self, ui: &mut Ui, button: Rect) {
        let ctx = ui.ctx().clone();
        let at = pos2(button.min.x, button.max.y + 4.0);
        // The click on the button itself toggles the menu (it opened in this same frame).
        let on_button = ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| button.contains(p));
        let mut pick = None;
        let area = egui::Area::new(Id::new("sp_artists_sort_menu")).order(egui::Order::Foreground).fixed_pos(at).show(&ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(170.0, 30.0 * IndexSort::ALL.len() as f32 + 8.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(3), sp::SURFACE_POPUP);
            p.rect_stroke(rect, CornerRadius::same(3), egui::Stroke::new(1.0, sp::TITLE_SEPARATOR), egui::StrokeKind::Inside);
            for (i, s) in IndexSort::ALL.into_iter().enumerate() {
                let row = Rect::from_min_size(pos2(rect.min.x + 4.0, rect.min.y + 4.0 + 30.0 * i as f32), vec2(162.0, 30.0));
                let resp = ui.interact(row, Id::new(("sp_artists_sort_item", i)), Sense::click());
                if resp.hovered() {
                    p.rect_filled(row, CornerRadius::same(2), sp::MENU_HOVER);
                }
                let c = if s == self.sp.artists.sort || resp.hovered() { sp::TEXT } else { sp::TEXT_SECONDARY };
                text(p, row.min.x + 14.0, row.min.y + 19.5, s.label(), regular(13.0), c, 140.0);
                if resp.clicked() {
                    pick = Some(s);
                }
            }
        });
        if let Some(s) = pick {
            self.sp.artists.sort = s;
            self.sp.artists.sort_menu = false;
        } else if ctx.input(|i| i.pointer.any_click()) && !area.response.hovered() && !on_button {
            self.sp.artists.sort_menu = false;
        }
    }

    fn sp_artist_order_menu(&mut self, ui: &mut Ui, button: Rect) {
        let ctx = ui.ctx().clone();
        let at = pos2(button.max.x - 140.0, button.max.y + 4.0);
        let on_button = ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| button.contains(p));
        let mut pick = None;
        let area = egui::Area::new(Id::new("sp_artist_order_menu")).order(egui::Order::Foreground).fixed_pos(at).show(&ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(140.0, 68.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(3), sp::SURFACE_POPUP);
            p.rect_stroke(rect, CornerRadius::same(3), egui::Stroke::new(1.0, sp::TITLE_SEPARATOR), egui::StrokeKind::Inside);
            for (i, o) in [Order::Newest, Order::Oldest].into_iter().enumerate() {
                let row = Rect::from_min_size(pos2(rect.min.x + 4.0, rect.min.y + 4.0 + 30.0 * i as f32), vec2(132.0, 30.0));
                let resp = ui.interact(row, Id::new(("sp_artist_order_item", i)), Sense::click());
                if resp.hovered() {
                    p.rect_filled(row, CornerRadius::same(2), sp::MENU_HOVER);
                }
                text(p, row.min.x + 14.0, row.min.y + 19.5, o.label(), regular(13.0), if o == self.sp.artists.order { sp::TEXT } else { sp::TEXT_SECONDARY }, 110.0);
                if resp.clicked() {
                    pick = Some(o);
                }
            }
        });
        if let Some(o) = pick {
            self.sp.artists.order = o;
            self.sp.artists.order_menu = false;
        } else if ctx.input(|i| i.pointer.any_click()) && !area.response.hovered() && !on_button {
            self.sp.artists.order_menu = false;
        }
    }

    /// A release's right-click menu: Open release.
    fn sp_release_menu(&mut self, ui: &mut Ui) {
        let Some((rid, at)) = self.sp.artists.menu.clone() else { return };
        let ctx = ui.ctx().clone();
        let mut chosen = false;
        let area = egui::Area::new(Id::new("sp_release_menu")).order(egui::Order::Foreground).fixed_pos(at).show(&ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(180.0, 38.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(3), sp::SURFACE_POPUP);
            p.rect_stroke(rect, CornerRadius::same(3), egui::Stroke::new(1.0, sp::TITLE_SEPARATOR), egui::StrokeKind::Inside);
            let row = Rect::from_min_size(pos2(rect.min.x + 4.0, rect.min.y + 4.0), vec2(172.0, 30.0));
            let resp = ui.interact(row, Id::new("sp_release_menu_open"), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(2), sp::MENU_HOVER);
            }
            text(p, row.min.x + 14.0, row.min.y + 19.5, "Open release", regular(13.0), sp::TEXT, 150.0);
            chosen = resp.clicked();
        });
        if chosen {
            self.sp.artists.menu = None;
            self.go(Page::Album(rid));
        } else if (ctx.input(|i| i.pointer.any_pressed()) && !area.response.hovered() && !ctx.input(|i| i.pointer.secondary_pressed())) || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.sp.artists.menu = None;
        }
    }

    /// A release you saved from Other releases joins Saved albums at once, from its facts
    /// (its songs come with the bands' batches).
    pub(in crate::app) fn sp_release_saved(&mut self, id: &str) {
        if self.albums.contains_key(id) || self.saved_albums.iter().any(|a| a.id == id) {
            return;
        }
        if let Some(r) = self.sp.artists.refs.get(id) {
            self.saved_albums.insert(0, album_from_ref(r));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dates(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn merges_groups_newest_first_and_waits_for_unknown_dates() {
        let d = dates(&[("a1", "2021"), ("a2", "2017"), ("s1", "2022"), ("s2", "2020"), ("c1", "2018"), ("p1", "2020")]);
        let groups = vec![(0, vec!["a1", "a2", "a3"]), (1, vec!["s1", "s2"]), (2, vec!["c1"]), (3, vec!["p1"])];
        let (rows, cursors) = merge(&groups, |r| d.get(r).cloned(), Order::Newest);
        let ids: Vec<&str> = rows.iter().map(|(_, r)| r.as_str()).collect();
        // Ties keep group order (the EP before the album it appears on); a3 has no date yet, so
        // the merge stops before anything that could come after it.
        assert_eq!(ids, ["s1", "a1", "s2", "p1", "c1", "a2"]);
        assert_eq!(cursors, vec![(0, 2), (1, 2), (2, 1), (3, 1)]);
    }

    #[test]
    fn merges_oldest_first_from_the_ends() {
        let d = dates(&[("a1", "2021"), ("a2", "2012"), ("s1", "2022")]);
        let groups = vec![(0, vec!["a1", "a2"]), (1, vec!["s1"])];
        let (rows, _) = merge(&groups, |r| d.get(r).cloned(), Order::Oldest);
        let ids: Vec<&str> = rows.iter().map(|(_, r)| r.as_str()).collect();
        assert_eq!(ids, ["a2", "a1", "s1"]);
    }

    #[test]
    fn nothing_placed_until_every_head_is_known() {
        let d = dates(&[("a1", "2021")]);
        let groups = vec![(0, vec!["a1"]), (1, vec!["s1"])];
        let (rows, cursors) = merge(&groups, |r| d.get(r).cloned(), Order::Newest);
        assert!(rows.is_empty());
        assert_eq!(cursors, vec![(0, 0), (1, 0)]);
    }

    fn entry(name: &str, albums: usize, followed: bool, liked: usize, newest: &str) -> IndexEntry {
        IndexEntry { id: name.to_lowercase(), name: name.into(), albums, image: None, followed, liked, newest: newest.into() }
    }

    /// 39, 40: each sort orders by its measure with ties in name order; Followed and the filter
    /// narrow the list first.
    #[test]
    fn index_sorts_and_followed() {
        // Name order already (as the index is kept).
        let index = vec![
            entry("Ana Ferreira", 1, false, 1, "2026-10-28"),
            entry("Glass Coast", 1, true, 1, "2026-10-25"),
            entry("Kasimir", 1, true, 1, "2026-10-30"),
            entry("The Lantern Fleet", 2, true, 11, "2026-10-31"),
            entry("Okon", 1, true, 0, "2026-10-27"),
            entry("Sable Twins", 1, false, 2, "2026-10-31"),
        ];
        let names = |v: Vec<usize>| v.into_iter().map(|i| index[i].name.as_str()).collect::<Vec<_>>().join(", ");
        assert_eq!(names(index_order(&index, "", false, IndexSort::Name)), "Ana Ferreira, Glass Coast, Kasimir, The Lantern Fleet, Okon, Sable Twins");
        assert_eq!(names(index_order(&index, "", false, IndexSort::Liked)), "The Lantern Fleet, Sable Twins, Ana Ferreira, Glass Coast, Kasimir, Okon");
        assert_eq!(names(index_order(&index, "", false, IndexSort::Recent)), "The Lantern Fleet, Sable Twins, Kasimir, Ana Ferreira, Okon, Glass Coast");
        assert_eq!(names(index_order(&index, "", false, IndexSort::Albums)), "The Lantern Fleet, Ana Ferreira, Glass Coast, Kasimir, Okon, Sable Twins");
        assert_eq!(names(index_order(&index, "", true, IndexSort::Liked)), "The Lantern Fleet, Glass Coast, Kasimir, Okon");
        assert_eq!(names(index_order(&index, "a", true, IndexSort::Name)), "Glass Coast, Kasimir, The Lantern Fleet");
    }

    /// Liked songs count every artist on the song; the newest date is the later of a liked song
    /// and a saved album.
    #[test]
    fn index_stats_counts_and_dates() {
        use crate::model::ArtistRef;
        let by = |ids: &[&str]| ids.iter().map(|id| ArtistRef { id: Some(id.to_string()), ..Default::default() }).collect::<Vec<_>>();
        let liked = vec![
            Track { artists: by(&["a", "b"]), added_at: Some("2026-10-01".into()), ..Default::default() },
            Track { artists: by(&["a"]), added_at: Some("2026-10-05".into()), ..Default::default() },
        ];
        let saved = vec![Album { artists: by(&["b"]), added_at: Some("2026-10-20T08:00:00Z".into()), ..Default::default() }];
        let st = index_stats(&liked, &saved);
        assert_eq!(st["a"], (2, "2026-10-05".to_string()));
        assert_eq!(st["b"], (1, "2026-10-20T08:00:00Z".to_string()));
    }

    #[test]
    fn index_order_and_initials() {
        assert_eq!(sort_name("The Lantern Fleet"), "lantern fleet");
        assert_eq!(initials("The Lantern Fleet"), "LF");
        assert_eq!(initials("Ward & Vale"), "WV");
        assert_eq!(initials("Okon"), "O");
    }
}

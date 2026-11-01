//! The release page (slice 16, redrawn in 18g; locked mockups 55-58): an album, single, EP or
//! compilation opened as a page, from an album band's cover or a list row on Albums, a cover in a
//! playlist, Open release on the artist page, the playing song in the control bar, or an album in
//! search. The whole page scrolls:
//!
//! - the header: the 150 cover, and beside it the release's type, its title at 22, the artists
//!   (links to their pages; a Various Artists credit is plain gray), one line of year, songs and
//!   length, then Play, Shuffle and the save control (a check when it's in your library, + when it
//!   isn't);
//! - the songs, full width, on the Albums band's row metrics: "Disc N" heads a release of several
//!   discs (numbering restarts on each), a compilation credited to Various Artists gets an Artist
//!   column, other artists on a song are "with …" after its title;
//! - quiet lines for the full release date (only when it's known to the day or month), the label,
//!   ℗ and ©, each only when there's something to say;
//! - Other saved albums by the first artist: your library's, no request, one row of whole tiles;
//!   nothing at all when there are none.
//!
//! Once the header's buttons have scrolled away, a bar pins at the top of the page with the
//! cover, the title, Play, Shuffle and the save control (as the artist page's, 05); the scrollbar
//! starts under it. There is no Download (cut, see SLICES.md).

use egui::{pos2, vec2, CornerRadius, Id, Pos2, Rect, Sense, Ui};

use super::super::theme::sp;
use super::super::{Action, App, Page, PlayTarget};
use super::albums::{release_date_words, release_kind, ROW};
use super::icons::{self, Icon};
use super::{base, clock, flat_face, hand, regular, save_ring, semibold, text, text_end, Focus, MenuPlay, RowAct, FS_COL, FS_HEAD, FS_ROW, FS_SMALL, PAD};
use crate::api::Req;
use crate::model::{Album, Track};

/// The sleeve (55).
const COVER: f32 = 150.0;
/// The title beside it, at 22 semibold.
const FS_TITLE: f32 = 22.0;
/// The artists' line.
const FS_ARTISTS: f32 = 12.0;
/// From the cover's foot to the column heading, which is 20 tall; the songs start 4 under it.
const HEAD_GAP: f32 = 22.0;
const HEADER: f32 = 20.0;
/// A "Disc N" subhead, and the gap above every one after the first.
const DISC_H: f32 = 24.0;
const DISC_GAP: f32 = 8.0;
/// The footer's lines: the first 26 under the songs, then one every 14.
const FOOT_LINE: f32 = 14.0;
/// Other saved albums: 104 covers 16 apart, the title and year under each.
const TILE: f32 = 104.0;
const TILE_GAP: f32 = 16.0;
/// The bar that pins once the header's buttons have scrolled away (as the artist page's).
const STICKY: f32 = 36.0;
/// Play and Shuffle, 22 tall.
const BTN_H: f32 = 22.0;
const PLAY_W: f32 = 46.0;
const SHUFFLE_W: f32 = 60.0;
/// Spotify's own Various Artists.
const VARIOUS_ID: &str = "0LyfQWJT6nXafLPZqxe9Of";

/// One line of the song list, in content coordinates.
enum Line {
    /// "Disc N" at `y`.
    Disc(u32, f32),
    /// Song `i` (an index into the tracks), its number on its disc, its row's top.
    Song(usize, usize, f32),
}

/// Where the page's parts sit, from the top of the scrolled content.
struct Layout {
    lines: Vec<Line>,
    /// The first footer line's baseline.
    foot_y: f32,
    /// The strip's heading row, when there is one.
    more_y: Option<f32>,
    height: f32,
}

/// Is this credit Spotify's Various Artists (plain gray, not a link)?
pub(super) fn is_various(a: &crate::model::ArtistRef) -> bool {
    a.id.as_deref() == Some(VARIOUS_ID) || a.name.eq_ignore_ascii_case("various artists")
}

/// The disc numbers in play order, `None` when the release has one disc (or doesn't say).
fn discs(tracks: &[Track]) -> Option<Vec<u32>> {
    let d: Vec<u32> = tracks.iter().map(|t| t.disc_number.unwrap_or(1).max(1)).collect();
    d.iter().any(|&n| n != d[0]).then_some(d)
}

/// "11 songs, 45 min"; "1 hr 4 min" from an hour; just the songs until the list arrives.
pub(super) fn songs_and_length(n: usize, ms: Option<u64>) -> String {
    let songs = if n == 1 { "1 song".to_string() } else { format!("{n} songs") };
    match ms {
        None => songs,
        Some(ms) => {
            let min = ms / 60_000;
            if min >= 60 {
                format!("{songs}, {} hr {} min", min / 60, min % 60)
            } else {
                format!("{songs}, {min} min")
            }
        }
    }
}

/// A copyright line as the footer shows it: "℗ 2019 …" or "© 2019 …", whether the text came with
/// its own mark ("(P) 2019 …", "℗2019 …") or none.
pub(super) fn copyright_line(kind: &str, text: &str) -> String {
    let mut t = text.trim();
    for mark in ["℗", "©", "(P)", "(p)", "(C)", "(c)"] {
        if let Some(rest) = t.strip_prefix(mark) {
            t = rest.trim_start();
            break;
        }
    }
    let mark = if kind.eq_ignore_ascii_case("p") { "℗" } else { "©" };
    format!("{mark} {t}")
}

/// The footer's lines, in order, each only when its data exists: the full release date (known to
/// the day or the month; a year alone is already in the header, and a date whose precision nobody
/// gave may be padded to January 1), the label, the ℗ line, the © line.
pub(super) fn footer_lines(album: &Album) -> Vec<String> {
    let mut out = Vec::new();
    if matches!(album.release_date_precision.as_deref(), Some("day") | Some("month")) {
        let d = release_date_words(album.release_date.as_deref());
        if d.len() > 4 {
            out.push(d);
        }
    }
    if let Some(l) = album.label.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
        out.push(l.to_string());
    }
    for kind in ["P", "C"] {
        if let Some(c) = album.copyrights.iter().find(|c| c.kind.eq_ignore_ascii_case(kind) && !c.text.trim().is_empty()) {
            out.push(copyright_line(kind, &c.text));
        }
    }
    out
}

/// Your saved albums whose first credited artist is `artist`, without `except`, newest first
/// (indices into `saved`).
pub(super) fn other_saved(saved: &[Album], artist: &str, except: &str) -> Vec<usize> {
    let mut out: Vec<usize> = (0..saved.len())
        .filter(|&i| saved[i].id != except && saved[i].artists.first().and_then(|a| a.id.as_deref()) == Some(artist))
        .collect();
    out.sort_by(|&a, &b| saved[b].release_date.cmp(&saved[a].release_date));
    out
}

fn layout(tracks: &[Track], n: usize, foot_lines: usize, more: bool) -> Layout {
    let mut y = PAD + COVER + HEAD_GAP + HEADER + 4.0;
    let mut lines = Vec::with_capacity(n + 2);
    if tracks.is_empty() {
        // Not here yet: placeholder rows where the songs will be.
        y += n.min(30) as f32 * ROW;
    } else {
        let discs = discs(tracks);
        let mut disc = None;
        let mut k = 0;
        for i in 0..tracks.len() {
            if let Some(d) = discs.as_ref().map(|d| d[i]) {
                if disc != Some(d) {
                    if disc.is_some() {
                        y += DISC_GAP;
                    }
                    lines.push(Line::Disc(d, y));
                    y += DISC_H;
                    disc = Some(d);
                    k = 0;
                }
            }
            k += 1;
            lines.push(Line::Song(i, k, y));
            y += ROW;
        }
    }
    let foot_y = y + 26.0;
    let mut end = foot_y + foot_lines as f32 * FOOT_LINE;
    let mut more_y = None;
    if more {
        let my = end + 22.0;
        more_y = Some(my);
        end = my + 26.0 + TILE + 30.0;
    }
    Layout { lines, foot_y, more_y, height: end + PAD + 8.0 }
}

/// Which saved albums the strip shows, and what that was worked out from.
#[derive(Default)]
pub struct ReleaseState {
    more: Vec<usize>,
    more_key: (String, String, usize, String),
    /// The control channel's `release_scroll`: an offset to scroll the page to.
    pub scroll_to: Option<f32>,
    /// Whether the bar was pinned last frame (the scrollbar starts under it).
    pub sticky: bool,
}

impl App {
    pub(in crate::app) fn sp_release(&mut self, ui: &mut Ui, page: Rect, id: &str) {
        self.warm_album(id);
        self.request_once(&format!("album:{id}"), Req::Album(id.to_string()));
        // Until its songs arrive, what's known of it already (a saved album, a release on an
        // artist page or in search) draws the header, with placeholders where the songs will be.
        let album: Option<Album> = self
            .albums
            .get(id)
            .cloned()
            .or_else(|| self.saved_albums.iter().find(|a| a.id == id).cloned())
            .or_else(|| self.sp.artists.refs.get(id).map(super::artists::album_from_ref));
        let saved = self.saved_albums.iter().any(|a| a.id == id);
        let tracks: Vec<Track> = album.as_ref().and_then(|a| a.tracks.as_ref()).map(|t| t.items.clone()).unwrap_or_default();
        let n = tracks.len().max(album.as_ref().and_then(|a| a.total_tracks).unwrap_or(0) as usize);
        let foot = album.as_ref().map(footer_lines).unwrap_or_default();
        let first = album.as_ref().and_then(|a| a.artists.first()).cloned();
        let various = first.as_ref().is_some_and(is_various);
        let compilation_column = various && album.as_ref().is_some_and(|a| release_kind(a) == "Compilation");

        // Other saved albums by the first artist, worked out again only when an input changed.
        let artist_id = first.as_ref().filter(|_| !various).and_then(|a| a.id.clone()).unwrap_or_default();
        let key = (id.to_string(), artist_id.clone(), self.saved_albums.len(), self.saved_albums.first().map(|a| a.id.clone()).unwrap_or_default());
        if key != self.sp.release.more_key {
            self.sp.release.more = if artist_id.is_empty() { Vec::new() } else { other_saved(&self.saved_albums, &artist_id, id) };
            self.sp.release.more_key = key;
        }
        let more = self.sp.release.more.clone();
        let l = layout(&tracks, n, foot.len(), !more.is_empty());

        let w = page.width();
        let (left, rx) = (PAD, w - PAD);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(page));
        child.set_clip_rect(page);
        let mut area = egui::ScrollArea::vertical().id_salt(("sp_release", id)).auto_shrink([false, false]);
        if self.sp.release.sticky {
            area = area.scroll_bar_rect(Rect::from_min_max(pos2(page.min.x, page.min.y + STICKY), page.max));
        }
        if let Some(y) = self.sp.release.scroll_to.take() {
            area = area.vertical_scroll_offset(y);
        }
        let mut play: Option<PlayTarget> = None;
        let mut go: Option<Page> = None;
        let out = area.show_viewport(&mut child, |ui, vp| {
            ui.set_min_height(l.height);
            let o = ui.max_rect().min;
            let vis = |y0: f32, y1: f32| y1 >= vp.min.y && y0 <= vp.max.y;
            let p = ui.painter().clone();

            // Header: the cover; beside it, from the cover's foot up, the buttons, the meta line,
            // the artists, the title, the type.
            if vis(0.0, PAD + COVER + HEAD_GAP + HEADER) {
                let y0 = o.y + PAD;
                let cov = Rect::from_min_size(pos2(o.x + left, y0), vec2(COVER, COVER));
                self.cover_in(ui, album.as_ref().and_then(|a| a.cover(640)), cov, 0);
                let tx = cov.max.x + 20.0;
                let tw = o.x + rx - tx;
                let by = y0 + COVER - BTN_H;
                if let Some(a) = album.as_ref() {
                    text(&p, tx, y0 + 50.0, release_kind(a), regular(FS_SMALL), sp::TEXT_TERTIARY, tw);
                    text(&p, tx, y0 + 77.0, &a.name, semibold(FS_TITLE), sp::TEXT, tw);
                    if let Some(page) = self.sp_release_artists(ui, &p, a, pos2(tx, by - 32.0), o.x + rx) {
                        go = Some(page);
                    }
                    let length = (!tracks.is_empty()).then(|| tracks.iter().map(|t| t.duration_ms as u64).sum::<u64>());
                    let songs = songs_and_length(n, length);
                    let meta = if a.year().is_empty() { songs } else { format!("{}  ·  {songs}", a.year()) };
                    text(&p, tx, by - 14.0, &meta, regular(FS_ROW), sp::TEXT_TERTIARY, tw);
                }
                let bplay = Rect::from_min_size(pos2(tx, by), vec2(PLAY_W, BTN_H));
                let bshuffle = Rect::from_min_size(pos2(bplay.max.x + 6.0, by), vec2(SHUFFLE_W, BTN_H));
                let ring = pos2(bshuffle.max.x + 6.0 + 11.0, by + BTN_H / 2.0);
                if let Some(t) = self.sp_release_buttons(ui, (bplay, bshuffle, ring), album.as_ref(), id, saved, "header") {
                    play = Some(t);
                }

                // The column heading: #, Title (and Artist on a Various Artists compilation), the clock.
                let hy = o.y + PAD + COVER + HEAD_GAP;
                let (lx, right) = (o.x + left, o.x + rx);
                p.rect_filled(Rect::from_min_max(pos2(lx, hy + HEADER - 1.0), pos2(right, hy + HEADER)), CornerRadius::ZERO, sp::LINE);
                text(&p, lx + 4.0, hy + 13.0, "#", regular(FS_COL), sp::TEXT_TERTIARY, 20.0);
                text(&p, lx + 26.0, hy + 13.0, "Title", regular(FS_COL), sp::TEXT_TERTIARY, 100.0);
                if compilation_column {
                    text(&p, artist_x(lx, right), hy + 13.0, "Artist", regular(FS_COL), sp::TEXT_TERTIARY, 100.0);
                }
                icons::paint(&p, Icon::Clock, pos2(right - 14.0, hy + 10.0), 0.55, sp::TEXT_TERTIARY);
            }

            // The songs.
            if let Some(a) = album.as_ref() {
                if tracks.is_empty() {
                    let y0 = PAD + COVER + HEAD_GAP + HEADER + 4.0;
                    for k in 0..n.min(30) {
                        let y = y0 + k as f32 * ROW;
                        if vis(y, y + ROW) {
                            p.rect_filled(Rect::from_min_size(pos2(o.x + left + 26.0, o.y + y + 7.0), vec2(84.0 + (k * 37 % 63) as f32, 6.0)), CornerRadius::same(2), sp::FIELD);
                        }
                    }
                } else if let Some(t) = self.sp_release_rows(ui, &p, a, &tracks, &l, o, vp, (left, rx), compilation_column) {
                    play = Some(t);
                }
            }

            // The footer: date, label, ℗, ©.
            for (k, line) in foot.iter().enumerate() {
                let y = l.foot_y + k as f32 * FOOT_LINE;
                if vis(y - 12.0, y + 4.0) {
                    text(&p, o.x + left, o.y + y, line, regular(FS_SMALL), sp::TEXT_TERTIARY, rx - left);
                }
            }

            // Other saved albums by the first artist.
            if let (Some(my), Some(artist)) = (l.more_y, first.as_ref()) {
                if vis(my, my + 26.0 + TILE + 30.0) {
                    if let Some(page) = self.sp_release_more(ui, &p, &more, artist, pos2(o.x + left, o.y + my), o.x + rx) {
                        go = Some(page);
                    }
                }
            }
        });
        let offset = out.state.offset.y;

        // Once the header's buttons are under where the bar sits, the bar pins: the cover, the
        // title, Play, Shuffle and the save control.
        let sticky = offset >= PAD + COVER - STICKY && out.content_size.y > out.inner_rect.height();
        if sticky != self.sp.release.sticky {
            // The scrollbar moves under (or back over) the bar's place next frame.
            self.sp.release.sticky = sticky;
            ui.ctx().request_repaint();
        }
        if sticky {
            let bar = Rect::from_min_size(page.min, vec2(w, STICKY));
            // Takes the pointer from the rows scrolled under it.
            ui.interact(bar, Id::new("sp_release_sticky"), Sense::click());
            let p = ui.painter().clone();
            p.rect_filled(bar, CornerRadius::ZERO, sp::SURFACE_MAIN);
            p.rect_filled(Rect::from_min_size(pos2(bar.min.x, bar.max.y), vec2(w, 1.0)), CornerRadius::ZERO, sp::LINE);
            let right = bar.min.x + rx;
            let ring = pos2(right - 9.0, bar.min.y + STICKY / 2.0);
            let bshuffle = Rect::from_min_size(pos2(right - 28.0 - SHUFFLE_W, bar.min.y + 7.0), vec2(SHUFFLE_W, BTN_H));
            let bplay = Rect::from_min_size(pos2(bshuffle.min.x - 6.0 - PLAY_W, bar.min.y + 7.0), vec2(PLAY_W, BTN_H));
            let cov = Rect::from_min_size(pos2(bar.min.x + PAD, bar.min.y + 6.0), vec2(24.0, 24.0));
            self.cover_in(ui, album.as_ref().and_then(|a| a.cover(300)), cov, 0);
            let name = album.as_ref().map(|a| a.name.as_str()).unwrap_or("");
            text(&p, cov.max.x + 10.0, base(bar.min.y, STICKY, 12.0), name, regular(12.0), sp::TEXT, (bplay.min.x - 12.0 - cov.max.x - 10.0).max(40.0));
            if let Some(t) = self.sp_release_buttons(ui, (bplay, bshuffle, ring), album.as_ref(), id, saved, "sticky") {
                play = Some(t);
            }
        }
        if let Some(t) = play {
            self.play(t);
        }
        if let Some(page) = go {
            self.go(page);
        }
    }

    /// Play, Shuffle (the release as the context) and the save control.
    fn sp_release_buttons(&mut self, ui: &mut Ui, at: (Rect, Rect, Pos2), album: Option<&Album>, id: &str, saved: bool, salt: &str) -> Option<PlayTarget> {
        let (bplay, bshuffle, ring) = at;
        let p = ui.painter().clone();
        let mut out = None;
        let uri = album.map(|a| a.uri.clone()).filter(|u| !u.is_empty());
        for (b, label, icon, shuffled) in [(bplay, "Play", Icon::Play, false), (bshuffle, "Shuffle", Icon::Shuffle, true)] {
            let can = uri.is_some();
            let resp = ui.interact(b, Id::new(("sp_release_play", salt, shuffled)), if can { Sense::click() } else { Sense::hover() });
            if can {
                hand(&resp);
            }
            p.rect_filled(b, CornerRadius::same(2), if can && resp.hovered() { sp::TOGGLE_ON } else { sp::CHIP });
            flat_face(&p, b, icon, label, if can { sp::TEXT } else { sp::ICON_DISABLED });
            if let (true, Some(uri)) = (resp.clicked(), uri.clone()) {
                out = Some(PlayTarget::Context { uri, track_uri: None, index: None, shuffle: shuffled });
            }
        }
        let b = ui.interact(Rect::from_center_size(ring, vec2(BTN_H, BTN_H)), Id::new(("sp_release_save", salt, id)), Sense::click());
        hand(&b);
        save_ring(&p, ring, 9.0, saved, b.hovered());
        if b.clicked() {
            if let Some(a) = album {
                if !saved {
                    // Its facts go where Other releases keeps them, so it joins Albums at once.
                    self.sp.artists.refs.entry(id.to_string()).or_insert_with(|| a.to_ref());
                }
                self.actions.push(Action::SaveAlbum(id.to_string(), !saved));
            }
        }
        out
    }

    /// The header's artists, comma-separated: each a link to its page (the text color, underlined
    /// under the pointer); a Various Artists credit is plain gray. Returns a page to go to.
    fn sp_release_artists(&mut self, ui: &mut Ui, p: &egui::Painter, a: &Album, at: Pos2, right: f32) -> Option<Page> {
        let mut x = at.x;
        let mut go = None;
        for (k, ar) in a.artists.iter().enumerate() {
            if x >= right - 20.0 {
                break;
            }
            if k > 0 {
                x = text(p, x, at.y, ", ", regular(FS_ARTISTS), sp::TEXT, right - x).max.x;
            }
            let link = !is_various(ar) && ar.id.is_some();
            let r = text(p, x, at.y, &ar.name, regular(FS_ARTISTS), if link { sp::TEXT } else { sp::TEXT_SECONDARY }, right - x);
            if link {
                let hit = Rect::from_min_max(pos2(r.min.x, at.y - FS_ARTISTS), pos2(r.max.x, at.y + 4.0));
                let resp = ui.interact(hit, Id::new(("sp_release_artist", k, &a.id)), Sense::click());
                hand(&resp);
                if resp.hovered() {
                    p.rect_filled(Rect::from_min_size(pos2(r.min.x, at.y + 2.5), vec2(r.width(), 1.0)), CornerRadius::ZERO, sp::TEXT);
                }
                if resp.clicked() {
                    go = ar.id.clone().map(Page::Artist);
                }
            }
            x = r.max.x;
        }
        go
    }

    /// The songs in `l`'s lines that are in view: the Albums band's rows, full width.
    #[allow(clippy::too_many_arguments)]
    fn sp_release_rows(&mut self, ui: &mut Ui, p: &egui::Painter, album: &Album, tracks: &[Track], l: &Layout, o: Pos2, vp: Rect, cols: (f32, f32), artist_column: bool) -> Option<PlayTarget> {
        let (left, rx) = (o.x + cols.0, o.x + cols.1);
        let now_uri = self.player.now.as_ref().map(|n| n.uri.clone());
        let focus = self.sp.focus;
        let col_time = rx - 24.0;
        let title_x = left + 26.0;
        let art_x = artist_x(left, rx);
        let album_artists: Vec<Option<String>> = album.artists.iter().map(|a| a.id.clone()).collect();
        // The songs as one list for the selection of several (18d); the key the band used.
        let list = format!("band:release:{}", album.id);
        let mut out = None;
        for line in &l.lines {
            let (i, number, y) = match *line {
                Line::Disc(d, y) => {
                    if y + DISC_H >= vp.min.y && y <= vp.max.y {
                        icons::paint(p, Icon::Disc, pos2(left + 8.0, o.y + y + 12.0), 0.5, sp::TEXT_TERTIARY);
                        text(p, title_x, base(o.y + y, DISC_H, FS_SMALL), &format!("Disc {d}"), regular(FS_SMALL), sp::TEXT_TERTIARY, 200.0);
                    }
                    continue;
                }
                Line::Song(i, k, y) => (i, k, y),
            };
            if y + ROW < vp.min.y || y > vp.max.y {
                continue;
            }
            let t = &tracks[i];
            let ty = o.y + y;
            let row = Rect::from_min_max(pos2(left, ty), pos2(rx, ty + ROW));
            let resp = ui.interact(row, Id::new(("sp_release_row", &album.id, i)), Sense::click());
            let playing = now_uri.as_deref() == Some(t.uri.as_str());
            let selected = self.sp.release_selected.as_ref().is_some_and(|(id, k)| id == &album.id && *k == i) || self.sp.picks.has(&list, i);
            if selected {
                p.rect_filled(row, CornerRadius::same(2), if focus == Focus::Page { sp::ACCENT_SELECTION } else { sp::SELECTION_INACTIVE });
            }
            self.song_row_hover(ui, p, row, row, selected, false);
            let sel_text = selected && focus == Focus::Page;
            let by = base(ty, ROW, FS_ROW);
            if playing {
                icons::paint(p, Icon::Speaker, pos2(left + 8.0, ty + ROW / 2.0), 0.6, sp::accent_playing());
            } else {
                text(p, left + 4.0, by, &number.to_string(), regular(FS_SMALL), if sel_text { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_TERTIARY }, 20.0);
            }
            let title_c = if playing { sp::accent_playing() } else if sel_text { sp::SELECTION_TEXT } else { sp::TEXT };
            let second_c = if sel_text { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_SECONDARY };
            if artist_column {
                // A compilation: everyone on the song in its own column.
                text(p, title_x, by, &t.name, regular(FS_ROW), title_c, art_x - 12.0 - title_x);
                let names: Vec<&str> = t.artists.iter().map(|a| a.name.as_str()).collect();
                text(p, art_x, by, &names.join(", "), regular(FS_ROW), second_c, col_time - 40.0 - art_x);
            } else {
                // Other artists on the song: "with …", gray, after the title (which then drops
                // its own "(feat. …)", so the name isn't said twice).
                let others: Vec<&str> = t.artists.iter().filter(|a| !album_artists.contains(&a.id)).map(|a| a.name.as_str()).collect();
                let title = if others.is_empty() { t.name.as_str() } else { super::albums::without_feat(&t.name) };
                let name = text(p, title_x, by, title, regular(FS_ROW), title_c, col_time - 40.0 - title_x);
                if !others.is_empty() {
                    let c = if sel_text { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_TERTIARY };
                    text(p, name.max.x + 8.0, by, &format!("with {}", others.join(", ")), regular(FS_ROW), c, (col_time - 40.0 - name.max.x - 8.0).max(0.0));
                }
            }
            if t.id.as_ref().is_some_and(|id| self.liked_set.contains(id)) {
                icons::paint(p, Icon::Heart, pos2(col_time - 22.0, ty + ROW / 2.0), 0.6, sp::accent_liked());
            }
            let time_c = if playing { sp::accent_playing() } else { second_c };
            text_end(p, col_time + 16.0, by, &clock(t.duration_ms), regular(FS_ROW), time_c);
            if let Some(click) = self.song_click(&resp) {
                let target = PlayTarget::Context { uri: album.uri.clone(), track_uri: Some(t.uri.clone()), index: Some(i as u32), shuffle: self.player.shuffle };
                let all: Vec<String> = tracks.iter().map(|t| t.uri.clone()).collect();
                let act = self.sp_row_click(&list, i, &t.uri, click, move |_| all);
                self.sp.focus = Focus::Page;
                match act {
                    RowAct::Keep => {}
                    RowAct::Deselect => {
                        if self.sp.release_selected.as_ref().is_some_and(|(id, k)| id == &album.id && *k == i) {
                            self.sp.release_selected = None;
                        }
                    }
                    _ => self.sp.release_selected = Some((album.id.clone(), i)),
                }
                match act {
                    RowAct::Play => out = Some(target),
                    RowAct::Menu(at) => {
                        let ctx = ui.ctx().clone();
                        self.sp_open_track_menu(&ctx, at, &list, super::menu::with_album(t, &album.id), Some(MenuPlay::Target(target)));
                    }
                    _ => {}
                }
            }
        }
        out
    }

    /// "Other saved albums by …": the heading (it opens the artist's page) and one row of whole
    /// tiles, a cover with the title and year under it (a tile opens that release).
    fn sp_release_more(&mut self, ui: &mut Ui, p: &egui::Painter, more: &[usize], artist: &crate::model::ArtistRef, at: Pos2, right: f32) -> Option<Page> {
        let mut go = None;
        let head = text(p, at.x, at.y + 13.0, &format!("Other saved albums by {}", artist.name), semibold(FS_HEAD), sp::TEXT, right - at.x);
        if let Some(aid) = artist.id.clone() {
            let resp = ui.interact(head.expand2(vec2(0.0, 3.0)), Id::new("sp_release_more_head"), Sense::click());
            hand(&resp);
            if resp.hovered() {
                p.rect_filled(Rect::from_min_size(pos2(head.min.x, at.y + 15.5), vec2(head.width(), 1.0)), CornerRadius::ZERO, sp::TEXT);
            }
            if resp.clicked() {
                go = Some(Page::Artist(aid));
            }
        }
        let fit = (((right - at.x + TILE_GAP) / (TILE + TILE_GAP)).floor() as usize).max(1);
        let y = at.y + 26.0;
        for (j, &i) in more.iter().take(fit).enumerate() {
            let Some(a) = self.saved_albums.get(i).cloned() else { continue };
            let x = at.x + j as f32 * (TILE + TILE_GAP);
            let cov = Rect::from_min_size(pos2(x, y), vec2(TILE, TILE));
            self.cover_in(ui, a.cover(300), cov, 0);
            text(p, x, y + TILE + 16.0, &a.name, regular(FS_ROW), sp::TEXT, TILE);
            text(p, x, y + TILE + 30.0, a.year(), regular(FS_ROW), sp::TEXT_TERTIARY, TILE);
            let resp = ui.interact(Rect::from_min_max(cov.min, pos2(cov.max.x, y + TILE + 34.0)), Id::new(("sp_release_more", &a.id)), Sense::click());
            hand(&resp);
            if resp.clicked() {
                go = Some(Page::Album(a.id.clone()));
            }
        }
        go
    }
}

/// Where a Various Artists compilation's Artist column starts: a little past the middle of the
/// room the title has.
fn artist_x(left: f32, right: f32) -> f32 {
    let title_x = left + 26.0;
    title_x + (right - 24.0 - 40.0 - title_x) * 0.52
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ArtistRef, Copyright};

    #[test]
    fn copyright_lines_take_one_mark() {
        assert_eq!(copyright_line("P", "2019 Saltline Records"), "℗ 2019 Saltline Records");
        assert_eq!(copyright_line("P", "(P) 2019 Saltline Records"), "℗ 2019 Saltline Records");
        assert_eq!(copyright_line("C", "© 2019 Saltline Records"), "© 2019 Saltline Records");
        assert_eq!(copyright_line("C", "(C)2019 Saltline"), "© 2019 Saltline");
        assert_eq!(copyright_line("P", "℗2021 The Lantern Fleet"), "℗ 2021 The Lantern Fleet");
    }

    #[test]
    fn footer_says_only_what_it_knows() {
        let mut a = Album { release_date: Some("2019-03-08".into()), release_date_precision: Some("day".into()), ..Default::default() };
        a.label = Some("Saltline Records".into());
        a.copyrights = vec![Copyright { text: "2019 Saltline Records".into(), kind: "C".into() }, Copyright { text: "(P) 2019 The Lantern Fleet".into(), kind: "P".into() }];
        assert_eq!(footer_lines(&a), ["March 8, 2019", "Saltline Records", "℗ 2019 The Lantern Fleet", "© 2019 Saltline Records"]);
        // A year alone is already in the header; a date nobody gave the precision of may be padded.
        let b = Album { release_date: Some("2019".into()), release_date_precision: Some("year".into()), ..Default::default() };
        assert!(footer_lines(&b).is_empty());
        let c = Album { release_date: Some("2019-01-01".into()), ..Default::default() };
        assert!(footer_lines(&c).is_empty());
        let d = Album { release_date: Some("2022-06".into()), release_date_precision: Some("month".into()), ..Default::default() };
        assert_eq!(footer_lines(&d), ["June 2022"]);
    }

    #[test]
    fn songs_and_length_in_words() {
        assert_eq!(songs_and_length(11, Some(45 * 60_000 + 30_000)), "11 songs, 45 min");
        assert_eq!(songs_and_length(16, Some(64 * 60_000)), "16 songs, 1 hr 4 min");
        assert_eq!(songs_and_length(1, None), "1 song");
    }

    #[test]
    fn discs_restart_numbering() {
        let t = |d: Option<u32>| Track { disc_number: d, ..Default::default() };
        assert!(discs(&[t(Some(1)), t(Some(1))]).is_none());
        assert!(discs(&[t(None), t(None)]).is_none());
        let tracks = [t(Some(1)), t(Some(1)), t(Some(2)), t(Some(2)), t(Some(2))];
        let l = layout(&tracks, 5, 0, false);
        let numbers: Vec<(usize, usize)> = l.lines.iter().filter_map(|l| if let Line::Song(i, k, _) = l { Some((*i, *k)) } else { None }).collect();
        assert_eq!(numbers, [(0, 1), (1, 2), (2, 1), (3, 2), (4, 3)]);
        assert_eq!(l.lines.iter().filter(|l| matches!(l, Line::Disc(..))).count(), 2);
    }

    #[test]
    fn other_saved_by_first_artist_newest_first() {
        let by = |id: &str, ids: &[&str], date: &str| Album {
            id: id.into(),
            artists: ids.iter().map(|a| ArtistRef { id: Some(a.to_string()), ..Default::default() }).collect(),
            release_date: Some(date.into()),
            ..Default::default()
        };
        let saved = vec![by("x", &["a"], "2015"), by("this", &["a"], "2019"), by("y", &["b", "a"], "2020"), by("z", &["a"], "2021")];
        assert_eq!(other_saved(&saved, "a", "this"), [3, 0]);
        assert!(is_various(&ArtistRef { name: "Various Artists".into(), ..Default::default() }));
    }
}

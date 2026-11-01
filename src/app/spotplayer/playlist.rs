//! Playlists and Liked Songs (slice 9, locked mockups 02 and 03): one song per row in columns
//! (#, Title, Artist, Album, time), with the album's 40px cover at the left. Neighboring songs
//! from one album share that cover, and the artist and album are said once, on the run's first
//! row. Every cover is the same size, so a playlist with no repeats is simply a cover per row.
//!
//! Built for big lists (Liked Songs at thousands of songs): the order, the runs and their heights
//! are worked out once per change of the list, filter or sort, and only the runs in view are
//! drawn.

use egui::{pos2, vec2, CornerRadius, Id, Rect, Sense, Ui};

use super::super::theme::sp;
use super::super::{Action, App, Page, PlayTarget, LIKED};
use super::icons::{self, Icon};
use super::{base, clock, flat_face, hand, menu, regular, text, text_end, text_width, Focus, MenuPlay, RowAct, RowClick, FS_COL, FS_PAGE, FS_ROW, FS_SMALL};
use crate::api::Req;
use crate::model::Track;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Sort {
    /// The playlist's own order (Liked Songs: most recently liked first).
    #[default]
    Custom,
    Title,
    Artist,
    Album,
    Duration,
}

impl Sort {
    fn label(self, liked: bool) -> &'static str {
        match self {
            Sort::Custom if liked => "Recently added",
            Sort::Custom => "Custom order",
            Sort::Title => "Title",
            Sort::Artist => "Artist",
            Sort::Album => "Album",
            Sort::Duration => "Duration",
        }
    }
}

#[derive(Default)]
pub struct PlaylistState {
    pub sort: Sort,
    pub filter: String,
    pub sort_menu: bool,
    /// (list key, index into the list, uri) of the selected song: the index survives sorting
    /// and filtering, the uri keeps the band off another song if the list changed underneath.
    pub selected: Option<(String, usize, String)>,
    /// The list the filter and sort belong to: opening another one starts it fresh.
    list_key: String,
    layout: Layout,
    layout_key: (String, u64, usize, Sort, String, u32),
}

/// What the page draws, worked out once per change.
#[derive(Default)]
struct Layout {
    /// Indices into the list's tracks, in the order shown.
    shown: Vec<usize>,
    runs: Vec<Run>,
    height: f32,
    total_ms: u64,
    /// Up to four tracks (indices into the list) whose covers make the header's mosaic.
    mosaic: Vec<usize>,
}

/// Neighboring songs from one album: `len` entries of `shown` from `start`, drawn at `y`.
struct Run {
    start: usize,
    len: usize,
    y: f32,
}

/// Rows 24 tall (18e); neighbors from one album share a cover, `list_cover()` square (18f: a
/// setting, 40 by default, the smallest a cover reads at; 18e had 20). With 40 a one-song run is
/// 52 tall, a longer one its rows.
const ROW: f32 = 24.0;
/// Space above and below a run.
const PAD: f32 = 6.0;
/// The page gutter.
const GUTTER: f32 = super::PAD;
/// From the page top to the column header.
const HEADER_Y: f32 = 46.0;
const HEADER_H: f32 = 20.0;

/// A run's height: its rows or its cover, whichever is taller, and the padding (mockup 02).
fn run_height(n: usize) -> f32 {
    (n as f32 * ROW).max(super::list_cover()) + PAD * 2.0
}

/// "1 hr 9 min", or "52 min" under an hour.
fn duration_words(ms: u64) -> String {
    let min = ms / 60_000;
    if min >= 60 {
        format!("{} hr {} min", min / 60, min % 60)
    } else {
        format!("{min} min")
    }
}

impl App {
    /// A playlist (`Page::Playlist`) or Liked Songs (`Page::Liked`).
    pub(in crate::app) fn sp_playlist(&mut self, ui: &mut Ui, rect: Rect) {
        let (key, liked) = match self.page().clone() {
            Page::Playlist(id) => (id, false),
            _ => (LIKED.to_string(), true),
        };
        if self.sp.playlist.list_key != key {
            self.sp.playlist.list_key = key.clone();
            self.sp.playlist.filter.clear();
            self.sp.playlist.sort = Sort::Custom;
            self.sp.playlist.sort_menu = false;
        }

        // Loading: the same requests Nanofy's pages made.
        let meta = if liked {
            self.request_once(LIKED, Req::Liked);
            None
        } else {
            self.ensure_playlist(&key);
            let in_library = self.in_library(&key);
            if self.playlists_loaded && !in_library && !key.starts_with("37i9dQZ") {
                self.request_once(&format!("plmeta:{key}"), Req::PlaylistMeta(key.clone()));
            }
            self.playlists.iter().find(|p| p.id == key).cloned().or_else(|| self.playlist_meta.get(&key).cloned())
        };
        self.sp_playlist_layout(&key);

        let (loaded, total, loading) = match self.lists.get(&key) {
            Some(l) => (l.tracks.len(), l.total as usize, l.loading),
            None => (0, 0, true),
        };
        let total = if total > 0 {
            total
        } else if liked {
            self.liked_set.len().max(loaded)
        } else {
            meta.as_ref().and_then(|m| m.tracks.as_ref()).map(|t| t.total as usize).unwrap_or(loaded)
        };
        let name = if liked { "Liked Songs".to_string() } else { meta.as_ref().map(|m| m.name.clone()).unwrap_or_else(|| "Playlist".into()) };
        let uri = if liked { String::new() } else { meta.as_ref().map(|m| m.uri.clone()).filter(|u| !u.is_empty()).unwrap_or_else(|| format!("spotify:playlist:{key}")) };

        let p = ui.painter().clone();
        let left = rect.min.x + GUTTER;
        let right = rect.max.x - GUTTER;
        let top = rect.min.y;

        // Header: the mosaic of the first four albums, the name and the facts.
        let mosaic: Vec<Option<String>> = {
            let list = self.lists.get(&key);
            self.sp.playlist.layout.mosaic.iter().map(|&i| list.and_then(|l| l.tracks.get(i)).and_then(|t| t.cover(300)).map(str::to_string)).collect()
        };
        if mosaic.len() >= 4 {
            for (n, url) in mosaic.iter().take(4).enumerate() {
                let cell = Rect::from_min_size(pos2(left + (n % 2) as f32 * 17.0, top + 10.0 + (n / 2) as f32 * 17.0), vec2(17.0, 17.0));
                self.cover_in(ui, url.as_deref(), cell, 0);
            }
        } else if let Some(url) = mosaic.first() {
            self.cover_in(ui, url.as_deref(), Rect::from_min_size(pos2(left, top + 10.0), vec2(34.0, 34.0)), 0);
        }
        let mut facts = format!("{} song{}", super::thousands(total), if total == 1 { "" } else { "s" });
        if loaded > 0 && loaded >= total {
            facts = format!("{facts}, {}", duration_words(self.sp.playlist.layout.total_ms));
        }
        if !liked {
            let whose = match &meta {
                Some(m) if self.is_mine(m) => "Your playlist".to_string(),
                Some(m) if !m.owner_name().is_empty() => format!("Playlist by {}", m.owner_name()),
                _ => "Playlist".to_string(),
            };
            facts = format!("{whose}  ·  {facts}");
        }

        // Toolbar, from the right: filter, sort, Shuffle and Play.
        let field = Rect::from_min_size(pos2(right - 120.0, top + 12.0), vec2(120.0, 22.0));
        p.rect_filled(field, CornerRadius::same(2), sp::FIELD);
        let inner = Rect::from_min_max(pos2(field.min.x + 8.0, field.min.y + 1.0), pos2(field.max.x - 20.0, field.max.y - 1.0));
        let edit = egui::TextEdit::singleline(&mut self.sp.playlist.filter)
            .id(Id::new("sp_playlist_filter"))
            .frame(egui::Frame::NONE)
            .font(regular(FS_SMALL))
            .text_color(sp::TEXT)
            .hint_text(egui::RichText::new(if liked { "Filter songs" } else { "Filter playlist" }).font(regular(10.0)).color(sp::TEXT_TERTIARY))
            .vertical_align(egui::Align::Center)
            .desired_width(inner.width());
        ui.put(inner, edit);
        icons::paint(&p, Icon::Search, pos2(field.max.x - 11.0, field.center().y), 0.55, sp::ICON_DIM);

        let sort_end = field.min.x - 12.0;
        let sort_label = self.sp.playlist.sort.label(liked);
        let sw = text_width(&p, sort_label, regular(FS_SMALL));
        let sort_rect = Rect::from_min_max(pos2(sort_end - sw - 4.0, top + 12.0), pos2(sort_end + 14.0, top + 34.0));
        let sresp = ui.interact(sort_rect, Id::new("sp_playlist_sort"), Sense::click());
        hand(&sresp);
        text_end(&p, sort_end, base(top + 12.0, 22.0, FS_SMALL), sort_label, regular(FS_SMALL), sp::TEXT);
        icons::paint(&p, Icon::ChevronDown, pos2(sort_end + 8.0, top + 23.0), 0.75, sp::TEXT_SECONDARY);
        if sresp.clicked() {
            self.sp.playlist.sort_menu = !self.sp.playlist.sort_menu;
        }

        let buttons_end = sort_end - 82.0;
        let shuffle = Rect::from_min_size(pos2(buttons_end - 60.0, top + 12.0), vec2(60.0, 22.0));
        let play = Rect::from_min_size(pos2(buttons_end - 112.0, top + 12.0), vec2(46.0, 22.0));
        let can_play = loaded > 0;
        for (b, label, icon, shuffled) in [(play, "Play", Icon::Play, false), (shuffle, "Shuffle", Icon::Shuffle, true)] {
            let resp = ui.interact(b, Id::new(("sp_playlist_play", shuffled)), if can_play { Sense::click() } else { Sense::hover() });
            if can_play {
                hand(&resp);
            }
            p.rect_filled(b, CornerRadius::same(2), if can_play && resp.hovered() { sp::TOGGLE_ON } else { sp::CHIP });
            let c = if can_play { sp::TEXT } else { sp::ICON_DISABLED };
            flat_face(&p, b, icon, label, c);
            if can_play && resp.clicked() {
                self.sp_playlist_play(&key, &uri, liked, None, shuffled);
            }
        }

        let title_x = left + 44.0;
        let title_w = (play.min.x - 12.0 - title_x).max(40.0);
        text(&p, title_x, top + 24.0, &name, regular(FS_PAGE), sp::TEXT, title_w);
        text(&p, title_x, top + 38.0, &facts, regular(FS_SMALL), sp::TEXT_SECONDARY, title_w);

        // Columns: Title, Artist and Album get 260, 160 and the rest of 661 parts of what's
        // between the title column and the time (the shares the mockups have kept since slice 7).
        let num = left + super::list_cover() + 16.0;
        let c_title = num + 20.0;
        let col_time = right - 24.0;
        let span = (col_time - 40.0 - c_title).max(210.0);
        let c_artist = c_title + span * (260.0 / 661.0);
        let c_album = c_artist + span * (160.0 / 661.0);
        let cols = Cols { left, num, c_title, c_artist, c_album, col_time, right };
        let hy = top + HEADER_Y;
        p.rect_filled(Rect::from_min_max(pos2(left, hy + 19.0), pos2(right, hy + 20.0)), CornerRadius::ZERO, sp::LINE);
        text(&p, num, hy + 13.0, "#", regular(FS_COL), sp::TEXT_TERTIARY, 20.0);
        text(&p, c_title, hy + 13.0, "Title", regular(FS_COL), sp::TEXT_TERTIARY, 100.0);
        text(&p, c_artist, hy + 13.0, "Artist", regular(FS_COL), sp::TEXT_TERTIARY, 100.0);
        text(&p, c_album, hy + 13.0, "Album", regular(FS_COL), sp::TEXT_TERTIARY, 100.0);
        icons::paint(&p, Icon::Clock, pos2(col_time + 2.0, hy + 10.0), 0.55, sp::TEXT_TERTIARY);

        let list_rect = Rect::from_min_max(pos2(rect.min.x, hy + HEADER_H), rect.max);
        self.sp_playlist_rows(ui, list_rect, &key, &uri, liked, &cols, (loaded, total, loading));

        if self.sp.playlist.sort_menu {
            self.sp_playlist_sort_menu(ui, sort_rect, liked);
        }
    }

    /// The shown order and its runs, worked out again only when the list, the filter or the
    /// sort changed.
    fn sp_playlist_layout(&mut self, key: &str) {
        let (gen, len) = self.lists.get(key).map(|l| (l.gen, l.tracks.len())).unwrap_or((0, 0));
        let st = &self.sp.playlist;
        let lkey = (key.to_string(), gen, len, st.sort, st.filter.trim().to_lowercase(), super::list_cover() as u32);
        if lkey == st.layout_key {
            return;
        }
        let empty = Vec::new();
        let tracks: &Vec<Track> = self.lists.get(key).map(|l| &l.tracks).unwrap_or(&empty);
        let f = &lkey.4;
        let mut shown: Vec<usize> = (0..tracks.len())
            .filter(|&i| {
                let t = &tracks[i];
                f.is_empty() || t.name.to_lowercase().contains(f) || t.artists_str().to_lowercase().contains(f) || t.album_name().to_lowercase().contains(f)
            })
            .collect();
        // Text sorts ignore case and put songs without a name (removed from Spotify) last.
        let text_key = |s: &str| (s.trim().is_empty(), s.trim().to_lowercase());
        match lkey.3 {
            Sort::Custom => {}
            Sort::Title => shown.sort_by_cached_key(|&i| text_key(&tracks[i].name)),
            Sort::Artist => shown.sort_by_cached_key(|&i| {
                let a = tracks[i].artists.first().map(|a| a.name.to_lowercase()).unwrap_or_default();
                let a = a.strip_prefix("the ").map(str::to_string).unwrap_or(a);
                (text_key(&a), text_key(tracks[i].album_name()), tracks[i].track_number)
            }),
            Sort::Album => shown.sort_by_cached_key(|&i| (text_key(tracks[i].album_name()), tracks[i].track_number)),
            Sort::Duration => shown.sort_by_key(|&i| tracks[i].duration_ms),
        }
        let album = |i: usize| tracks[i].album.as_ref().and_then(|a| a.id.as_deref());
        let mut runs = Vec::new();
        let mut y = 0.0;
        let mut k = 0;
        while k < shown.len() {
            let a = album(shown[k]);
            let mut end = k + 1;
            while a.is_some() && end < shown.len() && album(shown[end]) == a {
                end += 1;
            }
            runs.push(Run { start: k, len: end - k, y });
            y += run_height(end - k);
            k = end;
        }
        let mut mosaic = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        for (i, t) in tracks.iter().enumerate() {
            if let Some(id) = t.album.as_ref().and_then(|a| a.id.as_deref()) {
                if !seen.contains(&id) && t.cover(300).is_some() {
                    seen.push(id);
                    mosaic.push(i);
                    if mosaic.len() == 4 {
                        break;
                    }
                }
            }
        }
        let total_ms = tracks.iter().map(|t| t.duration_ms as u64).sum();
        self.sp.playlist.layout = Layout { shown, runs, height: y, total_ms, mosaic };
        self.sp.playlist.layout_key = lkey;
    }

    #[allow(clippy::too_many_arguments)]
    fn sp_playlist_rows(&mut self, ui: &mut Ui, list_rect: Rect, key: &str, uri: &str, liked: bool, cols: &Cols, counts: (usize, usize, bool)) {
        let (loaded, total, loading) = counts;
        let height = self.sp.playlist.layout.height;
        let partial = !liked && self.list_retry.contains_key(key) && loaded < total;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
        child.set_clip_rect(list_rect);
        let mut clicked: Option<(usize, usize, RowClick)> = None;
        let list = format!("pl:{key}");
        let mut open_album: Option<String> = None;
        let mut retry = false;
        egui::ScrollArea::vertical().id_salt(("sp_playlist", key)).auto_shrink([false, false]).show_viewport(&mut child, |ui, vp| {
            // Exactly the rows (a list that fits doesn't scroll), plus room for the Retry line.
            ui.set_min_height(height + if partial { 34.0 } else { 0.0 });
            let origin = ui.max_rect().min;
            let dx = origin.x - list_rect.min.x;
            let x = |v: f32| v + dx;
            let p = ui.painter().clone();
            let layout = &self.sp.playlist.layout;
            let first = layout.runs.partition_point(|r| r.y + run_height(r.len) < vp.min.y);
            let last = layout.runs.partition_point(|r| r.y <= vp.max.y);
            // The tracks in view, copied out (a screenful), so covers can be drawn with `&mut self`.
            // Each song with its place in the list as shown (for the selection of several, 18d).
            let visible: Vec<(usize, usize, f32, Vec<(usize, usize, Track)>)> = layout.runs[first..last.max(first)]
                .iter()
                .enumerate()
                .map(|(n, r)| {
                    let tracks = layout.shown[r.start..r.start + r.len]
                        .iter()
                        .enumerate()
                        .filter_map(|(k, &i)| self.lists.get(key).and_then(|l| l.tracks.get(i)).map(|t| (r.start + k, i, t.clone())))
                        .collect();
                    (first + n, r.len, r.y, tracks)
                })
                .collect();
            let runs_n = layout.runs.len();
            let now_uri = self.player.now.as_ref().map(|n| n.uri.clone());
            let focus = self.sp.focus;
            let selected = self.sp.playlist.selected.clone().filter(|(k, ..)| k == key);
            for (ri, n, ry, tracks) in visible {
                let y0 = origin.y + ry;
                let cover_px = super::list_cover();
                let inner = (n as f32 * ROW).max(cover_px);
                let Some((_, _, first_t)) = tracks.first() else { continue };
                let cov = Rect::from_min_size(pos2(x(cols.left), y0 + PAD), vec2(cover_px, cover_px));
                self.cover_in(ui, first_t.cover(300), cov, 0);
                let cresp = ui.interact(cov, Id::new(("sp_pl_cover", key, ri)), Sense::click());
                hand(&cresp);
                if cresp.clicked() {
                    open_album = first_t.album.as_ref().and_then(|a| a.id.clone());
                }
                let first_artists = first_t.artists_str();
                let mut ty = y0 + PAD + (inner - n as f32 * ROW) / 2.0;
                for (j, (pos, i, t)) in tracks.iter().enumerate() {
                    let row = Rect::from_min_max(pos2(x(cols.num) - 6.0, ty), pos2(x(cols.right), ty + ROW));
                    let resp = ui.interact(row, Id::new(("sp_pl_row", key, *i)), Sense::click());
                    let playing = now_uri.as_deref() == Some(t.uri.as_str());
                    let sel = selected.as_ref().is_some_and(|(_, si, su)| si == i && *su == t.uri) || self.sp.picks.has(&list, *pos);
                    let band = Rect::from_min_max(pos2(row.min.x, ty + 1.0), pos2(row.max.x, ty + ROW - 1.0));
                    if sel {
                        p.rect_filled(band, CornerRadius::same(2), if focus == Focus::Page { sp::ACCENT_SELECTION } else { sp::SELECTION_INACTIVE });
                    }
                    self.song_row_hover(ui, &p, row, band, sel, false);
                    let sel_text = sel && focus == Focus::Page;
                    let second = if sel_text { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_SECONDARY };
                    let base = base(ty, ROW, FS_ROW);
                    if playing {
                        icons::paint(&p, Icon::Speaker, pos2(x(cols.num) + 3.0, ty + ROW / 2.0), 0.6, sp::accent_playing());
                    } else {
                        text(&p, x(cols.num), base, &(i + 1).to_string(), regular(FS_SMALL), if sel_text { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_TERTIARY }, 20.0);
                    }
                    let title_c = if playing { sp::accent_playing() } else if sel_text { sp::SELECTION_TEXT } else { sp::TEXT };
                    text(&p, x(cols.c_title), base, &t.name, regular(FS_ROW), title_c, cols.c_artist - cols.c_title - 12.0);
                    // The artist and album once per run; a later song by someone else names them.
                    let artists = t.artists_str();
                    if j == 0 || artists != first_artists {
                        text(&p, x(cols.c_artist), base, &artists, regular(FS_ROW), second, cols.c_album - cols.c_artist - 12.0);
                    }
                    if j == 0 {
                        text(&p, x(cols.c_album), base, t.album_name(), regular(FS_ROW), second, cols.col_time - cols.c_album - 40.0);
                    }
                    // Liked Songs are all liked: the heart only says something on a playlist.
                    if !liked && t.id.as_ref().is_some_and(|id| self.liked_set.contains(id)) {
                        icons::paint(&p, Icon::Heart, pos2(x(cols.col_time) - 22.0, ty + ROW / 2.0), 0.6, sp::accent_liked());
                    }
                    let time_c = if playing { sp::accent_playing() } else { second };
                    text_end(&p, x(cols.col_time) + 16.0, base, &clock(t.duration_ms), regular(FS_ROW), time_c);
                    if let Some(click) = self.song_click(&resp) {
                        clicked = Some((*pos, *i, click));
                    }
                    ty += ROW;
                }
                if ri + 1 < runs_n {
                    let ly = y0 + run_height(n);
                    p.rect_filled(Rect::from_min_max(pos2(x(cols.left), ly), pos2(x(cols.right), ly + 1.0)), CornerRadius::ZERO, sp::LINE);
                }
            }

            // Below the last row: what's still on its way, or why nothing shows.
            let end_y = origin.y + height;
            if loaded == 0 && (loading || total > 0 || self.warming.contains_key(key)) && !partial {
                // Not here yet: quiet placeholders where the songs will be.
                for k in 0..total.clamp(8, 16) {
                    let y = origin.y + PAD + k as f32 * ROW;
                    p.rect_filled(Rect::from_min_size(pos2(x(cols.c_title), y + 9.0), vec2(84.0 + (k * 37 % 63) as f32, 6.0)), CornerRadius::same(2), sp::FIELD);
                }
            } else if partial {
                let msg = if loaded == 0 { "Couldn't load this playlist.".to_string() } else { format!("Showing {} of {}.", super::thousands(loaded), super::thousands(total)) };
                let r = text(&p, x(cols.c_title), end_y + 20.0, &msg, regular(FS_ROW), sp::TEXT_TERTIARY, 400.0);
                if self.list_retry_busy(key) {
                    text(&p, r.max.x + 7.0, end_y + 20.0, "Retrying…", regular(FS_ROW), sp::TEXT_TERTIARY, 120.0);
                } else {
                    let b = text(&p, r.max.x + 7.0, end_y + 20.0, "Retry", regular(FS_ROW), sp::TEXT, 120.0);
                    let resp = ui.interact(b.expand(4.0), Id::new(("sp_pl_retry", key)), Sense::click());
                    hand(&resp);
                    retry = resp.clicked();
                }
            } else if height <= 0.0 {
                let msg = if !self.sp.playlist.filter.trim().is_empty() {
                    "No songs match."
                } else if liked {
                    "Songs you like show up here."
                } else {
                    "This playlist is empty."
                };
                text(&p, x(cols.c_title), origin.y + 20.0, msg, regular(FS_ROW), sp::TEXT_TERTIARY, 400.0);
            }
        });
        if let Some(id) = open_album {
            self.go(Page::Album(id));
        }
        if retry {
            self.actions.push(Action::RetryList(key.to_string()));
        }
        if let Some((pos, i, click)) = clicked {
            self.sp.focus = Focus::Page;
            let uri_i = self.lists.get(key).and_then(|l| l.tracks.get(i)).map(|t| t.uri.clone()).unwrap_or_default();
            let k = key.to_string();
            let act = self.sp_row_click(&list, pos, &uri_i, click, move |app| {
                let tracks = app.lists.get(&k).map(|l| &l.tracks[..]).unwrap_or(&[]);
                app.sp.playlist.layout.shown.iter().filter_map(|&i| tracks.get(i).map(|t| t.uri.clone())).collect()
            });
            match act {
                RowAct::Keep => {}
                RowAct::Deselect => {
                    if self.sp.playlist.selected.as_ref().is_some_and(|(_, si, _)| *si == i) {
                        self.sp.playlist.selected = None;
                    }
                }
                _ => self.sp.playlist.selected = Some((key.to_string(), i, uri_i)),
            }
            match act {
                RowAct::Play => self.sp_playlist_play(key, uri, liked, Some(i), self.player.shuffle),
                RowAct::Menu(at) => {
                    let play = self.sp_playlist_target(key, uri, liked, Some(i), self.player.shuffle).map(MenuPlay::Target);
                    if let Some(t) = self.lists.get(key).and_then(|l| l.tracks.get(i)).cloned() {
                        let ctx = ui.ctx().clone();
                        self.sp_open_track_menu(&ctx, at, &list, t, play);
                    }
                }
                _ => {}
            }
        }
    }

    /// Plays the list as shown, from song `from` (an index into the list) or from the top.
    /// A playlist in its own order plays as its context; sorted or filtered, it plays the songs
    /// as shown, still named after the playlist. Liked Songs plays its songs as Nanofy did.
    fn sp_playlist_play(&mut self, key: &str, uri: &str, liked: bool, from: Option<usize>, shuffle: bool) {
        if let Some(target) = self.sp_playlist_target(key, uri, liked, from, shuffle) {
            self.play(target);
        }
    }

    /// What `sp_playlist_play` plays.
    fn sp_playlist_target(&self, key: &str, uri: &str, liked: bool, from: Option<usize>, shuffle: bool) -> Option<PlayTarget> {
        let list = self.lists.get(key)?;
        let shown = &self.sp.playlist.layout.shown;
        let whole = shown.len() == list.tracks.len() && self.sp.playlist.sort == Sort::Custom;
        let target = if !liked && whole {
            PlayTarget::Context {
                uri: uri.to_string(),
                track_uri: from.and_then(|i| list.tracks.get(i)).map(|t| t.uri.clone()),
                index: from.map(|i| i as u32),
                shuffle,
            }
        } else {
            let index = from.and_then(|i| shown.iter().position(|&s| s == i)).unwrap_or(0);
            PlayTarget::Tracks {
                uris: shown.iter().filter_map(|&i| list.tracks.get(i)).map(|t| t.uri.clone()).collect(),
                index: Some(index as u32),
                shuffle,
                context: (!liked).then(|| uri.to_string()),
            }
        };
        Some(target)
    }

    fn sp_playlist_sort_menu(&mut self, ui: &mut Ui, button: Rect, liked: bool) {
        let ctx = ui.ctx().clone();
        let at = pos2(button.min.x, button.max.y + 3.0);
        // The click on the button itself toggles the menu (it opened in this same frame).
        let on_button = ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| button.contains(p));
        let options = [Sort::Custom, Sort::Title, Sort::Artist, Sort::Album, Sort::Duration];
        let mut pick = None;
        // TopPlayer's menu metrics, as the song menu (18e).
        let w = menu::menu_width(&ctx.layer_painter(egui::LayerId::background()), options.iter().map(|s| s.label(liked)));
        let area = egui::Area::new(Id::new("sp_playlist_sort_menu")).order(egui::Order::Foreground).fixed_pos(at).show(&ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(w, menu::ITEM * options.len() as f32 + 2.0 * menu::PAD), Sense::hover());
            let p = ui.painter();
            menu::popup(p, rect);
            for (i, s) in options.into_iter().enumerate() {
                let row = Rect::from_min_size(pos2(rect.min.x + menu::PAD, rect.min.y + menu::PAD + menu::ITEM * i as f32), vec2(w - 2.0 * menu::PAD, menu::ITEM));
                let resp = ui.interact(row, Id::new(("sp_playlist_sort_item", i)), Sense::click());
                menu::choice_row(p, row, s.label(liked), s == self.sp.playlist.sort, resp.hovered());
                if resp.clicked() {
                    pick = Some(s);
                }
            }
        });
        if let Some(s) = pick {
            self.sp.playlist.sort = s;
            self.sp.playlist.sort_menu = false;
        } else if ctx.input(|i| i.pointer.any_click()) && !area.response.hovered() && !on_button {
            self.sp.playlist.sort_menu = false;
        }
    }
}

/// Column positions (absolute x on the page).
struct Cols {
    left: f32,
    num: f32,
    c_title: f32,
    c_artist: f32,
    c_album: f32,
    col_time: f32,
    right: f32,
}

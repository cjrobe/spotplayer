//! Albums (slice 7, locked mockup 01): your saved albums as bands, the cover with the album's
//! facts under it and its songs to the right. Built for big libraries: every band's height is
//! known from its track count before the tracks arrive, only bands in view are drawn, and only
//! albums within about a screen of the view ask for their tracks (once each).

use egui::{pos2, vec2, CornerRadius, Id, Rect, Sense, Ui};

use super::super::theme::sp;
use super::super::{App, Page, PlayTarget};
use super::icons::{self, Icon};
use super::{base, clock, hand, menu, regular, semibold, text, text_end, text_width, Focus, MenuPlay, RowAct, FS_COL, FS_PAGE, FS_ROW, FS_SMALL, PAD};
use crate::api::Req;
use crate::model::{Album, Track};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum View {
    /// Album bands (SpotPlayer's).
    #[default]
    Rows,
    /// One line per album.
    List,
    /// Nanofy's card grid, until a slice replaces it.
    Grid,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Sort {
    #[default]
    Recent,
    Name,
    Artist,
    Year,
}

impl Sort {
    fn label(self) -> &'static str {
        match self {
            Sort::Recent => "Recently added",
            Sort::Name => "Name",
            Sort::Artist => "Artist",
            Sort::Year => "Release date",
        }
    }
}

#[derive(Default)]
pub struct AlbumsState {
    pub view: View,
    pub sort: Sort,
    pub filter: String,
    /// (album id, track index) of the selected song.
    pub selected: Option<(String, usize)>,
    pub sort_menu: bool,
    /// When the batch of albums now being fetched was sent (`None`: none in flight).
    pub batch_at: Option<std::time::Instant>,
    /// The order shown, and what it was worked out from.
    order: Vec<usize>,
    order_key: (Sort, String, usize, String),
}

/// The band's sleeve (88 since 18e; the release page's is 150).
const COVER: f32 = 88.0;
/// Albums per request: the most `/albums?ids=` takes.
const BATCH: usize = 20;
/// A batch that never answered stops blocking the next one after this long.
const BATCH_STALE: std::time::Duration = std::time::Duration::from_secs(10);
pub(super) const ROW: f32 = 20.0;
/// A page's toolbar row: the title, then its 22-tall controls.
pub(super) const TOOLBAR: f32 = 36.0;
/// The column heading under it (9 point, a line at its foot).
pub(super) const HEADER: f32 = 20.0;
const LIST_ROW: f32 = 32.0;
/// The toolbar's controls: 22 tall, 7 down the row.
pub(super) const CTL_H: f32 = 22.0;
pub(super) const CTL_Y: f32 = 7.0;
/// Facts under a band's sleeve: one line every 14.
const FACT_LINE: f32 = 14.0;
/// The gap a separator line sits in, above the next band.
const BAND_SEP: f32 = 6.0;

/// A band's height for `n` songs beside a `cover`-sized sleeve: the song rows, or the cover and
/// room for four lines of facts, whichever is taller, plus the gap to the next band (01, 04).
pub(super) fn band_height(n: usize, cover: f32) -> f32 {
    (8.0 + n as f32 * ROW + 10.0).max(12.0 + cover + 16.0 + 4.0 * FACT_LINE - 3.0) + 10.0
}

/// Whose selection a band's songs belong to: the Albums page's, the artist page's or the
/// release page's.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BandOwner {
    Albums,
    Artist,
    Release,
}

/// What the facts under the sleeve say.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BandFacts {
    /// Albums (01): the title, the artist, then year · songs, length.
    Albums,
    /// The artist page (04): the title, the year, the songs; the artist is the page's.
    Artist,
    /// The release page (21): the title is the page's, so the artist, type · release date,
    /// songs and length, genres.
    Release,
}

/// How a band looks: the sleeve's size, what the facts under it say, and whose selection its
/// songs belong to.
#[derive(Clone, Copy)]
pub(super) struct BandStyle {
    pub cover: f32,
    pub facts: BandFacts,
    pub owner: BandOwner,
}

const ALBUMS_BAND: BandStyle = BandStyle { cover: COVER, facts: BandFacts::Albums, owner: BandOwner::Albums };

impl App {
    pub(in crate::app) fn sp_albums(&mut self, ui: &mut Ui, rect: Rect) {
        self.request_once("albums", Req::SavedAlbums);
        self.sp_albums_order();
        let p = ui.painter().clone();
        let left = rect.min.x + PAD;
        let right = rect.max.x - PAD;
        let top = rect.min.y;

        // Toolbar: title and count; sort, view, filter.
        let title = text(&p, left, top + 23.0, "Albums", regular(FS_PAGE), sp::TEXT, 200.0);
        text(&p, title.max.x + 10.0, top + 23.0, &format!("{} saved", super::thousands(self.saved_albums.len())), regular(FS_SMALL), sp::TEXT_SECONDARY, 160.0);
        let field = Rect::from_min_size(pos2(right - 120.0, top + CTL_Y), vec2(120.0, CTL_H));
        p.rect_filled(field, CornerRadius::same(2), sp::FIELD);
        let inner = Rect::from_min_max(pos2(field.min.x + 8.0, field.min.y + 1.0), pos2(field.max.x - 20.0, field.max.y - 1.0));
        let edit = egui::TextEdit::singleline(&mut self.sp.albums.filter)
            .id(Id::new("sp_albums_filter"))
            .frame(egui::Frame::NONE)
            .font(regular(FS_SMALL))
            .text_color(sp::TEXT)
            .hint_text(egui::RichText::new("Filter albums").font(regular(10.0)).color(sp::TEXT_TERTIARY))
            .vertical_align(egui::Align::Center)
            .desired_width(inner.width());
        ui.put(inner, edit);
        icons::paint(&p, Icon::Search, pos2(field.max.x - 11.0, field.center().y), 0.55, sp::ICON_DIM);

        let group = Rect::from_min_size(pos2(field.min.x - 10.0 - 66.0, top + CTL_Y), vec2(66.0, CTL_H));
        p.rect_filled(group, CornerRadius::same(2), sp::FIELD);
        for (i, (view, icon)) in [(View::Rows, Icon::Rows), (View::List, Icon::List), (View::Grid, Icon::Grid)].into_iter().enumerate() {
            let cell = Rect::from_min_size(pos2(group.min.x + 22.0 * i as f32, group.min.y), vec2(22.0, CTL_H));
            let on = self.sp.albums.view == view;
            let resp = ui.interact(cell, Id::new(("sp_albums_view", i)), Sense::click());
            hand(&resp);
            if on {
                p.rect_filled(cell, CornerRadius::same(2), sp::TOGGLE_ON);
            }
            icons::paint(&p, icon, cell.center(), if icon == Icon::Grid { 0.55 } else { 0.6 }, if on || resp.hovered() { sp::TEXT } else { sp::ICON_DIM });
            if resp.clicked() {
                self.sp.albums.view = view;
            }
        }
        let sort_label = self.sp.albums.sort.label();
        let sw = text_width(&p, sort_label, regular(FS_SMALL));
        let sort_rect = Rect::from_min_max(pos2(group.min.x - 18.0 - sw - 6.0, top + CTL_Y), pos2(group.min.x - 4.0, top + CTL_Y + CTL_H));
        let sresp = ui.interact(sort_rect, Id::new("sp_albums_sort"), Sense::click());
        hand(&sresp);
        text_end(&p, group.min.x - 18.0, base(top + CTL_Y, CTL_H, FS_SMALL), sort_label, regular(FS_SMALL), sp::TEXT);
        icons::paint(&p, Icon::ChevronDown, pos2(group.min.x - 10.0, top + CTL_Y + CTL_H / 2.0), 0.75, sp::TEXT_SECONDARY);
        if sresp.clicked() {
            self.sp.albums.sort_menu = !self.sp.albums.sort_menu;
        }

        let body = Rect::from_min_max(pos2(rect.min.x, top + TOOLBAR), rect.max);
        match self.sp.albums.view {
            View::List => self.sp_albums_list(ui, body),
            _ => self.sp_albums_rows(ui, body),
        }
        if self.sp.albums.sort_menu {
            self.sp_albums_sort_menu(ui, sort_rect);
        }
    }

    /// Sorted and filtered indices into `saved_albums`, worked out again only when an input changed.
    fn sp_albums_order(&mut self) {
        let st = &self.sp.albums;
        let key = (st.sort, st.filter.trim().to_lowercase(), self.saved_albums.len(), self.saved_albums.first().map(|a| a.id.clone()).unwrap_or_default());
        if key == st.order_key {
            return;
        }
        let f = &key.1;
        let mut order: Vec<usize> = (0..self.saved_albums.len())
            .filter(|&i| {
                let a = &self.saved_albums[i];
                f.is_empty() || a.name.to_lowercase().contains(f) || a.artists_str().to_lowercase().contains(f)
            })
            .collect();
        let albums = &self.saved_albums;
        let skip_the = |s: String| s.strip_prefix("the ").map(str::to_string).unwrap_or(s);
        match key.0 {
            Sort::Recent => {}
            Sort::Name => order.sort_by_key(|&i| albums[i].name.to_lowercase()),
            Sort::Artist => order.sort_by_key(|&i| (skip_the(albums[i].artists_str().to_lowercase()), albums[i].release_date.clone())),
            Sort::Year => order.sort_by(|&a, &b| albums[b].release_date.cmp(&albums[a].release_date)),
        }
        self.sp.albums.order = order;
        self.sp.albums.order_key = key;
    }

    fn sp_albums_sort_menu(&mut self, ui: &mut Ui, button: Rect) {
        let ctx = ui.ctx().clone();
        let at = pos2(button.min.x, button.max.y + 3.0);
        // The click on the button itself toggles the menu (it opened in this same frame).
        let on_button = ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| button.contains(p));
        let options = [Sort::Recent, Sort::Name, Sort::Artist, Sort::Year];
        let mut pick = None;
        // TopPlayer's menu metrics, as the song menu (18e).
        let w = menu::menu_width(&ctx.layer_painter(egui::LayerId::background()), options.iter().map(|s| s.label()));
        let area = egui::Area::new(Id::new("sp_albums_sort_menu")).order(egui::Order::Foreground).fixed_pos(at).show(&ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(w, menu::ITEM * options.len() as f32 + 2.0 * menu::PAD), Sense::hover());
            let p = ui.painter();
            menu::popup(p, rect);
            for (i, s) in options.into_iter().enumerate() {
                let row = Rect::from_min_size(pos2(rect.min.x + menu::PAD, rect.min.y + menu::PAD + menu::ITEM * i as f32), vec2(w - 2.0 * menu::PAD, menu::ITEM));
                let resp = ui.interact(row, Id::new(("sp_albums_sort_item", i)), Sense::click());
                menu::choice_row(p, row, s.label(), s == self.sp.albums.sort, resp.hovered());
                if resp.clicked() {
                    pick = Some(s);
                }
            }
        });
        if let Some(s) = pick {
            self.sp.albums.sort = s;
            self.sp.albums.sort_menu = false;
        } else if ctx.input(|i| i.pointer.any_click()) && !area.response.hovered() && !on_button {
            self.sp.albums.sort_menu = false;
        }
    }

    // ------------------------------------------------------------------------------ bands

    fn sp_albums_rows(&mut self, ui: &mut Ui, body: Rect) {
        let p = ui.painter().clone();
        let left = body.min.x + PAD;
        let right = body.max.x - PAD;
        let lx = left + COVER + 16.0;
        // Column header.
        let hy = body.min.y;
        column_header(&p, left, right, hy, lx);

        let order = self.sp.albums.order.clone();
        let counts: Vec<usize> = order.iter().map(|&i| self.sp_album_song_count(&self.saved_albums[i])).collect();
        let total: f32 = counts.iter().map(|&n| band_height(n, COVER)).sum();
        let list = Rect::from_min_max(pos2(body.min.x, hy + HEADER), body.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        child.set_clip_rect(list);
        egui::ScrollArea::vertical().id_salt("sp_albums_rows").auto_shrink([false, false]).show_viewport(&mut child, |ui, vp| {
            ui.set_min_height(total);
            let origin = ui.max_rect().min;
            let near = vp.expand2(vec2(0.0, vp.height()));
            let mut missing: Vec<(f32, String)> = Vec::new();
            let mut y = 0.0;
            for (k, &i) in order.iter().enumerate() {
                let h = band_height(counts[k], COVER);
                let band = Rect::from_min_size(pos2(0.0, y), vec2(1.0, h));
                if band.max.y >= near.min.y && band.min.y <= near.max.y {
                    let id = &self.saved_albums[i].id;
                    if !self.albums.contains_key(id) {
                        // How far from the view: on screen first, then the nearest off it.
                        let d = if band.max.y >= vp.min.y && band.min.y <= vp.max.y { 0.0 } else { (band.center().y - vp.center().y).abs() };
                        missing.push((d, id.clone()));
                    }
                    if band.max.y >= vp.min.y && band.min.y <= vp.max.y {
                        let album = self.saved_albums[i].clone();
                        let at = pos2(origin.x, origin.y + y);
                        self.sp_album_band(ui, &album, at, (left - body.min.x, lx - body.min.x, right - body.min.x), k + 1 < order.len(), ALBUMS_BAND);
                    }
                }
                y += h;
            }
            self.sp_request_albums(missing);
            if order.is_empty() {
                let msg = if self.saved_albums.is_empty() { "No saved albums yet." } else { "No albums match." };
                text(ui.painter(), origin.x + PAD, origin.y + 28.0, msg, regular(FS_ROW), sp::TEXT_TERTIARY, 300.0);
            }
        });
    }

    /// Sends the nearest missing albums as one batch, if no batch is in flight. One at a time: when
    /// you scroll fast, the next batch asks for what's near the view *then*, so albums you only
    /// passed are never asked for.
    pub(super) fn sp_request_albums(&mut self, mut missing: Vec<(f32, String)>) {
        if self.sp.albums.batch_at.is_some_and(|t| t.elapsed() < BATCH_STALE) || missing.is_empty() {
            return;
        }
        missing.sort_by(|a, b| a.0.total_cmp(&b.0));
        let batch: Vec<String> = missing
            .into_iter()
            .map(|(_, id)| id)
            .filter(|id| !self.requested.contains(&format!("album:{id}")))
            .take(BATCH)
            .collect();
        if batch.is_empty() {
            return;
        }
        for id in &batch {
            self.requested.insert(format!("album:{id}"));
        }
        self.api.send(Req::Albums(batch));
        self.sp.albums.batch_at = Some(std::time::Instant::now());
    }

    pub(super) fn sp_album_song_count(&self, a: &Album) -> usize {
        self.albums
            .get(&a.id)
            .and_then(|full| full.tracks.as_ref().map(|t| t.items.len()))
            .or(a.total_tracks.map(|n| n as usize))
            .unwrap_or(10)
    }

    /// One album: cover and facts at the left, its songs to the right. `cols` holds the left edge,
    /// the songs' left edge and the right edge, as offsets from `at.x`.
    pub(super) fn sp_album_band(&mut self, ui: &mut Ui, album: &Album, at: egui::Pos2, cols: (f32, f32, f32), separator: bool, style: BandStyle) {
        let (left, lx, right) = cols;
        let cover_size = style.cover;
        let p = ui.painter().clone();
        let full = self.albums.get(&album.id).cloned();
        let tracks: Vec<Track> = full.as_ref().and_then(|a| a.tracks.as_ref()).map(|t| t.items.clone()).unwrap_or_default();
        let n = tracks.len().max(album.total_tracks.unwrap_or(0) as usize);
        let x = at.x;
        let cov = Rect::from_min_size(pos2(x + left, at.y + 12.0), vec2(cover_size, cover_size));
        self.cover_in(ui, album.cover(640), cov, 0);
        // The cover opens the release page (on that page it's already open).
        if style.facts != BandFacts::Release {
            let cresp = ui.interact(cov, Id::new(("sp_album_cover", &album.id)), Sense::click());
            hand(&cresp);
            if cresp.clicked() {
                self.go(Page::Album(album.id.clone()));
            }
        }

        // The album's facts under the cover.
        let minutes: u32 = tracks.iter().map(|t| t.duration_ms).sum::<u32>() / 60_000;
        match style.facts {
            BandFacts::Albums => {
                // At an 88 sleeve the year and the length take a line each (18e).
                let mut my = cov.max.y + 16.0;
                text(&p, x + left, my, &album.name, semibold(FS_ROW), sp::TEXT, cover_size + 8.0);
                my += FACT_LINE;
                text(&p, x + left, my, &album.artists_str(), regular(FS_ROW), sp::TEXT_SECONDARY, cover_size + 8.0);
                my += FACT_LINE;
                if !album.year().is_empty() {
                    text(&p, x + left, my, album.year(), regular(FS_ROW), sp::TEXT_TERTIARY, cover_size + 8.0);
                    my += FACT_LINE;
                }
                let facts = if tracks.is_empty() { format!("{n} songs") } else { format!("{n} songs, {minutes} min") };
                text(&p, x + left, my, &facts, regular(FS_ROW), sp::TEXT_TERTIARY, cover_size + 8.0);
            }
            BandFacts::Artist => {
                // The year, then the songs, on lines of their own (mockup 04).
                let mut my = cov.max.y + 16.0;
                text(&p, x + left, my, &album.name, semibold(FS_ROW), sp::TEXT, cover_size + 8.0);
                my += FACT_LINE;
                if !album.year().is_empty() {
                    text(&p, x + left, my, album.year(), regular(FS_ROW), sp::TEXT_TERTIARY, cover_size + 8.0);
                    my += FACT_LINE;
                }
                let facts = if tracks.is_empty() { format!("{n} songs") } else { format!("{n} songs, {minutes} min") };
                text(&p, x + left, my, &facts, regular(FS_ROW), sp::TEXT_TERTIARY, cover_size + 8.0);
            }
            BandFacts::Release => {
                // The title is the page's: the artist, type and date, songs and length, genres (21).
                let mut my = cov.max.y + 18.0;
                text(&p, x + left, my, &album.artists_str(), regular(FS_ROW), sp::TEXT, cover_size + 8.0);
                my += 16.0;
                let date = release_date_words(album.release_date.as_deref());
                let kind = release_kind(album);
                let line = if date.is_empty() { kind.to_string() } else { format!("{kind}  ·  {date}") };
                text(&p, x + left, my, &line, regular(FS_ROW), sp::TEXT_TERTIARY, cover_size + 8.0);
                my += FACT_LINE;
                let songs = if n == 1 { "1 song".to_string() } else { format!("{n} songs") };
                let facts = if tracks.is_empty() { songs } else { format!("{songs}, {minutes} min") };
                text(&p, x + left, my, &facts, regular(FS_ROW), sp::TEXT_TERTIARY, cover_size + 8.0);
                my += FACT_LINE;
                if !album.genres.is_empty() {
                    text(&p, x + left, my, &genres_words(&album.genres), regular(FS_ROW), sp::TEXT_TERTIARY, cover_size + 8.0);
                }
            }
        }

        // Songs.
        let now_uri = self.player.now.as_ref().map(|n| n.uri.clone());
        let focus = self.sp.focus;
        let col_time = x + right - 24.0;
        let album_artists: Vec<Option<String>> = album.artists.iter().map(|a| a.id.clone()).collect();
        let mut ty = at.y + 8.0;
        // The band's songs as one list for the selection of several (18d).
        let list = format!("band:{}:{}", match style.owner { BandOwner::Albums => "albums", BandOwner::Artist => "artist", BandOwner::Release => "release" }, album.id);
        for (i, t) in tracks.iter().enumerate() {
            let row = Rect::from_min_max(pos2(x + lx, ty), pos2(x + right, ty + ROW));
            let resp = ui.interact(row, Id::new(("sp_album_row", &album.id, i)), Sense::click());
            let playing = now_uri.as_deref() == Some(t.uri.as_str());
            let selected = self.sp_band_selected(style.owner, &album.id, i) || self.sp.picks.has(&list, i);
            if selected {
                p.rect_filled(row, CornerRadius::same(2), if focus == Focus::Page { sp::ACCENT_SELECTION } else { sp::SELECTION_INACTIVE });
            }
            self.song_row_hover(ui, &p, row, row, selected, false);
            let sel_text = selected && focus == Focus::Page;
            let by = base(ty, ROW, FS_ROW);
            if playing {
                icons::paint(&p, Icon::Speaker, pos2(row.min.x + 8.0, ty + ROW / 2.0), 0.6, sp::accent_playing());
            } else {
                text(&p, row.min.x + 4.0, by, &(i + 1).to_string(), regular(FS_SMALL), sp::TEXT_TERTIARY, 20.0);
            }
            let title_c = if playing { sp::accent_playing() } else if sel_text { sp::SELECTION_TEXT } else { sp::TEXT };
            // Other artists on the song: "with …", gray, after the title (which then drops its own
            // "(feat. …)", so the name isn't said twice).
            let others: Vec<&str> = t.artists.iter().filter(|a| !album_artists.contains(&a.id)).map(|a| a.name.as_str()).collect();
            let title = if others.is_empty() { t.name.as_str() } else { without_feat(&t.name) };
            let name = text(&p, row.min.x + 26.0, by, title, regular(FS_ROW), title_c, col_time - row.min.x - 84.0);
            if !others.is_empty() {
                text(&p, name.max.x + 8.0, by, &format!("with {}", others.join(", ")), regular(FS_ROW), if sel_text { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_TERTIARY }, (col_time - 40.0 - name.max.x).max(0.0));
            }
            if t.id.as_ref().is_some_and(|id| self.liked_set.contains(id)) {
                icons::paint(&p, Icon::Heart, pos2(col_time - 22.0, ty + ROW / 2.0), 0.6, sp::accent_liked());
            }
            let time_c = if playing { sp::accent_playing() } else if sel_text { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_SECONDARY };
            text_end(&p, col_time + 16.0, by, &clock(t.duration_ms), regular(FS_ROW), time_c);
            if let Some(click) = self.song_click(&resp) {
                let target = PlayTarget::Context { uri: album.uri.clone(), track_uri: Some(t.uri.clone()), index: Some(i as u32), shuffle: self.player.shuffle };
                let all: Vec<String> = tracks.iter().map(|t| t.uri.clone()).collect();
                let act = self.sp_row_click(&list, i, &t.uri, click, move |_| all);
                self.sp.focus = Focus::Page;
                match act {
                    RowAct::Keep => {}
                    RowAct::Deselect => {
                        if self.sp_band_selected(style.owner, &album.id, i) {
                            self.sp_band_unselect(style.owner);
                        }
                    }
                    _ => self.sp_band_select(style.owner, &album.id, i),
                }
                match act {
                    RowAct::Play => self.play(target),
                    RowAct::Menu(at) => {
                        let ctx = ui.ctx().clone();
                        self.sp_open_track_menu(&ctx, at, &list, super::menu::with_album(t, &album.id), Some(MenuPlay::Target(target)));
                    }
                    _ => {}
                }
            }
            ty += ROW;
        }
        if tracks.is_empty() {
            // Not here yet: quiet placeholders where the songs will be.
            for k in 0..n.min(30) {
                let y = at.y + 8.0 + k as f32 * ROW;
                p.rect_filled(Rect::from_min_size(pos2(x + lx + 26.0, y + 7.0), vec2(84.0 + (k * 37 % 63) as f32, 6.0)), CornerRadius::same(2), sp::FIELD);
            }
        }
        if separator {
            let h = band_height(n, cover_size);
            p.rect_filled(Rect::from_min_max(pos2(x + left, at.y + h - BAND_SEP), pos2(x + right, at.y + h - BAND_SEP + 1.0)), CornerRadius::ZERO, sp::LINE);
        }
    }

    fn sp_band_selected(&self, owner: BandOwner, album: &str, i: usize) -> bool {
        match owner {
            BandOwner::Albums => self.sp.albums.selected.as_ref().is_some_and(|(id, k)| id == album && *k == i),
            BandOwner::Artist => self.sp.artists.band_selected(album, i),
            BandOwner::Release => self.sp.release_selected.as_ref().is_some_and(|(id, k)| id == album && *k == i),
        }
    }

    fn sp_band_unselect(&mut self, owner: BandOwner) {
        match owner {
            BandOwner::Albums => self.sp.albums.selected = None,
            BandOwner::Artist => self.sp.artists.unselect(),
            BandOwner::Release => self.sp.release_selected = None,
        }
    }

    fn sp_band_select(&mut self, owner: BandOwner, album: &str, i: usize) {
        match owner {
            BandOwner::Albums => self.sp.albums.selected = Some((album.to_string(), i)),
            BandOwner::Artist => self.sp.artists.select_band(album, i),
            BandOwner::Release => self.sp.release_selected = Some((album.to_string(), i)),
        }
    }

    // ------------------------------------------------------------------------------ list

    fn sp_albums_list(&mut self, ui: &mut Ui, body: Rect) {
        let order = self.sp.albums.order.clone();
        let left = PAD;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
        child.set_clip_rect(body);
        egui::ScrollArea::vertical().id_salt("sp_albums_list").auto_shrink([false, false]).show_viewport(&mut child, |ui, vp| {
            ui.set_min_height(order.len() as f32 * LIST_ROW);
            let origin = ui.max_rect().min;
            let w = ui.max_rect().width();
            let first = (vp.min.y / LIST_ROW).floor().max(0.0) as usize;
            let last = ((vp.max.y / LIST_ROW).ceil() as usize).min(order.len());
            for k in first..last {
                let a = self.saved_albums[order[k]].clone();
                let row = Rect::from_min_size(pos2(origin.x + left, origin.y + k as f32 * LIST_ROW), vec2(w - 2.0 * left, LIST_ROW));
                let resp = ui.interact(row, Id::new(("sp_album_list_row", &a.id)), Sense::click());
                let p = ui.painter().clone();
                if resp.hovered() {
                    p.rect_filled(row, CornerRadius::same(2), sp::SURFACE_CELL);
                }
                self.cover_in(ui, a.cover(128), Rect::from_min_size(pos2(row.min.x, row.min.y + 4.0), vec2(24.0, 24.0)), 0);
                text(&p, row.min.x + 35.0, row.min.y + 13.5, &a.name, semibold(FS_ROW), sp::TEXT, row.width() * 0.45);
                text(&p, row.min.x + 35.0, row.min.y + 26.0, &a.artists_str(), regular(FS_SMALL), sp::TEXT_SECONDARY, row.width() * 0.45);
                text(&p, row.min.x + row.width() * 0.62, base(row.min.y, LIST_ROW, FS_ROW), a.year(), regular(FS_ROW), sp::TEXT_TERTIARY, 60.0);
                if let Some(n) = a.total_tracks {
                    text_end(&p, row.max.x - 8.0, base(row.min.y, LIST_ROW, FS_ROW), &format!("{n} songs"), regular(FS_ROW), sp::TEXT_TERTIARY);
                }
                hand(&resp);
                if resp.double_clicked() {
                    self.play(PlayTarget::Context { uri: a.uri.clone(), track_uri: None, index: None, shuffle: self.player.shuffle });
                } else if resp.clicked() {
                    self.go(Page::Album(a.id.clone()));
                }
            }
        });
    }
}

/// A band list's column heading: "#" and Title over the songs, the clock over the times, a line
/// at its foot (20 tall, 9 point; 01, 04, 21).
pub(super) fn column_header(p: &egui::Painter, left: f32, right: f32, hy: f32, lx: f32) {
    p.rect_filled(Rect::from_min_max(pos2(left, hy + HEADER - 1.0), pos2(right, hy + HEADER)), CornerRadius::ZERO, sp::LINE);
    text(p, lx + 4.0, hy + 13.0, "#", regular(FS_COL), sp::TEXT_TERTIARY, 20.0);
    text(p, lx + 26.0, hy + 13.0, "Title", regular(FS_COL), sp::TEXT_TERTIARY, 100.0);
    icons::paint(p, Icon::Clock, pos2(right - 14.0, hy + 10.0), 0.55, sp::TEXT_TERTIARY);
}

/// What kind of release it is, in a word: Album, Single, EP, Compilation.
pub(super) fn release_kind(a: &Album) -> &'static str {
    match a.album_type.as_deref() {
        Some("single") => "Single",
        Some("ep") => "EP",
        Some("compilation") => "Compilation",
        _ => "Album",
    }
}

/// "2019-03-08" → "March 8, 2019"; "2019-03" → "March 2019"; "2019" stays.
pub(super) fn release_date_words(date: Option<&str>) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let Some(d) = date.map(str::trim).filter(|d| !d.is_empty()) else { return String::new() };
    let mut parts = d.split('-');
    let year = parts.next().unwrap_or_default();
    let month = parts.next().and_then(|m| m.parse::<usize>().ok()).filter(|m| (1..=12).contains(m));
    let day = parts.next().and_then(|m| m.parse::<u32>().ok()).filter(|d| (1..=31).contains(d));
    match (month, day) {
        (Some(m), Some(day)) => format!("{} {day}, {year}", MONTHS[m - 1]),
        (Some(m), None) => format!("{} {year}", MONTHS[m - 1]),
        _ => year.to_string(),
    }
}

/// Genres as one line: "Indie folk, chamber pop" (the first capitalized, the rest as given).
pub(super) fn genres_words(genres: &[String]) -> String {
    let mut out = genres.iter().take(3).map(|g| g.to_lowercase()).collect::<Vec<_>>().join(", ");
    if let Some(c) = out.chars().next() {
        out.replace_range(..c.len_utf8(), &c.to_uppercase().to_string());
    }
    out
}

/// "Night Shift (feat. Theo Rask)" → "Night Shift": the title without its own credit for the
/// other artists (shown separately).
fn without_feat(name: &str) -> &str {
    let lower = name.to_lowercase();
    ["(feat.", "(ft.", "(with ", "[feat.", "(featuring "]
        .iter()
        .filter_map(|m| lower.find(m))
        .min()
        .map(|i| name[..i].trim_end())
        .filter(|s| !s.is_empty())
        .unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_dates_in_words() {
        assert_eq!(release_date_words(Some("2019-03-08")), "March 8, 2019");
        assert_eq!(release_date_words(Some("2022-06")), "June 2022");
        assert_eq!(release_date_words(Some("2016")), "2016");
        assert_eq!(release_date_words(None), "");
        assert_eq!(genres_words(&["indie folk".into(), "Chamber Pop".into()]), "Indie folk, chamber pop");
    }
}

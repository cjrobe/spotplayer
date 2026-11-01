//! SpotPlayer's interface: the window frame (title bar, library sidebar, docked queue, seek row
//! and control bar) and the views that replace Nanofy's. Drawn to `mockup/locked/` (01 for the
//! frame), with every color from `theme::sp`.
//!
//! Layout, in egui panel order (each panel takes what the earlier ones left):
//! title bar (top, 40) · control bar (bottom, full width, 56) · dock (right, 334: History, Queue
//! or Lyrics; or its 44-point rail when collapsed, never hidden) · seek row (bottom, 28, so it
//! ends at the dock) · sidebar (left, 211) · page.
//! SpotPlayer's pages: Albums (`albums.rs`), playlists and Liked Songs (`playlist.rs`), Artists
//! and an artist's page (`artists.rs`), a release opened as a page (`release.rs`), search
//! results (`search.rs`, which also draws the title bar's search field and its dropdown),
//! Settings (`settings.rs`). Pages without a SpotPlayer view yet draw through `legacy_page`. There is no Home: whatever
//! would land on Nanofy's (launch, the Home shortcut, closing the main view) opens Albums.

mod albums;
mod artists;
mod connect;
mod dock;
mod history;
pub mod icons;
mod lyrics;
mod menu;
mod notices;
mod playlist;
mod release;
mod search;
mod settings;
mod transport;

use std::collections::HashSet;

use egui::text::{LayoutJob, TextWrapping};
use egui::{pos2, vec2, Color32, CornerRadius, CursorIcon, FontId, Frame, Id, Painter, Pos2, Rect, Sense, Ui, ViewportCommand};

use super::theme::{self, sp};
use super::{App, Page, LIKED};
use icons::Icon;
pub(super) use dock::DockTab;
pub(super) use menu::{MenuPlay, RowAct};
pub(super) use notices::status_left;

pub const TITLE_H: f32 = 40.0;
pub const SIDEBAR_W: f32 = 210.0;
pub const DOCK_W: f32 = 330.0;
pub const DOCK_EDGE: f32 = 4.0;
/// The dock collapsed to its rail: the edge, then the tabs' icons (37).
pub const RAIL_W: f32 = 44.0;
/// The collapse cell at the right end of the dock's tab bar (38).
pub const COLLAPSE_W: f32 = 32.0;
pub const SEEK_H: f32 = 28.0;
pub const CONTROLS_H: f32 = 56.0;
/// How close to the window edge the pointer must be to resize (frameless window).
const RESIZE_EDGE: f32 = 5.0;

/// Which list has the keyboard and the blue selection.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Focus {
    #[default]
    Page,
    Dock,
    /// The search dropdown is open: the page and the queue keep their selections in gray.
    Search,
}

#[derive(Default)]
pub struct State {
    pub focus: Focus,
    pub app_menu: Option<Pos2>,
    /// Playlist folders the user closed in the sidebar (open by default).
    pub folders_closed: HashSet<String>,
    pub dock: dock::DockState,
    pub history: history::HistoryState,
    pub lyrics: lyrics::LyricsState,
    pub albums: albums::AlbumsState,
    pub playlist: playlist::PlaylistState,
    pub artists: artists::ArtistsState,
    pub search: search::SearchState,
    /// (album id, track index) of the selected song on the release page.
    pub release_selected: Option<(String, usize)>,
    pub scrub: transport::Scrub,
    /// 18d: the songs selected with Ctrl- and Shift-click, and the song menu.
    pub picks: menu::Picks,
    pub track_menu: Option<menu::TrackMenu>,
    /// (followed artists, saved albums) when `artist_count` was last worked out.
    artist_count_key: (usize, usize),
    artist_count: usize,
}

impl State {
    /// A fresh state with the dock as the settings left it: collapsed to its rail or not.
    pub fn with_dock(collapsed: bool) -> Self {
        let mut s = Self::default();
        s.dock.collapsed = collapsed;
        s
    }

    /// The Albums view's batch answered (or failed): the next one can go.
    pub fn albums_batch_done(&mut self) {
        self.albums.batch_at = None;
    }

    /// Answers for the artist page's own requests: which batch is no longer in flight, what a
    /// failed one may ask again, and where the discography and the releases' facts go.
    pub fn on_api(&mut self, req: &crate::api::Req, result: &Result<crate::api::Resp, String>) {
        use crate::api::{Req, Resp};
        match (req, result) {
            (Req::ReleaseRefs(ids), r) => {
                if let Ok(Resp::ReleaseRefs(list)) = r {
                    for a in list {
                        if let Some(id) = a.id.clone() {
                            self.artists.refs.insert(id, a.clone());
                        }
                    }
                }
                self.artists.refs_done(ids, r.is_ok());
            }
            (Req::ArtistThumbs(ids), _) => self.artists.thumbs_done(ids),
            (Req::ArtistReleases(_), Ok(Resp::ArtistReleases { id, groups })) => {
                self.artists.discography.insert(id.clone(), groups.clone());
            }
            (Req::ArtistReleases(id), Err(_)) => {
                self.artists.discography_failed.insert(id.clone());
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------------------- text

/// One line of text with its baseline at `base`, cut with "…" to fit `max_w`. Returns its rect.
pub(super) fn text(p: &Painter, x: f32, base: f32, s: &str, font: FontId, color: Color32, max_w: f32) -> Rect {
    let mut job = LayoutJob::simple_singleline(s.to_string(), font, color);
    job.wrap = TextWrapping::truncate_at_width(max_w.max(1.0));
    let galley = p.layout_job(job);
    super::widgets::text_on_baseline(p, pos2(x, base), galley, color)
}

/// Like `text`, right-aligned at `right`.
pub(super) fn text_end(p: &Painter, right: f32, base: f32, s: &str, font: FontId, color: Color32) -> Rect {
    let galley = p.layout_no_wrap(s.to_string(), font, color);
    let w = galley.size().x;
    super::widgets::text_on_baseline(p, pos2(right - w, base), galley, color)
}

/// Like `text`, with the part that matches `query` (case-insensitive, its first occurrence) in
/// bold, as search suggestions and results show what matched.
pub(super) fn text_match(p: &Painter, x: f32, base: f32, s: &str, query: &str, size: f32, color: Color32, max_w: f32) -> Rect {
    let Some((a, b)) = match_range(s, query) else {
        return text(p, x, base, s, regular(size), color, max_w);
    };
    let mut job = LayoutJob::default();
    for (part, font) in [(&s[..a], regular(size)), (&s[a..b], theme::bold(size)), (&s[b..], regular(size))] {
        if !part.is_empty() {
            job.append(part, 0.0, egui::TextFormat { font_id: font, color, ..Default::default() });
        }
    }
    job.wrap = TextWrapping::truncate_at_width(max_w.max(1.0));
    let galley = p.layout_job(job);
    super::widgets::text_on_baseline(p, pos2(x, base), galley, color)
}

/// Byte range of the first case-insensitive occurrence of `query` (trimmed) in `s`.
pub(super) fn match_range(s: &str, query: &str) -> Option<(usize, usize)> {
    let q: Vec<char> = query.trim().chars().flat_map(char::to_lowercase).collect();
    if q.is_empty() {
        return None;
    }
    for (start, _) in s.char_indices() {
        let mut k = 0;
        let mut end = start;
        for (i, c) in s[start..].char_indices() {
            for lc in c.to_lowercase() {
                if k < q.len() && lc == q[k] {
                    k += 1;
                } else {
                    k = usize::MAX;
                    break;
                }
            }
            if k == usize::MAX {
                break;
            }
            if k == q.len() {
                end = start + i + c.len_utf8();
                break;
            }
        }
        if k == q.len() {
            return Some((start, end));
        }
    }
    None
}

pub(super) fn text_width(p: &Painter, s: &str, font: FontId) -> f32 {
    p.layout_no_wrap(s.to_string(), font, Color32::WHITE).size().x
}

pub(super) fn regular(size: f32) -> FontId {
    theme::regular(size)
}

pub(super) fn semibold(size: f32) -> FontId {
    theme::semibold(size)
}

/// "m:ss", or "h:mm:ss" from an hour up.
pub(super) fn clock(ms: u32) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// The pointing hand over anything clickable.
pub(super) fn hand(r: &egui::Response) {
    if r.hovered() {
        r.ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
}

// ------------------------------------------------------------------------------------ song rows

/// What a click on a song row asks for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RowClick {
    /// Select it (a plain click in double-click mode).
    Select,
    /// Select it and play from it.
    Play,
    /// Ctrl-click: add it to the selection or take it out (18d).
    Toggle,
    /// Shift-click: select from the last row clicked to this one (18d).
    Range,
    /// Right-click: the song menu, here (18d).
    Menu(Pos2),
}

/// What a click on a song row asks for (18c, 18d). Double-click mode (`single` off, the default):
/// a click selects, a double-click plays. Single-click mode: a plain click plays at once, and the
/// later clicks of a double- or triple-click add nothing (the first one already played). In both,
/// Ctrl-click adds to the selection or takes out, Shift-click selects a run, right-click opens the
/// menu; none of those plays.
pub(in crate::app) fn song_click(resp: &egui::Response, single: bool) -> Option<RowClick> {
    if resp.secondary_clicked() {
        let at = resp.interact_pointer_pos().unwrap_or(resp.rect.center());
        return Some(RowClick::Menu(at));
    }
    if !resp.clicked() {
        return None;
    }
    let (repeat, ctrl, shift) = resp.ctx.input(|i| {
        let primary = egui::PointerButton::Primary;
        let repeat = i.pointer.button_double_clicked(primary) || i.pointer.button_triple_clicked(primary);
        // Held now, or carried by the click itself (scripted clicks carry them on the event).
        let mut mods = i.modifiers;
        for e in &i.events {
            if let egui::Event::PointerButton { modifiers, .. } = e {
                mods = mods | *modifiers;
            }
        }
        (repeat, mods.ctrl || mods.command, mods.shift)
    });
    if ctrl {
        return (!repeat).then_some(RowClick::Toggle);
    }
    if shift {
        return (!repeat).then_some(RowClick::Range);
    }
    match (single, repeat) {
        (true, true) => None,
        (true, false) => Some(RowClick::Play),
        (false, _) if resp.double_clicked() => Some(RowClick::Play),
        (false, _) => Some(RowClick::Select),
    }
}

impl App {
    /// `song_click` in the mode Settings › Playback sets.
    pub(in crate::app) fn song_click(&self, resp: &egui::Response) -> Option<RowClick> {
        song_click(resp, self.settings.single_click_play)
    }

    /// 18c: while the pointer is on a song row (`hit`), the hover band (`band`, the selection's
    /// rect) under it unless it's selected (both selections win), in the dock's gray in the dock;
    /// in single-click mode, the pointing hand. Checked against where the row is drawn this frame,
    /// so a list that scrolled under a resting pointer is right at once: hover never asks for a
    /// frame of its own.
    pub(super) fn song_row_hover(&self, ui: &Ui, p: &Painter, hit: Rect, band: Rect, selected: bool, dock: bool) {
        if !ui.rect_contains_pointer(hit) || ui.ctx().dragged_id().is_some() {
            return;
        }
        if !selected {
            p.rect_filled(band, CornerRadius::same(2), if dock { sp::ROW_HOVER_DOCK } else { sp::ROW_HOVER });
        }
        if self.settings.single_click_play {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }
}

// ---------------------------------------------------------------------------------------- frame

impl App {
    /// Draws the whole window. Returns the page rect (the lyrics float over it).
    pub(super) fn spotplayer_frame(&mut self, ui: &mut Ui) -> Rect {
        // The accent as Settings › Appearance has it (18d): a change shows in this frame.
        sp::set_accent(sp::parse_accent(&self.settings.accent));
        if self.active == super::ActiveTab::Home {
            self.go_main(Page::Albums);
        }
        let fill = |c: Color32| Frame::new().fill(c);
        egui::Panel::top("sp_title")
            .exact_size(TITLE_H)
            .resizable(false)
            .show_separator_line(false)
            .frame(fill(sp::SURFACE_BAR))
            .show(ui, |ui| self.sp_title_bar(ui));
        egui::Panel::bottom("sp_controls")
            .exact_size(CONTROLS_H)
            .resizable(false)
            .show_separator_line(false)
            .frame(fill(sp::SURFACE_CONTROLS))
            .show(ui, |ui| self.sp_control_bar(ui));
        // The dock: History, Queue or Lyrics (Nanofy's side panel, queue or lyrics), or its rail.
        // Never hidden (18b).
        if self.sp.dock.collapsed {
            egui::Panel::right("sp_dock_rail")
                .exact_size(RAIL_W)
                .resizable(false)
                .show_separator_line(false)
                .frame(fill(sp::SURFACE_BAR))
                .show(ui, |ui| self.sp_dock_rail(ui));
        } else {
            egui::Panel::right("sp_dock")
                .exact_size(DOCK_W + DOCK_EDGE)
                .resizable(false)
                .show_separator_line(false)
                .frame(fill(sp::SURFACE_DOCK))
                .show(ui, |ui| self.sp_dock(ui));
        }
        egui::Panel::bottom("sp_seek")
            .exact_size(SEEK_H)
            .resizable(false)
            .show_separator_line(false)
            .frame(fill(sp::SURFACE_SEEK))
            .show(ui, |ui| self.sp_seek_row(ui));
        if self.settings.sidebar_visible {
            egui::Panel::left("sp_sidebar")
                .exact_size(SIDEBAR_W + 1.0)
                .resizable(false)
                .show_separator_line(false)
                .frame(fill(sp::SURFACE_SIDE))
                .show(ui, |ui| self.sp_sidebar(ui));
        }
        let page = egui::CentralPanel::default()
            .frame(fill(sp::SURFACE_MAIN))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                if self.sp_library_missing() {
                    self.sp_library_connect(ui, rect);
                } else if self.page() == &Page::Albums && self.signed_in() && self.sp.albums.view != albums::View::Grid {
                    self.sp_albums(ui, rect);
                } else if matches!(self.page(), Page::Playlist(_) | Page::Liked) && self.signed_in() {
                    self.sp_playlist(ui, rect);
                } else if matches!(self.page(), Page::Artists | Page::Artist(_)) && self.signed_in() {
                    self.sp_artists(ui, rect);
                } else if let (Page::Album(id), true) = (self.page().clone(), self.signed_in()) {
                    self.sp_release(ui, rect, &id);
                } else if self.page() == &Page::History && self.signed_in() {
                    self.sp_history_page(ui, rect);
                } else if self.page() == &Page::Search && self.signed_in() {
                    self.sp_search_page(ui, rect);
                } else if self.page() == &Page::Settings {
                    self.sp_settings(ui, rect);
                } else {
                    self.legacy_page(ui);
                }
                rect
            })
            .inner;
        self.sp_notices(ui.ctx(), page);
        self.sp_search_dropdown(ui.ctx());
        self.sp_app_menu(ui.ctx());
        self.sp_track_menu(ui.ctx());
        self.sp_window_edges(ui.ctx());
        page
    }

    // ------------------------------------------------------------------------------ title bar

    fn sp_title_bar(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let ctx = ui.ctx().clone();
        let p = ui.painter().clone();
        let cy = r.center().y;
        // The bar moves the window (frameless). Added first, so the controls on it win.
        let bar = ui.interact(r, Id::new("sp_title_drag"), Sense::click_and_drag());
        if bar.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if bar.double_clicked() {
            toggle_maximized(&ctx);
        }

        // App menu: "SpotPlayer ˅".
        let app = Rect::from_min_size(r.min, vec2(132.0, r.height()));
        let resp = ui.interact(app, Id::new("sp_app_menu"), Sense::click());
        p.rect_filled(app, CornerRadius::ZERO, if resp.hovered() { sp::WINDOW_BUTTON_HOVER } else { sp::SURFACE_CELL });
        text(&p, r.min.x + 16.0, r.min.y + 26.0, "SpotPlayer", regular(16.0), sp::APP_NAME, 100.0);
        icons::paint(&p, Icon::ChevronDown, pos2(r.min.x + 114.0, cy), 1.0, sp::TEXT_SECONDARY);
        hand(&resp);
        if resp.clicked() {
            self.sp.app_menu = if self.sp.app_menu.is_some() { None } else { Some(pos2(app.min.x, app.max.y)) };
        }

        // Back, forward, where you are.
        for (x, icon, on, back) in [(154.0, Icon::Back, self.can_back(), true), (186.0, Icon::Forward, self.can_forward(), false)] {
            let c = pos2(r.min.x + x, cy);
            let hit = Rect::from_center_size(c, vec2(30.0, 30.0));
            let resp = ui.interact(hit, Id::new(("sp_nav", back)), if on { Sense::click() } else { Sense::hover() });
            if on && resp.hovered() {
                p.rect_filled(hit, CornerRadius::same(3), sp::WINDOW_BUTTON_HOVER);
                hand(&resp);
            }
            icons::paint(&p, icon, c, 1.0, if on { sp::ICON } else { sp::ICON_DISABLED });
            if resp.clicked() {
                if back { self.back() } else { self.forward() }
            }
        }
        p.rect_filled(Rect::from_min_size(pos2(r.min.x + 208.0, r.min.y + 12.0), vec2(1.0, 16.0)), CornerRadius::ZERO, sp::TITLE_SEPARATOR);
        let crumb = self.sp_crumb();
        let search_x = (r.center().x - 170.0).max(r.min.x + 340.0);
        text(&p, r.min.x + 224.0, r.min.y + 26.0, &crumb, regular(15.0), sp::CRUMB, search_x - r.min.x - 240.0);

        // Global search.
        let field = Rect::from_min_size(pos2(search_x, r.min.y + 7.0), vec2(340.0, 26.0));
        self.sp_search_field(ui, field);

        // Window buttons: minimize, maximize, close.
        let cell = 46.0;
        let x0 = r.max.x - cell * 3.0;
        p.rect_filled(Rect::from_min_max(pos2(x0, r.min.y), r.max), CornerRadius::ZERO, sp::SURFACE_CELL);
        let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        for (i, icon) in [Icon::Minimize, Icon::Maximize, Icon::Close].into_iter().enumerate() {
            let b = Rect::from_min_size(pos2(x0 + cell * i as f32, r.min.y), vec2(cell, r.height()));
            let resp = ui.interact(b, Id::new(("sp_window", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(b, CornerRadius::ZERO, if icon == Icon::Close { sp::WINDOW_CLOSE_HOVER } else { sp::WINDOW_BUTTON_HOVER });
            }
            icons::paint(&p, icon, b.center() + vec2(0.0, if icon == Icon::Minimize { 5.0 } else { 0.0 }), 1.0, sp::ICON);
            if resp.clicked() {
                match icon {
                    Icon::Minimize => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                    Icon::Maximize => ctx.send_viewport_cmd(ViewportCommand::Maximized(!max)),
                    _ => ctx.send_viewport_cmd(ViewportCommand::Close),
                }
            }
        }
    }

    /// What the crumb says: the page you're on.
    fn sp_crumb(&self) -> String {
        match self.page() {
            Page::Home => "Home".into(),
            Page::Library => "Library".into(),
            Page::Liked => "Liked Songs".into(),
            Page::Albums => "Albums".into(),
            Page::Artists => self.sp.artists.current.as_deref().and_then(|id| self.sp_artist_name(id)).unwrap_or_else(|| "Artists".into()),
            Page::Shows => "Podcasts".into(),
            Page::Audiobooks => "Audiobooks".into(),
            Page::Folders => "Folders".into(),
            Page::History => "Play history".into(),
            Page::Saves => "Saves".into(),
            Page::Search => "Search".into(),
            Page::Settings => "Settings".into(),
            Page::Playlist(id) => self.playlists.iter().find(|p| &p.id == id).map(|p| p.name.clone()).unwrap_or_else(|| "Playlist".into()),
            Page::Album(id) => self.albums.get(id).map(|a| a.name.clone()).unwrap_or_else(|| "Album".into()),
            Page::Artist(id) => self.sp_artist_name(id).unwrap_or_else(|| "Artist".into()),
            Page::Track(_) => self.player.now.as_ref().map(|n| n.name.clone()).unwrap_or_else(|| "Song".into()),
            Page::Show(id) | Page::Episode(id) => self.shows.get(id).map(|s| s.0.name.clone()).unwrap_or_else(|| "Podcast".into()),
            Page::Browse(_) => "Browse".into(),
            Page::User(_) => "Profile".into(),
        }
    }

    /// The app menu under "SpotPlayer ˅".
    fn sp_app_menu(&mut self, ctx: &egui::Context) {
        let Some(at) = self.sp.app_menu else { return };
        let items = ["Settings", "Lyrics", "Play history", "Quit"];
        let w = 200.0;
        let ih = 30.0;
        let mut chosen: Option<usize> = None;
        let area = egui::Area::new(Id::new("sp_app_menu_area")).order(egui::Order::Foreground).fixed_pos(at).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(w, ih * items.len() as f32 + 8.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(3), sp::SURFACE_POPUP);
            p.rect_stroke(rect, CornerRadius::same(3), egui::Stroke::new(1.0, sp::TITLE_SEPARATOR), egui::StrokeKind::Inside);
            for (i, label) in items.iter().enumerate() {
                let row = Rect::from_min_size(pos2(rect.min.x + 4.0, rect.min.y + 4.0 + ih * i as f32), vec2(w - 8.0, ih));
                let resp = ui.interact(row, Id::new(("sp_app_menu_item", i)), Sense::click());
                if resp.hovered() {
                    p.rect_filled(row, CornerRadius::same(2), sp::MENU_HOVER);
                }
                text(p, row.min.x + 14.0, row.min.y + 19.5, label, regular(13.0), sp::TEXT, w - 30.0);
                if resp.clicked() {
                    chosen = Some(i);
                }
            }
        });
        let outside = ctx.input(|i| i.pointer.any_click()) && !area.response.hovered() && !ctx.is_being_dragged(Id::new("sp_app_menu"));
        if let Some(i) = chosen {
            self.sp.app_menu = None;
            match i {
                0 => {
                    self.draft = self.settings.clone();
                    self.go(Page::Settings)
                }
                1 => self.sp_dock_show(dock::DockTab::Lyrics),
                2 => self.go(Page::History),
                _ => self.close_window(ctx),
            }
        } else if outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            // The click that opened it is still in this frame's input: ignore it for one frame.
            if !ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| Rect::from_min_size(pos2(0.0, 0.0), vec2(132.0, TITLE_H)).contains(p)) {
                self.sp.app_menu = None;
            }
        }
    }

    /// A frameless window still resizes from its edges.
    fn sp_window_edges(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)) {
            return;
        }
        let screen = ctx.content_rect();
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
        let e = RESIZE_EDGE;
        let (l, r, t, b) = (pos.x < screen.min.x + e, pos.x > screen.max.x - e, pos.y < screen.min.y + e, pos.y > screen.max.y - e);
        use egui::viewport::ResizeDirection as D;
        let dir = match (l, r, t, b) {
            (true, _, true, _) => D::NorthWest,
            (_, true, true, _) => D::NorthEast,
            (true, _, _, true) => D::SouthWest,
            (_, true, _, true) => D::SouthEast,
            (true, ..) => D::West,
            (_, true, ..) => D::East,
            (_, _, true, _) => D::North,
            (_, _, _, true) => D::South,
            _ => return,
        };
        ctx.set_cursor_icon(match dir {
            D::West | D::East => CursorIcon::ResizeHorizontal,
            D::North | D::South => CursorIcon::ResizeVertical,
            D::NorthWest | D::SouthEast => CursorIcon::ResizeNwSe,
            D::NorthEast | D::SouthWest => CursorIcon::ResizeNeSw,
        });
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }

    // ------------------------------------------------------------------------------ sidebar

    fn sp_sidebar(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        let w = SIDEBAR_W;
        ui.painter().rect_filled(Rect::from_min_size(pos2(full.min.x + w, full.min.y), vec2(1.0, full.height())), CornerRadius::ZERO, sp::DIVIDER);
        if self.logged_in() {
            self.request_once("rootlist", crate::api::Req::Rootlist);
        }
        let playing_from = self.sp_playing_from();
        let artists = self.sp_artist_count();
        let liked = self.lists.get(LIKED).map(|l| l.total as usize).filter(|n| *n > 0).unwrap_or(self.liked_set.len());
        let rows = [
            ("Liked Songs", liked, Icon::Heart, Page::Liked),
            ("Artists", artists, Icon::Person, Page::Artists),
            ("Albums", self.saved_albums.len(), Icon::Disc, Page::Albums),
            ("Podcasts", self.followed_shows_list.len(), Icon::Mic, Page::Shows),
        ];
        let current = self.page().clone();
        egui::ScrollArea::vertical().id_salt("sp_sidebar").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            label_row(ui, "LIBRARY", 40.0, None, None);
            for (name, count, icon, page) in rows {
                // An artist's page belongs to Artists: the index stays beside it. A release you
                // saved belongs to Albums (22: one you didn't leaves nothing current).
                let on = current == page
                    || (page == Page::Artists && matches!(current, Page::Artist(_)))
                    || (page == Page::Albums && matches!(&current, Page::Album(id) if self.saved_albums.iter().any(|a| &a.id == id)));
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
                // Liked Songs plays from here (41): a play button in the count's place on hover.
                let play = (page == Page::Liked).then(|| sidebar_play_button(ui, rect, &resp, "liked"));
                let p = ui.painter();
                if on {
                    p.rect_filled(rect, CornerRadius::ZERO, sp::SELECTION_INACTIVE);
                } else if resp.contains_pointer() {
                    p.rect_filled(rect, CornerRadius::ZERO, sp::SURFACE_CELL);
                }
                hand(&resp);
                icons::paint(p, icon, pos2(rect.min.x + 28.0, rect.center().y), 0.85, if on { sp::TEXT } else { sp::TEXT_SECONDARY });
                text(p, rect.min.x + 48.0, rect.min.y + 21.0, name, regular(13.5), if on { sp::TEXT } else { sp::NAV_TEXT }, w - 100.0);
                let from_here = playing_from.as_deref() == Some(match page {
                    Page::Liked => "liked",
                    _ => "",
                });
                if let Some(play) = play.filter(|b| b.shown) {
                    icons::paint(p, Icon::Play, play.at, 0.7, sp::TEXT);
                    if play.clicked {
                        self.sp_sidebar_play(None);
                    }
                } else if from_here {
                    icons::paint(p, Icon::Speaker, pos2(rect.max.x - 22.0, rect.center().y), 0.75, sp::accent_playing());
                } else if count > 0 {
                    text_end(p, rect.max.x - 16.0, rect.min.y + 21.0, &thousands(count), regular(12.0), sp::TEXT_TERTIARY);
                }
                if resp.clicked() {
                    self.go_main(page);
                }
            }
            ui.add_space(16.0);
            // PLAYLISTS folds away (18d): a click on the heading, kept with the settings.
            let open = !self.settings.playlists_collapsed;
            let (plus, fold) = label_row(ui, "PLAYLISTS", 30.0, Some(Icon::Plus), Some(open));
            if plus && self.logged_in() {
                self.actions.push(super::Action::OpenEditor(None));
            }
            if fold {
                let ctx = ui.ctx().clone();
                self.apply_setting(&ctx, |s| s.playlists_collapsed = !s.playlists_collapsed);
            }
            if !open {
                ui.add_space(12.0);
                return;
            }
            // Folders first in rootlist order, each with its playlists, then the loose ones.
            let in_folder: HashSet<String> = self.folders.iter().flat_map(|f| f.playlists.iter().cloned()).collect();
            let folders = self.folders.clone();
            for f in &folders {
                let open = !self.sp.folders_closed.contains(&f.id);
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
                let p = ui.painter();
                if resp.hovered() {
                    p.rect_filled(rect, CornerRadius::ZERO, sp::SURFACE_CELL);
                }
                hand(&resp);
                icons::paint(p, Icon::Folder, pos2(rect.min.x + 28.0, rect.center().y), 0.85, sp::ICON_DIM);
                text(p, rect.min.x + 48.0, rect.min.y + 20.0, &f.name, regular(13.0), sp::NAV_PLAYLIST, w - 82.0);
                icons::paint(p, if open { Icon::ChevronDown } else { Icon::ChevronRight }, pos2(rect.max.x - 22.0, rect.center().y), 1.0, sp::TEXT_TERTIARY);
                if resp.clicked() {
                    if open { self.sp.folders_closed.insert(f.id.clone()); } else { self.sp.folders_closed.remove(&f.id); }
                }
                if open {
                    for pid in &f.playlists {
                        self.sp_playlist_row(ui, pid, 16.0, &current, playing_from.as_deref());
                    }
                }
            }
            let loose: Vec<String> = self.playlists.iter().filter(|p| !in_folder.contains(&p.id)).map(|p| p.id.clone()).collect();
            for pid in &loose {
                self.sp_playlist_row(ui, pid, 0.0, &current, playing_from.as_deref());
            }
            ui.add_space(12.0);
        });
    }

    fn sp_playlist_row(&mut self, ui: &mut Ui, id: &str, indent: f32, current: &Page, playing_from: Option<&str>) {
        let Some(name) = self.playlists.iter().find(|p| p.id == id).map(|p| p.name.clone()) else { return };
        let w = SIDEBAR_W;
        let on = matches!(current, Page::Playlist(c) if c == id);
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
        let play = sidebar_play_button(ui, rect, &resp, id);
        let p = ui.painter();
        if on {
            p.rect_filled(rect, CornerRadius::ZERO, sp::SELECTION_INACTIVE);
        } else if resp.contains_pointer() {
            p.rect_filled(rect, CornerRadius::ZERO, sp::SURFACE_CELL);
        }
        hand(&resp);
        let ix = rect.min.x + 28.0 + indent;
        icons::paint(p, Icon::Playlist, pos2(ix, rect.center().y), 0.85, if on { sp::TEXT } else { sp::ICON_DIM });
        let playing = playing_from == Some(id);
        text(p, ix + 20.0, rect.min.y + 20.0, &name, regular(13.0), if on { sp::TEXT } else { sp::NAV_PLAYLIST }, rect.max.x - ix - if playing || play.shown { 52.0 } else { 34.0 });
        if play.shown {
            icons::paint(p, Icon::Play, play.at, 0.7, sp::TEXT);
        } else if playing {
            icons::paint(p, Icon::Speaker, pos2(rect.max.x - 22.0, rect.center().y), 0.75, sp::accent_playing());
        }
        if play.clicked {
            self.sp_sidebar_play(Some(id));
        } else if resp.clicked() {
            self.go_main(Page::Playlist(id.to_string()));
        }
    }

    /// The sidebar's play button (41): Liked Songs (`None`) or a playlist from its start, in its
    /// own order, without leaving the page. The same play as the list page's Play with nothing
    /// sorted or filtered: a playlist as its context, Liked Songs as a list of songs (as Nanofy did).
    fn sp_sidebar_play(&mut self, playlist: Option<&str>) {
        let target = match playlist {
            Some(id) => {
                let uri = self.playlists.iter().find(|p| p.id == id).map(|p| p.uri.clone()).filter(|u| !u.is_empty()).unwrap_or_else(|| format!("spotify:playlist:{id}"));
                super::PlayTarget::Context { uri, track_uri: None, index: None, shuffle: false }
            }
            None => {
                self.request_once(LIKED, crate::api::Req::Liked);
                let uris: Vec<String> = self.lists.get(LIKED).map(|l| l.tracks.iter().map(|t| t.uri.clone()).collect()).unwrap_or_default();
                if uris.is_empty() {
                    return;
                }
                super::PlayTarget::Tracks { uris, index: Some(0), shuffle: false, context: None }
            }
        };
        self.play(target);
        // What's playing comes from that list, wherever the page is (the sidebar's speaker and
        // the dock's "Playing from" read it).
        self.last_play_page = Some(match playlist {
            Some(id) => Page::Playlist(id.to_string()),
            None => Page::Liked,
        });
    }

    /// The source that's playing, as the sidebar knows it: a playlist id or "liked".
    fn sp_playing_from(&self) -> Option<String> {
        if self.player.now.is_none() {
            return None;
        }
        match &self.last_play {
            Some(super::PlayTarget::Context { uri, .. }) | Some(super::PlayTarget::Tracks { context: Some(uri), .. }) => {
                if uri.ends_with(":collection") || uri.contains("collection:tracks") {
                    Some("liked".into())
                } else {
                    uri.strip_prefix("spotify:playlist:").map(str::to_string)
                }
            }
            // Liked Songs plays as a list of songs, not a context (as Nanofy's page did).
            Some(super::PlayTarget::Tracks { context: None, .. }) if self.last_play_page == Some(Page::Liked) => Some("liked".into()),
            _ => None,
        }
    }

    /// Artists, as SpotPlayer counts them: followed artists plus everyone on a saved album.
    /// Worked out again only when either list changes size.
    fn sp_artist_count(&mut self) -> usize {
        let key = (self.followed_artists.len(), self.saved_albums.len());
        if key != self.sp.artist_count_key {
            let mut ids: HashSet<&str> = self.followed_artists.iter().map(|a| a.id.as_str()).collect();
            for a in &self.saved_albums {
                ids.extend(a.artists.iter().filter_map(|r| r.id.as_deref()));
            }
            self.sp.artist_count = ids.len();
            self.sp.artist_count_key = key;
        }
        self.sp.artist_count
    }
}

/// The sidebar row's play button: where it sits, whether it shows (the row or the button is
/// hovered) and whether it was clicked. Added after the row, so it takes the click.
struct SidebarPlay {
    at: Pos2,
    shown: bool,
    clicked: bool,
}

fn sidebar_play_button(ui: &mut Ui, row: Rect, row_resp: &egui::Response, salt: &str) -> SidebarPlay {
    let at = pos2(row.max.x - 22.0, row.center().y);
    let resp = ui.interact(Rect::from_center_size(at, vec2(26.0, 26.0)), Id::new(("sp_sidebar_play", salt)), Sense::click());
    let shown = row_resp.contains_pointer() || resp.hovered();
    if shown {
        hand(&resp);
    }
    SidebarPlay { at, shown, clicked: resp.clicked() }
}

/// "LIBRARY", "PLAYLISTS": the small gray section label, with an optional icon button at the
/// right and, for a section that folds (`fold`: whether it's open), a chevron after the label as
/// a folder's; a click on the label folds it. Returns whether the button and the label were
/// clicked.
fn label_row(ui: &mut Ui, label: &str, h: f32, button: Option<Icon>, fold: Option<bool>) -> (bool, bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(SIDEBAR_W, h), Sense::hover());
    let base = rect.max.y - 10.0;
    let mut folded = false;
    if let Some(open) = fold {
        // The heading's whole width less the button's cell.
        let hit = Rect::from_min_max(rect.min, pos2(rect.max.x - 36.0, rect.max.y));
        let resp = ui.interact(hit, Id::new(("sp_label_fold", label)), Sense::click());
        hand(&resp);
        let ink = if resp.hovered() { sp::TEXT_SECONDARY } else { sp::TEXT_TERTIARY };
        let t = text(ui.painter(), rect.min.x + 18.0, base, label, regular(11.0), ink, 120.0);
        icons::paint(ui.painter(), if open { Icon::ChevronDown } else { Icon::ChevronRight }, pos2(t.max.x + 10.0, base - 4.0), 0.8, ink);
        folded = resp.clicked();
    } else {
        text(ui.painter(), rect.min.x + 18.0, base, label, regular(11.0), sp::TEXT_TERTIARY, 120.0);
    }
    let Some(icon) = button else { return (false, folded) };
    let c = pos2(rect.max.x - 22.0, base - 4.0);
    let resp = ui.interact(Rect::from_center_size(c, vec2(22.0, 22.0)), Id::new(("sp_label_button", label)), Sense::click());
    hand(&resp);
    icons::paint(ui.painter(), icon, c, 1.0, if resp.hovered() { sp::TEXT } else { sp::TEXT_TERTIARY });
    (resp.clicked(), folded)
}

fn toggle_maximized(ctx: &egui::Context) {
    let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    ctx.send_viewport_cmd(ViewportCommand::Maximized(!max));
}

/// 2184 → "2,184".
pub(super) fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton};

    /// What `song_click` says, frame by frame, for a row under the pointer given these clicks
    /// (button, modifiers, time of the press; each released 50 ms later).
    fn clicks(single: bool, presses: &[(PointerButton, Modifiers, f64)]) -> Vec<Option<RowClick>> {
        let ctx = egui::Context::default();
        let row = Rect::from_min_size(pos2(10.0, 10.0), vec2(200.0, 28.0));
        let at = pos2(60.0, 20.0);
        let mut out = Vec::new();
        let mut frame = |events: Vec<Event>, t: f64| {
            let raw = egui::RawInput { time: Some(t), events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))), ..Default::default() };
            let mut got = None;
            let _ = ctx.run_ui(raw, |ui| {
                let resp = ui.interact(row, Id::new("song_row"), Sense::click());
                got = song_click(&resp, single);
            });
            if got.is_some() {
                out.push(got);
            }
        };
        frame(vec![Event::PointerMoved(at)], 0.0);
        frame(vec![], 0.01);
        for &(button, modifiers, t) in presses {
            frame(vec![Event::PointerButton { pos: at, button, pressed: true, modifiers }], t);
            frame(vec![Event::PointerButton { pos: at, button, pressed: false, modifiers }], t + 0.05);
        }
        out
    }

    #[test]
    fn single_and_double_click_modes() {
        use RowClick::*;
        let (l, r, none) = (PointerButton::Primary, PointerButton::Secondary, Modifiers::NONE);
        let ctrl = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
        let shift = Modifiers { shift: true, ..Modifiers::NONE };
        let menu = Some(Menu(pos2(60.0, 20.0)));
        // Double-click mode, as before: a click selects, a double-click plays.
        assert_eq!(clicks(false, &[(l, none, 1.0)]), [Some(Select)]);
        assert_eq!(clicks(false, &[(l, none, 1.0), (l, none, 1.15)]), [Some(Select), Some(Play)]);
        assert_eq!(clicks(false, &[(r, none, 1.0)]), [menu]);
        // Single-click mode: a plain click plays at once, and the double-click's second click adds nothing.
        assert_eq!(clicks(true, &[(l, none, 1.0)]), [Some(Play)]);
        assert_eq!(clicks(true, &[(l, none, 1.0), (l, none, 1.15)]), [Some(Play)]);
        assert_eq!(clicks(true, &[(l, none, 1.0), (l, none, 2.0)]), [Some(Play), Some(Play)]);
        // Ctrl-, Shift- and right-click never play, in either mode.
        for single in [true, false] {
            assert_eq!(clicks(single, &[(l, ctrl, 1.0)]), [Some(Toggle)]);
            assert_eq!(clicks(single, &[(l, shift, 1.0)]), [Some(Range)]);
            assert_eq!(clicks(single, &[(r, none, 1.0)]), [menu]);
        }
    }
}

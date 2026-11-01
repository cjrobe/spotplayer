//! Play history (slice 18): the dock's History tab (locked mockup 24) and the Play history page
//! (25). Both read Nanofy's play log (`PlayLog`, kept on this computer: a song and when it last
//! played), newest first under day headings. The page adds what Spotify's recently-played list
//! has from your other devices, which holds only the last 50 songs (its footer says so); those
//! come without a time, under their own heading.
//!
//! The tab scrolls through the whole play log (18d; it showed whole rows only until then): its
//! layout is worked out once per change of the log (`tab_layout`), as far as it has scrolled, 200
//! more songs at a time as it nears the end, and only the rows in view are drawn. Show all
//! history, in the bar at its foot, opens the page.

use chrono::{Datelike, Local, NaiveDate, TimeZone};
use egui::{pos2, vec2, CornerRadius, Id, Rect, Sense, Ui};

use super::super::theme::sp;
use super::super::{App, Page, PlayTarget};
use super::icons::{self, Icon};
use super::albums::{CTL_H, CTL_Y, HEADER, TOOLBAR};
use super::dock::{FOOT_H, STRIP_H, TEXT_X};
use super::{base, clock, flat_face, hand, regular, text, text_end, text_width, Focus, MenuPlay, RowAct, RowClick, FS_COL, FS_LABEL, FS_PAGE, FS_ROW, FS_SMALL, PAD};
use crate::api::Req;
use crate::model::Track;

/// The tab's rows: a day heading, a song (cover, title, artist, time).
const TAB_HEADING: f32 = 20.0;
/// Two lines, 32 tall, a 24 cover (the dock's two-line rows, 18e).
const TAB_ROW: f32 = 32.0;
const TAB_DAY_GAP: f32 = 4.0;
/// How many more songs the tab takes in as it nears the end of what it has.
const TAB_PAGE: usize = 200;
/// The page: heading, song rows, a run's cover, the padding around a run.
const PAGE_HEADING: f32 = 24.0;
/// The playlist's rows: 24 tall, their cover the setting's (`list_cover()`, 18f; 18e had 20).
const PAGE_ROW: f32 = 24.0;
const PAGE_PAD: f32 = 6.0;

/// One song in the history: when it played here, or `None` for Spotify's list from your other
/// devices.
#[derive(Clone)]
pub struct Played {
    pub track: Track,
    pub at: Option<u64>,
    /// `at` as the rows show it ("9:38 AM"), and the day it falls on, worked out once.
    pub when: String,
    pub day: Option<NaiveDate>,
}

#[derive(Default)]
pub struct HistoryState {
    /// The page's filter and selected song (its uri).
    pub filter: String,
    pub selected: Option<String>,
    /// The page's rows and what they were worked out from.
    rows: Vec<Played>,
    key: (usize, u64, usize, String, String, u32),
    /// The page's layout, from `rows`.
    layout: Vec<Item>,
    height: f32,
    /// The tab's rows and what they were worked out from (the play log can hold thousands).
    tab_rows: Vec<Played>,
    tab_days: Vec<(String, usize)>,
    tab_key: (usize, u64, usize, String, Option<NaiveDate>),
    /// The tab's layout (where each heading and song goes, in the list) and its height; how many
    /// songs it has taken in (`tab_limit`) and how many the layout was made for.
    tab_items: Vec<(f32, TabItem)>,
    tab_height: f32,
    tab_limit: usize,
    tab_built: usize,
    /// The play log's entries newest first (indices), worked out once per change of the log, so
    /// more rows are taken in without sorting or copying again.
    tab_order: Vec<usize>,
}

/// One piece of the History tab: a day's heading (an index into its days) or a song (into its rows).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TabItem {
    Day(usize),
    Song(usize),
}

impl TabItem {
    fn height(self) -> f32 {
        match self {
            TabItem::Day(_) => TAB_HEADING,
            TabItem::Song(_) => TAB_ROW,
        }
    }
}

/// One drawn piece of the page, in content coordinates.
#[derive(Clone)]
enum Item {
    Heading { y: f32, label: String },
    /// A run of songs from one album: its first row, how many, where it starts.
    Run { first: usize, n: usize, y: f32 },
    Line { y: f32 },
    Footer { y: f32 },
}

/// The day a time (seconds since 1970) falls on, here.
fn local_day(secs: u64) -> Option<NaiveDate> {
    Local.timestamp_opt(secs as i64, 0).single().map(|t| t.date_naive())
}

/// TODAY, YESTERDAY, WEDNESDAY, OCTOBER 29 (with the year when it isn't this one).
pub fn day_label(day: NaiveDate, today: NaiveDate) -> String {
    match (today - day).num_days() {
        0 => "TODAY".into(),
        1 => "YESTERDAY".into(),
        _ if day.year() == today.year() => day.format("%A, %B %-d").to_string().to_uppercase(),
        _ => day.format("%A, %B %-d, %Y").to_string().to_uppercase(),
    }
}

/// "9:38 AM".
fn time_label(secs: u64) -> String {
    Local.timestamp_opt(secs as i64, 0).single().map(|t| t.format("%-I:%M %p").to_string()).unwrap_or_default()
}

/// Rows grouped by day, in order: (label, how many rows).
fn days(rows: &[Played], today: NaiveDate) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    let mut last: Option<Option<NaiveDate>> = None;
    for r in rows {
        let day = r.day;
        if last != Some(day) {
            let label = match day {
                Some(d) => day_label(d, today),
                None => "FROM OTHER DEVICES".into(),
            };
            out.push((label, 0));
            last = Some(day);
        }
        if let Some(g) = out.last_mut() {
            g.1 += 1;
        }
    }
    out
}

/// The History tab's layout for days of `groups` songs each, newest first: each day's heading,
/// then its songs, a gap after each day. Returns the pieces with where they start, and the height.
pub fn tab_layout(groups: &[usize]) -> (Vec<(f32, TabItem)>, f32) {
    let mut y = 0.0;
    let mut out = Vec::with_capacity(groups.len() + groups.iter().sum::<usize>());
    let mut song = 0;
    for (d, &n) in groups.iter().enumerate() {
        out.push((y, TabItem::Day(d)));
        y += TAB_HEADING;
        for _ in 0..n {
            out.push((y, TabItem::Song(song)));
            song += 1;
            y += TAB_ROW;
        }
        y += TAB_DAY_GAP;
    }
    (out, y)
}

impl App {
    /// What played here, newest first, without the song playing now (it's on the Queue tab until
    /// it ends); with `others`, Spotify's recently-played songs that aren't already in it.
    /// One entry of the play log as a row: its album filled in from Spotify's list when the log
    /// has it without one.
    fn sp_played_entry(&self, e: &crate::cache::PlayEntry) -> Played {
        let mut t = e.track.clone();
        if t.album.as_ref().is_none_or(|a| a.id.is_none()) {
            if let Some(r) = self.recent.iter().find(|r| r.uri == t.uri && r.album.as_ref().is_some_and(|a| a.id.is_some())) {
                t.album = r.album.clone();
            }
        }
        Played { track: t, at: Some(e.last), when: time_label(e.last), day: local_day(e.last) }
    }

    fn sp_played(&self, others: bool, limit: usize) -> Vec<Played> {
        let mut local: Vec<&crate::cache::PlayEntry> = self.play_log.entries.iter().collect();
        local.sort_by(|a, b| b.last.cmp(&a.last));
        let now_uri = self.player.now.as_ref().map(|n| n.uri.as_str());
        let mut seen = std::collections::HashSet::new();
        let mut out: Vec<Played> = Vec::new();
        for (k, e) in local.into_iter().take(limit.saturating_add(1)).enumerate() {
            if k == 0 && Some(e.track.uri.as_str()) == now_uri {
                seen.insert(e.track.uri.clone());
                continue;
            }
            if seen.insert(e.track.uri.clone()) {
                let mut t = e.track.clone();
                // Logged as it started, without its album: Spotify's, if its list has it.
                if t.album.as_ref().is_none_or(|a| a.id.is_none()) {
                    if let Some(r) = self.recent.iter().find(|r| r.uri == t.uri && r.album.as_ref().is_some_and(|a| a.id.is_some())) {
                        t.album = r.album.clone();
                    }
                }
                out.push(Played { track: t, at: Some(e.last), when: time_label(e.last), day: local_day(e.last) });
            }
        }
        if others {
            for t in &self.recent {
                if Some(t.uri.as_str()) != now_uri && seen.insert(t.uri.clone()) {
                    out.push(Played { track: t.clone(), at: None, when: String::new(), day: None });
                }
            }
        }
        out
    }

    // ------------------------------------------------------------------------------ the tab

    /// 24: "Played on this computer", then as many whole rows as fit, and Show all history in the
    /// bar at the foot.
    pub(super) fn sp_history_tab(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        let w = r.width();
        let bar = Rect::from_min_size(r.min, vec2(w, STRIP_H));
        p.rect_filled(bar, CornerRadius::ZERO, sp::DOCK_SOURCE_BAR);
        text(&p, bar.min.x + 10.0, base(bar.min.y, STRIP_H, FS_SMALL), "Played on this computer", regular(FS_SMALL), sp::TEXT_SECONDARY, w - 20.0);

        let foot = Rect::from_min_max(pos2(r.min.x, r.max.y - FOOT_H), r.max);
        let key = (
            self.play_log.entries.len(),
            self.play_log.entries.iter().map(|e| e.last).max().unwrap_or(0),
            self.recent.len(),
            self.player.now.as_ref().map(|n| n.uri.clone()).unwrap_or_default(),
            Some(Local::now().date_naive()),
        );
        if self.sp.history.tab_limit == 0 {
            self.sp.history.tab_limit = TAB_PAGE;
        }
        // The rows are worked out once per change of the log, as far as the tab has scrolled: more
        // come in as it nears the end (18d).
        if key != self.sp.history.tab_key {
            let entries = &self.play_log.entries;
            let mut order: Vec<usize> = (0..entries.len()).collect();
            order.sort_by(|&a, &b| entries[b].last.cmp(&entries[a].last));
            self.sp.history.tab_order = order;
            self.sp.history.tab_rows.clear();
            self.sp.history.tab_built = 0;
        }
        if key != self.sp.history.tab_key || self.sp.history.tab_built != self.sp.history.tab_limit {
            // Only the songs not taken in yet are copied.
            let now_uri = self.player.now.as_ref().map(|n| n.uri.clone());
            let from = self.sp.history.tab_built;
            let to = self.sp.history.tab_limit.min(self.sp.history.tab_order.len());
            for k in from..to {
                let e = &self.play_log.entries[self.sp.history.tab_order[k]];
                // The song playing now stays on the Queue tab until it ends.
                if k == 0 && Some(&e.track.uri) == now_uri.as_ref() {
                    continue;
                }
                let played = self.sp_played_entry(e);
                self.sp.history.tab_rows.push(played);
            }
            self.sp.history.tab_days = days(&self.sp.history.tab_rows, key.4.unwrap_or_default());
            let (items, height) = tab_layout(&self.sp.history.tab_days.iter().map(|g| g.1).collect::<Vec<_>>());
            self.sp.history.tab_items = items;
            self.sp.history.tab_height = height;
            self.sp.history.tab_key = key;
            self.sp.history.tab_built = self.sp.history.tab_limit;
        }
        let more = self.sp.history.tab_order.len() > self.sp.history.tab_limit;
        // A selection follows its song.
        if let Some((i, u)) = self.sp.dock.selected.clone() {
            let rows = &self.sp.history.tab_rows;
            if rows.get(i).is_none_or(|t| t.track.uri != u) {
                self.sp.dock.selected = rows.iter().position(|t| t.track.uri == u).map(|j| (j, u));
            }
        }
        let focus = self.sp.focus;
        let mut clicked: Option<(usize, RowClick)> = None;
        let list = Rect::from_min_max(pos2(r.min.x, bar.max.y + 3.0), pos2(r.max.x, foot.min.y));
        let height = self.sp.history.tab_height;
        let mut near_end = false;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        child.set_clip_rect(list);
        egui::ScrollArea::vertical().id_salt("sp_history_tab").auto_shrink([false, false]).show_viewport(&mut child, |ui, vp| {
            ui.set_min_height(height);
            near_end = vp.max.y + list.height() > height;
            let o = ui.max_rect().min;
            let p = ui.painter().clone();
            // Only what's in view is copied out and drawn.
            let items = &self.sp.history.tab_items;
            let first = items.partition_point(|(y, it)| y + it.height() < vp.min.y);
            let shown: Vec<(f32, TabItem, Option<Played>, String)> = items[first..]
                .iter()
                .take_while(|(y, _)| *y <= vp.max.y)
                .map(|&(y, it)| match it {
                    TabItem::Day(d) => (y, it, None, self.sp.history.tab_days.get(d).map(|g| g.0.clone()).unwrap_or_default()),
                    TabItem::Song(i) => (y, it, self.sp.history.tab_rows.get(i).cloned(), String::new()),
                })
                .collect();
            for (y, it, played, label) in shown {
                let y = o.y + y;
                let (TabItem::Song(i), Some(played)) = (it, played) else {
                    text(&p, r.min.x + 10.0, y + 14.0, &label, regular(FS_LABEL), sp::TEXT_TERTIARY, w - 20.0);
                    continue;
                };
                let row = Rect::from_min_size(pos2(r.min.x, y), vec2(w, TAB_ROW));
                let resp = ui.interact(row, Id::new(("sp_history_tab_row", i)), Sense::click());
                let selected = self.sp.dock.selected.as_ref().is_some_and(|(s, u)| *s == i && *u == played.track.uri) || self.sp.picks.has("history_tab", i);
                if selected {
                    p.rect_filled(row.shrink2(vec2(3.0, 0.0)), CornerRadius::same(2), if focus == Focus::Dock { sp::ACCENT_SELECTION } else { sp::SELECTION_INACTIVE });
                }
                self.song_row_hover(ui, &p, row, row.shrink2(vec2(3.0, 0.0)), selected, true);
                let sel_text = selected && focus == Focus::Dock;
                let t = &played.track;
                self.cover_in(ui, t.cover(64), Rect::from_min_size(pos2(r.min.x + 8.0, y + 4.0), vec2(24.0, 24.0)), 0);
                let ww = text_width(&p, &played.when, regular(FS_SMALL));
                text(&p, r.min.x + TEXT_X, y + 13.5, &t.name, regular(FS_ROW), if sel_text { sp::SELECTION_TEXT } else { sp::DOCK_TEXT }, w - TEXT_X - 24.0 - ww);
                text(&p, r.min.x + TEXT_X, y + 26.5, &t.artists_str(), regular(FS_ROW), if sel_text { sp::SELECTION_TEXT_SECONDARY } else { sp::DOCK_SUB }, w - TEXT_X - 24.0 - ww);
                text_end(&p, row.max.x - 10.0, y + 20.0, &played.when, regular(FS_SMALL), if sel_text { sp::DOCK_TIME_SELECTED } else { sp::DOCK_TIME });
                if let Some(click) = self.song_click(&resp) {
                    clicked = Some((i, click));
                }
            }
            if self.sp.history.tab_rows.is_empty() {
                text(&p, r.min.x + 10.0, o.y + 24.0, "Nothing played yet.", regular(FS_ROW), sp::TEXT_TERTIARY, w - 20.0);
            }
        });
        if near_end && more {
            self.sp.history.tab_limit += TAB_PAGE;
            ui.ctx().request_repaint();
        }
        if let Some((i, click)) = clicked {
            self.sp.focus = Focus::Dock;
            let track = self.sp.history.tab_rows[i].track.clone();
            let uri = track.uri.clone();
            let act = self.sp_row_click("history_tab", i, &uri, click, |app| app.sp.history.tab_rows.iter().map(|r| r.track.uri.clone()).collect());
            match act {
                RowAct::Keep => {}
                RowAct::Deselect => {
                    if self.sp.dock.selected.as_ref().is_some_and(|(s, _)| *s == i) {
                        self.sp.dock.selected = None;
                    }
                }
                _ => self.sp.dock.selected = Some((i, uri.clone())),
            }
            let target = PlayTarget::Tracks { uris: vec![uri], index: Some(0), shuffle: false, context: None };
            match act {
                RowAct::Play => self.play(target),
                RowAct::Menu(at) => {
                    let ctx = ui.ctx().clone();
                    self.sp_open_track_menu(&ctx, at, "history_tab", track, Some(MenuPlay::Target(target)));
                }
                _ => {}
            }
        }

        // Show all history, where the queue keeps its toolbar.
        p.rect_filled(foot, CornerRadius::ZERO, sp::SURFACE_BAR);
        let label = "Show all history";
        let lw = text_width(&p, label, regular(FS_ROW));
        let hit = Rect::from_min_max(pos2(foot.min.x + TEXT_X - 4.0, foot.min.y + 6.0), pos2(foot.min.x + TEXT_X + lw + 14.0, foot.max.y - 6.0));
        let resp = ui.interact(hit, Id::new("sp_history_show_all"), Sense::click());
        hand(&resp);
        let c = if resp.hovered() { sp::TEXT } else { sp::TEXT_SECONDARY };
        text(&p, foot.min.x + TEXT_X, base(foot.min.y, FOOT_H, FS_ROW), label, regular(FS_ROW), c, w);
        icons::paint(&p, Icon::ChevronRight, pos2(foot.min.x + TEXT_X + lw + 8.0, foot.center().y), 0.75, c);
        if resp.clicked() {
            self.go(Page::History);
        }
    }

    // ------------------------------------------------------------------------------ the page

    /// The page's rows and layout, worked out again only when the history or the filter changed.
    fn sp_history_layout(&mut self) {
        let key = (
            self.play_log.entries.len(),
            self.play_log.entries.iter().map(|e| e.last).max().unwrap_or(0),
            self.recent.len(),
            self.player.now.as_ref().map(|n| n.uri.clone()).unwrap_or_default(),
            self.sp.history.filter.trim().to_lowercase(),
            super::list_cover() as u32,
        );
        if key == self.sp.history.key && !self.sp.history.layout.is_empty() {
            return;
        }
        let f = &key.4;
        let rows: Vec<Played> = self
            .sp_played(true, usize::MAX)
            .into_iter()
            .filter(|r| f.is_empty() || [r.track.name.as_str(), &r.track.artists_str(), r.track.album_name()].iter().any(|s| s.to_lowercase().contains(f.as_str())))
            .collect();
        let today = Local::now().date_naive();
        let mut layout = Vec::new();
        let mut y = 0.0;
        let mut i = 0;
        for (label, n) in days(&rows, today) {
            layout.push(Item::Heading { y, label });
            y += PAGE_HEADING;
            let end = i + n;
            // Neighboring songs from one album share a cover, as in playlists.
            while i < end {
                let album = rows[i].track.album.as_ref().and_then(|a| a.id.clone());
                let mut k = i + 1;
                while album.is_some() && k < end && rows[k].track.album.as_ref().and_then(|a| a.id.clone()) == album {
                    k += 1;
                }
                layout.push(Item::Run { first: i, n: k - i, y });
                y += ((k - i) as f32 * PAGE_ROW).max(super::list_cover()) + PAGE_PAD * 2.0;
                layout.push(Item::Line { y });
                i = k;
            }
        }
        layout.push(Item::Footer { y });
        self.sp.history.height = y + 40.0;
        self.sp.history.rows = rows;
        self.sp.history.layout = layout;
        self.sp.history.key = key;
    }

    /// 25: Play history, the page (the app menu's Play history, Show all history).
    pub(in crate::app) fn sp_history_page(&mut self, ui: &mut Ui, rect: Rect) {
        if self.recent_at.elapsed() > std::time::Duration::from_secs(45) {
            self.recent_at = std::time::Instant::now();
            self.api.send(Req::Recent);
        }
        self.sp_history_layout();
        let p = ui.painter().clone();
        let left = rect.min.x + PAD;
        let right = rect.max.x - PAD;
        let top = rect.min.y;
        let n = self.sp.history.rows.len();

        // Toolbar: title and count; Play, Shuffle, filter.
        let title = text(&p, left, top + 23.0, "Play history", regular(FS_PAGE), sp::TEXT, 240.0);
        text(&p, title.max.x + 10.0, top + 23.0, &format!("{} song{}", super::thousands(n), if n == 1 { "" } else { "s" }), regular(FS_SMALL), sp::TEXT_SECONDARY, 160.0);
        let field = Rect::from_min_size(pos2(right - 120.0, top + CTL_Y), vec2(120.0, CTL_H));
        p.rect_filled(field, CornerRadius::same(2), sp::FIELD);
        let inner = Rect::from_min_max(pos2(field.min.x + 8.0, field.min.y + 1.0), pos2(field.max.x - 20.0, field.max.y - 1.0));
        let edit = egui::TextEdit::singleline(&mut self.sp.history.filter)
            .id(Id::new("sp_history_filter"))
            .frame(egui::Frame::NONE)
            .font(regular(FS_SMALL))
            .text_color(sp::TEXT)
            .hint_text(egui::RichText::new("Filter history").font(regular(10.0)).color(sp::TEXT_TERTIARY))
            .vertical_align(egui::Align::Center)
            .desired_width(inner.width());
        ui.put(inner, edit);
        icons::paint(&p, Icon::Search, pos2(field.max.x - 11.0, field.center().y), 0.55, sp::ICON_DIM);
        let shuffle = Rect::from_min_size(pos2(field.min.x - 10.0 - 60.0, top + CTL_Y), vec2(60.0, CTL_H));
        let play = Rect::from_min_size(pos2(shuffle.min.x - 6.0 - 46.0, top + CTL_Y), vec2(46.0, CTL_H));
        for (b, label, icon, shuffled) in [(play, "Play", Icon::Play, false), (shuffle, "Shuffle", Icon::Shuffle, true)] {
            let can = n > 0;
            let resp = ui.interact(b, Id::new(("sp_history_play", shuffled)), if can { Sense::click() } else { Sense::hover() });
            if can {
                hand(&resp);
            }
            p.rect_filled(b, CornerRadius::same(2), if can && resp.hovered() { sp::TOGGLE_ON } else { sp::CHIP });
            let c = if can { sp::TEXT } else { sp::ICON_DISABLED };
            flat_face(&p, b, icon, label, c);
            if can && resp.clicked() {
                self.sp_history_play(0, shuffled);
            }
        }

        // Columns: cover, Title, Artist, Played, the clock.
        let cov_x = left;
        let gut = cov_x + super::list_cover() + 13.0;
        let c_title = cov_x + super::list_cover() + 26.0;
        let c_artist = cov_x + super::list_cover() + 200.0;
        let c_when = right - 100.0;
        let col_time = right - 24.0;
        let hy = top + TOOLBAR;
        p.rect_filled(Rect::from_min_max(pos2(cov_x, hy + HEADER - 1.0), pos2(right, hy + HEADER)), CornerRadius::ZERO, sp::LINE);
        for (x, label) in [(c_title, "Title"), (c_artist, "Artist"), (c_when, "Played")] {
            text(&p, x, hy + 13.0, label, regular(FS_COL), sp::TEXT_TERTIARY, 100.0);
        }
        icons::paint(&p, Icon::Clock, pos2(col_time + 2.0, hy + 10.0), 0.55, sp::TEXT_TERTIARY);

        let list = Rect::from_min_max(pos2(rect.min.x, hy + HEADER), rect.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        child.set_clip_rect(list);
        let layout = self.sp.history.layout.clone();
        let height = self.sp.history.height;
        let focus = self.sp.focus;
        let mut picked: Option<(usize, RowClick)> = None;
        egui::ScrollArea::vertical().id_salt("sp_history_page").auto_shrink([false, false]).show_viewport(&mut child, |ui, vp| {
            ui.set_min_height(height);
            let o = ui.max_rect().min;
            let dx = o.x - rect.min.x;
            let p = ui.painter().clone();
            let visible = |y0: f32, y1: f32| y1 >= vp.min.y && y0 <= vp.max.y;
            for item in &layout {
                match item {
                    Item::Heading { y, label } if visible(*y, y + PAGE_HEADING) => {
                        text(&p, dx + cov_x, o.y + y + 18.0, label, regular(FS_LABEL), sp::TEXT_TERTIARY, right - cov_x);
                    }
                    Item::Line { y } if visible(*y, *y + 1.0) => {
                        p.rect_filled(Rect::from_min_max(pos2(dx + cov_x, o.y + y), pos2(dx + right, o.y + y + 1.0)), CornerRadius::ZERO, sp::LINE);
                    }
                    Item::Footer { y } if visible(*y, y + 30.0) => {
                        text(&p, dx + c_title, o.y + y + 21.0, "From your other devices, Spotify keeps only the last 50 songs.", regular(FS_SMALL), sp::TEXT_TERTIARY, right - c_title);
                    }
                    Item::Run { first, n, y } => {
                        let inner = (*n as f32 * PAGE_ROW).max(super::list_cover());
                        if !visible(*y, y + inner + PAGE_PAD * 2.0) {
                            continue;
                        }
                        let t0 = self.sp.history.rows[*first].track.clone();
                        self.cover_in(ui, t0.cover(128), Rect::from_min_size(pos2(dx + cov_x, o.y + y + PAGE_PAD), vec2(super::list_cover(), super::list_cover())), 0);
                        let mut ty = y + PAGE_PAD + (inner - *n as f32 * PAGE_ROW) / 2.0;
                        for j in 0..*n {
                            let i = first + j;
                            let played = self.sp.history.rows[i].clone();
                            let t = &played.track;
                            let row = Rect::from_min_max(pos2(dx + gut - 8.0, o.y + ty + 1.0), pos2(dx + right, o.y + ty + PAGE_ROW - 1.0));
                            let resp = ui.interact(row, Id::new(("sp_history_row", i)), Sense::click());
                            let sel = self.sp.history.selected.as_deref() == Some(t.uri.as_str()) || self.sp.picks.has("history_page", i);
                            if sel {
                                p.rect_filled(row, CornerRadius::same(2), if focus == Focus::Page { sp::ACCENT_SELECTION } else { sp::SELECTION_INACTIVE });
                            }
                            self.song_row_hover(ui, &p, row, row, sel, false);
                            let st = sel && focus == Focus::Page;
                            let base = base(o.y + ty, PAGE_ROW, FS_ROW);
                            text(&p, dx + c_title, base, &t.name, regular(FS_ROW), if st { sp::SELECTION_TEXT } else { sp::TEXT }, c_artist - c_title - 12.0);
                            if j == 0 || sel {
                                text(&p, dx + c_artist, base, &t.artists_str(), regular(FS_ROW), if st { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_SECONDARY }, c_when - c_artist - 40.0);
                            }
                            if played.at.is_some() {
                                text(&p, dx + c_when, base, &played.when, regular(FS_ROW), if st { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_TERTIARY }, 70.0);
                            }
                            text_end(&p, dx + col_time + 16.0, base, &clock(t.duration_ms), regular(FS_ROW), if st { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_SECONDARY });
                            if t.id.as_ref().is_some_and(|id| self.liked_set.contains(id)) {
                                icons::paint(&p, Icon::Heart, pos2(dx + col_time - 22.0, o.y + ty + PAGE_ROW / 2.0), 0.6, sp::accent_liked());
                            }
                            if let Some(click) = self.song_click(&resp) {
                                picked = Some((i, click));
                            }
                            ty += PAGE_ROW;
                        }
                    }
                    _ => {}
                }
            }
            if layout.len() <= 1 {
                text(&p, dx + c_title, o.y + 28.0, "Nothing played yet.", regular(FS_ROW), sp::TEXT_TERTIARY, 300.0);
            }
        });
        if let Some((i, click)) = picked {
            self.sp.focus = Focus::Page;
            let uri = self.sp.history.rows[i].track.uri.clone();
            let act = self.sp_row_click("history_page", i, &uri, click, |app| app.sp.history.rows.iter().map(|r| r.track.uri.clone()).collect());
            match act {
                RowAct::Keep => {}
                RowAct::Deselect => {
                    if self.sp.history.selected.as_deref() == Some(uri.as_str()) {
                        self.sp.history.selected = None;
                    }
                }
                _ => self.sp.history.selected = Some(uri.clone()),
            }
            match act {
                RowAct::Play => self.sp_history_play(i, false),
                RowAct::Menu(at) => {
                    let play = self.sp_history_target(i, false).map(MenuPlay::Target);
                    let ctx = ui.ctx().clone();
                    self.sp_open_track_menu(&ctx, at, "history_page", self.sp.history.rows[i].track.clone(), play);
                }
                _ => {}
            }
        }
    }

    /// Plays the shown history as a list of songs, from row `from`.
    fn sp_history_play(&mut self, from: usize, shuffle: bool) {
        if let Some(target) = self.sp_history_target(from, shuffle) {
            self.play(target);
        }
    }

    fn sp_history_target(&self, from: usize, shuffle: bool) -> Option<PlayTarget> {
        let uris: Vec<String> = self.sp.history.rows.iter().map(|r| r.track.uri.clone()).filter(|u| u.starts_with("spotify:")).collect();
        (!uris.is_empty()).then_some(PlayTarget::Tracks { uris, index: Some(from as u32), shuffle, context: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tab scrolls (18d): every day's heading, then its songs, a gap after each day; songs are
    /// numbered through the days.
    #[test]
    fn tab_layout_runs_through_the_days() {
        let (items, h) = tab_layout(&[2, 1]);
        assert_eq!(
            items,
            vec![(0.0, TabItem::Day(0)), (20.0, TabItem::Song(0)), (52.0, TabItem::Song(1)), (88.0, TabItem::Day(1)), (108.0, TabItem::Song(2))]
        );
        assert_eq!(h, 108.0 + 32.0 + 4.0);
        assert_eq!(tab_layout(&[]), (Vec::new(), 0.0));
        // Sorted by where they start, so the rows in view are found by bisection.
        let (items, _) = tab_layout(&[300, 5, 1000]);
        assert!(items.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(items.iter().filter(|(_, it)| matches!(it, TabItem::Song(_))).count(), 1305);
    }

    #[test]
    fn day_headings() {
        let today = NaiveDate::from_ymd_opt(2026, 10, 31).unwrap();
        assert_eq!(day_label(today, today), "TODAY");
        assert_eq!(day_label(NaiveDate::from_ymd_opt(2026, 10, 30).unwrap(), today), "YESTERDAY");
        assert_eq!(day_label(NaiveDate::from_ymd_opt(2026, 10, 29).unwrap(), today), "THURSDAY, OCTOBER 29");
        assert_eq!(day_label(NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(), today), "MONDAY, DECEMBER 1, 2025");
    }
}

//! Play history (slice 18): the dock's History tab (locked mockup 24) and the Play history page
//! (25). Both read Nanofy's play log (`PlayLog`, kept on this computer: a song and when it last
//! played), newest first under day headings. The page adds what Spotify's recently-played list
//! has from your other devices, which holds only the last 50 songs (its footer says so); those
//! come without a time, under their own heading.
//!
//! The tab doesn't scroll: it shows the newest songs that fit as whole rows (`fit_rows`), and
//! Show all history, in the bar at its foot, opens the page.

use chrono::{Datelike, Local, NaiveDate, TimeZone};
use egui::{pos2, vec2, CornerRadius, Id, Rect, Sense, Ui};

use super::super::theme::sp;
use super::super::{App, Page, PlayTarget};
use super::icons::{self, Icon};
use super::{clock, hand, regular, text, text_end, text_width, Focus};
use crate::api::Req;
use crate::model::Track;

/// The tab's rows: a day heading, a song (cover, title, artist, time).
const TAB_HEADING: f32 = 28.0;
const TAB_ROW: f32 = 40.0;
const TAB_DAY_GAP: f32 = 6.0;
/// The page: heading, song rows, a run's cover, the padding around a run.
const PAGE_HEADING: f32 = 34.0;
const PAGE_ROW: f32 = 32.0;
const PAGE_COVER: f32 = 40.0;
const PAGE_PAD: f32 = 6.0;
const TOOLBAR: f32 = 52.0;
const HEADER: f32 = 28.0;

/// One song in the history: when it played here, or `None` for Spotify's list from your other
/// devices.
#[derive(Clone)]
pub struct Played {
    pub track: Track,
    pub at: Option<u64>,
    /// `at` as the rows show it ("9:38 AM"), worked out once.
    pub when: String,
}

#[derive(Default)]
pub struct HistoryState {
    /// The page's filter and selected song (its uri).
    pub filter: String,
    pub selected: Option<String>,
    /// The page's rows and what they were worked out from.
    rows: Vec<Played>,
    key: (usize, u64, usize, String, String),
    /// The page's layout, from `rows`.
    layout: Vec<Item>,
    height: f32,
    /// The tab's rows and what they were worked out from (the play log can hold thousands).
    tab_rows: Vec<Played>,
    tab_days: Vec<(String, usize)>,
    tab_key: (usize, u64, usize, String, Option<NaiveDate>),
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
        let day = r.at.and_then(local_day);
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

/// The History tab doesn't scroll: how many rows of each day fit whole between `top` and
/// `bottom`, newest first. A day's heading goes in only with room for it and one row under it;
/// a row goes in only if all of it fits. Days that don't fit are left out (0).
pub fn fit_rows(groups: &[usize], top: f32, bottom: f32) -> Vec<usize> {
    let mut y = top;
    let mut out = vec![0; groups.len()];
    for (g, &n) in groups.iter().enumerate() {
        if y + TAB_HEADING + TAB_ROW > bottom {
            break;
        }
        y += TAB_HEADING;
        for _ in 0..n {
            if y + TAB_ROW > bottom {
                return out;
            }
            out[g] += 1;
            y += TAB_ROW;
        }
        y += TAB_DAY_GAP;
    }
    out
}

impl App {
    /// What played here, newest first, without the song playing now (it's on the Queue tab until
    /// it ends); with `others`, Spotify's recently-played songs that aren't already in it.
    fn sp_played(&self, others: bool) -> Vec<Played> {
        let mut local: Vec<&crate::cache::PlayEntry> = self.play_log.entries.iter().collect();
        local.sort_by(|a, b| b.last.cmp(&a.last));
        let now_uri = self.player.now.as_ref().map(|n| n.uri.as_str());
        let mut seen = std::collections::HashSet::new();
        let mut out: Vec<Played> = Vec::new();
        for (k, e) in local.into_iter().take(200).enumerate() {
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
                out.push(Played { track: t, at: Some(e.last), when: time_label(e.last) });
            }
        }
        if others {
            for t in &self.recent {
                if Some(t.uri.as_str()) != now_uri && seen.insert(t.uri.clone()) {
                    out.push(Played { track: t.clone(), at: None, when: String::new() });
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
        let bar = Rect::from_min_size(r.min, vec2(w, 30.0));
        p.rect_filled(bar, CornerRadius::ZERO, sp::DOCK_SOURCE_BAR);
        text(&p, bar.min.x + 14.0, bar.min.y + 20.0, "Played on this computer", regular(12.0), sp::TEXT_SECONDARY, w - 28.0);

        let foot = Rect::from_min_max(pos2(r.min.x, r.max.y - 46.0), r.max);
        let key = (
            self.play_log.entries.len(),
            self.play_log.entries.iter().map(|e| e.last).max().unwrap_or(0),
            self.recent.len(),
            self.player.now.as_ref().map(|n| n.uri.clone()).unwrap_or_default(),
            Some(Local::now().date_naive()),
        );
        if key != self.sp.history.tab_key {
            self.sp.history.tab_rows = self.sp_played(false);
            self.sp.history.tab_days = days(&self.sp.history.tab_rows, key.4.unwrap_or_default());
            self.sp.history.tab_key = key;
        }
        let groups = self.sp.history.tab_days.clone();
        // Only what can fit is copied out: about a screen of rows.
        let rows: Vec<Played> = self.sp.history.tab_rows.iter().take((r.height() / TAB_ROW) as usize + 1).cloned().collect();
        let top = bar.max.y + 4.0;
        let fit = fit_rows(&groups.iter().map(|g| g.1).collect::<Vec<_>>(), top, foot.min.y);
        // A selection follows its song.
        if let Some((i, u)) = self.sp.dock.selected.clone() {
            if rows.get(i).is_none_or(|t| t.track.uri != u) {
                self.sp.dock.selected = rows.iter().position(|t| t.track.uri == u).map(|j| (j, u));
            }
        }
        let focus = self.sp.focus;
        let mut clicked: Option<(usize, bool)> = None;
        let mut y = top;
        let mut first = 0;
        for ((label, n), shown) in groups.iter().zip(&fit) {
            if *shown == 0 {
                break;
            }
            text(&p, r.min.x + 14.0, y + 20.0, label, regular(11.0), sp::TEXT_TERTIARY, w - 28.0);
            y += TAB_HEADING;
            for i in first..first + shown {
                let row = Rect::from_min_size(pos2(r.min.x, y), vec2(w, TAB_ROW));
                let resp = ui.interact(row, Id::new(("sp_history_tab_row", i)), Sense::click());
                let played = &rows[i];
                let selected = self.sp.dock.selected.as_ref().is_some_and(|(s, u)| *s == i && *u == played.track.uri);
                if selected {
                    p.rect_filled(row.shrink2(vec2(4.0, 0.0)), CornerRadius::same(2), if focus == Focus::Dock { sp::ACCENT_SELECTION } else { sp::SELECTION_INACTIVE });
                }
                let sel_text = selected && focus == Focus::Dock;
                let t = &played.track;
                self.cover_in(ui, t.cover(64), Rect::from_min_size(pos2(r.min.x + 12.0, y + 6.0), vec2(28.0, 28.0)), 0);
                let when = played.when.clone();
                let ww = text_width(&p, &when, regular(12.0));
                text(&p, r.min.x + 50.0, y + 17.0, &t.name, regular(13.0), if sel_text { sp::SELECTION_TEXT } else { sp::DOCK_TEXT }, w - 80.0 - ww);
                text(&p, r.min.x + 50.0, y + 33.0, &t.artists_str(), regular(11.5), if sel_text { sp::SELECTION_TEXT_SECONDARY } else { sp::DOCK_SUB }, w - 80.0 - ww);
                text_end(&p, row.max.x - 14.0, y + 25.0, &when, regular(12.0), if sel_text { sp::DOCK_TIME_SELECTED } else { sp::DOCK_TIME });
                if resp.double_clicked() {
                    clicked = Some((i, true));
                } else if resp.clicked() {
                    clicked = Some((i, false));
                }
                y += TAB_ROW;
            }
            y += TAB_DAY_GAP;
            first += n;
        }
        if rows.is_empty() {
            text(&p, r.min.x + 14.0, top + 38.0, "Nothing played yet.", regular(13.0), sp::TEXT_TERTIARY, w - 28.0);
        }
        if let Some((i, double)) = clicked {
            self.sp.focus = Focus::Dock;
            self.sp.dock.selected = Some((i, rows[i].track.uri.clone()));
            if double {
                self.play(PlayTarget::Tracks { uris: vec![rows[i].track.uri.clone()], index: Some(0), shuffle: false, context: None });
            }
        }

        // Show all history, where the queue keeps its toolbar.
        p.rect_filled(foot, CornerRadius::ZERO, sp::SURFACE_BAR);
        let label = "Show all history";
        let lw = text_width(&p, label, regular(12.5));
        let hit = Rect::from_min_max(pos2(foot.min.x + 44.0, foot.min.y + 10.0), pos2(foot.min.x + 50.0 + lw + 20.0, foot.max.y - 10.0));
        let resp = ui.interact(hit, Id::new("sp_history_show_all"), Sense::click());
        hand(&resp);
        let c = if resp.hovered() { sp::TEXT } else { sp::TEXT_SECONDARY };
        text(&p, foot.min.x + 50.0, foot.min.y + 28.0, label, regular(12.5), c, w);
        icons::paint(&p, Icon::ChevronRight, pos2(foot.min.x + 50.0 + lw + 9.0, foot.min.y + 24.0), 1.0, c);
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
        );
        if key == self.sp.history.key && !self.sp.history.layout.is_empty() {
            return;
        }
        let f = &key.4;
        let rows: Vec<Played> = self
            .sp_played(true)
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
                y += ((k - i) as f32 * PAGE_ROW).max(PAGE_COVER) + PAGE_PAD * 2.0;
                layout.push(Item::Line { y });
                i = k;
            }
        }
        layout.push(Item::Footer { y });
        self.sp.history.height = y + 60.0;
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
        let left = rect.min.x + 24.0;
        let right = rect.max.x - 24.0;
        let top = rect.min.y;
        let n = self.sp.history.rows.len();

        // Toolbar: title and count; Play, Shuffle, filter.
        let title = text(&p, left, top + 32.0, "Play history", regular(18.0), sp::TEXT, 240.0);
        text(&p, title.max.x + 14.0, top + 32.0, &format!("{} song{}", super::thousands(n), if n == 1 { "" } else { "s" }), regular(12.5), sp::TEXT_SECONDARY, 160.0);
        let field = Rect::from_min_size(pos2(right - 150.0, top + 13.0), vec2(150.0, 26.0));
        p.rect_filled(field, CornerRadius::same(3), sp::FIELD);
        let inner = Rect::from_min_max(pos2(field.min.x + 12.0, field.min.y + 2.0), pos2(field.max.x - 26.0, field.max.y - 2.0));
        let edit = egui::TextEdit::singleline(&mut self.sp.history.filter)
            .id(Id::new("sp_history_filter"))
            .frame(egui::Frame::NONE)
            .font(regular(12.5))
            .text_color(sp::TEXT)
            .hint_text(egui::RichText::new("Filter history").color(sp::TEXT_TERTIARY))
            .vertical_align(egui::Align::Center)
            .desired_width(inner.width());
        ui.put(inner, edit);
        icons::paint(&p, Icon::Search, pos2(field.max.x - 16.0, field.center().y), 0.8, sp::ICON_DIM);
        let shuffle = Rect::from_min_size(pos2(field.min.x - 16.0 - 84.0, top + 12.0), vec2(84.0, 28.0));
        let play = Rect::from_min_size(pos2(shuffle.min.x - 8.0 - 64.0, top + 12.0), vec2(64.0, 28.0));
        for (b, label, icon, shuffled) in [(play, "Play", Icon::Play, false), (shuffle, "Shuffle", Icon::Shuffle, true)] {
            let can = n > 0;
            let resp = ui.interact(b, Id::new(("sp_history_play", shuffled)), if can { Sense::click() } else { Sense::hover() });
            if can {
                hand(&resp);
            }
            p.rect_filled(b, CornerRadius::same(2), if can && resp.hovered() { sp::TOGGLE_ON } else { sp::CHIP });
            let c = if can { sp::TEXT } else { sp::ICON_DISABLED };
            icons::paint(&p, icon, pos2(b.min.x + 17.0, b.min.y + 14.0), 0.8, c);
            text(&p, b.min.x + 32.0, b.min.y + 18.5, label, regular(12.5), c, b.width() - 34.0);
            if can && resp.clicked() {
                self.sp_history_play(0, shuffled);
            }
        }

        // Columns: cover, Title, Artist, Played, the clock.
        let cov_x = left;
        let gut = cov_x + PAGE_COVER + 20.0;
        let c_title = cov_x + PAGE_COVER + 40.0;
        let c_artist = cov_x + PAGE_COVER + 250.0;
        let c_when = right - 140.0;
        let col_time = right - 34.0;
        let hy = top + TOOLBAR;
        p.rect_filled(Rect::from_min_max(pos2(cov_x, hy + 27.0), pos2(right, hy + 28.0)), CornerRadius::ZERO, sp::LINE);
        for (x, label) in [(c_title, "Title"), (c_artist, "Artist"), (c_when, "Played")] {
            text(&p, x, hy + 18.0, label, regular(11.5), sp::TEXT_TERTIARY, 100.0);
        }
        icons::paint(&p, Icon::Clock, pos2(col_time + 4.0, hy + 14.0), 0.75, sp::TEXT_TERTIARY);

        let list = Rect::from_min_max(pos2(rect.min.x, hy + HEADER), rect.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        child.set_clip_rect(list);
        let layout = self.sp.history.layout.clone();
        let height = self.sp.history.height;
        let focus = self.sp.focus;
        let mut picked: Option<(usize, bool)> = None;
        egui::ScrollArea::vertical().id_salt("sp_history_page").auto_shrink([false, false]).show_viewport(&mut child, |ui, vp| {
            ui.set_min_height(height);
            let o = ui.max_rect().min;
            let dx = o.x - rect.min.x;
            let p = ui.painter().clone();
            let visible = |y0: f32, y1: f32| y1 >= vp.min.y && y0 <= vp.max.y;
            for item in &layout {
                match item {
                    Item::Heading { y, label } if visible(*y, y + PAGE_HEADING) => {
                        text(&p, dx + cov_x, o.y + y + 26.0, label, regular(11.0), sp::TEXT_TERTIARY, right - cov_x);
                    }
                    Item::Line { y } if visible(*y, *y + 1.0) => {
                        p.rect_filled(Rect::from_min_max(pos2(dx + cov_x, o.y + y), pos2(dx + right, o.y + y + 1.0)), CornerRadius::ZERO, sp::LINE);
                    }
                    Item::Footer { y } if visible(*y, y + 40.0) => {
                        text(&p, dx + c_title, o.y + y + 30.0, "From your other devices, Spotify keeps only the last 50 songs.", regular(12.0), sp::TEXT_TERTIARY, right - c_title);
                    }
                    Item::Run { first, n, y } => {
                        let inner = (*n as f32 * PAGE_ROW).max(PAGE_COVER);
                        if !visible(*y, y + inner + PAGE_PAD * 2.0) {
                            continue;
                        }
                        let t0 = self.sp.history.rows[*first].track.clone();
                        self.cover_in(ui, t0.cover(128), Rect::from_min_size(pos2(dx + cov_x, o.y + y + PAGE_PAD), vec2(PAGE_COVER, PAGE_COVER)), 0);
                        let mut ty = y + PAGE_PAD + (inner - *n as f32 * PAGE_ROW) / 2.0;
                        for j in 0..*n {
                            let i = first + j;
                            let played = self.sp.history.rows[i].clone();
                            let t = &played.track;
                            let row = Rect::from_min_max(pos2(dx + gut - 12.0, o.y + ty + 2.0), pos2(dx + right, o.y + ty + PAGE_ROW - 2.0));
                            let resp = ui.interact(row, Id::new(("sp_history_row", i)), Sense::click());
                            let sel = self.sp.history.selected.as_deref() == Some(t.uri.as_str());
                            if sel {
                                p.rect_filled(row, CornerRadius::same(2), if focus == Focus::Page { sp::ACCENT_SELECTION } else { sp::SELECTION_INACTIVE });
                            }
                            let st = sel && focus == Focus::Page;
                            let base = o.y + ty + 20.5;
                            text(&p, dx + c_title, base, &t.name, regular(13.5), if st { sp::SELECTION_TEXT } else { sp::TEXT }, c_artist - c_title - 16.0);
                            if j == 0 || sel {
                                text(&p, dx + c_artist, base, &t.artists_str(), regular(12.5), if st { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_SECONDARY }, c_when - c_artist - 60.0);
                            }
                            if played.at.is_some() {
                                text(&p, dx + c_when, base, &played.when, regular(12.5), if st { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_TERTIARY }, 100.0);
                            }
                            text_end(&p, dx + col_time + 22.0, base, &clock(t.duration_ms), regular(12.5), if st { sp::SELECTION_TEXT_SECONDARY } else { sp::TEXT_SECONDARY });
                            if t.id.as_ref().is_some_and(|id| self.liked_set.contains(id)) {
                                icons::paint(&p, Icon::Heart, pos2(dx + col_time - 34.0, o.y + ty + PAGE_ROW / 2.0), 0.75, if st { sp::SELECTION_ICON } else { sp::ICON_DIM });
                            }
                            if resp.double_clicked() {
                                picked = Some((i, true));
                            } else if resp.clicked() {
                                picked = Some((i, false));
                            }
                            ty += PAGE_ROW;
                        }
                    }
                    _ => {}
                }
            }
            if layout.len() <= 1 {
                text(&p, dx + c_title, o.y + 40.0, "Nothing played yet.", regular(13.0), sp::TEXT_TERTIARY, 300.0);
            }
        });
        if let Some((i, double)) = picked {
            self.sp.focus = Focus::Page;
            self.sp.history.selected = Some(self.sp.history.rows[i].track.uri.clone());
            if double {
                self.sp_history_play(i, false);
            }
        }
    }

    /// Plays the shown history as a list of songs, from row `from`.
    fn sp_history_play(&mut self, from: usize, shuffle: bool) {
        let uris: Vec<String> = self.sp.history.rows.iter().map(|r| r.track.uri.clone()).filter(|u| u.starts_with("spotify:")).collect();
        if uris.is_empty() {
            return;
        }
        self.play(PlayTarget::Tracks { uris, index: Some(from as u32), shuffle, context: None });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tab shows whole rows only: a row that would be cut off is left out, and a day's heading
    /// needs room for a row under it.
    #[test]
    fn whole_rows_only() {
        // 400 points: heading 28 + 5 rows (200) + gap 6 = 234; heading 28 → 262; 3 rows → 382; a
        // fourth would end at 422.
        assert_eq!(fit_rows(&[5, 4, 3], 0.0, 400.0), vec![5, 3, 0]);
        // Exactly fits: the last row ends on the edge.
        assert_eq!(fit_rows(&[2], 0.0, 28.0 + 80.0), vec![2]);
        assert_eq!(fit_rows(&[2], 0.0, 28.0 + 79.0), vec![1]);
        // No room for a heading and a row: the day isn't started.
        assert_eq!(fit_rows(&[3, 3], 0.0, 28.0 + 120.0 + 6.0 + 60.0), vec![3, 0]);
        assert_eq!(fit_rows(&[], 0.0, 500.0), Vec::<usize>::new());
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

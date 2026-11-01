//! The docked queue (right of the page, from the title bar down to the control bar). Tabs:
//! History (`history.rs`), Queue and Lyrics (`lyrics.rs`). Since 18b the dock is never hidden:
//! the chevron at the tab bar's right end collapses it to a 44-point rail with the three tabs'
//! icons, and a click on one opens it again on that tab (37, 38). Which tab and whether it's
//! collapsed are kept with the settings. On the Queue tab, "Playing from"
//! with a count of the songs the tab holds; the list; a footer with move buttons, CLEAR, SAVE and
//! a filter (locked mockups 01 and 13).
//!
//! The Queue tab is the playing song plus what's coming. With songs you queued it has three
//! parts under small headings: Now playing; Next in queue (what you added: Play next puts a song
//! at its front, Add to queue at its end); Next from, the rest of the album or playlist (13).
//! With nothing queued it's one list (01). Neighboring songs from one album share one cover and
//! one album line, then bare titles; under a "Next from" heading that already names the album,
//! the cover sits beside the first title. Yellow is the playing song; blue is the selection when
//! the dock has focus, gray when it doesn't.
//!
//! The move buttons act on the selected song in Next in queue. CLEAR removes Next in queue and
//! leaves the album or playlist alone. SAVE makes a new playlist from Now playing onward (the
//! songs the tab holds), through Nanofy's create-playlist and add-tracks requests.

use egui::{pos2, vec2, CornerRadius, Id, Rect, Sense, Ui};

use super::super::theme::sp;
use super::super::{App, Page, SideTab};
use super::icons::{self, Icon};
use super::{base, FS_LABEL, FS_ROW, FS_SMALL, clock, hand, regular, semibold, text, text_end, Focus, COLLAPSE_W, DOCK_EDGE};
use crate::api::Req;
use crate::model::Track;

/// How many more times the queue is asked for while a Play next song isn't in it yet.
const PLAY_NEXT_TRIES: u8 = 4;

// The dock's parts at TopPlayer's proportions (its panel.py × 0.4, 18e): the tab bar 27 with
// 10-point labels, the strip under it 20, single-line rows 20 (a 16 cover, the artist after the
// title), two-line rows 32 (a 24 cover), the footer 29.
pub(super) const TAB_H: f32 = 27.0;
pub(super) const STRIP_H: f32 = 20.0;
pub(super) const ROW_H: f32 = 20.0;
pub(super) const TWO_LINE_H: f32 = 32.0;
pub(super) const FOOT_H: f32 = 29.0;
/// Titles start here, after the cover column.
pub(super) const TEXT_X: f32 = 40.0;
/// Room kept at the right for the time.
const TIME_ROOM: f32 = 50.0;

#[derive(Default)]
pub struct DockState {
    /// Selected row (an index into the tab's list) and the uri it had. When the list moves
    /// underneath (a move, a song ending) the selection follows the song.
    pub selected: Option<(usize, String)>,
    pub filter: String,
    /// A song sent with Play next: it goes in at the end, like Add to queue, and moves to the
    /// front of Next in queue once Spotify's queue lists it (`play_next_landed`). The count is
    /// how many more times the queue is asked for while it isn't listed yet.
    pub play_next: Option<(Vec<String>, u8)>,
    /// SAVE: the new playlist's name and the songs it gets once Spotify has made it.
    pub save_pending: Option<(String, Vec<String>)>,
    /// Collapsed to the rail (the dock is never hidden).
    pub collapsed: bool,
}

/// The dock's tabs (23–25; 13 and earlier show the first two).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockTab {
    History,
    Queue,
    Lyrics,
}

impl DockTab {
    pub(in crate::app) const ALL: [DockTab; 3] = [DockTab::History, DockTab::Queue, DockTab::Lyrics];

    fn icon(self) -> Icon {
        match self {
            DockTab::History => Icon::Clock,
            DockTab::Queue => Icon::Queue,
            DockTab::Lyrics => Icon::Lyrics,
        }
    }

    /// How the settings keep it (`dock_tab`).
    pub(in crate::app) fn index(self) -> u8 {
        match self {
            DockTab::History => 0,
            DockTab::Queue => 1,
            DockTab::Lyrics => 2,
        }
    }

    fn label(self) -> &'static str {
        match self {
            DockTab::History => "History",
            DockTab::Queue => "Queue",
            DockTab::Lyrics => "Lyrics",
        }
    }
}

/// The Queue tab's songs in their three parts.
#[derive(Default)]
pub struct Sections {
    pub now: Option<Track>,
    /// Next in queue: the songs you added, in the order they'll play.
    pub queued: Vec<Track>,
    /// Next from: the rest of the album or playlist.
    pub rest: Vec<Track>,
}

/// One drawn line of the list.
enum Line {
    /// A section heading (Now playing, Next in queue, Next from …).
    Label(String),
    Gap(f32),
    /// A song on its own: cover, title, artist, time.
    Single(usize),
    /// The first line of a run from one album: cover, album, artist.
    Album(usize),
    /// A song inside a run: title and time.
    Song(usize),
    /// The first song of a run whose album the heading above names: the cover beside its title.
    SongCover(usize),
}

impl App {
    /// The Queue tab's songs: what's playing, then Spotify's queue split where the songs you
    /// queued (`queued_local`, in front) end and the album or playlist goes on.
    pub(in crate::app) fn queue_sections(&self) -> Sections {
        let Some(q) = self.queue.as_ref() else { return Sections::default() };
        let mut out = Sections { now: q.currently_playing.clone(), ..Default::default() };
        let mut pending: Vec<&str> = self.queued_local.iter().map(String::as_str).collect();
        // The Web API sometimes repeats the playing song as the first in the queue (it isn't
        // next): left out, unless you queued it again yourself.
        let now_uri = self.player.now.as_ref().map(|n| n.uri.as_str()).or(out.now.as_ref().map(|t| t.uri.as_str()));
        let skip = usize::from(q.queue.first().is_some_and(|t| Some(t.uri.as_str()) == now_uri && !pending.contains(&t.uri.as_str())));
        for t in q.queue.iter().skip(skip) {
            if out.rest.is_empty() {
                if let Some(i) = pending.iter().position(|u| *u == t.uri) {
                    pending.remove(i);
                    out.queued.push(t.clone());
                    continue;
                }
            }
            out.rest.push(t.clone());
        }
        out
    }

    /// Play next: the song goes to the front of Next in queue. Spotify takes it at the end (as
    /// Add to queue) and it's moved to the front once the queue lists it. Playing on another
    /// device, where the queue can't be reordered, it's added at the end.
    pub(in crate::app) fn queue_play_next(&mut self, uri: String) {
        self.queue_play_next_all(vec![uri]);
    }

    /// Play next for several songs (the song menu on a selection, 18d): they go to the front of
    /// Next in queue in their order, each added as with Add to queue and moved once listed.
    pub(in crate::app) fn queue_play_next_all(&mut self, uris: Vec<String>) {
        if !self.logged_in() || uris.is_empty() {
            return;
        }
        if self.player.remote.is_none() {
            self.queued_local.retain(|u| !uris.contains(u));
            for (k, u) in uris.iter().enumerate() {
                self.queued_local.insert(k, u.clone());
            }
            self.sp.dock.play_next = Some((uris.clone(), PLAY_NEXT_TRIES));
        }
        for u in uris {
            self.api.send(Req::AddToQueue(u));
        }
    }

    /// Spotify's queue arrived: a song sent with Play next that's now in it moves to the front of
    /// Next in queue (shown in place at once, confirmed by Spotify with the next refresh).
    pub(in crate::app) fn play_next_landed(&mut self) {
        let Some((uris, tries)) = self.sp.dock.play_next.clone() else { return };
        let s = self.queue_sections();
        if !uris.iter().all(|u| s.queued.iter().any(|t| t.uri == *u)) {
            // Not all listed yet (Spotify takes a moment to pass them on): ask again, a few times.
            self.sp.dock.play_next = (tries > 0).then_some((uris, tries - 1));
            if tries > 0 {
                self.api.send(Req::Queue);
            }
            return;
        }
        self.sp.dock.play_next = None;
        // In their order, in front of the first queued song that isn't one of them.
        let Some(first) = s.queued.iter().map(|t| t.uri.clone()).find(|u| !uris.contains(u)) else { return };
        let already = s.queued.iter().take(uris.len()).map(|t| &t.uri).eq(uris.iter());
        if !already {
            for u in uris {
                self.queue_move(u, Some(first.clone()), None);
            }
        }
    }

    /// Spotify took a song added to the queue: with a Play next waiting, its queue is asked for
    /// now, whether or not the dock is open (the move to the front can't wait for the panel).
    pub(in crate::app) fn play_next_added(&mut self) {
        if self.sp.dock.play_next.is_some() {
            self.api.send(Req::Queue);
        }
    }

    /// SAVE: a new private playlist with the songs the Queue tab holds, Now playing onward.
    pub(in crate::app) fn queue_save(&mut self) {
        let s = self.queue_sections();
        let uris: Vec<String> = s.now.iter().chain(&s.queued).chain(&s.rest).map(|t| t.uri.clone()).filter(|u| u.starts_with("spotify:track:")).collect();
        if uris.is_empty() || self.sp.dock.save_pending.is_some() {
            return;
        }
        let Some(user_id) = self.my_id().map(str::to_string) else {
            self.status_err("Sign in to save the queue");
            return;
        };
        let name = match self.now_context() {
            Some((source, _)) => format!("Queue from {source}"),
            None => "Queue".to_string(),
        };
        self.sp.dock.save_pending = Some((name.clone(), uris));
        self.api.send(Req::CreatePlaylist { user_id, name, description: String::new(), public: false, collaborative: false });
        self.status("Saving the queue as a playlist…");
    }

    /// A playlist was made: if it's SAVE's, its songs go in (the playlist page opens on it).
    pub(in crate::app) fn queue_save_created(&mut self, id: &str, name: &str) {
        if self.sp.dock.save_pending.as_ref().is_some_and(|(n, _)| n == name) {
            if let Some((_, uris)) = self.sp.dock.save_pending.take() {
                self.api.send(Req::AddToPlaylist { id: id.to_string(), uris });
            }
        }
    }

    /// The Queue tab by part, for the control channel's `state`: names in order, the selected row.
    pub(in crate::app) fn queue_control_state(&self) -> serde_json::Value {
        let q = self.queue_sections();
        let names = |v: &[Track]| v.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
        serde_json::json!({
            "now": q.now.as_ref().map(|t| t.name.clone()),
            "queued": names(&q.queued),
            "rest": names(&q.rest),
            "selected": self.sp.dock.selected.as_ref().map(|(i, _)| *i),
            "play_next": self.sp.dock.play_next.as_ref().map(|(u, _)| u.clone()),
            "saving": self.sp.dock.save_pending.as_ref().map(|(name, _)| name.clone()),
        })
    }

    /// The tab the dock shows. Nanofy's state carries it: the side panel is the queue or the
    /// lyrics (`side`), and the queue panel shows what's next or what played (`queue_recent`).
    pub(in crate::app) fn sp_dock_tab(&self) -> DockTab {
        match (self.side, self.queue_recent) {
            (Some(SideTab::Lyrics), _) => DockTab::Lyrics,
            (_, true) => DockTab::History,
            _ => DockTab::Queue,
        }
    }

    /// Opens the dock on `tab` (expanding it from the rail).
    pub(in crate::app) fn sp_dock_show(&mut self, tab: DockTab) {
        self.sp.dock.selected = None;
        let was_collapsed = std::mem::take(&mut self.sp.dock.collapsed);
        let side = if tab == DockTab::Lyrics { SideTab::Lyrics } else { SideTab::Queue };
        if tab != DockTab::Lyrics {
            self.queue_recent = tab == DockTab::History;
        }
        if self.side != Some(side) || was_collapsed {
            self.side = Some(side);
            match side {
                // What's next may have moved on while the Queue tab wasn't showing.
                SideTab::Queue => self.queue_at = std::time::Instant::now() - std::time::Duration::from_secs(60),
                SideTab::Lyrics => self.ensure_lyrics(),
            }
        }
    }

    /// The tab's shortcut (L for Lyrics, Nanofy's queue shortcut): opens the dock on it, or, when
    /// it's already showing, collapses the dock to its rail. Never hides it.
    pub(in crate::app) fn sp_dock_toggle(&mut self, tab: DockTab) {
        if !self.sp.dock.collapsed && self.sp_dock_tab() == tab {
            self.sp_dock_collapse();
        } else {
            self.sp_dock_show(tab);
        }
    }

    /// Collapses the dock to its rail; the tab it was on is kept.
    pub(in crate::app) fn sp_dock_collapse(&mut self) {
        self.sp.dock.collapsed = true;
        if self.sp.focus == Focus::Dock {
            self.sp.focus = Focus::Page;
        }
    }

    /// Whether the dock is open on Nanofy's side panel `tab` (and not collapsed): the queue and
    /// lyrics are only kept fresh while they show.
    pub(in crate::app) fn dock_shows(&self, tab: SideTab) -> bool {
        self.side == Some(tab) && !self.sp.dock.collapsed
    }

    /// The collapsed dock (37): the three tabs' icons stacked at the top of a rail.
    pub(in crate::app) fn sp_dock_rail(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        let p = ui.painter().clone();
        p.rect_filled(Rect::from_min_size(full.min, vec2(DOCK_EDGE, full.height())), CornerRadius::ZERO, sp::DIVIDER);
        let x0 = full.min.x + DOCK_EDGE;
        let w = full.max.x - x0;
        for (i, tab) in DockTab::ALL.into_iter().enumerate() {
            let cell = Rect::from_min_size(pos2(x0, full.min.y + TAB_H * i as f32), vec2(w, TAB_H));
            let resp = ui.interact(cell, Id::new(("sp_dock_rail", i)), Sense::click());
            hand(&resp);
            if resp.hovered() {
                p.rect_filled(cell, CornerRadius::ZERO, sp::SURFACE_CELL);
            }
            icons::paint(&p, tab.icon(), cell.center(), 0.6, if resp.hovered() { sp::DOCK_TAB_ON } else { sp::DOCK_TAB_OFF });
            if resp.clicked() {
                self.sp_dock_show(tab);
                ui.ctx().request_repaint();
            }
        }
    }

    pub(in crate::app) fn sp_dock(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        let p = ui.painter().clone();
        p.rect_filled(Rect::from_min_size(full.min, vec2(DOCK_EDGE, full.height())), CornerRadius::ZERO, sp::DIVIDER);
        let r = Rect::from_min_max(pos2(full.min.x + DOCK_EDGE, full.min.y), full.max);
        let w = r.width();

        // Tabs: History, Queue, Lyrics, sharing the width less the collapse cell at the right end.
        let tabs = Rect::from_min_size(r.min, vec2(w, TAB_H));
        p.rect_filled(tabs, CornerRadius::ZERO, sp::SURFACE_BAR);
        let current = self.sp_dock_tab();
        let tab_w = (w - COLLAPSE_W) / 3.0;
        for (i, tab) in DockTab::ALL.into_iter().enumerate() {
            let cell = Rect::from_min_size(pos2(r.min.x + tab_w * i as f32, r.min.y), vec2(tab_w, TAB_H));
            let on = tab == current;
            if on {
                p.rect_filled(Rect::from_min_max(pos2(cell.min.x, cell.min.y + 2.0), cell.max), CornerRadius::ZERO, sp::SURFACE_DOCK);
            }
            let resp = ui.interact(cell, Id::new(("sp_dock_tab", i)), Sense::click());
            hand(&resp);
            let label = tab.label();
            let tw = super::text_width(&p, label, regular(FS_SMALL));
            text(&p, cell.center().x - tw / 2.0, base(cell.min.y, TAB_H, FS_SMALL), label, regular(FS_SMALL), if on { sp::DOCK_TAB_ON } else { sp::DOCK_TAB_OFF }, tab_w);
            if resp.clicked() && !on {
                self.sp_dock_show(tab);
            }
        }
        // Collapse to the rail (38): a chevron pointing at the window's edge.
        let cell = Rect::from_min_max(pos2(r.max.x - COLLAPSE_W, r.min.y), pos2(r.max.x, r.min.y + TAB_H));
        let resp = ui.interact(cell, Id::new("sp_dock_collapse"), Sense::click());
        hand(&resp);
        if resp.hovered() {
            p.rect_filled(cell, CornerRadius::ZERO, sp::SURFACE_CELL);
        }
        icons::paint(&p, Icon::ChevronRight, cell.center(), 0.9, if resp.hovered() { sp::DOCK_TAB_ON } else { sp::DOCK_TAB_OFF });
        if resp.clicked() {
            self.sp_dock_collapse();
            ui.ctx().request_repaint();
            return;
        }
        let below = Rect::from_min_max(pos2(r.min.x, tabs.max.y), r.max);
        match current {
            DockTab::History => return self.sp_history_tab(ui, below),
            DockTab::Lyrics => return self.sp_lyrics_tab(ui, below),
            DockTab::Queue => {}
        }

        // The list: what's playing and what's next. `queued` is where Next in queue sits in `rows`.
        let context = self.now_context();
        let (rows, queued, rest_at): (Vec<Track>, std::ops::Range<usize>, usize) = {
            let s = self.queue_sections();
            let n_now = usize::from(s.now.is_some());
            let q = n_now..n_now + s.queued.len();
            let rest_at = q.end;
            (s.now.into_iter().chain(s.queued).chain(s.rest).collect(), q, rest_at)
        };
        // A selection follows its song when the list moves underneath it.
        if let Some((i, u)) = self.sp.dock.selected.clone() {
            if rows.get(i).is_none_or(|t| t.uri != u) {
                self.sp.dock.selected = rows.iter().position(|t| t.uri == u).map(|j| (j, u));
            }
        }
        let filter = self.sp.dock.filter.trim().to_lowercase();
        let shown: Vec<usize> = (0..rows.len())
            .filter(|&i| {
                let t = &rows[i];
                filter.is_empty() || [t.name.as_str(), &t.artists_str(), t.album_name()].iter().any(|s| s.to_lowercase().contains(&filter))
            })
            .collect();

        let bar = Rect::from_min_size(pos2(r.min.x, tabs.max.y), vec2(w, STRIP_H));
        p.rect_filled(bar, CornerRadius::ZERO, sp::DOCK_SOURCE_BAR);
        let source = context.as_ref().map(|(name, _)| format!("Playing from {name}")).unwrap_or_else(|| "Up next".into());
        let count = format!("{} song{}", rows.len(), if rows.len() == 1 { "" } else { "s" });
        let cw = super::text_width(&p, &count, regular(FS_SMALL));
        let by = base(bar.min.y, STRIP_H, FS_SMALL);
        text(&p, bar.min.x + 10.0, by, &source, regular(FS_SMALL), sp::TEXT_SECONDARY, w - cw - 30.0);
        text_end(&p, bar.max.x - 10.0, by, &count, regular(FS_SMALL), sp::TEXT_TERTIARY);

        let footer = Rect::from_min_max(pos2(r.min.x, r.max.y - FOOT_H), r.max);
        let list = Rect::from_min_max(pos2(r.min.x, bar.max.y + 3.0), pos2(r.max.x, footer.min.y));
        let lines = if queued.is_empty() {
            group(&rows, &shown)
        } else {
            let album_context = match &context {
                Some((_, Some(Page::Album(id)))) => Some(id.clone()),
                _ => None,
            };
            let source = context.as_ref().map(|(name, _)| name.as_str());
            sections(&rows, &shown, queued.clone(), rest_at, source, album_context.as_deref())
        };
        let now_uri = self.player.now.as_ref().map(|n| n.uri.clone());
        let focus = self.sp.focus;
        let mut clicked: Option<(usize, super::RowClick)> = None;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        child.set_clip_rect(list);
        egui::ScrollArea::vertical().id_salt("sp_dock_list").auto_shrink([false, false]).show(&mut child, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for line in &lines {
                let i = match line {
                    Line::Gap(h) => {
                        ui.add_space(*h);
                        continue;
                    }
                    Line::Label(label) => {
                        let (rect, _) = ui.allocate_exact_size(vec2(w, 17.0), Sense::hover());
                        text(ui.painter(), rect.min.x + 10.0, rect.min.y + 12.0, label, regular(FS_LABEL), sp::TEXT_TERTIARY, w - 20.0);
                        continue;
                    }
                    Line::Single(i) | Line::Album(i) | Line::Song(i) | Line::SongCover(i) => *i,
                };
                let h = match line {
                    Line::Album(_) => TWO_LINE_H,
                    _ => ROW_H,
                };
                let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                let p = ui.painter().clone();
                let t = &rows[i];
                let playing = now_uri.as_deref() == Some(t.uri.as_str()) && i == 0;
                let selected = (self.sp.dock.selected.as_ref().is_some_and(|(s, u)| *s == i && *u == t.uri) || self.sp.picks.has("queue", i)) && !matches!(line, Line::Album(_));
                if selected {
                    let band = if focus == Focus::Dock { sp::ACCENT_SELECTION } else { sp::SELECTION_INACTIVE };
                    p.rect_filled(rect.shrink2(vec2(3.0, 0.0)), CornerRadius::same(2), band);
                }
                // An album's line in the queue isn't a song: no hover, no click.
                if !matches!(line, Line::Album(_)) {
                    self.song_row_hover(ui, &p, rect, rect.shrink2(vec2(3.0, 0.0)), selected, true);
                }
                let sel_text = selected && focus == Focus::Dock;
                let title_c = if playing { sp::accent_playing() } else if sel_text { sp::SELECTION_TEXT } else { sp::DOCK_TEXT };
                let sub_c = if sel_text { sp::SELECTION_TEXT_SECONDARY } else { sp::DOCK_SUB };
                let time_c = if playing { sp::accent_playing() } else if sel_text { sp::DOCK_TIME_SELECTED } else { sp::DOCK_TIME };
                let x = rect.min.x;
                let by = base(rect.min.y, ROW_H, FS_ROW);
                match line {
                    Line::Single(_) => {
                        // One line: a 16 cover, the title, the artist after it in the gray, the time.
                        self.cover_in(ui, t.cover(64), Rect::from_min_size(pos2(x + 12.0, rect.min.y + 2.0), vec2(16.0, 16.0)), 0);
                        let title = text(&p, x + TEXT_X, by, &t.name, regular(FS_ROW), title_c, w - TEXT_X - TIME_ROOM);
                        let ax = title.max.x + 8.0;
                        if ax < x + w - TIME_ROOM - 20.0 {
                            text(&p, ax, by, &t.artists_str(), regular(FS_ROW), sub_c, x + w - TIME_ROOM - ax);
                        }
                        text_end(&p, rect.max.x - 10.0, by, &clock(t.duration_ms), regular(FS_ROW), time_c);
                    }
                    Line::Album(_) => {
                        self.cover_in(ui, t.cover(64), Rect::from_min_size(pos2(x + 8.0, rect.min.y + 4.0), vec2(24.0, 24.0)), 0);
                        text(&p, x + TEXT_X, rect.min.y + 13.5, t.album_name(), semibold(FS_ROW), sp::DOCK_ALBUM, w - TEXT_X - 14.0);
                        let artist = t.album.as_ref().map(|a| a.artists_str()).unwrap_or_else(|| t.artists_str());
                        text(&p, x + TEXT_X, rect.min.y + 26.5, &artist, regular(FS_ROW), sp::DOCK_SUB, w - TEXT_X - 14.0);
                    }
                    _ => {
                        if matches!(line, Line::SongCover(_)) {
                            // The album's 24 cover beside its first title, running into the next row.
                            self.cover_in(ui, t.cover(64), Rect::from_min_size(pos2(x + 8.0, rect.min.y + 2.0), vec2(24.0, 24.0)), 0);
                        } else if playing {
                            icons::paint(&p, Icon::Speaker, pos2(x + 20.0, rect.center().y), 0.55, sp::accent_playing());
                        }
                        text(&p, x + TEXT_X, by, &t.name, regular(FS_ROW), title_c, w - TEXT_X - TIME_ROOM);
                        text_end(&p, rect.max.x - 10.0, by, &clock(t.duration_ms), regular(FS_ROW), time_c);
                    }
                }
                if !matches!(line, Line::Album(_)) {
                    if let Some(click) = self.song_click(&resp) {
                        clicked = Some((i, click));
                    }
                }
            }
            if rows.is_empty() {
                ui.add_space(16.0);
                let (rect, _) = ui.allocate_exact_size(vec2(w, 14.0), Sense::hover());
                text(ui.painter(), rect.min.x + 10.0, rect.min.y + 10.0, "Nothing queued.", regular(FS_ROW), sp::TEXT_TERTIARY, w - 20.0);
            }
        });
        if let Some((i, click)) = clicked {
            use super::RowAct;
            self.sp.focus = Focus::Dock;
            let uri = rows[i].uri.clone();
            let all: Vec<String> = rows.iter().map(|t| t.uri.clone()).collect();
            let act = self.sp_row_click("queue", i, &uri, click, move |_| all);
            match act {
                RowAct::Keep => {}
                RowAct::Deselect => {
                    if self.sp.dock.selected.as_ref().is_some_and(|(s, _)| *s == i) {
                        self.sp.dock.selected = None;
                    }
                }
                _ => self.sp.dock.selected = Some((i, uri.clone())),
            }
            match act {
                RowAct::Play => self.play_from_queue(&uri, &rows, i),
                RowAct::Menu(at) => {
                    let play = super::MenuPlay::Queue { uri, rows: rows.clone(), i };
                    let ctx = ui.ctx().clone();
                    self.sp_open_track_menu(&ctx, at, "queue", rows[i].clone(), Some(play));
                }
                _ => {}
            }
        }

        let mine: Vec<String> = rows[queued.clone()].iter().map(|t| t.uri.clone()).collect();
        let at = self.sp.dock.selected.as_ref().filter(|(i, _)| queued.contains(i)).map(|(i, _)| i - queued.start);
        let can_save = !rows.is_empty();
        self.sp_dock_footer(ui, footer, &mine, at, can_save);
    }

    /// Move buttons (awake while a song you queued is selected), CLEAR, SAVE, and the filter.
    fn sp_dock_footer(&mut self, ui: &mut Ui, f: Rect, mine: &[String], at: Option<usize>, can_save: bool) {
        let p = ui.painter().clone();
        p.rect_filled(f, CornerRadius::ZERO, sp::SURFACE_BAR);
        let awake = at.is_some();
        // TopPlayer's footer: the move buttons 17 by 15 on a 21.2 pitch, CLEAR and SAVE 15 tall with
        // 8.8-point labels, the 76 by 20 filter at the right.
        let mut bx = f.min.x + 6.4;
        let by = f.min.y + 8.0;
        for n in 0..4 {
            let b = Rect::from_min_size(pos2(bx, by), vec2(17.0, 15.0));
            let resp = ui.interact(b, Id::new(("sp_dock_move", n)), if awake { Sense::click() } else { Sense::hover() });
            if awake {
                hand(&resp);
            }
            let fill = match (awake, resp.hovered()) {
                (true, true) => sp::DOCK_BUTTON_AWAKE_HOVER,
                (true, false) => sp::DOCK_BUTTON_AWAKE,
                _ => sp::DOCK_BUTTON,
            };
            p.rect_filled(b, CornerRadius::same(2), fill);
            let c = if awake { sp::DOCK_BUTTON_TEXT_AWAKE } else { sp::DOCK_BUTTON_TEXT };
            // TopPlayer's 18-unit triangles: the 12-wide glyphs at 0.6.
            let (m, k) = (b.center(), 0.6);
            let tri = |up: bool, dy: f32| {
                let pts = if up {
                    vec![pos2(m.x - 6.0 * k, m.y + (4.0 + dy) * k), pos2(m.x + 6.0 * k, m.y + (4.0 + dy) * k), pos2(m.x, m.y + (dy - 5.0) * k)]
                } else {
                    vec![pos2(m.x - 6.0 * k, m.y + (dy - 4.0) * k), pos2(m.x + 6.0 * k, m.y + (dy - 4.0) * k), pos2(m.x, m.y + (5.0 + dy) * k)]
                };
                p.add(egui::Shape::convex_polygon(pts, c, egui::Stroke::NONE));
            };
            match n {
                0 => {
                    p.rect_filled(Rect::from_min_size(pos2(m.x - 6.0 * k, m.y - 7.0 * k), vec2(12.0 * k, 2.0 * k)), CornerRadius::ZERO, c);
                    tri(true, 2.0);
                }
                1 => tri(true, 0.0),
                2 => tri(false, 0.0),
                _ => {
                    tri(false, -2.0);
                    p.rect_filled(Rect::from_min_size(pos2(m.x - 6.0 * k, m.y + 5.0 * k), vec2(12.0 * k, 2.0 * k)), CornerRadius::ZERO, c);
                }
            }
            // At the top (or the bottom) already, its buttons do nothing.
            if let (true, Some(i)) = (resp.clicked(), at) {
                let u = mine[i].clone();
                match n {
                    0 if i > 0 => self.queue_move(u, mine.first().cloned(), None),
                    1 if i > 0 => self.queue_move(u, mine.get(i - 1).cloned(), None),
                    2 if i + 1 < mine.len() => self.queue_move(u, None, mine.get(i + 1).cloned()),
                    3 if i + 1 < mine.len() => self.queue_move(u, None, mine.last().cloned()),
                    _ => {}
                }
            }
            bx += 21.2;
        }
        bx += 8.0 - 4.2;

        // CLEAR and SAVE: flat gray buttons; they take a click only when they have something to do.
        let can_clear = !mine.is_empty();
        for (label, bw, can) in [("CLEAR", 32.0, can_clear), ("SAVE", 27.0, can_save)] {
            let b = Rect::from_min_size(pos2(bx, by), vec2(bw, 15.0));
            let resp = ui.interact(b, Id::new(("sp_dock_button", label)), if can { Sense::click() } else { Sense::hover() });
            if can {
                hand(&resp);
            }
            p.rect_filled(b, CornerRadius::same(2), if can && resp.hovered() { sp::TOGGLE_ON } else { sp::DOCK_BUTTON });
            let label_w = super::text_width(&p, label, regular(8.8));
            text(&p, b.center().x - label_w / 2.0, b.min.y + 10.9, label, regular(8.8), sp::DOCK_BUTTON_TEXT, bw);
            if can && resp.clicked() {
                match label {
                    "CLEAR" => {
                        self.queue_clear();
                        self.sp.dock.selected = None;
                    }
                    _ => self.queue_save(),
                }
            }
            bx += bw + 4.4;
        }

        // Filter: an empty field with its magnifier, as in the mockups (no hint text).
        let field = Rect::from_min_size(pos2(f.max.x - 6.4 - 76.0, f.min.y + 5.6), vec2(76.0, 20.0));
        p.rect_filled(field, CornerRadius::same(2), sp::DOCK_FIELD);
        let inner = Rect::from_min_max(pos2(field.min.x + 6.0, field.min.y + 1.0), pos2(field.max.x - 18.0, field.max.y - 1.0));
        let edit = egui::TextEdit::singleline(&mut self.sp.dock.filter)
            .id(Id::new("sp_dock_filter"))
            .frame(egui::Frame::NONE)
            .font(regular(FS_SMALL))
            .text_color(sp::TEXT)
            .vertical_align(egui::Align::Center)
            .desired_width(inner.width());
        ui.put(inner, edit);
        icons::paint(&p, Icon::Search, pos2(field.max.x - 10.0, field.center().y), 0.55, sp::DOCK_BUTTON_TEXT);
    }
}

/// Lines for the shown rows: neighboring songs from one album share an album line.
fn group(rows: &[Track], shown: &[usize]) -> Vec<Line> {
    let album = |i: usize| rows[i].album.as_ref().and_then(|a| a.id.clone());
    let mut out = Vec::new();
    let mut k = 0;
    while k < shown.len() {
        let a = album(shown[k]);
        let mut end = k + 1;
        while a.is_some() && end < shown.len() && album(shown[end]) == a {
            end += 1;
        }
        if end - k == 1 {
            out.push(Line::Single(shown[k]));
        } else {
            out.push(Line::Gap(3.0));
            out.push(Line::Album(shown[k]));
            out.extend(shown[k..end].iter().map(|&i| Line::Song(i)));
            out.push(Line::Gap(3.0));
        }
        k = end;
    }
    out
}

/// Lines for the Queue tab with songs you queued (13): Now playing, Next in queue (`queued`, a
/// row each), Next from (rows from `rest_at` on). Under a heading that names the album playing,
/// its run gets the cover beside the first title instead of an album line.
fn sections(rows: &[Track], shown: &[usize], queued: std::ops::Range<usize>, rest_at: usize, source: Option<&str>, album_context: Option<&str>) -> Vec<Line> {
    let mut out = Vec::new();
    let now: Vec<usize> = shown.iter().copied().filter(|&i| i < queued.start).collect();
    let mine: Vec<usize> = shown.iter().copied().filter(|i| queued.contains(i)).collect();
    let rest: Vec<usize> = shown.iter().copied().filter(|&i| i >= rest_at).collect();
    for (label, part) in [("NOW PLAYING", &now), ("NEXT IN QUEUE", &mine)] {
        if !part.is_empty() {
            out.push(Line::Label(label.into()));
            out.extend(part.iter().map(|&i| Line::Single(i)));
            out.push(Line::Gap(6.0));
        }
    }
    if !rest.is_empty() {
        out.push(Line::Label(source.map(|s| format!("NEXT FROM {}", s.to_uppercase())).unwrap_or_else(|| "NEXT UP".into())));
        let album = |i: usize| rows[i].album.as_ref().and_then(|a| a.id.as_deref());
        if album_context.is_some() && rest.iter().all(|&i| album(i) == album_context) {
            out.push(Line::SongCover(rest[0]));
            out.extend(rest[1..].iter().map(|&i| Line::Song(i)));
        } else {
            out.extend(group(rows, &rest));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::AlbumRef;

    fn song(name: &str, album: &str) -> Track {
        Track { uri: format!("spotify:track:{name}"), name: name.into(), album: Some(AlbumRef { id: Some(album.into()), ..Default::default() }), ..Default::default() }
    }

    fn kinds(lines: &[Line]) -> String {
        lines
            .iter()
            .map(|l| match l {
                Line::Label(s) => format!("[{s}]"),
                Line::Gap(_) => "_".into(),
                Line::Single(i) => format!("S{i}"),
                Line::Album(i) => format!("A{i}"),
                Line::Song(i) => format!("s{i}"),
                Line::SongCover(i) => format!("C{i}"),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// 13: Now playing, Next in queue a row each, then the album's run with its cover beside the
    /// first title (the heading names the album).
    #[test]
    fn three_parts_after_play_next() {
        let rows = vec![song("harbor", "hl"), song("fathom", "bn"), song("glass", "vr"), song("salt", "hl"), song("breakwater", "hl")];
        let shown: Vec<usize> = (0..rows.len()).collect();
        let lines = sections(&rows, &shown, 1..3, 3, Some("Harbor Lights"), Some("hl"));
        assert_eq!(kinds(&lines), "[NOW PLAYING] S0 _ [NEXT IN QUEUE] S1 S2 _ [NEXT FROM HARBOR LIGHTS] C3 s4");
    }

    /// From a playlist, Next from keeps album lines for runs (the heading names the playlist).
    #[test]
    fn playlist_runs_keep_album_lines() {
        let rows = vec![song("now", "x"), song("q", "y"), song("a1", "a"), song("a2", "a"), song("b1", "b")];
        let shown: Vec<usize> = (0..rows.len()).collect();
        let lines = sections(&rows, &shown, 1..2, 2, Some("Sunday Records"), None);
        assert_eq!(kinds(&lines), "[NOW PLAYING] S0 _ [NEXT IN QUEUE] S1 _ [NEXT FROM SUNDAY RECORDS] _ A2 s2 s3 _ S4");
    }

    /// A filter that leaves a part empty drops its heading too.
    #[test]
    fn filtered_parts_lose_their_heading() {
        let rows = vec![song("now", "x"), song("q", "y"), song("r", "z")];
        let lines = sections(&rows, &[2], 1..2, 2, None, None);
        assert_eq!(kinds(&lines), "[NEXT UP] S2");
    }
}

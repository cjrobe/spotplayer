//! The song menu (slice 18d, locked 11, 12 and 47) and the selection of several songs it acts on.
//!
//! Every song list (album bands, the release page, the artist page, playlists and Liked Songs,
//! search results, the queue and History tabs, Play history) opens the same menu on a right-click:
//! Play, Play next, Add to queue; Add to playlist ▸ (Find a playlist, New playlist…, then the
//! playlists you can edit, folders as submenus); Add to or Remove from Liked Songs; Go to artist,
//! Go to album; Copy song link. Ctrl-click adds a row to the selection or takes it out, Shift-click
//! selects the rows from the last one clicked; the menu then acts on all of them (Go to artist and
//! Go to album on the row it was opened on). Everything goes through Nanofy's own requests: the
//! queue (`AddToQueue`, Play next's move), `AddToPlaylist`, `CreatePlaylist`, likes, the clipboard.

use std::collections::BTreeMap;

use egui::{pos2, vec2, CornerRadius, Id, Pos2, Rect, Sense, Stroke};

use super::super::theme::sp;
use super::super::{Action, App, Page, PlayTarget};
use super::icons::{self, Icon};
use super::{regular, text, text_width, RowClick};
use crate::api::Req;
use crate::model::Track;

// Every popup menu (this one, the app menu, the sort menus) on TopPlayer's metrics (`popup.py`,
// design units × 0.4, 18e): 61-unit rows, 7-unit separators, 30-unit (12 point) text starting 67
// units in, its baseline 43 units down the row; as wide as its widest label plus 26.8 before it
// and 40 after.
pub(super) const ITEM: f32 = 24.4;
pub(super) const SEP: f32 = 2.8;
pub(super) const PAD: f32 = 3.0;
pub(super) const TEXT_X: f32 = 26.8;
pub(super) const BASE: f32 = 17.2;
pub(super) const FS: f32 = 12.0;
/// Add to playlist's Find a playlist strip (a 20-tall field).
const FIND_H: f32 = 30.0;
/// The submenu is at least this wide, so Find a playlist has room.
const SUB_MIN_W: f32 = 168.0;

/// A menu's width for these labels (TopPlayer's: the widest plus 26.8 before and 40 after).
pub(super) fn menu_width<'a>(p: &egui::Painter, labels: impl IntoIterator<Item = &'a str>) -> f32 {
    let widest = labels.into_iter().map(|l| text_width(p, l, regular(FS))).fold(0.0, f32::max);
    (TEXT_X + widest + 40.0).round()
}

/// One menu row: the hover band, an icon in the left column, the label, a chevron for a submenu.
pub(super) fn menu_row(p: &egui::Painter, row: Rect, label: &str, icon: Option<Icon>, sub: bool, on: bool) {
    if on {
        p.rect_filled(row, CornerRadius::same(2), sp::MENU_HOVER);
    }
    let ink = if on { sp::SELECTION_TEXT } else { sp::TEXT };
    if let Some(icon) = icon {
        icons::paint(p, icon, pos2(row.min.x + 11.0, row.center().y), 0.55, if on { sp::SELECTION_TEXT } else { sp::MENU_ICON });
    }
    let x = row.min.x - PAD + TEXT_X;
    text(p, x, row.min.y + BASE, label, regular(FS), ink, row.max.x - x - 14.0);
    if sub {
        icons::paint(p, Icon::ChevronRight, pos2(row.max.x - 9.0, row.center().y), 0.85, if on { sp::SELECTION_TEXT } else { sp::TEXT_SECONDARY });
    }
}

/// A sort menu's row (Albums', the Artists index's): no icon, the current choice (and the hovered
/// row) in the text color, the others in the secondary gray.
pub(super) fn choice_row(p: &egui::Painter, row: Rect, label: &str, current: bool, on: bool) {
    if on {
        p.rect_filled(row, CornerRadius::same(2), sp::MENU_HOVER);
    }
    let x = row.min.x - PAD + TEXT_X;
    text(p, x, row.min.y + BASE, label, regular(FS), if current || on { sp::TEXT } else { sp::TEXT_SECONDARY }, row.max.x - x - 8.0);
}

/// A separator line, from the text column to near the menu's right edge.
fn menu_sep(p: &egui::Painter, menu: Rect, yy: f32) {
    p.rect_filled(Rect::from_min_size(pos2(menu.min.x + TEXT_X - 2.0, yy + 1.0), vec2(menu.width() - TEXT_X - 6.0, 1.0)), CornerRadius::ZERO, sp::MENU_LINE);
}

/// Several songs selected in one list. `list` names the list (a band, a playlist, the queue…) and
/// `rows` holds the selected rows by their place in it, with their songs' uris. A plain click
/// leaves just that row; `anchor` is where a Shift-click selects from.
#[derive(Default, Clone, Debug)]
pub struct Picks {
    pub list: String,
    pub rows: BTreeMap<usize, String>,
    pub anchor: Option<usize>,
}

impl Picks {
    pub fn has(&self, list: &str, pos: usize) -> bool {
        self.list == list && self.rows.contains_key(&pos)
    }

    /// Just this row (a plain click, a play).
    pub fn only(&mut self, list: &str, pos: usize, uri: &str) {
        self.list = list.to_string();
        self.rows.clear();
        self.rows.insert(pos, uri.to_string());
        self.anchor = Some(pos);
    }

    /// Ctrl-click: the row joins the selection or leaves it. Returns whether it's selected now.
    pub fn toggle(&mut self, list: &str, pos: usize, uri: &str) -> bool {
        if self.list != list {
            self.list = list.to_string();
            self.rows.clear();
        }
        self.anchor = Some(pos);
        if self.rows.remove(&pos).is_some() {
            false
        } else {
            self.rows.insert(pos, uri.to_string());
            true
        }
    }

    /// Shift-click: the rows from the anchor to `pos` (just `pos` with no anchor in this list);
    /// `all` is the list's songs in order. The anchor stays, so another Shift-click redraws it.
    pub fn range(&mut self, list: &str, pos: usize, all: &[String]) {
        let anchor = if self.list == list { self.anchor.unwrap_or(pos) } else { pos };
        self.list = list.to_string();
        self.rows.clear();
        for p in anchor.min(pos)..=anchor.max(pos) {
            if let Some(u) = all.get(p) {
                self.rows.insert(p, u.clone());
            }
        }
        self.anchor = Some(anchor);
    }

    /// The selected songs of `list`, in its order.
    pub fn uris(&self, list: &str) -> Vec<String> {
        if self.list == list {
            self.rows.values().cloned().collect()
        } else {
            Vec::new()
        }
    }
}

/// What a click on a song row means for the view that drew it, once the selection has taken it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RowAct {
    /// Make it the view's selected row.
    Select,
    /// The same, and play from it.
    Play,
    /// It left the selection (Ctrl-click on a selected row).
    Deselect,
    /// The selection changed around it (Shift-click); the view's own row stays.
    Keep,
    /// Open the menu here (right-click): the view selects the row unless it's already selected.
    Menu(Pos2),
}

/// What the menu's Play does for one song: the view's own play from that row, or (from the
/// queue) a jump within what's queued.
#[derive(Clone)]
pub enum MenuPlay {
    Target(PlayTarget),
    Queue { uri: String, rows: Vec<Track>, i: usize },
}

pub struct TrackMenu {
    pub at: Pos2,
    /// The songs it acts on, in their list's order.
    pub uris: Vec<String>,
    /// The row it was opened on (Go to artist, Go to album).
    pub track: Track,
    /// Play for a single song; several play as a list of songs.
    pub play: Option<MenuPlay>,
    /// Add to playlist's submenu, a folder open in it, and its Find a playlist text.
    pub sub: bool,
    pub folder: Option<String>,
    pub find: String,
    /// The frame it opened in: that frame's click doesn't close it.
    pub born: u64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Item {
    Play,
    PlayNext,
    Queue,
    AddTo,
    Like,
    Artist,
    Album,
    Link,
}

/// `t` with its album named, for Go to album (an album's own track list leaves it out).
pub(super) fn with_album(t: &Track, album_id: &str) -> Track {
    let mut t = t.clone();
    if t.album.as_ref().is_none_or(|a| a.id.is_none()) {
        t.album = Some(crate::model::AlbumRef { id: Some(album_id.to_string()), ..Default::default() });
    }
    t
}

/// The id in a song's uri ("spotify:track:ID").
fn track_id(uri: &str) -> Option<&str> {
    uri.strip_prefix("spotify:track:")
}

impl App {
    /// A click on song row `pos` of `list` (`uri` its song), applied to the selection. `all`
    /// gives the list's songs in order, asked for only on a Shift-click.
    pub(super) fn sp_row_click(&mut self, list: &str, pos: usize, uri: &str, click: RowClick, all: impl FnOnce(&App) -> Vec<String>) -> RowAct {
        match click {
            RowClick::Select => {
                self.sp.picks.only(list, pos, uri);
                RowAct::Select
            }
            RowClick::Play => {
                self.sp.picks.only(list, pos, uri);
                RowAct::Play
            }
            RowClick::Toggle => {
                if self.sp.picks.toggle(list, pos, uri) {
                    RowAct::Select
                } else {
                    RowAct::Deselect
                }
            }
            RowClick::Range => {
                let all = all(self);
                self.sp.picks.range(list, pos, &all);
                RowAct::Keep
            }
            RowClick::Menu(at) => {
                if !self.sp.picks.has(list, pos) {
                    self.sp.picks.only(list, pos, uri);
                }
                RowAct::Menu(at)
            }
        }
    }

    /// Opens the menu at `at` on the selection of `list` (the row it was opened on is `track`).
    pub(super) fn sp_open_track_menu(&mut self, ctx: &egui::Context, at: Pos2, list: &str, track: Track, play: Option<MenuPlay>) {
        let mut uris = self.sp.picks.uris(list);
        if uris.is_empty() {
            uris.push(track.uri.clone());
        }
        let play = if uris.len() == 1 { play } else { None };
        self.sp.track_menu = Some(TrackMenu { at, uris, track, play, sub: false, folder: None, find: String::new(), born: ctx.cumulative_pass_nr() });
    }

    /// Whether every song the menu acts on is liked (then it offers to remove them).
    fn sp_menu_all_liked(&self, uris: &[String]) -> bool {
        uris.iter().filter_map(|u| track_id(u)).all(|id| self.liked_set.contains(id))
    }

    /// The playlists you can add to: your own and collaborative ones.
    pub(super) fn sp_editable_playlists(&self) -> Vec<(String, String)> {
        self.playlists.iter().filter(|p| self.is_mine(p) || p.collaborative == Some(true)).map(|p| (p.id.clone(), p.name.clone())).collect()
    }

    /// The menu's labels as it shows them now, for the control channel.
    pub(in crate::app) fn sp_menu_state(&self) -> serde_json::Value {
        let Some(m) = &self.sp.track_menu else { return serde_json::Value::Null };
        let items: Vec<&str> = self.sp_menu_items(m).iter().flatten().map(|(_, l, _)| *l).collect();
        let (folders, loose) = self.sp_menu_playlists(&m.find);
        serde_json::json!({
            "songs": m.uris.len(),
            "items": items,
            "sub": m.sub,
            "folder": m.folder,
            "folders": folders.iter().map(|(_, n, _)| n.clone()).collect::<Vec<_>>(),
            "playlists": loose.iter().map(|(_, n)| n.clone()).collect::<Vec<_>>(),
        })
    }

    fn sp_menu_items(&self, m: &TrackMenu) -> Vec<Option<(Item, &'static str, Option<Icon>)>> {
        let liked = self.sp_menu_all_liked(&m.uris);
        vec![
            Some((Item::Play, "Play", Some(Icon::Play))),
            Some((Item::PlayNext, "Play next", Some(Icon::Queue))),
            Some((Item::Queue, "Add to queue", None)),
            None,
            Some((Item::AddTo, "Add to playlist", Some(Icon::Playlist))),
            Some((Item::Like, if liked { "Remove from Liked Songs" } else { "Add to Liked Songs" }, Some(Icon::Heart))),
            None,
            Some((Item::Artist, "Go to artist", Some(Icon::Person))),
            Some((Item::Album, "Go to album", Some(Icon::Disc))),
            None,
            Some((Item::Link, if m.uris.len() > 1 { "Copy song links" } else { "Copy song link" }, None)),
        ]
    }

    /// Add to playlist's entries for `find`: the folders with a playlist you can edit (id, name,
    /// their playlists), then the playlists in no folder. With text in Find a playlist, only the
    /// playlists whose names have it, all in one list.
    fn sp_menu_playlists(&self, find: &str) -> (Vec<(String, String, Vec<(String, String)>)>, Vec<(String, String)>) {
        let editable = self.sp_editable_playlists();
        let q = find.trim().to_lowercase();
        if !q.is_empty() {
            return (Vec::new(), editable.into_iter().filter(|(_, n)| n.to_lowercase().contains(&q)).collect());
        }
        let mut in_folder = std::collections::HashSet::new();
        let mut folders = Vec::new();
        for f in &self.folders {
            let inside: Vec<(String, String)> = f.playlists.iter().filter_map(|id| editable.iter().find(|(e, _)| e == id).cloned()).collect();
            in_folder.extend(f.playlists.iter().cloned());
            if !inside.is_empty() {
                folders.push((f.id.clone(), f.name.clone(), inside));
            }
        }
        let loose = editable.into_iter().filter(|(id, _)| !in_folder.contains(id)).collect();
        (folders, loose)
    }

    /// Draws the open menu and does what's chosen. Esc or a click outside closes it.
    pub(super) fn sp_track_menu(&mut self, ctx: &egui::Context) {
        let Some(mut m) = self.sp.track_menu.take() else { return };
        // Read before Find a playlist's field, which takes Esc for itself when it has the keyboard.
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let screen = ctx.content_rect();
        let items = self.sp_menu_items(&m);
        let measure = ctx.layer_painter(egui::LayerId::background());
        let w = menu_width(&measure, items.iter().flatten().map(|(_, l, _)| *l));
        let h = PAD * 2.0 + items.iter().map(|i| if i.is_some() { ITEM } else { SEP }).sum::<f32>();
        // Below and right of the pointer, moved in to stay on screen.
        let x = (m.at.x + 2.0).min(screen.max.x - w - 4.0);
        let y = if m.at.y + 2.0 + h > screen.max.y - 4.0 { (m.at.y - h).max(screen.min.y + 4.0) } else { m.at.y + 2.0 };
        let rect = Rect::from_min_size(pos2(x, y), vec2(w, h));
        let mut chosen: Option<Item> = None;
        let mut sub_row: Option<Rect> = None;
        let mut popups = vec![rect];
        egui::Area::new(Id::new("sp_track_menu")).order(egui::Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
            let _ = ui.allocate_exact_size(rect.size(), Sense::hover());
            let p = ui.painter();
            popup(p, rect);
            let mut yy = rect.min.y + PAD;
            for it in &items {
                let Some((item, label, icon)) = *it else {
                    menu_sep(p, rect, yy);
                    yy += SEP;
                    continue;
                };
                let row = Rect::from_min_size(pos2(rect.min.x + PAD, yy), vec2(w - 2.0 * PAD, ITEM));
                let resp = ui.interact(row, Id::new(("sp_track_menu_item", label)), Sense::click());
                if item == Item::AddTo {
                    sub_row = Some(row);
                    if resp.hovered() || resp.clicked() {
                        m.sub = true;
                    }
                } else if resp.hovered() {
                    m.sub = false;
                    m.folder = None;
                }
                let on = resp.hovered() || (item == Item::AddTo && m.sub);
                menu_row(p, row, label, icon, item == Item::AddTo, on);
                if resp.clicked() && item != Item::AddTo {
                    chosen = Some(item);
                }
                yy += ITEM;
            }
        });

        // Add to playlist: Find a playlist, New playlist…, then folders and playlists.
        let mut add_to: Option<(String, String)> = None;
        let mut new_playlist = false;
        if let (true, Some(row)) = (m.sub, sub_row) {
            let (folders, loose) = self.sp_menu_playlists(&m.find);
            let n = 1 + folders.len() + loose.len();
            let sub_w = menu_width(&measure, std::iter::once("New playlist…").chain(folders.iter().map(|f| f.1.as_str())).chain(loose.iter().map(|l| l.1.as_str()))).max(SUB_MIN_W);
            let sh = FIND_H + PAD * 2.0 + ITEM * n as f32 + SEP;
            let sx = if rect.max.x - PAD + sub_w < screen.max.x { rect.max.x - PAD } else { rect.min.x - sub_w + PAD };
            let sy = (row.min.y - PAD).min(screen.max.y - sh - 4.0).max(screen.min.y + 4.0);
            let srect = Rect::from_min_size(pos2(sx, sy), vec2(sub_w, sh));
            popups.push(srect);
            let mut folder_row: Option<(Rect, Vec<(String, String)>)> = None;
            egui::Area::new(Id::new("sp_track_menu_sub")).order(egui::Order::Foreground).fixed_pos(srect.min).show(ctx, |ui| {
                let _ = ui.allocate_exact_size(srect.size(), Sense::hover());
                let p = ui.painter().clone();
                popup(&p, srect);
                let field = Rect::from_min_size(pos2(srect.min.x + 6.0, srect.min.y + 5.0), vec2(sub_w - 12.0, 20.0));
                p.rect_filled(field, CornerRadius::same(2), sp::MENU_FIELD);
                icons::paint(&p, Icon::Search, pos2(field.max.x - 11.0, field.center().y), 0.55, sp::ICON_DIM);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field.shrink2(vec2(7.0, 3.0))));
                let edit = child.add(
                    egui::TextEdit::singleline(&mut m.find)
                        .id(Id::new("sp_track_menu_find"))
                        .frame(egui::Frame::NONE)
                        .hint_text(egui::RichText::new("Find a playlist").font(regular(10.0)).color(sp::TEXT_TERTIARY))
                        .font(regular(10.0))
                        .text_color(sp::TEXT)
                        .desired_width(field.width() - 28.0),
                );
                if edit.changed() {
                    m.folder = None;
                }
                let yy = std::cell::Cell::new(srect.min.y + FIND_H + PAD);
                let entry = |ui: &mut egui::Ui, key: &str, label: &str, icon: Icon, folder: bool, open: bool| -> (egui::Response, Rect) {
                    let row = Rect::from_min_size(pos2(srect.min.x + PAD, yy.get()), vec2(sub_w - 2.0 * PAD, ITEM));
                    let resp = ui.interact(row, Id::new(("sp_track_menu_pl", key)), Sense::click());
                    let on = resp.hovered() || open;
                    menu_row(&p, row, label, Some(icon), folder, on);
                    yy.set(yy.get() + ITEM);
                    (resp, row)
                };
                let (r, _) = entry(ui, "\u{0}new", "New playlist…", Icon::Plus, false, false);
                if r.hovered() {
                    m.folder = None;
                }
                if r.clicked() {
                    new_playlist = true;
                }
                menu_sep(&p, srect, yy.get());
                yy.set(yy.get() + SEP);
                for (fid, name, inside) in &folders {
                    let open = m.folder.as_deref() == Some(fid.as_str());
                    let (r, row) = entry(ui, fid, name, Icon::Folder, true, open);
                    if r.hovered() || r.clicked() {
                        m.folder = Some(fid.clone());
                    }
                    if m.folder.as_deref() == Some(fid.as_str()) {
                        folder_row = Some((row, inside.clone()));
                    }
                }
                for (id, name) in &loose {
                    let (r, _) = entry(ui, id, name, Icon::Playlist, false, false);
                    if r.hovered() {
                        m.folder = None;
                    }
                    if r.clicked() {
                        add_to = Some((id.clone(), name.clone()));
                    }
                }
            });
            // A folder's playlists, beside it.
            if let Some((row, inside)) = folder_row {
                let fh = PAD * 2.0 + ITEM * inside.len() as f32;
                let folder_w = menu_width(&measure, inside.iter().map(|i| i.1.as_str()));
                let fx = if srect.max.x - PAD + folder_w < screen.max.x { srect.max.x - PAD } else { srect.min.x - folder_w + PAD };
                let fy = (row.min.y - PAD).min(screen.max.y - fh - 4.0);
                let frect = Rect::from_min_size(pos2(fx, fy), vec2(folder_w, fh));
                popups.push(frect);
                egui::Area::new(Id::new("sp_track_menu_folder")).order(egui::Order::Foreground).fixed_pos(frect.min).show(ctx, |ui| {
                    let _ = ui.allocate_exact_size(frect.size(), Sense::hover());
                    let p = ui.painter();
                    popup(p, frect);
                    for (k, (id, name)) in inside.iter().enumerate() {
                        let row = Rect::from_min_size(pos2(frect.min.x + PAD, frect.min.y + PAD + ITEM * k as f32), vec2(folder_w - 2.0 * PAD, ITEM));
                        let resp = ui.interact(row, Id::new(("sp_track_menu_folder_pl", id)), Sense::click());
                        menu_row(p, row, name, Some(Icon::Playlist), false, resp.hovered());
                        if resp.clicked() {
                            add_to = Some((id.clone(), name.clone()));
                        }
                    }
                });
            }
        }

        let done = chosen.is_some() || add_to.is_some() || new_playlist;
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let outside = ctx.input(|i| i.pointer.any_click()) && !pointer.is_some_and(|p| popups.iter().any(|r| r.contains(p)));
        let closing = done || esc || (outside && ctx.cumulative_pass_nr() != m.born);
        if let Some(item) = chosen {
            self.sp_menu_do(item, &m);
        }
        if let Some((id, name)) = add_to {
            self.api.send(Req::AddToPlaylist { id, uris: m.uris.clone() });
            let n = m.uris.len();
            self.status(if n == 1 { format!("Added to {name}") } else { format!("Added {n} songs to {name}") });
        }
        if new_playlist {
            self.sp_menu_new_playlist(&m);
        }
        if !closing {
            self.sp.track_menu = Some(m);
        }
    }

    fn sp_menu_do(&mut self, item: Item, m: &TrackMenu) {
        match item {
            Item::Play => match &m.play {
                Some(MenuPlay::Target(t)) => self.play(t.clone()),
                Some(MenuPlay::Queue { uri, rows, i }) => self.play_from_queue(uri, rows, *i),
                None => self.play(PlayTarget::Tracks { uris: m.uris.clone(), index: Some(0), shuffle: self.player.shuffle, context: None }),
            },
            Item::PlayNext => self.queue_play_next_all(m.uris.clone()),
            Item::Queue => {
                for u in &m.uris {
                    self.actions.push(Action::AddToQueue(u.clone()));
                }
            }
            Item::Like => {
                let on = !self.sp_menu_all_liked(&m.uris);
                for id in m.uris.iter().filter_map(|u| track_id(u)) {
                    if self.liked_set.contains(id) != on {
                        self.actions.push(Action::Like(id.to_string(), on));
                    }
                }
            }
            Item::Artist => {
                if let Some(id) = m.track.artists.iter().find_map(|a| a.id.clone()) {
                    self.go(Page::Artist(id));
                }
            }
            Item::Album => {
                if let Some(id) = m.track.album.as_ref().and_then(|a| a.id.clone()) {
                    self.go(Page::Album(id));
                }
            }
            Item::Link => {
                let links: Vec<String> = m.uris.iter().map(|u| super::super::widgets::uri_to_link(u)).collect();
                self.actions.push(Action::CopyText(links.join("\n"), if links.len() > 1 { "Links" } else { "Link" }));
            }
            Item::AddTo => {}
        }
    }

    /// New playlist…: a private playlist named after the (first) song, as Spotify names one, with
    /// the songs in it; its page opens, as after SAVE (the same path, `queue_save_created`).
    fn sp_menu_new_playlist(&mut self, m: &TrackMenu) {
        let Some(user_id) = self.my_id().map(str::to_string) else {
            self.status_err("Sign in to make a playlist");
            return;
        };
        if self.sp.dock.save_pending.is_some() {
            return;
        }
        let name = if m.uris.first() == Some(&m.track.uri) || m.uris.len() == 1 { m.track.name.clone() } else { "New playlist".to_string() };
        self.sp.dock.save_pending = Some((name.clone(), m.uris.clone()));
        self.api.send(Req::CreatePlaylist { user_id, name: name.clone(), description: String::new(), public: false, collaborative: false });
        self.status(format!("Making the playlist “{name}”…"));
    }
}

/// A popup's face, edge and shadow, as the other menus.
pub(super) fn popup(p: &egui::Painter, r: Rect) {
    for (n, c) in sp::POPUP_SHADOW.iter().enumerate() {
        let k = 4.0 - n as f32;
        p.rect_filled(r.translate(vec2(0.0, 2.0)).expand(k), CornerRadius::same(4), *c);
    }
    p.rect_filled(r, CornerRadius::same(3), sp::SURFACE_POPUP);
    p.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, sp::POPUP_EDGE), egui::StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_toggle_and_range() {
        let all: Vec<String> = (0..10).map(|i| format!("spotify:track:{i}")).collect();
        let mut p = Picks::default();
        p.only("a", 2, &all[2]);
        assert!(p.toggle("a", 5, &all[5]));
        assert_eq!(p.uris("a"), vec![all[2].clone(), all[5].clone()]);
        assert!(!p.toggle("a", 2, &all[2]));
        assert_eq!(p.uris("a"), vec![all[5].clone()]);
        // Shift-click from the last row clicked (2, Ctrl-clicked off, as Explorer does) to 8.
        p.range("a", 8, &all);
        assert_eq!(p.uris("a"), all[2..=8].to_vec());
        // And back to 0: the anchor stays at 2.
        p.range("a", 0, &all);
        assert_eq!(p.uris("a"), all[0..=2].to_vec());
        // Another list starts over; this one's rows aren't its.
        assert!(p.toggle("b", 1, &all[1]));
        assert!(!p.has("a", 4));
        assert!(p.has("b", 1));
        p.range("c", 4, &all);
        assert_eq!(p.uris("c"), vec![all[4].clone()]);
    }
}

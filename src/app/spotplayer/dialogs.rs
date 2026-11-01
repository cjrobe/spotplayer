//! SpotPlayer's dialogs and the sidebar's library menus (slice 18f, locked 48–53).
//!
//! The dialogs replace Nanofy's Spotify-styled ones (green pills, a green switch, bold capitals)
//! with TopPlayer's look (`potplayer-study/player/app/dialogs.py`) at SpotPlayer's sizes: the
//! popup's face and edge with square-ish corners, a plain 25-point title strip with a close ×,
//! fields like the pages' filter boxes, checkboxes that fill with the accent when they're on, and
//! the buttons right-aligned at the foot, the default one filled with the accent. They are New
//! playlist and Edit details (Nanofy's `PlaylistEditor`), New folder and Rename folder (its
//! `FolderDialog`), and a confirmation before a playlist leaves the library or a folder goes.
//! What they send is Nanofy's own requests (`CreatePlaylist`, `UpdatePlaylist`, `Folder*`,
//! `UnfollowPlaylist`); the miniplayer, which has no SpotPlayer frame, keeps Nanofy's dialogs.
//!
//! The sidebar's menus: PLAYLISTS + (New playlist…, New folder…), a right-click on a playlist (Move
//! to folder ▸, Edit details…, Copy link, Delete or Remove from library) and on a folder (Rename
//! folder…, Delete folder; the playlists in it stay in the library, outside any folder).

use egui::{pos2, vec2, CornerRadius, Id, Pos2, Rect, Response, Sense, Stroke, Ui};

use super::super::theme::sp;
use super::super::{pick_image_file, Action, FolderDialog};
use super::icons::{self, Icon};
use super::menu::{self, menu_row, menu_width, popup, ITEM, PAD, SEP};
use super::{base, hand, regular, text, text_width, FS_ROW, FS_SMALL};
use crate::api::Req;

/// The title strip (as TopPlayer's dialogs, at the title bar's old 25), the inset of the body,
/// fields and buttons 22 tall (the pages' filter boxes and toolbar buttons), the checkbox.
const TITLE_STRIP: f32 = 25.0;
const INSET: f32 = 14.0;
const CONTROL_H: f32 = 22.0;
const BUTTON_W: f32 = 64.0;
const CHECK: f32 = 12.0;
/// From the dialog's foot to its buttons' rule, and the buttons' top.
const FOOT: f32 = 37.0;
const PLAYLIST_W: f32 = 320.0;
const PLAYLIST_H: f32 = 300.0;
const FOLDER_W: f32 = 290.0;
const CONFIRM_W: f32 = 320.0;

/// A dialog that asks before something leaves the library.
#[derive(Clone, Debug)]
pub enum Confirm {
    /// A playlist: yours is deleted, someone else's is removed from your library (both unfollow).
    Playlist { id: String, name: String, mine: bool },
    Folder { id: String, name: String },
}

/// What the sidebar's open menu is for.
#[derive(Clone, Debug, PartialEq)]
pub enum SideMenuKind {
    /// PLAYLISTS +.
    New,
    Playlist(String),
    Folder(String),
}

#[derive(Clone, Debug)]
pub struct SideMenu {
    pub at: Pos2,
    pub kind: SideMenuKind,
    /// Move to folder's submenu is open.
    pub sub: bool,
    /// The frame it opened in: that frame's click doesn't close it.
    pub born: u64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Item {
    NewPlaylist,
    NewFolder,
    MoveTo,
    Edit,
    CopyLink,
    Delete,
    RenameFolder,
    DeleteFolder,
}

/// One of Move to folder's rows.
#[derive(Clone, PartialEq, Debug)]
enum MoveItem {
    Folder(String, String),
    NewFolder,
    Out,
}

/// Where a dialog of `w` × `h` sits: the middle of the window, on whole points.
fn place(ctx: &egui::Context, w: f32, h: f32) -> Rect {
    let c = ctx.content_rect().center();
    Rect::from_min_size(pos2((c.x - w / 2.0).round(), (c.y - h / 2.0).round()), vec2(w, h))
}

/// A dialog's face, its title strip and the close ×. Returns whether the × was clicked.
fn dialog_face(ui: &mut Ui, r: Rect, title: &str) -> bool {
    let p = ui.painter().clone();
    popup(&p, r);
    let strip = Rect::from_min_size(r.min + vec2(1.0, 1.0), vec2(r.width() - 2.0, TITLE_STRIP));
    p.rect_filled(strip, CornerRadius { nw: 2, ne: 2, sw: 0, se: 0 }, sp::DIALOG_TITLE);
    p.rect_filled(Rect::from_min_size(pos2(r.min.x + 1.0, strip.max.y), vec2(r.width() - 2.0, 1.0)), CornerRadius::ZERO, sp::DIALOG_LINE);
    text(&p, r.min.x + 11.0, base(strip.min.y, TITLE_STRIP, 10.8), title, regular(10.8), sp::TEXT, r.width() - 50.0);
    let c = pos2(r.max.x - 14.0, strip.center().y);
    let close = ui.interact(Rect::from_center_size(c, vec2(22.0, TITLE_STRIP)), Id::new(("sp_dialog_close", title)), Sense::click());
    hand(&close);
    icons::paint(&p, Icon::Close, c, 0.65, if close.hovered() { sp::TEXT } else { sp::TEXT_SECONDARY });
    close.clicked()
}

/// A field's label over it, in the secondary gray.
fn label(ui: &Ui, x: f32, baseline: f32, s: &str) {
    text(ui.painter(), x, baseline, s, regular(FS_SMALL), sp::TEXT_SECONDARY, 280.0);
}

/// A text field in the style of the pages' filter boxes: `FIELD` with a thin edge, 10-point text.
fn field(ui: &mut Ui, r: Rect, value: &mut String, hint: &str, id: &str, multiline: bool) -> Response {
    let p = ui.painter().clone();
    p.rect_filled(r, CornerRadius::same(2), sp::FIELD);
    let id = Id::new(id);
    let focused = ui.ctx().memory(|m| m.has_focus(id));
    p.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.0, if focused { sp::SEARCH_FIELD_FOCUS } else { sp::FIELD_EDGE }), egui::StrokeKind::Inside);
    let hint = egui::RichText::new(hint).font(regular(FS_SMALL)).color(sp::TEXT_TERTIARY);
    if multiline {
        let inner = r.shrink2(vec2(6.0, 3.0));
        let edit = egui::TextEdit::multiline(value).id(id).frame(egui::Frame::NONE).font(regular(FS_SMALL)).text_color(sp::TEXT).hint_text(hint).desired_width(inner.width()).desired_rows(3);
        ui.put(inner, edit)
    } else {
        let inner = Rect::from_min_max(pos2(r.min.x + 8.0, r.min.y + 1.0), pos2(r.max.x - 8.0, r.max.y - 1.0));
        let edit = egui::TextEdit::singleline(value).id(id).frame(egui::Frame::NONE).font(regular(FS_SMALL)).text_color(sp::TEXT).hint_text(hint).vertical_align(egui::Align::Center).desired_width(inner.width());
        ui.put(inner, edit)
    }
}

/// A button 22 tall: the default one filled with the accent (its label `ON_ACCENT`), the others
/// the toolbar buttons' gray.
fn button(ui: &mut Ui, r: Rect, label: &str, default: bool, enabled: bool) -> Response {
    let resp = ui.interact(r, Id::new(("sp_dialog_button", label)), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let (fill, ink) = match (default, enabled) {
        (true, true) => (if resp.hovered() { sp::accent(sp::Shade::Text) } else { sp::accent(sp::Shade::Fill) }, sp::ON_ACCENT),
        (true, false) => (sp::CHIP, sp::ICON_DISABLED),
        (false, _) => (if enabled && resp.hovered() { sp::TOGGLE_ON } else { sp::CHIP }, if enabled { sp::TEXT } else { sp::ICON_DISABLED }),
    };
    p.rect_filled(r, CornerRadius::same(2), fill);
    let w = text_width(p, label, regular(FS_SMALL));
    text(p, r.center().x - w / 2.0, base(r.min.y, r.height(), FS_SMALL), label, regular(FS_SMALL), ink, r.width());
    if enabled {
        hand(&resp);
    }
    resp
}

/// A checkbox with its label and a line of help under it; on, the box fills with the accent and
/// the tick is `ON_ACCENT` (TopPlayer's). Returns whether it was clicked.
fn checkbox(ui: &mut Ui, x: f32, cy: f32, on: bool, label: &str, help: &str, enabled: bool) -> bool {
    let w = 18.0 + text_width(ui.painter(), label, regular(FS_ROW)).max(text_width(ui.painter(), help, regular(FS_SMALL)));
    let hit = Rect::from_min_size(pos2(x - 2.0, cy - 8.0), vec2(w + 4.0, 28.0));
    let resp = ui.interact(hit, Id::new(("sp_dialog_check", label)), if enabled { Sense::click() } else { Sense::hover() });
    if enabled {
        hand(&resp);
    }
    let p = ui.painter();
    let b = Rect::from_min_size(pos2(x, cy - CHECK / 2.0), vec2(CHECK, CHECK));
    if on && enabled {
        p.rect_filled(b, CornerRadius::same(2), if resp.hovered() { sp::accent(sp::Shade::Text) } else { sp::accent(sp::Shade::Fill) });
        icons::paint(p, Icon::Tick, b.center(), 0.7, sp::ON_ACCENT);
    } else {
        p.rect_filled(b, CornerRadius::same(2), sp::CHECKBOX);
        let edge = if enabled && resp.hovered() { sp::TEXT_TERTIARY } else { sp::CHECKBOX_EDGE };
        p.rect_stroke(b, CornerRadius::same(2), Stroke::new(1.0, edge), egui::StrokeKind::Inside);
        if on {
            icons::paint(p, Icon::Tick, b.center(), 0.7, sp::TEXT_TERTIARY);
        }
    }
    text(p, x + 18.0, cy + 3.5, label, regular(FS_ROW), if enabled { sp::TEXT } else { sp::TEXT_TERTIARY }, 260.0);
    text(p, x + 18.0, cy + 16.0, help, regular(FS_SMALL), sp::TEXT_TERTIARY, 270.0);
    enabled && resp.clicked()
}

/// Covers the window under a dialog so the page, the sidebar and the controls don't take its
/// clicks (as a modal). Drawn before the dialog, which is then raised over it.
fn blocker(ctx: &egui::Context) {
    let screen = ctx.content_rect();
    egui::Area::new(Id::new("sp_dialog_block")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        let _ = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
    });
}

/// A dialog's area: on the Foreground layer, over the blocker.
fn dialog_area(ctx: &egui::Context, id: &str, r: Rect, add: impl FnOnce(&mut Ui)) {
    blocker(ctx);
    let id = Id::new(id);
    egui::Area::new(id).order(egui::Order::Foreground).fixed_pos(r.min).show(ctx, |ui| {
        let _ = ui.allocate_exact_size(r.size(), Sense::hover());
        add(ui);
    });
    ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, id));
}

impl super::super::App {
    /// The open dialog, if any (one at a time: New playlist, a folder's, then a confirmation).
    pub(in crate::app) fn sp_dialogs(&mut self, ctx: &egui::Context) {
        if self.editor.is_some() {
            self.sp_playlist_dialog(ctx);
        } else if self.folder_dialog.is_some() {
            self.sp_folder_dialog(ctx);
        } else if self.sp.confirm.is_some() {
            self.sp_confirm_dialog(ctx);
        }
    }

    /// New playlist (the sidebar's +, Ctrl+N) and Edit details (a playlist's menu): Nanofy's
    /// editor in SpotPlayer's look (48). Public and Collaborative exclude each other, as Spotify
    /// has it (a collaborative playlist is private).
    fn sp_playlist_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut ed) = self.editor.take() else { return };
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let new = ed.id.is_none();
        let title = if new { "New playlist" } else { "Edit details" };
        let r = place(ctx, PLAYLIST_W, PLAYLIST_H);
        let mut open = true;
        let mut submit = false;
        // The name takes the keyboard whenever neither field has it (opening, after Choose…).
        let first = !ctx.memory(|m| m.focused().is_some_and(|f| f == Id::new("sp_dialog_name") || f == Id::new("sp_dialog_description")));
        dialog_area(ctx, "sp_playlist_dialog", r, |ui| {
            if dialog_face(ui, r, title) {
                open = false;
            }
            let x = r.min.x + INSET;
            let fw = r.width() - 2.0 * INSET;
            let y = r.min.y;
            label(ui, x, y + 46.0, "Name");
            let name = field(ui, Rect::from_min_size(pos2(x, y + 52.0), vec2(fw, CONTROL_H)), &mut ed.name, "My playlist", "sp_dialog_name", false);
            if first && !ed.busy {
                name.request_focus();
            }
            if name.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }
            label(ui, x, y + 92.0, "Description");
            field(ui, Rect::from_min_size(pos2(x, y + 98.0), vec2(fw, 46.0)), &mut ed.description, "Optional", "sp_dialog_description", true);
            if checkbox(ui, x, y + 164.0, ed.public, "Public", "It shows on your profile and in search.", true) {
                ed.public = !ed.public;
                ed.public_known = true;
                if ed.public {
                    ed.collaborative = false;
                }
            }
            if checkbox(ui, x, y + 196.0, ed.collaborative, "Collaborative", "Others with the link can add and remove songs.", true) {
                ed.collaborative = !ed.collaborative;
                if ed.collaborative {
                    ed.public = false;
                    ed.public_known = true;
                }
            }
            // Image: Choose…, or a JPG or PNG dropped on the window (`handle_dropped_files`).
            let iy = y + 226.0;
            label(ui, x, base(iy, CONTROL_H, FS_SMALL), "Image");
            let bx = x + 46.0;
            let bw = (text_width(ui.painter(), "Choose…", regular(FS_SMALL)) + 20.0).round();
            if button(ui, Rect::from_min_size(pos2(bx, iy), vec2(bw, CONTROL_H)), "Choose…", false, true).clicked() {
                if let Some(path) = pick_image_file() {
                    ed.image_path = Some(path);
                }
            }
            let tx = bx + bw + 8.0;
            match &ed.image_path {
                Some(path) => {
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("image").to_string();
                    let t = text(ui.painter(), tx, base(iy, CONTROL_H, FS_SMALL), &name, regular(FS_SMALL), sp::TEXT, r.max.x - INSET - tx - 22.0);
                    let c = pos2(t.max.x + 10.0, iy + CONTROL_H / 2.0);
                    let x_resp = ui.interact(Rect::from_center_size(c, vec2(16.0, 16.0)), Id::new("sp_dialog_image_clear"), Sense::click());
                    hand(&x_resp);
                    icons::paint(ui.painter(), Icon::Close, c, 0.5, if x_resp.hovered() { sp::TEXT } else { sp::TEXT_SECONDARY });
                    if x_resp.clicked() {
                        ed.image_path = None;
                    }
                }
                None => {
                    text(ui.painter(), tx, base(iy, CONTROL_H, FS_SMALL), "or drop a JPG or PNG here", regular(FS_SMALL), sp::TEXT_TERTIARY, r.max.x - INSET - tx);
                }
            }
            let can = !ed.busy && !ed.name.trim().is_empty();
            match self.sp_dialog_foot(ui, r, if new { "Create" } else { "Save" }, can, ed.busy) {
                Some(true) => submit = true,
                Some(false) => open = false,
                None => {}
            }
        });
        if esc || !open {
            return;
        }
        if submit && !ed.busy && !ed.name.trim().is_empty() {
            ed.busy = true;
            let name = ed.name.trim().to_string();
            let description = ed.description.trim().to_string();
            match &ed.id {
                Some(id) => self.api.send(Req::UpdatePlaylist { id: id.clone(), name, description, public: ed.public_known.then_some(ed.public), collaborative: ed.collaborative }),
                None => {
                    let Some(user_id) = self.my_id().map(str::to_string) else {
                        self.status_err("Your profile hasn't loaded yet; try again in a moment");
                        ed.busy = false;
                        self.editor = Some(ed);
                        return;
                    };
                    self.api.send(Req::CreatePlaylist { user_id, name, description, public: ed.public, collaborative: ed.collaborative });
                }
            }
        }
        self.editor = Some(ed);
    }

    /// The rule and the buttons at a dialog's foot: the default (accent) button rightmost, Cancel
    /// beside it, "Saving…" at the left while a request is out. Returns `Some(true)` for the
    /// default, `Some(false)` for Cancel.
    fn sp_dialog_foot(&self, ui: &mut Ui, r: Rect, default: &str, can: bool, busy: bool) -> Option<bool> {
        let p = ui.painter().clone();
        let fy = r.max.y - FOOT;
        p.rect_filled(Rect::from_min_size(pos2(r.min.x + 1.0, fy), vec2(r.width() - 2.0, 1.0)), CornerRadius::ZERO, sp::DIALOG_LINE);
        let by = fy + 8.0;
        let ok = Rect::from_min_size(pos2(r.max.x - INSET - BUTTON_W, by), vec2(BUTTON_W, CONTROL_H));
        let cancel = Rect::from_min_size(pos2(ok.min.x - 6.0 - BUTTON_W, by), vec2(BUTTON_W, CONTROL_H));
        if busy {
            text(&p, r.min.x + INSET, base(by, CONTROL_H, FS_SMALL), "Saving…", regular(FS_SMALL), sp::TEXT_TERTIARY, 120.0);
        }
        if button(ui, ok, default, true, can).clicked() {
            return Some(true);
        }
        // Cancel stays available while a request is out (it ends on its own).
        if button(ui, cancel, "Cancel", false, true).clicked() {
            return Some(false);
        }
        None
    }

    /// New folder (the + menu; from a playlist's Move to folder, the playlist goes in it) and
    /// Rename folder (49).
    fn sp_folder_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.folder_dialog.take() else { return };
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let rename = d.id.is_some();
        let note = d.playlist.as_ref().and_then(|id| self.playlists.iter().find(|p| &p.id == id)).map(|p| format!("{} moves into the new folder.", p.name));
        let h = if note.is_some() { 148.0 } else { 130.0 };
        let r = place(ctx, FOLDER_W, h);
        let mut open = true;
        let mut submit = false;
        let first = !ctx.memory(|m| m.focused() == Some(Id::new("sp_dialog_folder_name")));
        dialog_area(ctx, "sp_folder_dialog", r, |ui| {
            if dialog_face(ui, r, if rename { "Rename folder" } else { "New folder" }) {
                open = false;
            }
            let x = r.min.x + INSET;
            label(ui, x, r.min.y + 46.0, "Name");
            let name = field(ui, Rect::from_min_size(pos2(x, r.min.y + 52.0), vec2(r.width() - 2.0 * INSET, CONTROL_H)), &mut d.name, "My folder", "sp_dialog_folder_name", false);
            if first && !d.busy {
                name.request_focus();
            }
            if name.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }
            if let Some(note) = &note {
                text(ui.painter(), x, r.min.y + 92.0, note, regular(FS_SMALL), sp::TEXT_TERTIARY, r.width() - 2.0 * INSET);
            }
            match self.sp_dialog_foot(ui, r, if rename { "Save" } else { "Create" }, !d.busy && !d.name.trim().is_empty(), d.busy) {
                Some(true) => submit = true,
                Some(false) => open = false,
                None => {}
            }
        });
        if esc || !open {
            return;
        }
        if submit && !d.busy && !d.name.trim().is_empty() {
            d.busy = true;
            let name = d.name.trim().to_string();
            match &d.id {
                Some(id) => self.api.send(Req::FolderRename { id: id.clone(), name }),
                None => self.api.send(Req::FolderCreate { name, playlists: d.playlist.iter().cloned().collect() }),
            }
        }
        self.folder_dialog = Some(d);
    }

    /// Before a playlist leaves the library or a folder goes (50).
    fn sp_confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(c) = self.sp.confirm.clone() else { return };
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let (title, line1, line2, default) = match &c {
            Confirm::Playlist { name, mine: true, .. } => ("Delete playlist", format!("Delete “{name}” from your library?"), "It leaves your library and your profile.", "Delete"),
            Confirm::Playlist { name, mine: false, .. } => ("Remove playlist", format!("Remove “{name}” from your library?"), "You can follow it again from its page.", "Remove"),
            Confirm::Folder { name, .. } => ("Delete folder", format!("Delete the folder “{name}”?"), "Its playlists stay in your library, outside any folder.", "Delete"),
        };
        let r = place(ctx, CONFIRM_W, 122.0);
        let mut answer = None;
        dialog_area(ctx, "sp_confirm_dialog", r, |ui| {
            if dialog_face(ui, r, title) {
                answer = Some(false);
            }
            let x = r.min.x + INSET;
            text(ui.painter(), x, r.min.y + 50.0, &line1, regular(FS_ROW), sp::TEXT, r.width() - 2.0 * INSET);
            text(ui.painter(), x, r.min.y + 66.0, line2, regular(FS_SMALL), sp::TEXT_TERTIARY, r.width() - 2.0 * INSET);
            if let Some(a) = self.sp_dialog_foot(ui, r, default, true, false) {
                answer = Some(a);
            }
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            answer = Some(true);
        }
        if esc {
            answer = Some(false);
        }
        match answer {
            Some(true) => {
                match &c {
                    Confirm::Playlist { id, .. } => self.actions.push(Action::FollowPlaylist(id.clone(), false)),
                    Confirm::Folder { id, .. } => self.api.send(Req::FolderDelete(id.clone())),
                }
                self.sp.confirm = None;
            }
            Some(false) => self.sp.confirm = None,
            None => {}
        }
    }

    // ------------------------------------------------------------------------- sidebar menus

    /// Opens a sidebar menu at `at`.
    pub(super) fn sp_open_side_menu(&mut self, ctx: &egui::Context, at: Pos2, kind: SideMenuKind) {
        self.request_once("rootlist", Req::Rootlist);
        self.sp.side_menu = Some(SideMenu { at, kind, sub: false, born: ctx.cumulative_pass_nr() });
    }

    fn sp_side_menu_items(&self, kind: &SideMenuKind) -> Vec<Option<(Item, &'static str, Option<Icon>)>> {
        match kind {
            SideMenuKind::New => vec![Some((Item::NewPlaylist, "New playlist…", Some(Icon::Playlist))), Some((Item::NewFolder, "New folder…", Some(Icon::Folder)))],
            SideMenuKind::Playlist(id) => {
                let mine = self.playlists.iter().find(|p| &p.id == id).is_some_and(|p| self.is_mine(p));
                let mut v = vec![Some((Item::MoveTo, "Move to folder", Some(Icon::Folder))), None];
                if mine {
                    v.push(Some((Item::Edit, "Edit details…", None)));
                }
                v.push(Some((Item::CopyLink, "Copy link", None)));
                v.push(None);
                v.push(Some((Item::Delete, if mine { "Delete" } else { "Remove from library" }, None)));
                v
            }
            SideMenuKind::Folder(_) => vec![Some((Item::RenameFolder, "Rename folder…", None)), Some((Item::DeleteFolder, "Delete folder", None))],
        }
    }

    /// Move to folder's rows for playlist `id`: the folders it isn't in, then New folder…, then
    /// Remove from folder when it's in one. `None` is a separator.
    fn sp_move_items(&self, id: &str) -> Vec<Option<(MoveItem, String, Option<Icon>)>> {
        let current = self.folders.iter().find(|f| f.playlists.iter().any(|p| p == id)).map(|f| f.id.clone());
        let mut v: Vec<Option<(MoveItem, String, Option<Icon>)>> =
            self.folders.iter().filter(|f| Some(&f.id) != current.as_ref()).map(|f| Some((MoveItem::Folder(f.id.clone(), f.name.clone()), f.name.clone(), Some(Icon::Folder)))).collect();
        if !v.is_empty() {
            v.push(None);
        }
        v.push(Some((MoveItem::NewFolder, "New folder…".to_string(), Some(Icon::Plus))));
        if current.is_some() {
            v.push(Some((MoveItem::Out, "Remove from folder".to_string(), None)));
        }
        v
    }

    /// The open sidebar menu, for the control channel.
    pub(in crate::app) fn sp_side_menu_state(&self) -> serde_json::Value {
        let Some(m) = &self.sp.side_menu else { return serde_json::Value::Null };
        let items: Vec<&str> = self.sp_side_menu_items(&m.kind).iter().flatten().map(|(_, l, _)| *l).collect();
        let sub: Vec<String> = match (&m.kind, m.sub) {
            (SideMenuKind::Playlist(id), true) => self.sp_move_items(id).into_iter().flatten().map(|(_, l, _)| l).collect(),
            _ => Vec::new(),
        };
        serde_json::json!({ "kind": format!("{:?}", m.kind), "items": items, "sub": sub })
    }

    /// Draws the open sidebar menu and does what's chosen. Esc or a click outside closes it.
    pub(super) fn sp_side_menu(&mut self, ctx: &egui::Context) {
        let Some(mut m) = self.sp.side_menu.take() else { return };
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let screen = ctx.content_rect();
        let items = self.sp_side_menu_items(&m.kind);
        let measure = ctx.layer_painter(egui::LayerId::background());
        let w = menu_width(&measure, items.iter().flatten().map(|(_, l, _)| *l));
        let h = PAD * 2.0 + items.iter().map(|i| if i.is_some() { ITEM } else { SEP }).sum::<f32>();
        let x = (m.at.x + 2.0).min(screen.max.x - w - 4.0);
        let y = if m.at.y + 2.0 + h > screen.max.y - 4.0 { (m.at.y - h).max(screen.min.y + 4.0) } else { m.at.y + 2.0 };
        let rect = Rect::from_min_size(pos2(x, y), vec2(w, h));
        let mut chosen: Option<Item> = None;
        let mut sub_row: Option<Rect> = None;
        let mut popups = vec![rect];
        egui::Area::new(Id::new("sp_side_menu")).order(egui::Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
            let _ = ui.allocate_exact_size(rect.size(), Sense::hover());
            let p = ui.painter();
            popup(p, rect);
            let mut yy = rect.min.y + PAD;
            for it in &items {
                let Some((item, label, icon)) = *it else {
                    p.rect_filled(Rect::from_min_size(pos2(rect.min.x + menu::TEXT_X - 2.0, yy + 1.0), vec2(rect.width() - menu::TEXT_X - 6.0, 1.0)), CornerRadius::ZERO, sp::MENU_LINE);
                    yy += SEP;
                    continue;
                };
                let row = Rect::from_min_size(pos2(rect.min.x + PAD, yy), vec2(w - 2.0 * PAD, ITEM));
                let resp = ui.interact(row, Id::new(("sp_side_menu_item", label)), Sense::click());
                if item == Item::MoveTo {
                    sub_row = Some(row);
                    if resp.hovered() || resp.clicked() {
                        m.sub = true;
                    }
                } else if resp.hovered() {
                    m.sub = false;
                }
                menu_row(p, row, label, icon, item == Item::MoveTo, resp.hovered() || (item == Item::MoveTo && m.sub));
                if resp.clicked() && item != Item::MoveTo {
                    chosen = Some(item);
                }
                yy += ITEM;
            }
        });
        // Move to folder's submenu.
        let mut moved: Option<MoveItem> = None;
        if let (true, Some(row), SideMenuKind::Playlist(pid)) = (m.sub, sub_row, &m.kind) {
            let sub = self.sp_move_items(pid);
            let sw = menu_width(&measure, sub.iter().flatten().map(|(_, l, _)| l.as_str()));
            let sh = PAD * 2.0 + sub.iter().map(|i| if i.is_some() { ITEM } else { SEP }).sum::<f32>();
            let sx = if rect.max.x - PAD + sw < screen.max.x { rect.max.x - PAD } else { rect.min.x - sw + PAD };
            let sy = (row.min.y - PAD).min(screen.max.y - sh - 4.0).max(screen.min.y + 4.0);
            let srect = Rect::from_min_size(pos2(sx, sy), vec2(sw, sh));
            popups.push(srect);
            egui::Area::new(Id::new("sp_side_menu_sub")).order(egui::Order::Foreground).fixed_pos(srect.min).show(ctx, |ui| {
                let _ = ui.allocate_exact_size(srect.size(), Sense::hover());
                let p = ui.painter();
                popup(p, srect);
                let mut yy = srect.min.y + PAD;
                for it in &sub {
                    let Some((mi, label, icon)) = it else {
                        p.rect_filled(Rect::from_min_size(pos2(srect.min.x + menu::TEXT_X - 2.0, yy + 1.0), vec2(srect.width() - menu::TEXT_X - 6.0, 1.0)), CornerRadius::ZERO, sp::MENU_LINE);
                        yy += SEP;
                        continue;
                    };
                    let row = Rect::from_min_size(pos2(srect.min.x + PAD, yy), vec2(sw - 2.0 * PAD, ITEM));
                    let resp = ui.interact(row, Id::new(("sp_side_menu_move", label.as_str())), Sense::click());
                    menu_row(p, row, label, *icon, false, resp.hovered());
                    if resp.clicked() {
                        moved = Some(mi.clone());
                    }
                    yy += ITEM;
                }
            });
        }

        let done = chosen.is_some() || moved.is_some();
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let outside = ctx.input(|i| i.pointer.any_click()) && !pointer.is_some_and(|p| popups.iter().any(|r| r.contains(p)));
        let closing = done || esc || (outside && ctx.cumulative_pass_nr() != m.born);
        if let Some(item) = chosen {
            self.sp_side_menu_do(item, &m.kind);
        }
        if let (Some(mi), SideMenuKind::Playlist(pid)) = (moved, &m.kind) {
            match mi {
                MoveItem::Folder(fid, name) => {
                    self.api.send(Req::FolderMove { playlist: pid.clone(), folder: Some(fid) });
                    self.status(format!("Moved to {name}"));
                }
                MoveItem::Out => {
                    self.api.send(Req::FolderMove { playlist: pid.clone(), folder: None });
                    self.status("Removed from the folder");
                }
                MoveItem::NewFolder => {
                    self.folder_dialog = Some(FolderDialog { id: None, name: String::new(), playlist: Some(pid.clone()), busy: false });
                }
            }
        }
        if !closing {
            self.sp.side_menu = Some(m);
        }
    }

    fn sp_side_menu_do(&mut self, item: Item, kind: &SideMenuKind) {
        let playlist = match kind {
            SideMenuKind::Playlist(id) => self.playlists.iter().find(|p| &p.id == id).cloned(),
            _ => None,
        };
        let folder = match kind {
            SideMenuKind::Folder(id) => self.folders.iter().find(|f| &f.id == id).cloned(),
            _ => None,
        };
        match item {
            Item::NewPlaylist => {
                if self.logged_in() {
                    self.actions.push(Action::OpenEditor(None));
                }
            }
            Item::NewFolder => {
                if self.logged_in() {
                    self.folder_dialog = Some(FolderDialog { id: None, name: String::new(), playlist: None, busy: false });
                }
            }
            Item::Edit => {
                if let Some(p) = playlist {
                    self.actions.push(Action::OpenEditor(Some(p)));
                }
            }
            Item::CopyLink => {
                if let Some(p) = playlist {
                    let uri = if p.uri.is_empty() { format!("spotify:playlist:{}", p.id) } else { p.uri.clone() };
                    self.actions.push(Action::CopyText(super::super::widgets::uri_to_link(&uri), tk!("Enlace")));
                }
            }
            Item::Delete => {
                if let Some(p) = playlist {
                    let mine = self.is_mine(&p);
                    self.sp.confirm = Some(Confirm::Playlist { id: p.id.clone(), name: p.name.clone(), mine });
                }
            }
            Item::RenameFolder => {
                if let Some(f) = folder {
                    self.folder_dialog = Some(FolderDialog { id: Some(f.id.clone()), name: f.name.clone(), playlist: None, busy: false });
                }
            }
            Item::DeleteFolder => {
                if let Some(f) = folder {
                    self.sp.confirm = Some(Confirm::Folder { id: f.id.clone(), name: f.name.clone() });
                }
            }
            Item::MoveTo => {}
        }
    }
}

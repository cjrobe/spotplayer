//! Notices (slice 17, locked mockups 34–36), drawn in the new frame. What they say and when they
//! come and go is still Nanofy's; only how they look and where they sit is SpotPlayer's.
//!
//! - Status notices (`App::status`: reconnecting, "Album saved", a quota note): one at a time at
//!   the bottom left of the page, above the seek row; they go away by themselves (`STATUS_FOR`).
//!   A reconnection updates its own line in place (`reconnect.rs`).
//! - The playback error (`App::playback_error`): the same place, with what happened, what's being
//!   done, Retry and Skip where they apply, and ×. While it shows, it has the spot.
//! - The update card (`App::update_banner`, Nanofy's `banner_view`), the "was updated" toast and
//!   the failed update: top right of the page.
//!
//! Everything is the popup gray, errors included: no red or amber; the warning icon is in the
//! text color. Download's status lines (cut, see SLICES.md) never show.

use std::time::{Duration, Instant};

use egui::{pos2, vec2, CornerRadius, Id, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui};

use super::super::panels::{banner_view, UpdAction};
use super::super::player_bar::PlaybackErrorKind;
use super::super::theme::sp;
use super::super::App;
use super::icons::{self, Icon};
use super::{base, hand, regular, semibold, text, text_end, text_width, FS_ROW, FS_SMALL};

/// Notices at 0.7 of before (18e): the gap to the page's edge, a line's pitch, the text inset.
const EDGE: f32 = 12.0;
const LINE: f32 = 12.0;
const INSET: f32 = 11.0;
use crate::i18n::t;

/// How long a status notice stays (Nanofy's 8 s). A reconnection keeps its own line up while it
/// lasts (it refreshes the time).
pub const STATUS_FOR: Duration = Duration::from_secs(8);

/// What a status notice still has to go: `None` once it's due to go.
pub fn status_left(at: Instant, now: Instant) -> Option<Duration> {
    STATUS_FOR.checked_sub(now.saturating_duration_since(at)).filter(|d| !d.is_zero())
}

/// Download's status lines (Download is cut): they never show, in either language.
const HIDDEN: [&str; 6] = [
    "Activa la caché de audio en Ajustes para descargar",
    "Ya estaban descargadas",
    "Descargando 1 canción…",
    "Descargando {} canciones…",
    "Descarga: {}",
    "Descarga completada",
];

/// Whether a status line is one of Download's.
pub fn hidden_status(text: &str) -> bool {
    HIDDEN.iter().any(|key| [*key, t(key)].iter().any(|k| matches_template(text, k)))
}

/// `text` is `template` with its `{}` filled in (or the same text, without one).
fn matches_template(text: &str, template: &str) -> bool {
    match template.split_once("{}") {
        Some((a, b)) => text.len() >= a.len() + b.len() && text.starts_with(a) && text.ends_with(b),
        None => text == template,
    }
}

/// Which notice has the bottom-left spot: the playback error over a status line.
#[derive(Debug, PartialEq, Eq)]
pub enum Spot {
    Error,
    Status,
    Nothing,
}

pub fn spot(error: bool, status: Option<&str>) -> Spot {
    if error {
        Spot::Error
    } else if status.is_some_and(|s| !hidden_status(s)) {
        Spot::Status
    } else {
        Spot::Nothing
    }
}

/// The song a Nanofy playback text names: it quotes it «like this».
fn quoted_name(text: &str) -> Option<&str> {
    let a = text.find('«')? + '«'.len_utf8();
    let b = a + text[a..].find('»')?;
    Some(&text[a..b]).filter(|s| !s.trim().is_empty())
}

/// The error's first line, from its kind and the song.
pub fn error_title(kind: PlaybackErrorKind, song: Option<&str>) -> String {
    use PlaybackErrorKind::*;
    let q = |s: &str| format!("“{s}”");
    match (kind, song) {
        (Retrying, Some(s)) => format!("{} didn't load", q(s)),
        (Retrying, None) => "The song didn't load".into(),
        (Failed, Some(s)) => format!("{} can't play", q(s)),
        (Failed, None) => "The song can't play".into(),
        (Skipped, Some(s)) => format!("{} was skipped", q(s)),
        (Skipped, None) => "A song was skipped".into(),
        (Cascade, _) => "Playback stopped".into(),
        (Stalled, Some(s)) => format!("{} stopped loading", q(s)),
        (Stalled, None) => "The song stopped loading".into(),
        (Stuck, Some(s)) => format!("{} isn't loading", q(s)),
        (Stuck, None) => "The song isn't loading".into(),
        (NoOutput, _) => "No audio output".into(),
        (NotPremium, _) => "Playing needs Spotify Premium".into(),
    }
}

/// Words greedily on lines of at most `w` points.
fn wrap(p: &Painter, s: &str, size: f32, w: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let trial = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if cur.is_empty() || text_width(p, &trial, regular(size)) <= w {
            cur = trial;
        } else {
            lines.push(std::mem::replace(&mut cur, word.to_string()));
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// The popup gray with its thin edge and soft shadow (as the search dropdown).
pub(super) fn popup_box(p: &Painter, rect: Rect) {
    let (x, y, w, h) = (rect.min.x, rect.min.y, rect.width(), rect.height());
    for (n, c) in sp::POPUP_SHADOW.iter().enumerate() {
        let n = n as f32;
        p.rect_filled(Rect::from_min_size(pos2(x - 2.0 + n, y + 2.0 + n), vec2(w + 4.0 - 2.0 * n, h + 2.0)), CornerRadius::same(4), *c);
    }
    p.rect_filled(rect, CornerRadius::same(3), sp::SURFACE_POPUP);
    p.rect_stroke(rect, CornerRadius::same(3), Stroke::new(1.0, sp::POPUP_EDGE), egui::StrokeKind::Inside);
}

/// Waiting, drawn still (a turning one would repaint the window while nothing else changes).
fn spinner(p: &Painter, c: Pos2, s: f32) {
    p.circle_stroke(c, 6.5 * s, Stroke::new(1.8 * s, sp::SPINNER_TRACK));
    let arc: Vec<Pos2> = (0..=8)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_2 * i as f32 / 8.0;
            pos2(c.x + 6.5 * s * a.cos(), c.y + 6.5 * s * a.sin())
        })
        .collect();
    p.add(Shape::line(arc, Stroke::new(1.8 * s, sp::TEXT_SECONDARY)));
}

/// A flat gray button (the mockups' `button`): label centered, 22 high. Returns its response.
fn button(ui: &mut Ui, p: &Painter, at: Pos2, label: &str, w: Option<f32>, salt: &str) -> (egui::Response, f32) {
    let w = w.unwrap_or_else(|| (text_width(p, label, regular(FS_SMALL)) + 20.0).round());
    let b = Rect::from_min_size(at, vec2(w, 22.0));
    let resp = ui.interact(b, Id::new(("sp_notice_button", salt, label)), Sense::click());
    hand(&resp);
    p.rect_filled(b, CornerRadius::same(2), if resp.hovered() { sp::TOGGLE_ON } else { sp::CHIP });
    let lw = text_width(p, label, regular(FS_SMALL));
    text(p, b.center().x - lw / 2.0, base(b.min.y, 22.0, FS_SMALL), label, regular(FS_SMALL), sp::TEXT, w);
    (resp, w)
}

/// × at the top right of a notice.
fn close(ui: &mut Ui, p: &Painter, c: Pos2, salt: &str) -> bool {
    let resp = ui.interact(Rect::from_center_size(c, vec2(16.0, 16.0)), Id::new(("sp_notice_close", salt)), Sense::click());
    hand(&resp);
    icons::paint(p, Icon::Close, c, 0.47, if resp.hovered() { sp::TEXT } else { sp::TEXT_SECONDARY });
    resp.clicked()
}

impl App {
    /// The notices over the page (`page` is its rect).
    pub(super) fn sp_notices(&mut self, ctx: &egui::Context, page: Rect) {
        let error = self.playback_error.is_some() && self.player.remote.is_none();
        let status = self.status.as_ref().map(|s| s.0.clone());
        match spot(error, status.as_deref()) {
            Spot::Error => self.sp_playback_error(ctx, page),
            Spot::Status => self.sp_status_notice(ctx, page),
            Spot::Nothing => {}
        }
        if self.update_banner && self.update.is_some() {
            self.sp_update_card(ctx, page);
        } else if self.update_failed_banner {
            self.sp_update_failed(ctx, page);
        } else if self.updated_toast.is_some() {
            self.sp_updated_toast(ctx, page);
        }
    }

    /// 34: one line, a still spinner while something is under way (its text ends in "…"), the
    /// warning icon for an error.
    fn sp_status_notice(&mut self, ctx: &egui::Context, page: Rect) {
        let Some((raw, _, err)) = self.status.clone() else { return };
        // Spanish texts that arrive from Spotify's errors are translated as they show (Nanofy).
        let msg = english_quotes(&crate::i18n::t_message(&raw));
        let waiting = !err && msg.trim_end().ends_with('…');
        let icon = waiting || err;
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("sp_status_notice")));
        let pad = if icon { 40.0 } else { 22.0 };
        let max = page.width() - 2.0 * EDGE - pad;
        let tw = text_width(&p, &msg, regular(FS_ROW)).min(max);
        let (w, h) = (tw + pad, 27.0);
        let r = Rect::from_min_size(pos2(page.min.x + EDGE, page.max.y - EDGE - h), vec2(w, h));
        popup_box(&p, r);
        let tx = if icon { r.min.x + 27.0 } else { r.min.x + INSET };
        if waiting {
            spinner(&p, pos2(r.min.x + 14.0, r.center().y), 0.6);
        } else if err {
            icons::paint(&p, Icon::Warning, pos2(r.min.x + 14.0, r.center().y), 0.56, sp::TEXT);
        }
        text(&p, tx, base(r.min.y, h, FS_ROW), &msg, regular(FS_ROW), sp::TEXT, max);
    }

    /// 35: what happened (the song by name), what's being done (Nanofy's line), Retry and Skip
    /// where Nanofy offers them, ×. It stays until it's resolved or closed.
    fn sp_playback_error(&mut self, ctx: &egui::Context, page: Rect) {
        let Some(err) = self.playback_error.clone() else { return };
        let now_name = self.player.now.as_ref().map(|n| n.name.clone());
        let song = quoted_name(&err.text).map(str::to_string).or(now_name);
        let title = error_title(err.kind, song.as_deref());
        let detail = english_quotes(&err.text);
        let actions = err.has_actions();
        let w = 410.0_f32.min(page.width() - 2.0 * EDGE);
        let mut action = None;
        egui::Area::new(Id::new("sp_playback_error")).order(egui::Order::Foreground).fixed_pos(pos2(page.min.x + EDGE, page.min.y)).show(ctx, |ui| {
            let p = ui.painter().clone();
            let text_w = w - 29.0 - if actions { 24.0 + 40.0 + 6.0 + 46.0 + 8.0 } else { 28.0 };
            let lines = wrap(&p, &detail, FS_SMALL, text_w);
            let h = 46.0 + LINE * lines.len().saturating_sub(1) as f32;
            let r = Rect::from_min_size(pos2(page.min.x + EDGE, page.max.y - EDGE - h), vec2(w, h));
            ui.allocate_rect(r, Sense::hover());
            popup_box(&p, r);
            icons::paint(&p, Icon::Warning, pos2(r.min.x + 15.0, r.min.y + 16.0), 0.6, sp::TEXT);
            text(&p, r.min.x + 29.0, r.min.y + 19.0, &title, regular(FS_ROW), sp::TEXT, text_w);
            for (n, line) in lines.iter().enumerate() {
                text(&p, r.min.x + 29.0, r.min.y + 33.0 + LINE * n as f32, line, regular(FS_SMALL), sp::TEXT_SECONDARY, text_w + 3.0);
            }
            if close(ui, &p, pos2(r.max.x - 13.0, r.min.y + 13.0), "error") {
                action = Some(0);
            }
            if actions {
                let (skip, _) = button(ui, &p, pos2(r.max.x - 24.0 - 40.0, r.min.y + 12.0), "Skip", Some(40.0), "error");
                let (retry, _) = button(ui, &p, pos2(r.max.x - 24.0 - 40.0 - 6.0 - 46.0, r.min.y + 12.0), "Retry", Some(46.0), "error");
                if retry.clicked() {
                    action = Some(1);
                }
                if skip.clicked() {
                    action = Some(2);
                }
            }
        });
        match action {
            Some(1) => match err.kind {
                PlaybackErrorKind::Stalled => self.retry_stall_now(),
                PlaybackErrorKind::Stuck => self.retry_stuck_load(),
                _ => self.retry_failed_load(),
            },
            Some(2) => self.skip_failed_load(),
            Some(_) => self.playback_error = None,
            None => {}
        }
    }

    /// 36: Nanofy's update card (`banner_view`) in the popup gray, top right of the page, with
    /// flat buttons and its links as plain text.
    fn sp_update_card(&mut self, ctx: &egui::Context, page: Rect) {
        let Some(info) = self.update.clone() else { return };
        let current = crate::update::current_version();
        let applying = self.update_applying || self.restart_after_exit.is_some();
        let in_jam = self.jam.is_some() || self.update_confirm_jam;
        let view = banner_view(&self.update_stage, &info, &current, crate::update::can_self_install(), in_jam, applying);
        let w = 240.0;
        let x = page.max.x - EDGE - w;
        let mut action: Option<UpdAction> = None;
        egui::Area::new(Id::new("sp_update_card")).order(egui::Order::Foreground).fixed_pos(pos2(x, page.min.y + EDGE)).show(ctx, |ui| {
            let p = ui.painter().clone();
            let back = p.add(Shape::Noop);
            let (x, top) = (x, page.min.y + EDGE);
            let inner = w - 2.0 * INSET;
            text(&p, x + INSET, top + 19.0, &view.title, semibold(FS_ROW), sp::TEXT, inner - 16.0);
            if close(ui, &p, pos2(x + w - 14.0, top + 15.0), "update") {
                action = Some(UpdAction::Later);
            }
            // `y` is the next line's baseline, 12 apart (36: the text from 34, the buttons' top
            // where the next line would sit, the footnote 36 under it, 10 under that the edge).
            let mut y = top + 34.0;
            let lines = |p: &Painter, s: &str, size: f32, color: egui::Color32, y: &mut f32| {
                for line in wrap(p, s, size, inner) {
                    text(p, x + INSET, *y, &line, regular(size), color, inner + 3.0);
                    *y += LINE;
                }
            };
            if let Some(sub) = &view.sub {
                lines(&p, sub, FS_SMALL, sp::TEXT_SECONDARY, &mut y);
            }
            if view.notes {
                for l in info.preview_lines(3) {
                    lines(&p, &l, FS_SMALL, sp::TEXT, &mut y);
                }
            }
            if let Some((frac, label)) = &view.progress {
                let bar = Rect::from_min_size(pos2(x + INSET, y - 6.0), vec2(inner, 2.0));
                p.rect_filled(bar, CornerRadius::same(1), sp::SEEK_TRACK);
                if let Some(f) = frac {
                    p.rect_filled(Rect::from_min_size(bar.min, vec2(inner * f.clamp(0.0, 1.0), 2.0)), CornerRadius::same(1), sp::SLIDER_FILL);
                }
                y += 10.0;
                lines(&p, label, FS_SMALL, sp::TEXT_SECONDARY, &mut y);
            }
            if let Some(label) = &view.spinner {
                spinner(&p, pos2(x + 17.0, y - 3.5), 0.6);
                text(&p, x + 28.0, y, label, regular(FS_SMALL), sp::TEXT_SECONDARY, inner - 17.0);
                y += LINE;
            }
            if let Some((msg, _)) = &view.message {
                lines(&p, msg, FS_SMALL, sp::TEXT, &mut y);
            }
            if let Some(d) = &view.detail {
                lines(&p, d, 9.0, sp::TEXT_TERTIARY, &mut y);
            }
            // Where the card ends: under the last thing drawn.
            let mut end = y - LINE + 14.0;
            // Buttons: the flat gray pair, a text link at the right.
            if view.primary.is_some() || view.secondary.is_some() || view.link.is_some() || view.skip {
                let by = y;
                let mut bx = x + INSET;
                for (label, a) in [view.primary, view.secondary].into_iter().flatten() {
                    let (resp, bw) = button(ui, &p, pos2(bx, by), label, None, "update");
                    if resp.clicked() {
                        action = Some(a);
                    }
                    bx += bw + 6.0;
                }
                let link = match (view.link, view.skip) {
                    (Some((label, a)), _) => Some((label.to_string(), a)),
                    (None, true) => Some((t("Omitir esta versión").to_string(), UpdAction::Skip)),
                    // A version that's ready: What's new, as in 36.
                    (None, false) => Some(("What's new".to_string(), UpdAction::Notes)),
                };
                if let Some((label, a)) = link {
                    let lw = text_width(&p, &label, regular(FS_SMALL));
                    let r = Rect::from_min_max(pos2(x + w - INSET - lw, by + 3.0), pos2(x + w - INSET, by + 19.0));
                    let resp = ui.interact(r, Id::new(("sp_update_link", label.as_str())), Sense::click());
                    hand(&resp);
                    text_end(&p, x + w - INSET, base(by, 22.0, FS_SMALL), &label, regular(FS_SMALL), if resp.hovered() { sp::TEXT } else { sp::TEXT_SECONDARY });
                    if resp.clicked() {
                        action = Some(a);
                    }
                }
                y = by + 36.0;
                end = by + 22.0 + 10.0;
            }
            if let Some(note) = view.footnote {
                text(&p, x + INSET, y, note, regular(9.0), sp::TEXT_TERTIARY, inner + 3.0);
                end = y + 10.0;
            }
            let r = Rect::from_min_max(pos2(x, top), pos2(x + w, end));
            ui.allocate_rect(r, Sense::hover());
            let mut shapes = Vec::new();
            for (n, c) in sp::POPUP_SHADOW.iter().enumerate() {
                let n = n as f32;
                shapes.push(Shape::rect_filled(Rect::from_min_size(pos2(r.min.x - 2.0 + n, r.min.y + 2.0 + n), vec2(r.width() + 4.0 - 2.0 * n, r.height() + 2.0)), CornerRadius::same(4), *c));
            }
            shapes.push(Shape::rect_filled(r, CornerRadius::same(3), sp::SURFACE_POPUP));
            shapes.push(Shape::rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, sp::POPUP_EDGE), egui::StrokeKind::Inside));
            p.set(back, Shape::Vec(shapes));
        });
        if let Some(a) = action {
            self.run_update_action(ctx, a);
        }
    }

    /// The version that didn't start (or failed to install on opening): what happened, Retry.
    fn sp_update_failed(&mut self, ctx: &egui::Context, page: Rect) {
        let Some(msg) = self.update_failed.clone() else {
            self.update_failed_banner = false;
            return;
        };
        let w = 240.0;
        let x = page.max.x - EDGE - w;
        let top = page.min.y + EDGE;
        let mut action = None;
        egui::Area::new(Id::new("sp_update_failed")).order(egui::Order::Foreground).fixed_pos(pos2(x, top)).show(ctx, |ui| {
            let p = ui.painter().clone();
            let lines = wrap(&p, &msg, FS_SMALL, w - 2.0 * INSET);
            let h = 34.0 + LINE * lines.len() as f32 + 32.0;
            let r = Rect::from_min_size(pos2(x, top), vec2(w, h));
            ui.allocate_rect(r, Sense::hover());
            popup_box(&p, r);
            icons::paint(&p, Icon::Warning, pos2(x + 17.0, top + 15.0), 0.56, sp::TEXT);
            text(&p, x + 28.0, top + 19.0, t("No se pudo actualizar"), semibold(FS_ROW), sp::TEXT, w - 56.0);
            if close(ui, &p, pos2(x + w - 14.0, top + 15.0), "update_failed") {
                action = Some(0);
            }
            for (n, line) in lines.iter().enumerate() {
                text(&p, x + INSET, top + 34.0 + LINE * n as f32, line, regular(FS_SMALL), sp::TEXT_SECONDARY, w - 20.0);
            }
            let (retry, _) = button(ui, &p, pos2(x + INSET, r.max.y - 30.0), t("Reintentar"), None, "update_failed");
            if retry.clicked() && !self.update_busy {
                action = Some(1);
            }
        });
        match action {
            Some(0) => self.update_failed_banner = false,
            Some(_) => self.run_update_action(ctx, UpdAction::Recheck),
            None => {}
        }
    }

    /// After an update: "SpotPlayer was updated to …", What's new, ×; it goes by itself
    /// (Nanofy's `UPDATED_TOAST_FOR`), and waits while the pointer is on it.
    fn sp_updated_toast(&mut self, ctx: &egui::Context, page: Rect) {
        let now = Instant::now();
        let (version, since) = match &mut self.updated_toast {
            Some(t) => (t.version.clone(), *t.since.get_or_insert(now)),
            None => return,
        };
        let left = super::super::UPDATED_TOAST_FOR.saturating_sub(now.duration_since(since));
        if left.is_zero() {
            self.updated_toast = None;
            return;
        }
        let msg = tr!("Nanofy se actualizó a la {}", version);
        let mut action = None;
        let p0 = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("sp_updated_toast_measure")));
        let w = text_width(&p0, &msg, regular(FS_ROW)) + INSET + 17.0 + text_width(&p0, "What's new", regular(FS_SMALL)) + INSET + 21.0;
        let x = page.max.x - EDGE - w;
        let top = page.min.y + EDGE;
        let resp = egui::Area::new(Id::new("sp_updated_toast")).order(egui::Order::Foreground).fixed_pos(pos2(x, top)).show(ctx, |ui| {
            let p = ui.painter().clone();
            let h = 31.0;
            let r = Rect::from_min_size(pos2(x, top), vec2(w, h));
            ui.allocate_rect(r, Sense::hover());
            popup_box(&p, r);
            text(&p, x + INSET, base(top, h, FS_ROW), &msg, regular(FS_ROW), sp::TEXT, w);
            let lw = text_width(&p, "What's new", regular(FS_SMALL));
            let lr = Rect::from_min_size(pos2(x + w - 28.0 - lw, top + 8.0), vec2(lw, 15.0));
            let link = ui.interact(lr, Id::new("sp_updated_toast_notes"), Sense::click());
            hand(&link);
            text(&p, lr.min.x, base(top, h, FS_SMALL), "What's new", regular(FS_SMALL), if link.hovered() { sp::TEXT } else { sp::TEXT_SECONDARY }, lw + 3.0);
            if link.clicked() {
                action = Some(1);
            }
            if close(ui, &p, pos2(x + w - 13.0, top + h / 2.0), "updated") {
                action = Some(2);
            }
        });
        if resp.response.contains_pointer() {
            if let Some(t) = &mut self.updated_toast {
                t.since = Some(now);
            }
            ctx.request_repaint_after(super::super::UPDATED_TOAST_FOR);
        } else {
            ctx.request_repaint_after(left);
        }
        match action {
            Some(1) => {
                self.updated_toast = None;
                let info = self.current_release_notes();
                self.open_release_notes(ctx, Some(info));
            }
            Some(_) => self.updated_toast = None,
            None => {}
        }
    }
}

/// Nanofy quotes with « »; the English text uses “ ”.
fn english_quotes(s: &str) -> String {
    s.replace('«', "\u{201c}").replace('»', "\u{201d}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A status line shows for 8 s, then it's due to go; one set again starts over.
    #[test]
    fn status_lifetime() {
        let t0 = Instant::now();
        assert_eq!(status_left(t0, t0), Some(STATUS_FOR));
        assert_eq!(status_left(t0, t0 + Duration::from_millis(7_999)), Some(Duration::from_millis(1)));
        assert_eq!(status_left(t0, t0 + STATUS_FOR), None);
        assert_eq!(status_left(t0, t0 + Duration::from_secs(60)), None);
    }

    /// The playback error has the spot; Download's lines never show.
    #[test]
    fn one_notice_at_a_time() {
        assert_eq!(spot(true, Some("Album saved")), Spot::Error);
        assert_eq!(spot(false, Some("Album saved")), Spot::Status);
        assert_eq!(spot(false, None), Spot::Nothing);
        assert_eq!(spot(false, Some("Descargando 12 canciones…")), Spot::Nothing);
        assert_eq!(spot(false, Some("Descarga completada")), Spot::Nothing);
        assert_eq!(spot(false, Some("Descarga: sin red")), Spot::Nothing);
        assert_eq!(spot(false, Some("Descargas")), Spot::Status);
    }

    #[test]
    fn titles_name_the_song() {
        assert_eq!(quoted_name("No se pudo reproducir «Harbor Lights»."), Some("Harbor Lights"));
        assert_eq!(quoted_name("Se cortó la conexión."), None);
        assert_eq!(error_title(PlaybackErrorKind::Stalled, Some("Harbor Lights")), "“Harbor Lights” stopped loading");
        assert_eq!(english_quotes("No se pudo reproducir «Harbor Lights»."), "No se pudo reproducir “Harbor Lights”.");
    }
}

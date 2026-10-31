//! The docked queue (right of the page, from the title bar down to the control bar). Tabs:
//! History and Queue; "Playing from"; the list; a footer with move buttons, CLEAR and a filter.
//! Neighboring songs from one album share one cover and one album line, then bare titles
//! (locked mockups 01 and 13). Yellow is the playing song; blue is the selection when the dock
//! has focus, gray when it doesn't.

use egui::{pos2, vec2, CornerRadius, Id, Rect, Sense, Ui};

use super::super::theme::sp;
use super::super::{App, PlayTarget};
use super::icons::{self, Icon};
use super::{clock, hand, regular, semibold, text, text_end, Focus, DOCK_EDGE};
use crate::model::Track;

#[derive(Default)]
pub struct DockState {
    /// Selected row (an index into the shown list) and the uri it had, so a list that moved
    /// underneath doesn't leave the band on another song.
    pub selected: Option<(usize, String)>,
    pub filter: String,
}

/// One drawn line of the list.
enum Line {
    /// A song on its own: cover, title, artist, time.
    Single(usize),
    /// The first line of a run from one album: cover, album, artist.
    Album(usize),
    /// A song inside a run: title and time.
    Song(usize),
}

impl App {
    pub(in crate::app) fn sp_dock(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        let p = ui.painter().clone();
        p.rect_filled(Rect::from_min_size(full.min, vec2(DOCK_EDGE, full.height())), CornerRadius::ZERO, sp::DIVIDER);
        let r = Rect::from_min_max(pos2(full.min.x + DOCK_EDGE, full.min.y), full.max);
        let w = r.width();

        // Tabs.
        let tabs = Rect::from_min_size(r.min, vec2(w, 44.0));
        p.rect_filled(tabs, CornerRadius::ZERO, sp::SURFACE_BAR);
        let history = self.queue_recent;
        for (i, label) in ["History", "Queue"].into_iter().enumerate() {
            let tab = Rect::from_min_size(pos2(r.min.x + w / 2.0 * i as f32, r.min.y), vec2(w / 2.0, 44.0));
            let on = (i == 0) == history;
            if on {
                p.rect_filled(Rect::from_min_max(pos2(tab.min.x, tab.min.y + 2.0), tab.max), CornerRadius::ZERO, sp::SURFACE_DOCK);
            }
            let resp = ui.interact(tab, Id::new(("sp_dock_tab", i)), Sense::click());
            hand(&resp);
            let tw = super::text_width(&p, label, regular(14.0));
            text(&p, tab.center().x - tw / 2.0, tab.min.y + 28.0, label, regular(14.0), if on { sp::DOCK_TAB_ON } else { sp::DOCK_TAB_OFF }, w / 2.0);
            if resp.clicked() && !on {
                self.queue_recent = i == 0;
                self.sp.dock.selected = None;
            }
        }

        // The list: what's playing and what's next, or what played.
        let rows: Vec<Track> = if history {
            self.history_list()
        } else {
            let q = self.queue.clone().unwrap_or_default();
            q.currently_playing.into_iter().chain(q.queue).collect()
        };
        let filter = self.sp.dock.filter.trim().to_lowercase();
        let shown: Vec<usize> = (0..rows.len())
            .filter(|&i| {
                let t = &rows[i];
                filter.is_empty() || [t.name.as_str(), &t.artists_str(), t.album_name()].iter().any(|s| s.to_lowercase().contains(&filter))
            })
            .collect();

        let bar = Rect::from_min_size(pos2(r.min.x, tabs.max.y), vec2(w, 30.0));
        p.rect_filled(bar, CornerRadius::ZERO, sp::DOCK_SOURCE_BAR);
        let source = if history {
            "Played on this device".to_string()
        } else {
            self.now_context().map(|(name, _)| format!("Playing from {name}")).unwrap_or_else(|| "Up next".into())
        };
        let count = format!("{} song{}", rows.len(), if rows.len() == 1 { "" } else { "s" });
        let cw = super::text_width(&p, &count, regular(12.0));
        text(&p, bar.min.x + 14.0, bar.min.y + 20.0, &source, regular(12.0), sp::TEXT_SECONDARY, w - cw - 40.0);
        text_end(&p, bar.max.x - 14.0, bar.min.y + 20.0, &count, regular(12.0), sp::TEXT_TERTIARY);

        let footer = Rect::from_min_max(pos2(r.min.x, r.max.y - 46.0), r.max);
        let list = Rect::from_min_max(pos2(r.min.x, bar.max.y + 2.0), pos2(r.max.x, footer.min.y));
        let lines = group(&rows, &shown);
        let now_uri = self.player.now.as_ref().map(|n| n.uri.clone());
        let focus = self.sp.focus;
        let mut clicked: Option<(usize, bool)> = None;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        child.set_clip_rect(list);
        egui::ScrollArea::vertical().id_salt(("sp_dock_list", history)).auto_shrink([false, false]).show(&mut child, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for (li, line) in lines.iter().enumerate() {
                let (h, gap) = match line {
                    Line::Single(_) => (40.0, 0.0),
                    Line::Album(_) => (36.0, 4.0),
                    Line::Song(_) => (26.0, 0.0),
                };
                if gap > 0.0 {
                    ui.add_space(gap);
                }
                let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                let p = ui.painter().clone();
                let i = match line {
                    Line::Single(i) | Line::Album(i) | Line::Song(i) => *i,
                };
                let t = &rows[i];
                let playing = !history && now_uri.as_deref() == Some(t.uri.as_str()) && i == 0;
                let selected = self.sp.dock.selected.as_ref().is_some_and(|(s, u)| *s == i && *u == t.uri) && !matches!(line, Line::Album(_));
                if selected {
                    let band = if focus == Focus::Dock { sp::ACCENT_SELECTION } else { sp::SELECTION_INACTIVE };
                    p.rect_filled(rect.shrink2(vec2(4.0, 0.0)), CornerRadius::same(2), band);
                }
                let sel_text = selected && focus == Focus::Dock;
                let title_c = if playing { sp::ACCENT_PLAYING } else if sel_text { sp::SELECTION_TEXT } else { sp::DOCK_TEXT };
                let sub_c = if sel_text { sp::SELECTION_TEXT_SECONDARY } else { sp::DOCK_SUB };
                let time_c = if playing { sp::ACCENT_PLAYING } else if sel_text { sp::SELECTION_TEXT_SECONDARY } else { sp::DOCK_TIME };
                let x = rect.min.x;
                match line {
                    Line::Single(_) => {
                        self.cover_in(ui, t.cover(64), Rect::from_min_size(pos2(x + 12.0, rect.min.y + 6.0), vec2(28.0, 28.0)), 0);
                        text(&p, x + 50.0, rect.min.y + 17.0, &t.name, regular(13.0), title_c, w - 110.0);
                        text(&p, x + 50.0, rect.min.y + 33.0, &t.artists_str(), regular(11.5), sub_c, w - 110.0);
                        text_end(&p, rect.max.x - 14.0, rect.min.y + 25.0, &clock(t.duration_ms), regular(12.0), time_c);
                    }
                    Line::Album(_) => {
                        self.cover_in(ui, t.cover(64), Rect::from_min_size(pos2(x + 12.0, rect.min.y + 4.0), vec2(28.0, 28.0)), 0);
                        text(&p, x + 50.0, rect.min.y + 15.0, t.album_name(), semibold(12.0), sp::DOCK_ALBUM, w - 110.0);
                        let artist = t.album.as_ref().map(|a| a.artists_str()).unwrap_or_else(|| t.artists_str());
                        text(&p, x + 50.0, rect.min.y + 30.0, &artist, regular(11.5), sp::DOCK_SUB, w - 110.0);
                    }
                    Line::Song(_) => {
                        if playing {
                            icons::paint(&p, Icon::Speaker, pos2(x + 26.0, rect.min.y + 13.0), 0.7, sp::ACCENT_PLAYING);
                        }
                        text(&p, x + 50.0, rect.min.y + 18.0, &t.name, regular(13.0), title_c, w - 110.0);
                        text_end(&p, rect.max.x - 14.0, rect.min.y + 18.0, &clock(t.duration_ms), regular(12.0), time_c);
                    }
                }
                if !matches!(line, Line::Album(_)) {
                    if resp.double_clicked() {
                        clicked = Some((i, true));
                    } else if resp.clicked() {
                        clicked = Some((i, false));
                    }
                }
                if matches!(line, Line::Song(_)) && !matches!(lines.get(li + 1), Some(Line::Song(_))) {
                    ui.add_space(6.0);
                }
            }
            if rows.is_empty() {
                ui.add_space(24.0);
                let (rect, _) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
                text(ui.painter(), rect.min.x + 14.0, rect.min.y + 14.0, if history { "Nothing played yet." } else { "Nothing queued." }, regular(13.0), sp::TEXT_TERTIARY, w - 28.0);
            }
        });
        if let Some((i, double)) = clicked {
            self.sp.focus = Focus::Dock;
            self.sp.dock.selected = Some((i, rows[i].uri.clone()));
            if double {
                if history {
                    self.play(PlayTarget::Tracks { uris: vec![rows[i].uri.clone()], index: Some(0), shuffle: false, context: None });
                } else {
                    self.play_from_queue(&rows[i].uri.clone(), &rows, i);
                }
            }
        }

        self.sp_dock_footer(ui, footer, history);
    }

    /// Move buttons (for songs you queued yourself), CLEAR, and the filter.
    fn sp_dock_footer(&mut self, ui: &mut Ui, f: Rect, history: bool) {
        let p = ui.painter().clone();
        p.rect_filled(f, CornerRadius::ZERO, sp::SURFACE_BAR);
        let mine: Vec<String> = self.queued_local.clone();
        let sel = self.sp.dock.selected.as_ref().map(|(_, u)| u.clone()).filter(|u| !history && mine.contains(u));
        let at = sel.as_ref().and_then(|u| mine.iter().position(|x| x == u));
        let mut bx = f.min.x + 10.0;
        for n in 0..4 {
            let b = Rect::from_min_size(pos2(bx, f.min.y + 10.0), vec2(26.0, 26.0));
            let can = match (n, at) {
                (0 | 1, Some(i)) => i > 0,
                (2 | 3, Some(i)) => i + 1 < mine.len(),
                _ => false,
            };
            let resp = ui.interact(b, Id::new(("sp_dock_move", n)), if can { Sense::click() } else { Sense::hover() });
            if can {
                hand(&resp);
            }
            p.rect_filled(b, CornerRadius::same(2), if can && resp.hovered() { sp::TOGGLE_ON } else { sp::DOCK_BUTTON });
            let c = if can { sp::TEXT } else { sp::ICON_DISABLED };
            let m = b.center();
            let tri = |up: bool, dy: f32| {
                let pts = if up {
                    vec![pos2(m.x - 6.0, m.y + 4.0 + dy), pos2(m.x + 6.0, m.y + 4.0 + dy), pos2(m.x, m.y - 5.0 + dy)]
                } else {
                    vec![pos2(m.x - 6.0, m.y - 4.0 + dy), pos2(m.x + 6.0, m.y - 4.0 + dy), pos2(m.x, m.y + 5.0 + dy)]
                };
                p.add(egui::Shape::convex_polygon(pts, c, egui::Stroke::NONE));
            };
            match n {
                0 => {
                    p.rect_filled(Rect::from_min_size(pos2(m.x - 6.0, m.y - 7.0), vec2(12.0, 2.0)), CornerRadius::ZERO, c);
                    tri(true, 2.0);
                }
                1 => tri(true, 0.0),
                2 => tri(false, 0.0),
                _ => {
                    tri(false, -2.0);
                    p.rect_filled(Rect::from_min_size(pos2(m.x - 6.0, m.y + 5.0), vec2(12.0, 2.0)), CornerRadius::ZERO, c);
                }
            }
            if can && resp.clicked() {
                if let (Some(u), Some(i)) = (sel.clone(), at) {
                    match n {
                        0 => self.queue_move(u, mine.first().cloned(), None),
                        1 => self.queue_move(u, mine.get(i - 1).cloned(), None),
                        2 => self.queue_move(u, None, mine.get(i + 1).cloned()),
                        _ => self.queue_move(u, None, mine.last().cloned()),
                    }
                }
            }
            bx += 31.0;
        }
        let clear = Rect::from_min_size(pos2(bx + 3.0, f.min.y + 10.0), vec2(50.0, 26.0));
        let can_clear = !history && !mine.is_empty();
        let resp = ui.interact(clear, Id::new("sp_dock_clear"), if can_clear { Sense::click() } else { Sense::hover() });
        if can_clear {
            hand(&resp);
        }
        p.rect_filled(clear, CornerRadius::same(2), if can_clear && resp.hovered() { sp::TOGGLE_ON } else { sp::DOCK_BUTTON });
        let label_w = super::text_width(&p, "CLEAR", regular(11.5));
        text(&p, clear.center().x - label_w / 2.0, clear.min.y + 17.5, "CLEAR", regular(11.5), if can_clear { sp::DOCK_BUTTON_TEXT } else { sp::ICON_DISABLED }, 50.0);
        if can_clear && resp.clicked() {
            self.queue_clear();
        }

        // Filter.
        let field = Rect::from_min_max(pos2(clear.max.x + 8.0, f.min.y + 8.0), pos2(f.max.x - 10.0, f.max.y - 8.0));
        p.rect_filled(field, CornerRadius::same(2), sp::DOCK_FIELD);
        let inner = Rect::from_min_max(pos2(field.min.x + 8.0, field.min.y + 2.0), pos2(field.max.x - 26.0, field.max.y - 2.0));
        let edit = egui::TextEdit::singleline(&mut self.sp.dock.filter)
            .id(Id::new("sp_dock_filter"))
            .frame(egui::Frame::NONE)
            .font(regular(12.0))
            .text_color(sp::TEXT)
            .hint_text(egui::RichText::new("Filter").color(sp::TEXT_TERTIARY))
            .vertical_align(egui::Align::Center)
            .desired_width(inner.width());
        ui.put(inner, edit);
        icons::paint(&p, Icon::Search, pos2(field.max.x - 13.0, field.center().y), 0.8, sp::DOCK_BUTTON_TEXT);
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
            out.push(Line::Album(shown[k]));
            out.extend(shown[k..end].iter().map(|&i| Line::Song(i)));
        }
        k = end;
    }
    out
}

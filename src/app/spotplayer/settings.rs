//! Settings (slice 15), drawn to locked mockups 14–20: the category list in the artist index's
//! column beside the sidebar, then the pane: label and help at the left, the control in one
//! column, thin rules between rows, small section headings. Controls stay neutral (checkboxes,
//! the segmented switch, gray slider lines, flat gray buttons; no accent). Rows that depend on
//! another sit indented under it and dim while it's off; rows that open in place have a chevron
//! left of their label.
//!
//! What each row says and does is Nanofy's (`settings_page.rs`: `Row`, `SECTIONS`, `row_view`,
//! `row_event`, the dropdowns' options, the profile, the developer app); this file only draws
//! it. Everything applies at once, as before: there is no OK or Apply.

use egui::{pos2, vec2, Color32, CornerRadius, Id, Painter, Rect, Response, Sense, Stroke, Ui};

use super::super::panels::about_view;
use super::super::settings_page::{Ctl, Drop as SettingsDrop, Event, Row, View, CREDITS, SECTIONS, TABS};
use super::super::theme::{self, sp};
use super::super::{Action, App, Auth, Page};
use super::icons::{self, Icon};
use super::{hand, regular, semibold, text, text_width};
use crate::config::Theme;
use crate::i18n::t;

/// The category column: the artist index's width, its heading and filter field, then a row per
/// category.
/// (In proportion with TopPlayer's chrome since 18e: labels 10.5, help 9.5, controls 22 tall
/// with 10-point text, the rest about 0.7 of before.)
const CAT_W: f32 = 170.0;
const CAT_TOP: f32 = 60.0;
const CAT_ROW: f32 = 26.0;
/// The pane, from its left edge: labels and headings, the control column, the rules' right end.
const PAD: f32 = 22.0;
const CTRL: f32 = 322.0;
const RULE: f32 = 588.0;
/// Room the widest control (the Client ID field and its button) needs right of the control
/// column, for windows too narrow for `CTRL`.
const CTRL_ROOM: f32 = 266.0;
/// Rows that depend on the one above.
const INDENT: f32 = 15.0;
const LABEL: f32 = 10.5;
const HELP: f32 = 9.5;
const HELP_LINE: f32 = 12.0;
/// Text in the controls (buttons, dropdowns, switches, fields).
const CTL_FS: f32 = 10.0;
const CTL_H: f32 = 22.0;
/// Rows: without help, with one help line; each further line adds `HELP_LINE`.
const ROW_H: f32 = 31.0;
const ROW_HELP_H: f32 = 41.0;
const DROP_W: f32 = 154.0;
const FIELD_W: f32 = 168.0;
const CLIENT_W: f32 = 198.0;
const SLIDER_W: f32 = 140.0;
/// A row that can't be used now: its colors at this opacity over the page.
const DIM: f32 = 0.42;

/// Where the pane's columns are, and how far down it has laid out.
struct Lay {
    lx: f32,
    cx: f32,
    cr: f32,
    y: f32,
}

impl Lay {
    /// Room for a label's help before the control column.
    fn help_w(&self, indent: f32) -> f32 {
        (self.cx - self.lx - PAD - indent).max(120.0)
    }
}

fn dim(c: Color32, on: bool) -> Color32 {
    if on {
        c
    } else {
        c.gamma_multiply(DIM)
    }
}

/// Rows indented under the row they depend on.
fn indent(row: Row) -> f32 {
    match row {
        Row::Loudness | Row::CrossfadeSecs | Row::CrossfadeAlbums | Row::UpdateAuto => INDENT,
        _ => 0.0,
    }
}

/// Greedy word wrap for help text: a line holds at most `width / (0.47 × size)` characters (the
/// line length the mockups set) and never more than `width` points.
pub(super) fn wrap(p: &Painter, s: &str, width: f32, size: f32) -> Vec<String> {
    let max_chars = (width / (size * 0.47)).floor() as usize;
    let font = regular(size);
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in s.split(' ') {
        let trial = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if cur.is_empty() || (trial.chars().count() <= max_chars && text_width(p, &trial, font.clone()) <= width) {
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

/// A flat gray button with its left edge at `x`, centered on `cy`. Returns it and its width.
fn flat_button(ui: &mut Ui, id: Id, x: f32, cy: f32, label: &str, enabled: bool) -> (Response, f32) {
    let p = ui.painter().clone();
    let w = (text_width(&p, label, regular(CTL_FS)) + 20.0).round();
    let r = Rect::from_min_size(pos2(x, cy - CTL_H / 2.0), vec2(w, CTL_H));
    let resp = ui.interact(r, id, if enabled { Sense::click() } else { Sense::hover() });
    let fill = if enabled && resp.hovered() { sp::MENU_HOVER } else { sp::CHIP };
    p.rect_filled(r, CornerRadius::same(2), dim(fill, enabled));
    let tw = text_width(&p, label, regular(CTL_FS));
    text(&p, r.center().x - tw / 2.0, cy + 3.5, label, regular(CTL_FS), dim(sp::TEXT, enabled), w);
    if enabled {
        hand(&resp);
    }
    (resp, w)
}

fn checkbox(p: &Painter, x: f32, cy: f32, checked: bool, on: bool) {
    let r = Rect::from_min_size(pos2(x, cy - 6.0), vec2(12.0, 12.0));
    p.rect_filled(r, CornerRadius::same(2), dim(sp::CHECKBOX, on));
    p.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.0, dim(sp::CHECKBOX_EDGE, on)), egui::StrokeKind::Middle);
    if checked {
        icons::paint(p, Icon::Tick, pos2(x + 6.0, cy), 0.7, dim(sp::TEXT, on));
    }
}

/// The segmented switch: one gray pill, the chosen part lighter. Returns the part clicked.
fn segmented(ui: &mut Ui, id: Id, x: f32, cy: f32, opts: &[String], sel: usize, on: bool, rects: &mut Vec<Rect>) -> Option<usize> {
    let p = ui.painter().clone();
    let widths: Vec<f32> = opts.iter().map(|o| (text_width(&p, o, regular(CTL_FS)) + 18.0).round().max(32.0)).collect();
    let total: f32 = widths.iter().sum();
    p.rect_filled(Rect::from_min_size(pos2(x, cy - CTL_H / 2.0), vec2(total, CTL_H)), CornerRadius::same(2), dim(sp::FIELD, on));
    let mut xx = x;
    let mut out = None;
    for (i, (o, w)) in opts.iter().zip(&widths).enumerate() {
        let part = Rect::from_min_size(pos2(xx, cy - CTL_H / 2.0), vec2(*w, CTL_H));
        rects.push(part);
        let resp = ui.interact(part, id.with(i), if on { Sense::click() } else { Sense::hover() });
        if i == sel {
            p.rect_filled(part, CornerRadius::same(2), dim(sp::TOGGLE_ON, on));
        }
        let color = if i == sel || (on && resp.hovered()) { sp::TEXT } else { sp::TEXT_SECONDARY };
        let tw = text_width(&p, o, regular(CTL_FS));
        text(&p, part.center().x - tw / 2.0, cy + 3.5, o, regular(CTL_FS), dim(color, on), *w);
        if on && i != sel {
            hand(&resp);
            if resp.clicked() {
                out = Some(i);
            }
        }
        xx += w;
    }
    out
}

impl App {
    /// The Settings page in `rect` (the main view's area).
    pub(super) fn sp_settings(&mut self, ui: &mut Ui, rect: Rect) {
        self.poll_image_usage();
        self.probe_output();
        self.settings_ui.rects.clear();
        let col = Rect::from_min_size(rect.min, vec2(CAT_W, rect.height()));
        self.sp_settings_categories(ui, col);
        let pane = Rect::from_min_max(pos2(col.max.x + 1.0, rect.min.y), rect.max);
        self.sp_settings_pane(ui, pane);
        self.sp_settings_dropdown(ui.ctx());
    }

    fn sp_settings_searching(&self) -> bool {
        self.settings_ui.search_open && !self.settings_ui.search.trim().is_empty()
    }

    /// The category column: "Settings", the search field, the five categories.
    fn sp_settings_categories(&mut self, ui: &mut Ui, col: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(col, CornerRadius::ZERO, sp::SURFACE_INDEX);
        p.rect_filled(Rect::from_min_size(pos2(col.max.x, col.min.y), vec2(1.0, col.height())), CornerRadius::ZERO, sp::DIVIDER);
        let (x, top) = (col.min.x, col.min.y);
        text(&p, x + 12.0, top + 23.0, t("Ajustes"), regular(super::FS_PAGE), sp::TEXT, CAT_W - 24.0);

        // Search: always there, like the artist index's filter.
        let field = Rect::from_min_size(pos2(x + 10.0, top + 33.0), vec2(CAT_W - 20.0, 20.0));
        p.rect_filled(field, CornerRadius::same(2), sp::INDEX_FIELD);
        let inner = Rect::from_min_max(pos2(field.min.x + 8.0, field.min.y + 1.0), pos2(field.max.x - 20.0, field.max.y - 1.0));
        let edit = egui::TextEdit::singleline(&mut self.settings_ui.search)
            .id(Id::new("sp_settings_search"))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(regular(CTL_FS))
            .text_color(sp::TEXT)
            .hint_text(egui::RichText::new(t("Buscar en Ajustes")).font(regular(CTL_FS)).color(sp::TEXT_TERTIARY))
            .vertical_align(egui::Align::Center)
            .desired_width(inner.width());
        let r = ui.put(inner, edit);
        if r.changed() {
            self.settings_ui.search_open = !self.settings_ui.search.trim().is_empty();
            self.settings_ui.dropdown = None;
            self.settings_ui.scroll_to = Some(0.0);
        }
        if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.settings_ui.search.clear();
            self.settings_ui.search_open = false;
        }
        icons::paint(&p, Icon::Search, pos2(field.max.x - 10.0, field.center().y), 0.55, sp::ICON_DIM);

        let searching = self.sp_settings_searching();
        for (i, label) in TABS.iter().enumerate() {
            let row = Rect::from_min_size(pos2(x, top + CAT_TOP + CAT_ROW * i as f32), vec2(CAT_W, CAT_ROW));
            self.settings_ui.rects.insert(format!("Tab/{i}"), row);
            let resp = ui.interact(row, Id::new(("sp_settings_cat", i)), Sense::click());
            let on = !searching && self.settings_ui.tab == i as u8;
            if on {
                p.rect_filled(row, CornerRadius::ZERO, sp::SELECTION_INACTIVE);
            } else if resp.hovered() {
                p.rect_filled(row, CornerRadius::ZERO, sp::SURFACE_CELL);
            }
            hand(&resp);
            let (icon, s) = match i {
                0 => (Icon::Volume, 0.62),
                1 => (Icon::Monitor, 0.66),
                2 => (Icon::Contrast, 0.66),
                3 => (Icon::Person, 0.62),
                _ => (Icon::Info, 0.66),
            };
            icons::paint(&p, icon, pos2(x + 21.0, row.center().y), s, if on { sp::TEXT } else { sp::TEXT_SECONDARY });
            text(&p, x + 36.0, super::base(row.min.y, CAT_ROW, super::FS_ROW), t(label), regular(super::FS_ROW), if on { sp::TEXT } else { sp::NAV_TEXT }, CAT_W - 44.0);
            if resp.clicked() {
                self.settings_ui.open_tab(i as u8);
                if i == 1 {
                    self.refresh_image_usage();
                }
            }
        }
    }

    /// The pane: the category's title and its sections, or, while searching, the matching rows
    /// under their categories' names.
    fn sp_settings_pane(&mut self, ui: &mut Ui, pane: Rect) {
        let w = pane.width();
        let rule = RULE.min(w - 16.0).max(PAD + 140.0);
        let ctrl = CTRL.min((rule - CTRL_ROOM).max(PAD + 112.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(pane));
        child.set_clip_rect(pane);
        let mut area = egui::ScrollArea::vertical().id_salt("sp_settings_pane").auto_shrink([false, false]);
        if let Some(off) = self.settings_ui.scroll_to.take() {
            area = area.vertical_scroll_offset(off);
        }
        let out = area.show(&mut child, |ui| {
            let o = ui.max_rect().min;
            let mut l = Lay { lx: o.x + PAD, cx: o.x + ctrl, cr: o.x + rule, y: o.y };
            if self.sp_settings_searching() {
                self.sp_settings_results(ui, &mut l);
            } else {
                self.sp_settings_tab(ui, &mut l);
            }
            // The content's size, without a widget over the rows (one would take their pointer).
            ui.set_min_size(vec2(w, l.y + 22.0 - o.y));
        });
        self.settings_ui.offset = out.state.offset.y;
    }

    fn sp_settings_tab(&mut self, ui: &mut Ui, l: &mut Lay) {
        let tab = self.settings_ui.tab;
        let p = ui.painter().clone();
        text(&p, l.lx, l.y + 23.0, t(TABS[tab as usize]), regular(super::FS_PAGE), sp::TEXT, l.cr - l.lx);
        l.y += 38.0;
        let mut first = true;
        for s in SECTIONS.iter().filter(|s| s.tab == tab) {
            let rows: Vec<Row> = s.rows.iter().copied().filter(|&r| self.row_shown(r)).collect();
            if rows.is_empty() {
                continue;
            }
            if !s.title.is_empty() {
                self.sp_settings_heading(ui, l, t(s.title));
            } else if first {
                l.y += 13.0;
            }
            for row in rows {
                self.sp_settings_row(ui, l, row);
            }
            first = false;
        }
        if tab == 4 {
            // The footer, under a thin rule.
            l.y += 7.0;
            p.rect_filled(Rect::from_min_size(pos2(l.lx, l.y), vec2(l.cr - l.lx, 1.0)), CornerRadius::ZERO, sp::LINE);
            l.y += 15.0;
            for line in wrap(&p, t(CREDITS), 364.0f32.min(l.cr - l.lx), HELP) {
                text(&p, l.lx, l.y + 10.0, &line, regular(HELP), sp::TEXT_TERTIARY, l.cr - l.lx);
                l.y += HELP_LINE;
            }
        }
    }

    fn sp_settings_results(&mut self, ui: &mut Ui, l: &mut Lay) {
        let q = super::super::settings_page::fold(self.settings_ui.search.trim());
        l.y += 14.0;
        let mut any = false;
        for tab in 0..TABS.len() as u8 {
            let rows: Vec<Row> = SECTIONS
                .iter()
                .filter(|s| s.tab == tab)
                .flat_map(|s| s.rows.iter().copied())
                .filter(|&r| self.row_shown(r) && self.row_matches(r, &q))
                .collect();
            if rows.is_empty() {
                continue;
            }
            self.sp_settings_heading(ui, l, t(TABS[tab as usize]));
            for row in rows {
                self.sp_settings_row(ui, l, row);
            }
            any = true;
        }
        if !any {
            let line = tr!("Ningún ajuste coincide con «{}».", self.settings_ui.search.trim());
            text(ui.painter(), l.lx, l.y + 22.0, &line, regular(HELP), sp::TEXT_TERTIARY, l.cr - l.lx);
            l.y += 31.0;
        }
    }

    /// A small section heading: "SOUND", "TRANSITIONS".
    fn sp_settings_heading(&self, ui: &mut Ui, l: &mut Lay, title: &str) {
        l.y += 13.0;
        text(ui.painter(), l.lx, l.y + 10.0, &title.to_uppercase(), semibold(super::FS_LABEL), sp::TEXT_SECONDARY, l.cr - l.lx);
        l.y += 17.0;
    }

    fn sp_settings_row(&mut self, ui: &mut Ui, l: &mut Lay, row: Row) {
        match row {
            Row::Profile => self.sp_settings_profile(ui, l),
            Row::AppInfo => self.sp_settings_app_info(ui, l),
            _ => {
                let v = self.row_view(row);
                self.sp_settings_plain_row(ui, l, row, &v);
                if self.settings_ui.expanded.contains(&row) {
                    match row {
                        Row::DevApp => self.sp_settings_dev_app(ui, l),
                        Row::TechInfo => self.sp_settings_tech_info(ui, l),
                        _ => {}
                    }
                }
            }
        }
    }

    /// A row: rule, label and help at the left, the control in the control column.
    fn sp_settings_plain_row(&mut self, ui: &mut Ui, l: &mut Lay, row: Row, v: &View) {
        let p = ui.painter().clone();
        let ind = indent(row);
        let x = l.lx + ind;
        let mut lines: Vec<(String, Color32)> = Vec::new();
        if let Some(s) = &v.sub {
            lines.extend(wrap(&p, s, l.help_w(ind), HELP).into_iter().map(|s| (s, sp::TEXT_TERTIARY)));
        }
        // A warning is one more help line, in the text color (the palette has no amber).
        if let Some(w) = &v.warn {
            lines.extend(wrap(&p, w, l.help_w(ind), HELP).into_iter().map(|s| (s, sp::TEXT)));
        }
        let n = lines.len();
        let h = if n == 0 { ROW_H } else { ROW_HELP_H + HELP_LINE * (n - 1) as f32 };
        let y = l.y;
        let r = Rect::from_min_max(pos2(l.lx, y), pos2(l.cr, y + h));
        self.settings_ui.rects.insert(format!("{row:?}"), r);
        p.rect_filled(Rect::from_min_size(pos2(l.lx, y), vec2(l.cr - l.lx, 1.0)), CornerRadius::ZERO, sp::LINE);
        let on = v.on;
        let gutter = matches!(row, Row::DevApp | Row::TechInfo);
        let id = Id::new(("sp_settings_row", row));

        // Checkboxes and rows that open take a click anywhere on the row (the gutter included).
        let mut event = None;
        if v.whole && on {
            let hit = Rect::from_min_max(pos2(l.lx - if gutter { 17.0 } else { 0.0 }, y + 1.0), r.max);
            let resp = ui.interact(hit, id.with("whole"), Sense::click());
            hand(&resp);
            if resp.clicked() {
                event = Some(if matches!(v.ctl, Ctl::Chevron(_)) { Event::Expand } else { Event::Toggle });
            }
        }

        let base = y + if n == 0 { 19.5 } else { 18.0 };
        let label = text(&p, x, base, &v.title, regular(LABEL), dim(sp::TEXT, on), l.cx - x - 12.0);
        if row == Row::CrossfadeSecs {
            ui.interact(label, id.with("tip"), Sense::hover())
                .on_hover_text(t("No se aplica al cambiar de canción a mano, al repetir una canción ni en podcasts."));
        }
        for (i, (s, c)) in lines.iter().enumerate() {
            text(&p, x, base + 13.5 + HELP_LINE * i as f32, s, regular(HELP), dim(*c, on), l.cx - x);
        }
        if gutter {
            let open = self.settings_ui.expanded.contains(&row);
            icons::paint(&p, if open { Icon::ChevronDown } else { Icon::ChevronRight }, pos2(l.lx - 10.0, base - 2.5), 0.75, sp::TEXT_SECONDARY);
        }
        let cy = y + if n < 2 { h / 2.0 } else { 21.0 };
        if let Some(e) = self.sp_settings_control(ui, l, row, v, cy) {
            event = Some(e);
        }
        l.y += h;
        if let Some(e) = event {
            let ctx = ui.ctx().clone();
            self.row_event(&ctx, row, e);
        }
    }

    /// Draws a row's control at the control column and returns what was done with it.
    fn sp_settings_control(&mut self, ui: &mut Ui, l: &Lay, row: Row, v: &View, cy: f32) -> Option<Event> {
        let p = ui.painter().clone();
        let x = l.cx;
        let on = v.on;
        let id = Id::new(("sp_settings_ctl", row));
        match &v.ctl {
            Ctl::None => None,
            Ctl::Toggle(checked) => {
                checkbox(&p, x, cy, *checked, on);
                None
            }
            Ctl::Chips(opts, sel) => {
                let mut parts = Vec::new();
                let out = segmented(ui, id, x, cy, opts, *sel, on, &mut parts);
                self.sp_settings_part_rects(row, parts);
                out.map(Event::Choose)
            }
            Ctl::Theme => {
                let opts = [t("Sistema"), t("Oscuro"), t("Claro")].map(str::to_string);
                let sel = [Theme::System, Theme::Dark, Theme::Light].iter().position(|th| *th == self.settings.theme).unwrap_or(0);
                let mut parts = Vec::new();
                let out = segmented(ui, id, x, cy, &opts, sel, on, &mut parts);
                self.sp_settings_part_rects(row, parts);
                out.map(Event::Choose)
            }
            Ctl::Drop(which, label) => {
                let r = Rect::from_min_size(pos2(x, cy - CTL_H / 2.0), vec2(DROP_W, CTL_H));
                self.settings_ui.drop_rects.insert(*which, r);
                self.settings_ui.rects.insert(format!("{which:?}/drop"), r);
                let resp = ui.interact(r, id, Sense::click());
                let open = self.settings_ui.dropdown == Some(*which);
                p.rect_filled(r, CornerRadius::same(2), if open || resp.hovered() { sp::MENU_HOVER } else { sp::DROPDOWN });
                // The accent's dropdown shows the color before its name (18d).
                let tx = if *which == SettingsDrop::Accent {
                    p.circle_filled(pos2(x + 13.0, cy), 4.5, sp::accent_playing());
                    x + 23.0
                } else {
                    x + 9.0
                };
                text(&p, tx, cy + 3.5, label, regular(CTL_FS), sp::TEXT, DROP_W - 28.0 - (tx - x - 9.0));
                icons::paint(&p, if open { Icon::ChevronUp } else { Icon::ChevronDown }, pos2(r.max.x - 11.0, cy), 0.75, sp::TEXT_SECONDARY);
                hand(&resp);
                resp.clicked().then_some(Event::OpenDrop(*which))
            }
            Ctl::Slider { frac, value } => {
                let zone = Rect::from_min_size(pos2(x, cy - 6.0), vec2(SLIDER_W, 12.0));
                self.settings_ui.rects.insert(format!("{row:?}/slider"), zone);
                let resp = ui.interact(zone, id, if on { Sense::click_and_drag() } else { Sense::hover() });
                let pointer = resp.interact_pointer_pos().or(resp.hover_pos()).map(|q| ((q.x - zone.min.x) / zone.width()).clamp(0.0, 1.0));
                let pressed = on && (resp.dragged() || resp.is_pointer_button_down_on());
                let shown = if pressed { pointer.unwrap_or(*frac) } else { *frac }.clamp(0.0, 1.0);
                p.rect_filled(Rect::from_min_size(pos2(x, cy - 0.6), vec2(SLIDER_W, 1.2)), CornerRadius::ZERO, dim(sp::SEEK_TRACK, on));
                p.rect_filled(Rect::from_min_size(pos2(x, cy - 0.8), vec2(SLIDER_W * shown, 1.6)), CornerRadius::ZERO, dim(sp::SLIDER_FILL, on));
                p.circle_filled(pos2(x + SLIDER_W * shown, cy), 3.5, dim(sp::SEEK_KNOB, on));
                text(&p, x + SLIDER_W + 11.0, cy + 3.5, value, regular(CTL_FS), dim(sp::TEXT, on), 84.0);
                if on {
                    hand(&resp);
                }
                if !on {
                    None
                } else if resp.drag_stopped() || (resp.clicked() && !resp.dragged()) {
                    pointer.or(Some(shown)).map(Event::SliderDone)
                } else if pressed {
                    pointer.map(Event::SliderMove)
                } else {
                    None
                }
            }
            Ctl::Field => self.sp_settings_name_field(ui, id, Rect::from_min_size(pos2(x, cy - CTL_H / 2.0), vec2(FIELD_W, CTL_H))),
            Ctl::Buttons(buttons) => {
                // `row_view` lists them right to left (Nanofy anchored them at the right edge);
                // here they run left to right from the control column.
                let enabled = on && !(row == Row::Library && self.web_busy && self.web_chain.is_none());
                let mut bx = x;
                let mut out = None;
                for (i, (label, _)) in buttons.iter().enumerate().rev() {
                    let (resp, w) = flat_button(ui, id.with(i), bx, cy, label, enabled);
                    if resp.clicked() {
                        out = Some(Event::Button(i as u8));
                    }
                    bx += w + 6.0;
                }
                if row == Row::Library && self.web_busy {
                    let phase = (ui.input(|i| i.time) * 4.0) as usize % 4;
                    text(&p, bx + 3.0, cy + 3.5, ["", "·", "··", "···"][phase], semibold(CTL_FS), sp::TEXT_TERTIARY, 28.0);
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
                }
                out
            }
            Ctl::Output => {
                match self.output_now() {
                    Some((name, rate)) => {
                        let r1 = text(&p, x, cy + 3.5, &name, regular(CTL_FS), sp::TEXT, (l.cr - x - 63.0).max(56.0));
                        let r2 = text(&p, r1.max.x, cy + 3.5, &format!("  ·  {} kHz", crate::model::fmt_khz(rate)), regular(CTL_FS), sp::TEXT_SECONDARY, 63.0);
                        if let Some(summary) = crate::backend::audio_output().summary(true) {
                            ui.interact(r1.union(r2).expand2(vec2(4.0, 4.0)), id.with("out"), Sense::hover()).on_hover_text(summary);
                        }
                    }
                    None => {
                        text(&p, x, cy + 3.5, t("Aún no ha sonado nada"), regular(CTL_FS), sp::TEXT_SECONDARY, l.cr - x);
                    }
                }
                None
            }
            Ctl::Chevron(_) => {
                // Keyboard shortcuts opens a panel; the rows that open in place show theirs in
                // the gutter.
                if row == Row::Shortcuts {
                    icons::paint(&p, Icon::ChevronRight, pos2(x + 3.0, cy), 0.85, sp::TEXT_SECONDARY);
                }
                None
            }
        }
    }

    /// Where each part of a segmented switch is (`Fps/part/2`), for the control channel.
    fn sp_settings_part_rects(&mut self, row: Row, parts: Vec<Rect>) {
        for (i, r) in parts.into_iter().enumerate() {
            self.settings_ui.rects.insert(format!("{row:?}/part/{i}"), r);
        }
    }

    /// Spotify Connect name: applied on Enter or when the field loses focus.
    fn sp_settings_name_field(&mut self, ui: &mut Ui, id: Id, r: Rect) -> Option<Event> {
        let p = ui.painter().clone();
        p.rect_filled(r, CornerRadius::same(2), sp::FIELD);
        let current = self.settings.device_name.clone();
        let editing = self.settings_ui.name_edit.get_or_insert(current);
        let inner = Rect::from_min_max(pos2(r.min.x + 8.0, r.min.y + 1.0), pos2(r.max.x - 8.0, r.max.y - 1.0));
        let resp = ui.put(
            inner,
            egui::TextEdit::singleline(editing)
                .id(id.with("field"))
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .font(regular(CTL_FS))
                .text_color(sp::TEXT)
                .char_limit(64)
                .vertical_align(egui::Align::Center)
                .desired_width(inner.width()),
        );
        let edge = if resp.has_focus() { sp::SEARCH_FIELD_FOCUS } else { sp::FIELD_EDGE };
        p.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.0, edge), egui::StrokeKind::Middle);
        if resp.lost_focus() {
            return Some(Event::Commit);
        }
        if !resp.has_focus() && self.settings_ui.name_edit.as_deref() == Some(self.settings.device_name.as_str()) {
            // Not being edited: it follows the setting (changed through the control channel, say).
            self.settings_ui.name_edit = None;
        }
        None
    }

    /// The account: picture (initials while there's none), name, plan, and Log out (Log in,
    /// Cancel) in the control column.
    fn sp_settings_profile(&mut self, ui: &mut Ui, l: &mut Lay) {
        let p = ui.painter().clone();
        let y = l.y;
        p.rect_filled(Rect::from_min_size(pos2(l.lx, y), vec2(l.cr - l.lx, 1.0)), CornerRadius::ZERO, sp::LINE);
        let cy = y + 24.0;
        let (title, sub, button) = self.profile_view();
        let logged_in = matches!(self.auth, Auth::LoggedIn { .. });
        let pic = Rect::from_center_size(pos2(l.lx + 14.0, cy), vec2(28.0, 28.0));
        let img = if logged_in {
            let mine = self.my_id().and_then(|id| self.users.get(id)).and_then(|u| u.cover(160)).map(str::to_string);
            mine.or_else(|| self.user.as_ref().and_then(|u| u.cover(160)).map(str::to_string))
        } else {
            None
        };
        match img {
            Some(url) => self.cover_in(ui, Some(&url), pic, 14),
            None => {
                p.circle_filled(pic.center(), 14.0, sp::AVATAR);
                if logged_in {
                    let s = super::artists::initials(&title);
                    let w = text_width(&p, &s, semibold(9.5));
                    text(&p, pic.center().x - w / 2.0, cy + 3.5, &s, semibold(9.5), sp::TEXT, 28.0);
                } else {
                    icons::paint(&p, Icon::Person, pic.center(), 0.7, sp::TEXT_SECONDARY);
                }
            }
        }
        let name = text(&p, l.lx + 38.0, cy - 2.0, &title, semibold(super::FS_HEAD), sp::TEXT, l.cx - l.lx - 50.0);
        if !sub.is_empty() {
            text(&p, l.lx + 38.0, cy + 11.0, &sub, regular(HELP), sp::TEXT_SECONDARY, l.cx - l.lx - 50.0);
        }
        // The picture and the name open your profile.
        if let Some(uid) = self.my_id().filter(|_| logged_in).map(str::to_string) {
            let resp = ui.interact(pic.union(name), Id::new("sp_settings_profile_open"), Sense::click()).on_hover_text(t("Ver mi perfil"));
            hand(&resp);
            if resp.hovered() {
                p.line_segment([pos2(name.min.x, cy + 1.5), pos2(name.max.x, cy + 1.5)], Stroke::new(1.0, sp::TEXT));
            }
            if resp.clicked() {
                self.actions.push(Action::Go(Page::User(uid)));
            }
        }
        if let Some((label, _)) = button {
            let enabled = self.profile_button_enabled();
            if flat_button(ui, Id::new("sp_settings_profile_button"), l.cx, cy, &label, enabled).0.clicked() {
                self.profile_button();
            }
        }
        l.y += 48.0;
        if self.free_account() {
            // Under the profile, in the text color (the palette has no amber).
            for line in wrap(&p, t("Con una cuenta gratuita Spotify no permite reproducir música en clientes externos."), l.cr - l.lx, HELP) {
                text(&p, l.lx, l.y + 3.0, &line, regular(HELP), sp::TEXT, l.cr - l.lx);
                l.y += HELP_LINE;
            }
            l.y += 6.0;
        }
    }

    /// About: SpotPlayer and its version, Check for updates, and under them the update's status
    /// when there's something to say.
    fn sp_settings_app_info(&mut self, ui: &mut Ui, l: &mut Lay) {
        let p = ui.painter().clone();
        let y = l.y;
        p.rect_filled(Rect::from_min_size(pos2(l.lx, y), vec2(l.cr - l.lx, 1.0)), CornerRadius::ZERO, sp::LINE);
        let cy = y + 22.0;
        let current = crate::update::current_version();
        text(&p, l.lx, cy - 1.5, "SpotPlayer", semibold(super::FS_HEAD), sp::TEXT, l.cx - l.lx);
        text(&p, l.lx, cy + 11.0, &tr!("Versión {}", current), regular(HELP), sp::TEXT_SECONDARY, l.cx - l.lx);
        let applying = self.update_applying || self.restart_after_exit.is_some();
        if flat_button(ui, Id::new("sp_settings_check_updates"), l.cx, cy, t("Buscar actualizaciones"), !self.update_busy && !applying).0.clicked() {
            self.check_updates(true);
        }
        l.y += 45.0;

        let Some(view) = about_view(&self.update_stage, self.update.as_ref(), self.update_note.as_ref(), self.update_busy, applying, crate::update::can_self_install(), &current) else {
            return;
        };
        // Saved in the language of the time: translated as it's shown.
        let mut status = crate::i18n::t_message(&view.text);
        if view.waiting {
            let phase = (ui.input(|i| i.time) * 4.0) as usize % 4;
            status.push_str(["", ".", "..", "..."][phase]);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        // Every tone in the text color, errors included (the palette has no red).
        let color = sp::TEXT;
        let detail = view.detail.as_ref().map(|d| wrap(&p, &crate::i18n::t_message(d), l.help_w(0.0), HELP)).unwrap_or_default();
        let h = if detail.is_empty() { ROW_H } else { ROW_HELP_H + HELP_LINE * (detail.len() - 1) as f32 };
        let base = l.y + if detail.is_empty() { 19.5 } else { 18.0 };
        text(&p, l.lx, base, &status, regular(LABEL), color, l.cx - l.lx - 12.0);
        for (i, d) in detail.iter().enumerate() {
            text(&p, l.lx, base + 13.5 + HELP_LINE * i as f32, d, regular(HELP), sp::TEXT_TERTIARY, l.cx - l.lx);
        }
        let bcy = l.y + if detail.len() < 2 { h / 2.0 } else { 21.0 };
        let mut bx = l.cx;
        let mut action = None;
        for (i, b) in [view.primary, view.secondary, view.link].into_iter().flatten().enumerate() {
            let (resp, w) = flat_button(ui, Id::new(("sp_settings_update", i)), bx, bcy, b.0, true);
            if resp.clicked() {
                action = Some(b.1);
            }
            bx += w + 6.0;
        }
        l.y += h;
        if let Some(a) = action {
            let ctx = ui.ctx().clone();
            self.run_update_action(&ctx, a);
        }
    }

    /// Your own developer app, opened: what to do, the Redirect URI with Copy, the Client ID with
    /// Connect my app (Reconnect app and Remove once it's set up).
    fn sp_settings_dev_app(&mut self, ui: &mut Ui, l: &mut Lay) {
        let p = ui.painter().clone();
        let x = l.lx + INDENT;
        l.y += 1.0;
        for line in wrap(&p, t("Crea una app en developer.spotify.com, añádele esta Redirect URI y pega aquí su Client ID."), l.cr - x, HELP) {
            text(&p, x, l.y + 10.0, &line, regular(HELP), sp::TEXT_TERTIARY, l.cr - x);
            l.y += HELP_LINE;
        }
        l.y += 6.0;

        let uri = crate::webauth::PERSONAL_REDIRECT_URI;
        let cy = l.y + ROW_H / 2.0;
        text(&p, x, l.y + 19.5, t("Redirect URI"), regular(CTL_FS), sp::TEXT, l.cx - x - 12.0);
        let ur = text(&p, l.cx, cy + 3.5, uri, theme::mono(CTL_FS), sp::TEXT, l.cr - l.cx);
        if flat_button(ui, Id::new("sp_settings_copy_uri"), ur.max.x + 10.0, cy, t("Copiar"), true).0.clicked() {
            self.actions.push(Action::CopyText(uri.to_string(), "URI"));
        }
        l.y += ROW_H;

        let cy = l.y + ROW_H / 2.0;
        text(&p, x, l.y + 19.5, t("Client ID"), regular(CTL_FS), sp::TEXT, l.cx - x - 12.0);
        let field = Rect::from_min_size(pos2(l.cx, cy - CTL_H / 2.0), vec2(CLIENT_W, CTL_H));
        self.settings_ui.rects.insert("ClientId/field".into(), field);
        p.rect_filled(field, CornerRadius::same(2), sp::FIELD);
        let current = self.settings.client_id.clone();
        let edit = self.settings_ui.client_id_edit.get_or_insert(current);
        let inner = Rect::from_min_max(pos2(field.min.x + 8.0, field.min.y + 1.0), pos2(field.max.x - 6.0, field.max.y - 1.0));
        let resp = ui.put(
            inner,
            egui::TextEdit::singleline(edit)
                .id(Id::new("sp_settings_client_id"))
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .font(theme::mono(CTL_FS))
                .text_color(sp::TEXT)
                .hint_text(egui::RichText::new(t("Client ID (32 caracteres)")).font(regular(CTL_FS)).color(sp::TEXT_TERTIARY))
                .vertical_align(egui::Align::Center)
                .desired_width(inner.width()),
        );
        let edge = if resp.has_focus() { sp::SEARCH_FIELD_FOCUS } else { sp::FIELD_EDGE };
        p.rect_stroke(field, CornerRadius::same(2), Stroke::new(1.0, edge), egui::StrokeKind::Middle);
        let typed = self.settings_ui.client_id_edit.clone().unwrap_or_default();
        let personal = self.api.personal_configured();
        let label = if personal { t("Reconectar app") } else { t("Conectar mi app") };
        let can = self.can_connect_personal(&typed);
        let (connect, w) = flat_button(ui, Id::new("sp_settings_connect_app"), field.max.x + 6.0, cy, label, can);
        if connect.clicked() {
            self.connect_personal_app(typed);
        }
        if personal {
            let busy = self.web_busy;
            if flat_button(ui, Id::new("sp_settings_remove_app"), field.max.x + 12.0 + w, cy, t("Quitar"), !busy).0.clicked() {
                self.remove_personal_app();
            }
        }
        l.y += ROW_H;
    }

    /// Technical information, opened: four lines under the row.
    fn sp_settings_tech_info(&mut self, ui: &mut Ui, l: &mut Lay) {
        let p = ui.painter().clone();
        let x = l.lx + INDENT;
        l.y -= 4.0;
        for line in self.tech_info_lines() {
            text(&p, x, l.y + 10.0, &line, regular(HELP), sp::TEXT_TERTIARY, l.cr - x);
            l.y += HELP_LINE;
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(2));
    }

    /// The open dropdown's menu, under its control: the chosen option checked, one that can't
    /// be chosen grayed with its note.
    fn sp_settings_dropdown(&mut self, ctx: &egui::Context) {
        let Some(which) = self.settings_ui.dropdown else { return };
        let Some(anchor) = self.settings_ui.drop_rects.get(&which).copied() else {
            self.settings_ui.dropdown = None;
            return;
        };
        let options = self.dropdown_options(which);
        // The menus' metrics (TopPlayer's 24.4 rows, 12-point text, 18e); a note adds a line.
        let item_h = |note: bool| super::menu::ITEM + if note { 11.0 } else { 0.0 };
        let h = 2.0 * super::menu::PAD + options.iter().map(|o| item_h(o.3.is_some())).sum::<f32>();
        let accent = which == SettingsDrop::Accent;
        let lead = if accent { 40.0 } else { 24.0 };
        let widest = ctx.fonts_mut(|f| options.iter().map(|o| f.layout_no_wrap(o.0.clone(), regular(super::menu::FS), Color32::WHITE).size().x).fold(0.0f32, f32::max));
        let w = anchor.width().max(widest + lead + 14.0);
        let screen = ctx.content_rect();
        let top = if anchor.max.y + 2.0 + h <= screen.max.y - 4.0 { anchor.max.y + 2.0 } else { (anchor.min.y - 2.0 - h).max(screen.min.y + 4.0) };
        let rect = Rect::from_min_size(pos2(anchor.min.x, top), vec2(w, h));
        let mut chosen = None;
        let mut option_rects = Vec::new();
        egui::Area::new(Id::new("sp_settings_dropdown")).order(egui::Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
            ui.allocate_rect(rect, Sense::click());
            let p = ui.painter().clone();
            for (n, c) in sp::POPUP_SHADOW.iter().enumerate() {
                let n = n as f32;
                p.rect_filled(Rect::from_min_size(pos2(rect.min.x - 2.0 + n, rect.min.y + 2.0 + n), vec2(w + 4.0 - 2.0 * n, h + 2.0)), CornerRadius::same(4), *c);
            }
            p.rect_filled(rect, CornerRadius::same(3), sp::SURFACE_POPUP);
            p.rect_stroke(rect, CornerRadius::same(3), Stroke::new(1.0, sp::POPUP_EDGE), egui::StrokeKind::Inside);
            let pad = super::menu::PAD;
            let mut yy = rect.min.y + pad;
            for (i, (label, on, enabled, note)) in options.iter().enumerate() {
                let ih = item_h(note.is_some());
                let item = Rect::from_min_size(pos2(rect.min.x + pad, yy), vec2(w - 2.0 * pad, ih));
                option_rects.push(item);
                let resp = ui.interact(item, Id::new(("sp_settings_option", i)), if *enabled { Sense::click() } else { Sense::hover() });
                if *enabled && resp.hovered() {
                    p.rect_filled(item, CornerRadius::same(2), sp::MENU_HOVER);
                    hand(&resp);
                }
                let mid = yy + super::menu::ITEM / 2.0;
                if *on {
                    icons::paint(&p, Icon::Tick, pos2(rect.min.x + 13.0, mid), 0.8, sp::TEXT);
                }
                let lx = if accent {
                    let c = sp::ACCENT_PRESETS.get(i).map(|(_, c)| *c).unwrap_or(sp::ACCENT_DEFAULT);
                    p.circle_filled(pos2(rect.min.x + 30.0, mid), 4.5, c);
                    rect.min.x + lead
                } else {
                    rect.min.x + lead
                };
                text(&p, lx, yy + super::menu::BASE, label, regular(super::menu::FS), if *enabled { sp::TEXT } else { sp::TEXT_TERTIARY }, w - lead - 8.0);
                if let Some(n) = note {
                    text(&p, rect.min.x + lead, yy + 30.0, n, regular(HELP), sp::TEXT_TERTIARY, w - lead - 8.0);
                }
                if *enabled && resp.clicked() {
                    chosen = Some(i);
                }
                yy += ih;
            }
        });
        for (i, r) in option_rects.into_iter().enumerate() {
            self.settings_ui.rects.insert(format!("{which:?}/option/{i}"), r);
        }
        let pressed_outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !rect.contains(q) && !anchor.contains(q)));
        if chosen.is_some() || pressed_outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.settings_ui.dropdown = None;
        }
        if let Some(i) = chosen {
            self.choose_dropdown(ctx, which, i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painter() -> (egui::Context, Painter) {
        let ctx = egui::Context::default();
        let mut out = None;
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            out = Some(ui.painter().clone());
        });
        (ctx, out.unwrap())
    }

    /// Help text breaks where the mockups break it: at the character measure, or earlier when the
    /// words are wider than the room.
    #[test]
    fn help_wraps_at_the_mockups_measure() {
        let (_ctx, p) = painter();
        // 396 points at 12.5: 67 characters a line.
        let lines = wrap(&p, "Authorize your account in the browser, once. Spotify is refusing this connection right now.", 396.0, 12.5);
        assert_eq!(lines, ["Authorize your account in the browser, once. Spotify is refusing", "this connection right now."]);
        let lines = wrap(&p, "Downloads new versions in the background; you'll only have to click Restart.", 374.0, 12.5);
        assert_eq!(lines, ["Downloads new versions in the background; you'll only have to", "click Restart."]);
        assert_eq!(wrap(&p, "This is how SpotPlayer appears on your other devices and in Jams.", 396.0, 12.5).len(), 1);
        // A word longer than the room still gets a line of its own.
        assert_eq!(wrap(&p, "a verylongwordthatcannotfit b", 20.0, 12.5), ["a", "verylongwordthatcannotfit", "b"]);
        assert!(wrap(&p, "", 100.0, 12.5).is_empty());
    }

    /// Only the rows that depend on another are indented.
    #[test]
    fn dependent_rows_are_indented() {
        for s in SECTIONS {
            for &r in s.rows {
                let dependent = matches!(r, Row::Loudness | Row::CrossfadeSecs | Row::CrossfadeAlbums | Row::UpdateAuto);
                assert_eq!(indent(r) > 0.0, dependent, "{r:?}");
            }
        }
    }

    /// Every one of Nanofy's 26 settings rows, and SpotPlayer's own Play songs with (18c), Accent
    /// color (18d) and Cover size in song lists (18f), is in a section, so this page draws it.
    #[test]
    fn every_setting_is_placed() {
        let n: usize = SECTIONS.iter().map(|s| s.rows.len()).sum();
        assert_eq!(n, 29);
        assert!(SECTIONS.iter().any(|s| s.tab == 0 && s.rows.contains(&Row::PlayClick)));
        assert!(SECTIONS.iter().any(|s| s.tab == 2 && s.rows.contains(&Row::Accent)));
        assert!(SECTIONS.iter().any(|s| s.tab == 2 && s.rows.contains(&Row::ListCover)));
    }
}

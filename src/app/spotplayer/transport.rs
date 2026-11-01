//! The seek row (progress and volume, ending at the queue dock) and the full-width control bar
//! (transport cells, what's playing, time, format chips, toggles, menu). Locked mockup 01.
//!
//! Seeking: the thumb and the time follow the pointer in the frame that handles it. While the
//! drag goes on, the audio follows too (live scrubbing), one seek at a time: the next goes only
//! once the player has reported where the last one landed, to wherever the pointer is then, so
//! seeks never queue up and the latest position wins. Release seeks to where it ends. Playing on
//! another device, where every seek is a Web API call, it seeks on release only.

use std::time::{Duration, Instant};

use egui::{pos2, vec2, CornerRadius, Id, Rect, Sense, Ui};

use super::super::theme::sp;
use super::super::{Action, App, PlayState, Repeat, SideTab};
use super::icons::{self, Icon};
use super::{clock, hand, regular, text, text_width};
use crate::config::{vol_pct_to_raw, vol_raw_to_pct};

const CELL: f32 = 54.0;
/// A seek whose landing never gets reported (nothing loaded, a dropped event) stops holding up
/// the next one after this long.
const SEEK_LOST: Duration = Duration::from_millis(300);

/// Live scrubbing: the seek in flight and the last position sent.
#[derive(Default)]
pub struct Scrub {
    in_flight: Option<Instant>,
    sent: Option<u32>,
}

impl Scrub {
    /// The player reported a position (`Event::Position`): the seek in flight has landed.
    pub fn landed(&mut self) {
        self.in_flight = None;
    }

    fn ready(&self) -> bool {
        self.in_flight.is_none_or(|t| t.elapsed() >= SEEK_LOST)
    }
}

impl App {
    pub(in crate::app) fn sp_seek_row(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let p = ui.painter().clone();
        let y = r.min.y;
        let dur = self.player.now.as_ref().map(|n| n.duration_ms).unwrap_or(0);

        // Progress.
        let x0 = r.min.x + 18.0;
        let x1 = r.max.x - 192.0;
        let hit = Rect::from_min_max(pos2(x0 - 6.0, y), pos2(x1 + 6.0, r.max.y));
        let resp = ui.interact(hit, Id::new("sp_seek"), if dur > 0 { Sense::click_and_drag() } else { Sense::hover() });
        hand(&resp);
        if dur > 0 && (resp.is_pointer_button_down_on() || resp.dragged()) {
            if let Some(ptr) = resp.interact_pointer_pos() {
                let f = ((ptr.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
                self.seek_drag = Some((f * dur as f32) as u32);
            }
            if let Some(ms) = self.seek_drag {
                if self.player.remote.is_none() && self.sp.scrub.ready() && self.sp.scrub.sent != Some(ms) {
                    self.sp.scrub = Scrub { in_flight: Some(Instant::now()), sent: Some(ms) };
                    self.seek(ms);
                }
                if self.sp.scrub.in_flight.is_some() {
                    // Not every landing comes with a repaint of its own: look again when a lost
                    // one stops counting.
                    ui.ctx().request_repaint_after(SEEK_LOST);
                }
            }
        } else if let Some(ms) = self.seek_drag.take() {
            // Where the drag ended, unless the last live seek already went there.
            if self.sp.scrub.sent != Some(ms) {
                self.seek(ms);
            }
            self.sp.scrub = Scrub::default();
        }
        let pos = self.seek_drag.unwrap_or_else(|| self.player.position());
        let f = if dur > 0 { (pos as f32 / dur as f32).clamp(0.0, 1.0) } else { 0.0 };
        let knob_x = x0 + (x1 - x0) * f;
        p.rect_filled(Rect::from_min_max(pos2(x0, y + 13.0), pos2(x1, y + 15.0)), CornerRadius::ZERO, sp::SEEK_TRACK);
        p.rect_filled(Rect::from_min_max(pos2(x0, y + 12.5), pos2(knob_x, y + 15.5)), CornerRadius::ZERO, sp::ACCENT_PLAYING);
        if dur > 0 {
            p.circle_filled(pos2(knob_x, y + 14.0), 5.5, sp::SEEK_KNOB);
        }

        // Volume: speaker (mute), then the slider; the wheel works over either.
        let vx = r.max.x - 158.0;
        let vw = 140.0;
        let icon_c = pos2(vx - 16.0, y + 14.0);
        let mute = ui.interact(Rect::from_center_size(icon_c, vec2(22.0, 22.0)), Id::new("sp_mute"), Sense::click());
        hand(&mute);
        if mute.clicked() {
            self.toggle_mute();
        }
        let vhit = Rect::from_min_max(pos2(vx - 6.0, y), pos2(vx + vw + 6.0, r.max.y));
        let vresp = ui.interact(vhit, Id::new("sp_volume"), Sense::click_and_drag());
        hand(&vresp);
        if vresp.is_pointer_button_down_on() || vresp.dragged() {
            if let Some(ptr) = vresp.interact_pointer_pos() {
                let raw = vol_pct_to_raw(((ptr.x - vx) / vw).clamp(0.0, 1.0) * 100.0);
                self.volume_drag = Some(raw);
                self.preview_volume(raw);
            }
        } else if let Some(raw) = self.volume_drag.take() {
            self.set_volume(raw);
        }
        if mute.hovered() || vresp.hovered() {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel != 0.0 {
                self.volume_wheel(wheel);
            }
        }
        let vol = self.volume_drag.unwrap_or(self.player.volume);
        let vf = (vol_raw_to_pct(vol) / 100.0).clamp(0.0, 1.0);
        icons::paint(&p, Icon::Volume, icon_c, 0.9, if mute.hovered() { sp::ICON } else { sp::ICON_DIM });
        p.rect_filled(Rect::from_min_max(pos2(vx, y + 13.0), pos2(vx + vw, y + 15.0)), CornerRadius::ZERO, sp::SEEK_TRACK);
        p.rect_filled(Rect::from_min_max(pos2(vx, y + 12.5), pos2(vx + vw * vf, y + 15.5)), CornerRadius::ZERO, sp::ACCENT_PLAYING);
        p.circle_filled(pos2(vx + vw * vf, y + 14.0), 5.5, sp::SEEK_KNOB);
    }

    pub(in crate::app) fn sp_control_bar(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let p = ui.painter().clone();
        let cy = r.center().y;

        // Transport cells: play/pause, stop, previous, next.
        let playing = matches!(self.player.state, PlayState::Playing | PlayState::Loading);
        let cells = [if playing { Icon::Pause } else { Icon::Play }, Icon::Stop, Icon::Prev, Icon::Next];
        for (i, icon) in cells.into_iter().enumerate() {
            let cell = Rect::from_min_size(pos2(r.min.x + CELL * i as f32, r.min.y), vec2(CELL, r.height()));
            let resp = ui.interact(cell, Id::new(("sp_transport", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(cell, CornerRadius::ZERO, sp::SURFACE_CELL);
            }
            hand(&resp);
            if i > 0 {
                p.rect_filled(Rect::from_min_size(pos2(cell.min.x, r.min.y), vec2(1.5, r.height())), CornerRadius::ZERO, sp::DIVIDER);
            }
            icons::paint(&p, icon, cell.center(), 1.0, sp::TEXT);
            if resp.clicked() {
                match i {
                    0 => self.play_pause(),
                    1 => {
                        // Spotify has no stop: pause and go back to the start.
                        if self.player.state == PlayState::Playing {
                            self.play_pause();
                        }
                        self.seek(0);
                    }
                    2 => self.prev(),
                    _ => self.next(),
                }
            }
        }
        p.rect_filled(Rect::from_min_size(pos2(r.min.x + CELL * 4.0, r.min.y), vec2(1.5, r.height())), CornerRadius::ZERO, sp::DIVIDER);

        // What's playing: cover, title, artist · album (the cover and title open the album).
        let mut x = r.min.x + CELL * 4.0 + 16.0;
        if let Some(now) = self.player.now.clone() {
            let cover = Rect::from_min_size(pos2(x, cy - 18.0), vec2(36.0, 36.0));
            self.cover_in(ui, now.cover_url.as_deref(), cover, 0);
            let info = Rect::from_min_max(cover.min, pos2(x + 260.0, cover.max.y));
            let open = ui.interact(info, Id::new("sp_now_open"), Sense::click());
            hand(&open);
            if open.clicked() {
                if let Some(id) = now.album_id.clone() {
                    self.actions.push(Action::Go(super::super::Page::Album(id)));
                }
            }
            text(&p, x + 48.0, cy - 2.0, &now.name, regular(13.5), sp::TEXT, 200.0);
            text(&p, x + 48.0, cy + 15.0, &format!("{} · {}", now.artists_str(), now.album), regular(12.0), sp::TEXT_SECONDARY, 220.0);
            x += 290.0;

            // Time, then the format chips.
            let pos = self.seek_drag.unwrap_or_else(|| self.player.position());
            let now_t = text(&p, x, cy + 5.0, &clock(pos), regular(14.0), sp::TIME, 80.0);
            let total = text(&p, now_t.max.x + 6.0, cy + 5.0, &format!("/  {}", clock(now.duration_ms)), regular(14.0), sp::TIME_TOTAL, 80.0);
            let mut cx = total.max.x + 22.0;
            if let Some(a) = self.player.audio.as_ref().filter(|a| a.uri == now.uri) {
                let codec = if a.codec.to_ascii_lowercase().contains("vorbis") { "OGG".to_string() } else { a.codec.to_uppercase() };
                let chips = [Some(codec), a.kbps.map(|k| format!("{k}k"))];
                for label in chips.into_iter().flatten() {
                    let w = text_width(&p, &label, regular(12.0)) + 14.0;
                    let chip = Rect::from_min_size(pos2(cx, cy - 11.0), vec2(w, 22.0));
                    p.rect_filled(chip, CornerRadius::same(2), sp::CHIP);
                    text(&p, chip.min.x + 7.0, cy + 4.5, &label, regular(12.0), sp::CHIP_TEXT, w);
                    cx += w + 6.0;
                }
            }
        }

        // Right: queue, liked, shuffle, repeat, then the menu cell.
        let rx = r.max.x;
        p.rect_filled(Rect::from_min_size(pos2(rx - CELL, r.min.y), vec2(1.5, r.height())), CornerRadius::ZERO, sp::DIVIDER);
        let menu_cell = Rect::from_min_max(pos2(rx - CELL, r.min.y), r.max);
        let menu = ui.interact(menu_cell, Id::new("sp_menu_cell"), Sense::click());
        if menu.hovered() {
            p.rect_filled(menu_cell, CornerRadius::ZERO, sp::SURFACE_CELL);
        }
        hand(&menu);
        icons::paint(&p, Icon::Menu, menu_cell.center(), 1.0, sp::TEXT);
        if menu.clicked() {
            self.sp.app_menu = if self.sp.app_menu.is_some() { None } else { Some(pos2(rx - 200.0, r.min.y - 4.0 * 30.0 - 8.0)) };
        }

        let liked = self.player.liked == Some(true);
        let repeat_on = self.player.repeat != Repeat::Off;
        // Lit whenever the dock is open, on any of its tabs.
        let queue_open = self.side.is_some();
        let buttons = [
            (rx - CELL - 210.0, Icon::Queue, queue_open),
            (rx - CELL - 168.0, if liked { Icon::Heart } else { Icon::HeartOutline }, liked),
            (rx - CELL - 126.0, Icon::Shuffle, self.player.shuffle),
            (rx - CELL - 84.0, Icon::Repeat, repeat_on),
        ];
        for (bx, icon, on) in buttons {
            let c = pos2(bx, cy);
            let resp = ui.interact(Rect::from_center_size(c, vec2(32.0, 32.0)), Id::new(("sp_toggle", bx as i32)), Sense::click());
            hand(&resp);
            if icon == Icon::Queue && on {
                // The open dock: PotPlayer's lit square.
                p.rect_filled(Rect::from_center_size(c, vec2(26.0, 26.0)), CornerRadius::same(3), sp::ACCENT_PLAYING);
                icons::paint(&p, icon, c, 1.0, sp::SURFACE_CONTROLS);
            } else {
                let color = if on { sp::ACCENT_PLAYING } else if resp.hovered() { sp::TEXT } else { sp::ICON };
                icons::paint(&p, icon, c, 1.0, color);
            }
            if self.player.repeat == Repeat::Track && icon == Icon::Repeat {
                text(&p, bx + 9.0, cy - 5.0, "1", regular(9.0), sp::ACCENT_PLAYING, 10.0);
            }
            if resp.clicked() {
                match icon {
                    Icon::Queue => {
                        if self.side.is_some() {
                            self.side = None;
                        } else {
                            self.toggle_side(SideTab::Queue);
                        }
                    }
                    Icon::Heart | Icon::HeartOutline => {
                        if let Some(id) = self.player.now.as_ref().and_then(|n| n.id.clone()) {
                            self.actions.push(Action::Like(id, !liked));
                        }
                    }
                    Icon::Shuffle => self.toggle_shuffle(),
                    _ => self.cycle_repeat(),
                }
            }
        }
    }
}

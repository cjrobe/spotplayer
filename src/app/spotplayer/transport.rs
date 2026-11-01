//! The seek row (progress and volume, ending at the queue dock) and the full-width control bar
//! (transport cells, what's playing, time, format chips, then liked, shuffle and repeat). Locked
//! mockup 01; since 18b without the queue toggle and the menu cell (37); since 18f what's playing
//! is one line across the free width, the time and chips beside the toggles (02).
//!
//! Seeking: the thumb and the time follow the pointer in the frame that handles it. While the
//! drag goes on, the audio follows too (live scrubbing), one seek at a time: the next goes only
//! once the player has reported where the last one landed, to wherever the pointer is then, so
//! seeks never queue up and the latest position wins. Release seeks to where it ends. Playing on
//! another device, where every seek is a Web API call, it seeks on release only.

use std::time::{Duration, Instant};

use egui::{pos2, vec2, CornerRadius, Id, Rect, Sense, Ui};

use super::super::theme::sp;
use super::super::{Action, App, PlayState, Repeat};
use super::icons::{self, Icon};
use super::{clock, hand, regular, text, text_width};
use crate::config::{vol_pct_to_raw, vol_raw_to_pct};

/// Transport cells on TopPlayer's pitch (84-unit cells and 2-unit dividers × 0.4, 18e).
const CELL: f32 = 34.4;
const CELL_DIV: f32 = 0.8;
/// The right-hand toggles' pitch (66 units).
const TOGGLE_PITCH: f32 = 26.4;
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
        // TopPlayer's seek row (18e): a 1.2 track with a 1.6 fill and a 6.4 thumb, the mute cell (16)
        // and the volume cell (60) at the right end, 9.2 short of the dock.
        let cy = r.center().y;
        let vol_x = r.max.x - 9.2 - 60.0;
        let x0 = r.min.x + 7.2;
        let x1 = vol_x - 16.0 - 4.8;
        let hit = Rect::from_min_max(pos2(x0 - 4.0, y), pos2(x1 + 4.0, r.max.y));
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
        p.rect_filled(Rect::from_min_max(pos2(x0, cy - 0.6), pos2(x1, cy + 0.6)), CornerRadius::ZERO, sp::SEEK_TRACK);
        p.rect_filled(Rect::from_min_max(pos2(x0, cy - 0.8), pos2(knob_x, cy + 0.8)), CornerRadius::ZERO, sp::accent_playing());
        if dur > 0 {
            p.circle_filled(pos2(knob_x, cy), 3.2, sp::SEEK_KNOB);
        }

        // Volume: speaker (mute), then the slider; the wheel works over either.
        let vx = vol_x + 2.4;
        let vw = 54.4;
        let icon_c = pos2(vol_x - 8.0, cy);
        let mute = ui.interact(Rect::from_center_size(icon_c, vec2(16.0, r.height())), Id::new("sp_mute"), Sense::click());
        hand(&mute);
        if mute.clicked() {
            self.toggle_mute();
        }
        let vhit = Rect::from_min_max(pos2(vol_x, y), pos2(vol_x + 60.0, r.max.y));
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
        icons::paint(&p, Icon::Volume, icon_c, 0.55, if mute.hovered() { sp::ICON } else { sp::ICON_DIM });
        p.rect_filled(Rect::from_min_max(pos2(vx, cy - 0.6), pos2(vx + vw, cy + 0.6)), CornerRadius::ZERO, sp::SEEK_TRACK);
        p.rect_filled(Rect::from_min_max(pos2(vx, cy - 0.8), pos2(vx + vw * vf, cy + 0.8)), CornerRadius::ZERO, sp::accent_playing());
        p.circle_filled(pos2(vx + vw * vf, cy), 3.2, sp::SEEK_KNOB);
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
            p.rect_filled(Rect::from_min_size(pos2(cell.max.x - CELL_DIV, r.min.y), vec2(CELL_DIV, r.height())), CornerRadius::ZERO, sp::DIVIDER);
            // Play about 7.8 by 9.6, stop 7.6, previous and next 8 (TopPlayer's glyphs).
            let s = match icon {
                Icon::Stop => 0.585,
                Icon::Prev | Icon::Next => 0.57,
                _ => 0.6,
            };
            icons::paint(&p, icon, cell.center(), s, sp::TEXT);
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

        // Right: liked, shuffle, repeat. Since 18b there's no queue toggle (the dock is never
        // hidden; its rail opens it) and no menu cell (SpotPlayer ˅ in the title bar opens that menu).
        let rx = r.max.x;

        // What's playing (18f): the cover, then one line, the title and the artists after it in
        // the gray, across the free width up to the time; the time and the format chips sit just
        // left of the toggles. The cover and the title open the album, the artists the first artist.
        if let Some(now) = self.player.now.clone() {
            // The chips, right to left, ending 10 short of the toggles.
            let mut cx = rx - 4.0 - TOGGLE_PITCH * 3.0 - 10.0;
            if let Some(a) = self.player.audio.as_ref().filter(|a| a.uri == now.uri) {
                let codec = if a.codec.to_ascii_lowercase().contains("vorbis") { "OGG".to_string() } else { a.codec.to_uppercase() };
                let chips = [a.kbps.map(|k| format!("{k}k")), Some(codec)];
                for label in chips.into_iter().flatten() {
                    let w = text_width(&p, &label, regular(9.2)) + 8.0;
                    let chip = Rect::from_min_size(pos2(cx - w, cy - 6.8), vec2(w, 13.6));
                    p.rect_filled(chip, CornerRadius::same(2), sp::CHIP);
                    text(&p, chip.min.x + 4.0, cy + 3.2, &label, regular(9.2), sp::CHIP_TEXT, w);
                    cx -= w + 4.8;
                }
                cx -= 10.2;
            }
            // The time: placed by the song's length, so it holds still while the position ticks.
            let total = format!("/  {}", clock(now.duration_ms));
            let time_w = text_width(&p, &clock(now.duration_ms), regular(10.0)) + 4.5 + text_width(&p, &total, regular(10.0));
            let time_x = cx - time_w;
            let pos = self.seek_drag.unwrap_or_else(|| self.player.position());
            let now_t = text(&p, time_x, cy + 3.5, &clock(pos), regular(10.0), sp::TIME, 60.0);
            text(&p, now_t.max.x + 4.5, cy + 3.5, &total, regular(10.0), sp::TIME_TOTAL, 60.0);

            let x = r.min.x + CELL * 4.0 + 8.0;
            let cover = Rect::from_min_size(pos2(x, cy - 13.0), vec2(26.0, 26.0));
            self.cover_in(ui, now.cover_url.as_deref(), cover, 0);
            let tx = x + 34.0;
            let room = (time_x - 20.0 - tx).max(0.0);
            let artists = now.artists_str();
            let (title_w, artist_w) = now_line_widths(
                text_width(&p, &now.name, regular(NOW_FS)),
                text_width(&p, NOW_SEP, regular(NOW_FS)),
                if artists.is_empty() { 0.0 } else { text_width(&p, &artists, regular(NOW_FS)) },
                room,
            );
            let by = cy + NOW_FS * 0.35;
            let title = text(&p, tx, by, &now.name, regular(NOW_FS), sp::TEXT, title_w + 1.0);
            let open = ui.interact(Rect::from_min_max(cover.min, pos2(title.max.x.max(cover.max.x), cover.max.y)), Id::new("sp_now_open"), Sense::click());
            hand(&open);
            if open.clicked() {
                if let Some(id) = now.album_id.clone() {
                    self.actions.push(Action::Go(super::super::Page::Album(id)));
                }
            }
            if artist_w > 0.0 {
                let sep = text(&p, title.max.x, by, NOW_SEP, regular(NOW_FS), sp::TEXT_SECONDARY, 40.0);
                let a = text(&p, sep.max.x, by, &artists, regular(NOW_FS), sp::TEXT_SECONDARY, artist_w + 1.0);
                let artist_id = now.artists.iter().find_map(|(_, id)| id.clone());
                if let Some(id) = artist_id {
                    let resp = ui.interact(Rect::from_min_max(pos2(a.min.x, cover.min.y), pos2(a.max.x, cover.max.y)), Id::new("sp_now_artist"), Sense::click());
                    hand(&resp);
                    if resp.clicked() {
                        self.actions.push(Action::Go(super::super::Page::Artist(id)));
                    }
                }
            }
        }

        let liked = self.player.liked == Some(true);
        let repeat_on = self.player.repeat != Repeat::Off;
        // On TopPlayer's 26.4 pitch, 4 in from the edge; glyphs about 12 points.
        let at = |n: f32| rx - 4.0 - TOGGLE_PITCH * (n + 0.5);
        let buttons = [
            (at(2.0), if liked { Icon::Heart } else { Icon::HeartOutline }, liked, 0.85),
            (at(1.0), Icon::Shuffle, self.player.shuffle, 0.55),
            (at(0.0), Icon::Repeat, repeat_on, 0.65),
        ];
        for (bx, icon, on, scale) in buttons {
            let c = pos2(bx, cy);
            let resp = ui.interact(Rect::from_center_size(c, vec2(TOGGLE_PITCH, TOGGLE_PITCH)), Id::new(("sp_toggle", icon_id(icon))), Sense::click());
            hand(&resp);
            let lit = if icon == Icon::Heart { sp::accent_liked() } else { sp::accent_playing() };
            let color = if on { lit } else if resp.hovered() { sp::TEXT } else { sp::ICON };
            icons::paint(&p, icon, c, scale, color);
            if self.player.repeat == Repeat::Track && icon == Icon::Repeat {
                text(&p, bx + 6.0, cy - 3.5, "1", regular(7.0), sp::accent_playing(), 8.0);
            }
            if resp.clicked() {
                match icon {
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

/// The now-playing line's text size (18f, up from two lines at 10) and the separator between the
/// title and the artists.
const NOW_FS: f32 = 12.5;
const NOW_SEP: &str = " · ";
/// The artists keep at least this much before the title gives way.
const ARTIST_MIN: f32 = 60.0;

/// The widths the title and the artists get in `room` (0 for the artists: left out). The artists
/// give way first, down to `ARTIST_MIN` (or their own width if less); then the title. With too
/// little room for both, the title alone.
fn now_line_widths(title: f32, sep: f32, artists: f32, room: f32) -> (f32, f32) {
    if artists <= 0.0 {
        return (title.min(room), 0.0);
    }
    if title + sep + artists <= room {
        return (title, artists);
    }
    let keep = artists.min(ARTIST_MIN);
    if title + sep + keep <= room {
        return (title, room - title - sep);
    }
    let t = room - sep - keep;
    if t >= 60.0 {
        (t, keep)
    } else {
        (title.min(room), 0.0)
    }
}

/// A stable id for a control-bar toggle (the heart changes icon when it's liked).
fn icon_id(icon: Icon) -> u8 {
    match icon {
        Icon::Heart | Icon::HeartOutline => 0,
        Icon::Shuffle => 1,
        _ => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::now_line_widths;

    #[test]
    fn now_line_gives_way_artists_first() {
        // Room for everything.
        assert_eq!(now_line_widths(100.0, 10.0, 80.0, 400.0), (100.0, 80.0));
        // The artists shrink first, the title stays whole.
        assert_eq!(now_line_widths(100.0, 10.0, 200.0, 250.0), (100.0, 140.0));
        // Down to 60 for the artists, then the title shrinks.
        assert_eq!(now_line_widths(300.0, 10.0, 200.0, 250.0), (180.0, 60.0));
        // Short artists keep their own width.
        assert_eq!(now_line_widths(300.0, 10.0, 40.0, 250.0), (200.0, 40.0));
        // Too narrow for both: the title alone.
        assert_eq!(now_line_widths(300.0, 10.0, 200.0, 100.0), (100.0, 0.0));
        // No artists.
        assert_eq!(now_line_widths(300.0, 10.0, 0.0, 250.0), (250.0, 0.0));
    }
}

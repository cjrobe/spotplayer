//! Lyrics, the dock's third tab (slice 18, locked mockup 23). The words come from Nanofy's
//! fetching and timing (`ensure_lyrics`, `Lyrics::current_line`); this draws them.
//!
//! The strip under the tabs names the song, with Follow song at its right. What's been sung is
//! the tertiary gray, the line being sung white and semibold, what's coming the secondary gray.
//! Follow song keeps the line being sung a little above the middle; scrolling turns it off (and
//! the button turns it back on). Following jumps to the next line instead of gliding to it: the
//! window paints once when a line starts (`App::tick` asks for that frame) and not in between.

use egui::{pos2, vec2, CornerRadius, Id, Rect, Sense, Ui};

use super::super::theme::sp;
use super::super::App;
use super::dock::STRIP_H;
use super::{base, hand, regular, semibold, text, text_width, FS_ROW, FS_SMALL};
use crate::model::Lyrics;

/// A line's pitch, the extra gap before a stanza (a blank line), and a wrapped line's next row.
/// (12-point words since 18e, 0.7 of before.)
const LINE: f32 = 21.0;
const STANZA: f32 = 10.0;
const WRAP_ROW: f32 = 15.0;
const SIZE: f32 = 12.0;
/// The words' left edge in the dock.
const INSET: f32 = 14.0;
/// The first baseline under the strip, and how far down the list the line being sung sits.
const FIRST: f32 = 21.0;
const ANCHOR: f32 = 0.40;
/// Lines whose baseline is this close to the list's top or bottom aren't drawn (never half a line).
const CLIP_TOP: f32 = 16.0;
const CLIP_BOTTOM: f32 = 7.0;

/// How a line is drawn, from where the song is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Sung,
    Now,
    Coming,
}

/// Line `i`'s tone with line `current` being sung (`None`: none yet, or no timing).
pub fn tone(i: usize, current: Option<usize>) -> Tone {
    match current {
        Some(c) if i < c => Tone::Sung,
        Some(c) if i == c => Tone::Now,
        _ => Tone::Coming,
    }
}

/// Where each line's first row sits (from the first baseline), and the height of them all.
/// `rows` is how many rows each line wraps to (0 for a blank line, a stanza break).
pub fn line_tops(rows: &[usize]) -> (Vec<f32>, f32) {
    let mut ys = Vec::with_capacity(rows.len());
    let mut y = 0.0;
    for (n, &r) in rows.iter().enumerate() {
        if r == 0 {
            ys.push(y);
            if n > 0 {
                y += STANZA;
            }
            continue;
        }
        ys.push(y);
        y += LINE + WRAP_ROW * (r - 1) as f32;
    }
    (ys, y)
}

/// The scroll that puts line `current`'s baseline at the anchor (`anchor` points under the
/// list's top), kept within the words.
pub fn follow_offset(ys: &[f32], current: Option<usize>, anchor: f32, max_off: f32) -> f32 {
    current.and_then(|c| ys.get(c)).map(|y| (y + FIRST - anchor).clamp(0.0, max_off.max(0.0))).unwrap_or(0.0)
}

#[derive(Default)]
pub struct LyricsState {
    /// The laid-out words: (track, width) they were wrapped for, each line's rows.
    key: (String, i32),
    rows: Vec<Vec<String>>,
}

/// A line's words on rows of at most `w` points (measured in the semibold the line being sung
/// takes, so it never wraps differently when its turn comes).
fn wrap(p: &egui::Painter, s: &str, w: f32) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let trial = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if cur.is_empty() || text_width(p, &trial, semibold(SIZE)) <= w {
            cur = trial;
        } else {
            out.push(std::mem::replace(&mut cur, word.to_string()));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

impl App {
    /// 23: the strip, then the words. `r` is the dock below its tabs.
    pub(super) fn sp_lyrics_tab(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        let w = r.width();
        let strip = Rect::from_min_size(r.min, vec2(w, STRIP_H));
        p.rect_filled(strip, CornerRadius::ZERO, sp::DOCK_SOURCE_BAR);
        let list = Rect::from_min_max(pos2(r.min.x, strip.max.y), r.max);
        let note = |p: &egui::Painter, s: &str| text(p, list.min.x + INSET, list.min.y + FIRST, s, regular(FS_ROW), sp::TEXT_TERTIARY, w - 2.0 * INSET);
        if !self.signed_in() {
            note(&p, "Log in to see the lyrics.");
            return;
        }
        self.ensure_lyrics();
        let Some(now) = self.player.now.clone() else {
            note(&p, "Nothing playing.");
            return;
        };
        let lyrics: Option<Lyrics> = self.lyrics.clone();
        let synced = lyrics.as_ref().is_some_and(|l| l.synced());

        // The song, and Follow song at the right (only for words with timing).
        let label = "Follow song";
        let fw = (text_width(&p, label, regular(9.0)) + 12.0).round();
        let fx = strip.max.x - 4.0 - fw;
        text(&p, strip.min.x + 10.0, base(strip.min.y, STRIP_H, FS_SMALL), &format!("{} · {}", now.name, now.artists_str()), regular(FS_SMALL), sp::TEXT_SECONDARY, if synced { fx - strip.min.x - 14.0 } else { w - 20.0 });
        let follow = self.settings.lyrics_sync && synced;
        if synced {
            let b = Rect::from_min_size(pos2(fx, strip.min.y + 3.0), vec2(fw, 14.0));
            let resp = ui.interact(b, Id::new("sp_lyrics_follow"), Sense::click());
            hand(&resp);
            p.rect_filled(b, CornerRadius::same(2), if follow { sp::TOGGLE_ON } else { sp::DOCK_FIELD });
            let lw = text_width(&p, label, regular(9.0));
            text(&p, b.center().x - lw / 2.0, base(b.min.y, 14.0, 9.0), label, regular(9.0), if follow || resp.hovered() { sp::TEXT } else { sp::TEXT_SECONDARY }, fw);
            if resp.clicked() {
                self.sp_lyrics_set_follow(!follow);
            }
        }

        if self.lyrics_loading {
            note(&p, "Looking for the lyrics…");
            return;
        }
        let Some(lyrics) = lyrics else {
            note(&p, "This song has no lyrics.");
            return;
        };
        self.prefetch_next_lyrics();

        // Laid out once per song and width.
        let key = (lyrics.track_id.clone(), list.width().round() as i32);
        if self.sp.lyrics.key != key {
            self.sp.lyrics.rows = lyrics.lines.iter().map(|l| wrap(&p, l.words.trim(), w - 2.0 * INSET)).collect();
            self.sp.lyrics.key = key;
        }
        let rows = self.sp.lyrics.rows.clone();
        let (ys, total) = line_tops(&rows.iter().map(Vec::len).collect::<Vec<_>>());
        let max_off = (total + FIRST + 14.0 - list.height()).max(0.0);
        let current = if synced { lyrics.current_line(self.player.position()) } else { None };
        if self.lyrics_follow_track != lyrics.track_id {
            self.lyrics_follow_track = lyrics.track_id.clone();
            self.lyrics_offset = 0.0;
            self.lyrics_anim = None;
        }
        // Scrolling turns Follow song off and moves the words.
        let wheel = if ui.rect_contains_pointer(list) { ui.input(|i| i.smooth_scroll_delta.y) } else { 0.0 };
        if wheel != 0.0 {
            if follow {
                self.lyrics_offset = follow_offset(&ys, current, list.height() * ANCHOR, max_off);
                self.sp_lyrics_set_follow(false);
            }
            self.lyrics_offset = (self.lyrics_offset - wheel).clamp(0.0, max_off);
        } else if follow {
            self.lyrics_offset = follow_offset(&ys, current, list.height() * ANCHOR, max_off);
        }
        let off = self.lyrics_offset.round();

        let mut seek = None;
        for (i, line) in rows.iter().enumerate() {
            let base = list.min.y + FIRST + ys[i] - off;
            if line.is_empty() || base + WRAP_ROW * (line.len() as f32 - 1.0) < list.min.y + CLIP_TOP {
                continue;
            }
            if base > list.max.y - CLIP_BOTTOM {
                break;
            }
            let (font, color) = match tone(i, current) {
                Tone::Sung => (regular(SIZE), sp::TEXT_TERTIARY),
                Tone::Now => (semibold(SIZE), sp::LYRIC_NOW),
                Tone::Coming => (regular(SIZE), sp::TEXT_SECONDARY),
            };
            let mut hit = Rect::NOTHING;
            for (k, row) in line.iter().enumerate() {
                let b = base + WRAP_ROW * k as f32;
                if b < list.min.y + CLIP_TOP || b > list.max.y - CLIP_BOTTOM {
                    continue;
                }
                hit = hit.union(text(&p, list.min.x + INSET, b, row, font.clone(), color, w - INSET - 10.0));
            }
            // A click on a line plays from it.
            if synced && hit.is_positive() {
                let resp = ui.interact(hit.expand2(vec2(3.0, 3.0)), Id::new(("sp_lyrics_line", i)), Sense::click());
                hand(&resp);
                if resp.clicked() {
                    seek = Some(lyrics.lines[i].start_ms);
                }
            }
        }
        if let Some(ms) = seek {
            self.seek(ms);
        }
    }

    /// Follow song on or off; kept with the settings, as Nanofy's sync button was.
    fn sp_lyrics_set_follow(&mut self, on: bool) {
        self.settings.lyrics_sync = on;
        self.draft.lyrics_sync = on;
        if !self.ephemeral {
            self.settings.save(&self.paths);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{LyricLine, Lyrics};

    fn sample() -> Lyrics {
        let line = |ms: u32, w: &str| LyricLine { start_ms: ms, words: w.into(), ..Default::default() };
        Lyrics {
            track_id: "t".into(),
            sync_type: "LINE_SYNCED".into(),
            lines: vec![line(1_000, "one"), line(5_000, "two"), line(9_000, ""), line(10_000, "three")],
            provider: String::new(),
        }
    }

    /// The line being sung is the last one started; before the first, none; a stanza break is
    /// a line of its own, so nothing is white while it lasts.
    #[test]
    fn line_timing() {
        let l = sample();
        assert_eq!(l.current_line(500), None);
        assert_eq!(l.current_line(1_000), Some(0));
        assert_eq!(l.current_line(7_000), Some(1));
        assert_eq!(l.current_line(9_500), Some(2));
        assert_eq!(l.current_line(60_000), Some(3));
        let tones: Vec<Tone> = (0..4).map(|i| tone(i, l.current_line(7_000))).collect();
        assert_eq!(tones, vec![Tone::Sung, Tone::Now, Tone::Coming, Tone::Coming]);
        assert!((0..4).all(|i| tone(i, None) == Tone::Coming));
    }

    /// 23's numbers: lines 21 apart, 10 more before a stanza; the tenth line (index 11 here, after
    /// two stanza breaks) at 209, which Follow song puts at the anchor.
    #[test]
    fn follow_keeps_the_line_at_the_anchor() {
        // Four lines, a break, four lines, a break, then the line being sung.
        let rows = [1, 1, 1, 1, 0, 1, 1, 1, 1, 0, 1, 1];
        let (ys, total) = line_tops(&rows);
        assert_eq!(ys[11], 209.0);
        assert_eq!(total, 230.0);
        let anchor = 204.0;
        assert_eq!(follow_offset(&ys, Some(11), anchor, 1_000.0), 26.0);
        // Near the top it stays put; it never scrolls past the words.
        assert_eq!(follow_offset(&ys, Some(1), anchor, 1_000.0), 0.0);
        assert_eq!(follow_offset(&ys, Some(11), anchor, 20.0), 20.0);
        assert_eq!(follow_offset(&ys, None, anchor, 1_000.0), 0.0);
        // A wrapped line takes a short second row.
        assert_eq!(line_tops(&[2, 1]).0, vec![0.0, 36.0]);
    }
}

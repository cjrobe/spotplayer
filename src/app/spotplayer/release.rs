//! The release page (slice 16, locked mockups 21 and 22): an album, single or EP opened as a page,
//! from an album band's cover or a list row on Albums, a cover in a playlist, Open release on the
//! artist page, the playing song in the control bar, or an album in search. One band at page
//! size, drawn by the Albums page's band code (`sp_album_band`) with a 200 point sleeve and the
//! release's facts under it; the title, Play, Shuffle and the save control (a check when it's in
//! your library, + when it isn't) along the top. There is no Download (cut, see SLICES.md).

use egui::{pos2, vec2, CornerRadius, Id, Rect, Sense, Stroke, Ui};

use super::super::theme::sp;
use super::super::{Action, App, PlayTarget};
use super::albums::{band_height, BandFacts, BandOwner, BandStyle};
use super::icons::{self, Icon};
use super::{hand, regular, text};
use crate::api::Req;
use crate::model::Album;

/// The sleeve, the page's size for it (21).
const COVER: f32 = 200.0;
const STYLE: BandStyle = BandStyle { cover: COVER, facts: BandFacts::Release, owner: BandOwner::Release };
/// The toolbar's height; the column header under it.
const TOOLBAR: f32 = 52.0;
const HEADER: f32 = 28.0;

impl App {
    pub(in crate::app) fn sp_release(&mut self, ui: &mut Ui, rect: Rect, id: &str) {
        self.warm_album(id);
        self.request_once(&format!("album:{id}"), Req::Album(id.to_string()));
        // Until its songs arrive, what's known of it already (a saved album, a release on an
        // artist page or in search) draws the band with placeholders where the songs will be.
        let album: Option<Album> = self
            .albums
            .get(id)
            .cloned()
            .or_else(|| self.saved_albums.iter().find(|a| a.id == id).cloned())
            .or_else(|| self.sp.artists.refs.get(id).map(super::artists::album_from_ref));
        let p = ui.painter().clone();
        let left = rect.min.x + 24.0;
        let right = rect.max.x - 24.0;
        let top = rect.min.y;
        let saved = self.saved_albums.iter().any(|a| a.id == id);

        // Toolbar, from the right: the save control, Shuffle, Play; the title at the left.
        let c = pos2(right - 12.0, top + 27.0);
        let b = ui.interact(Rect::from_center_size(c, vec2(28.0, 28.0)), Id::new(("sp_release_save", id)), Sense::click());
        hand(&b);
        if saved {
            p.circle(c, 12.0, sp::SAVED_FILL, Stroke::new(1.4, sp::SAVE_RING));
            icons::paint(&p, Icon::Check, c, 1.0, sp::SAVED_CHECK);
        } else {
            p.circle_stroke(c, 12.0, Stroke::new(1.4, if b.hovered() { sp::SAVE_PLUS } else { sp::SAVE_RING }));
            icons::paint(&p, Icon::Plus, c, 0.75, sp::SAVE_PLUS);
        }
        if b.clicked() && album.is_some() {
            if let Some(a) = album.as_ref().filter(|_| !saved) {
                // Its facts go where Other releases keeps them, so it joins Albums at once.
                self.sp.artists.refs.entry(id.to_string()).or_insert_with(|| a.to_ref());
            }
            self.actions.push(Action::SaveAlbum(id.to_string(), !saved));
        }
        let shuffle = Rect::from_min_size(pos2(right - 40.0 - 84.0, top + 13.0), vec2(84.0, 28.0));
        let play = Rect::from_min_size(pos2(shuffle.min.x - 8.0 - 64.0, top + 13.0), vec2(64.0, 28.0));
        let uri = album.as_ref().map(|a| a.uri.clone()).filter(|u| !u.is_empty());
        for (b, label, icon, shuffled) in [(play, "Play", Icon::Play, false), (shuffle, "Shuffle", Icon::Shuffle, true)] {
            let can = uri.is_some();
            let resp = ui.interact(b, Id::new(("sp_release_play", shuffled)), if can { Sense::click() } else { Sense::hover() });
            if can {
                hand(&resp);
            }
            p.rect_filled(b, CornerRadius::same(2), if can && resp.hovered() { sp::TOGGLE_ON } else { sp::CHIP });
            let color = if can { sp::TEXT } else { sp::ICON_DISABLED };
            icons::paint(&p, icon, pos2(b.min.x + 17.0, b.min.y + 14.0), 0.8, color);
            text(&p, b.min.x + 32.0, b.min.y + 18.5, label, regular(12.5), color, b.width() - 34.0);
            if let (true, Some(uri)) = (resp.clicked(), uri.clone()) {
                self.play(PlayTarget::Context { uri, track_uri: None, index: None, shuffle: shuffled });
            }
        }
        let name = album.as_ref().map(|a| a.name.as_str()).unwrap_or("");
        text(&p, left, top + 32.0, name, regular(18.0), sp::TEXT, (play.min.x - 16.0 - left).max(40.0));

        // Column header: #, Title, the clock, over the songs (as on Albums).
        let lx = left + COVER + 28.0;
        let col_time = right - 34.0;
        let hy = top + TOOLBAR;
        p.rect_filled(Rect::from_min_max(pos2(left, hy + 27.0), pos2(right, hy + 28.0)), CornerRadius::ZERO, sp::LINE);
        text(&p, lx + 6.0, hy + 18.0, "#", regular(11.5), sp::TEXT_TERTIARY, 20.0);
        text(&p, lx + 34.0, hy + 18.0, "Title", regular(11.5), sp::TEXT_TERTIARY, 100.0);
        icons::paint(&p, Icon::Clock, pos2(col_time + 4.0, hy + 14.0), 0.75, sp::TEXT_TERTIARY);

        let Some(album) = album else { return };
        let n = self.sp_album_song_count(&album);
        let list = Rect::from_min_max(pos2(rect.min.x, hy + HEADER), rect.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        child.set_clip_rect(list);
        let cols = (left - rect.min.x, lx - rect.min.x, right - rect.min.x);
        egui::ScrollArea::vertical().id_salt(("sp_release", id)).auto_shrink([false, false]).show(&mut child, |ui| {
            let (band, _) = ui.allocate_exact_size(vec2(rect.width(), band_height(n, COVER)), Sense::hover());
            self.sp_album_band(ui, &album, pos2(rect.min.x, band.min.y), cols, false, STYLE);
        });
    }
}

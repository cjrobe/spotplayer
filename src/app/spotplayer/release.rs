//! The release page (slice 16, locked mockups 21 and 22): an album, single or EP opened as a page,
//! from an album band's cover or a list row on Albums, a cover in a playlist, Open release on the
//! artist page, the playing song in the control bar, or an album in search. One band at page
//! size, drawn by the Albums page's band code (`sp_album_band`) with a 150 point sleeve and the
//! release's facts under it; the title, Play, Shuffle and the save control (a check when it's in
//! your library, + when it isn't) along the top. There is no Download (cut, see SLICES.md).

use egui::{pos2, vec2, CornerRadius, Id, Rect, Sense, Ui};

use super::super::theme::sp;
use super::super::{Action, App, PlayTarget};
use super::albums::{band_height, column_header, BandFacts, BandOwner, BandStyle, CTL_H, CTL_Y, HEADER, TOOLBAR};
use super::icons::Icon;
use super::{flat_face, hand, regular, save_ring, text, FS_PAGE, PAD};
use crate::api::Req;
use crate::model::Album;

/// The sleeve, the page's size for it (21).
const COVER: f32 = 150.0;
const STYLE: BandStyle = BandStyle { cover: COVER, facts: BandFacts::Release, owner: BandOwner::Release };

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
        let left = rect.min.x + PAD;
        let right = rect.max.x - PAD;
        let top = rect.min.y;
        let saved = self.saved_albums.iter().any(|a| a.id == id);

        // Toolbar, from the right: the save control, Shuffle, Play; the title at the left.
        let c = pos2(right - 9.0, top + CTL_Y + CTL_H / 2.0);
        let b = ui.interact(Rect::from_center_size(c, vec2(CTL_H, CTL_H)), Id::new(("sp_release_save", id)), Sense::click());
        hand(&b);
        save_ring(&p, c, 9.0, saved, b.hovered());
        if b.clicked() && album.is_some() {
            if let Some(a) = album.as_ref().filter(|_| !saved) {
                // Its facts go where Other releases keeps them, so it joins Albums at once.
                self.sp.artists.refs.entry(id.to_string()).or_insert_with(|| a.to_ref());
            }
            self.actions.push(Action::SaveAlbum(id.to_string(), !saved));
        }
        let shuffle = Rect::from_min_size(pos2(right - 28.0 - 60.0, top + CTL_Y), vec2(60.0, CTL_H));
        let play = Rect::from_min_size(pos2(shuffle.min.x - 6.0 - 46.0, top + CTL_Y), vec2(46.0, CTL_H));
        let uri = album.as_ref().map(|a| a.uri.clone()).filter(|u| !u.is_empty());
        for (b, label, icon, shuffled) in [(play, "Play", Icon::Play, false), (shuffle, "Shuffle", Icon::Shuffle, true)] {
            let can = uri.is_some();
            let resp = ui.interact(b, Id::new(("sp_release_play", shuffled)), if can { Sense::click() } else { Sense::hover() });
            if can {
                hand(&resp);
            }
            p.rect_filled(b, CornerRadius::same(2), if can && resp.hovered() { sp::TOGGLE_ON } else { sp::CHIP });
            let color = if can { sp::TEXT } else { sp::ICON_DISABLED };
            flat_face(&p, b, icon, label, color);
            if let (true, Some(uri)) = (resp.clicked(), uri.clone()) {
                self.play(PlayTarget::Context { uri, track_uri: None, index: None, shuffle: shuffled });
            }
        }
        let name = album.as_ref().map(|a| a.name.as_str()).unwrap_or("");
        text(&p, left, top + 23.0, name, regular(FS_PAGE), sp::TEXT, (play.min.x - 12.0 - left).max(40.0));

        // Column header: #, Title, the clock, over the songs (as on Albums).
        let lx = left + COVER + 20.0;
        let hy = top + TOOLBAR;
        column_header(&p, left, right, hy, lx);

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

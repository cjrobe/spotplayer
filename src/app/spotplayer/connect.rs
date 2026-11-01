//! The library's connection inside the new frame (slice 8b). Without the Web API authorized,
//! Albums, Liked Songs and Artists have nothing to show, so they say why and offer Connect, Cancel
//! while the sign-in waits on the browser, and the way to the developer-app fallback in Settings.

use egui::{pos2, vec2, CornerRadius, Id, Rect, Sense, Ui};

use super::super::settings_page::Row;
use super::super::theme::sp;
use super::super::{App, Page, LIKED};
use super::{hand, regular, text, text_width};
use crate::api::Req;

/// Settings' Account tab (`settings_page::TABS`).
const ACCOUNT_TAB: u8 = 3;

impl App {
    /// This page has nothing because the library isn't connected (neither Connect with Spotify
    /// nor the user's own developer app).
    pub(in crate::app) fn sp_library_missing(&self) -> bool {
        let empty = match self.page() {
            Page::Albums => self.saved_albums.is_empty(),
            Page::Liked => self.lists.get(LIKED).is_none_or(|l| l.tracks.is_empty()),
            Page::Artists => self.followed_artists.is_empty() && self.saved_albums.is_empty(),
            _ => return false,
        };
        empty && self.signed_in() && !self.api.web_configured() && !self.api.personal_configured()
    }

    pub(in crate::app) fn sp_library_connect(&mut self, ui: &mut Ui, rect: Rect) {
        // Asked for anyway: without either app the session's own token sometimes answers.
        if self.logged_in() {
            self.request_once("albums", Req::SavedAlbums);
            self.request_once("artists", Req::FollowedArtists);
        }
        let p = ui.painter().clone();
        let cx = rect.center().x;
        let mut y = rect.min.y + (rect.height() * 0.36).max(67.0);
        let waiting = self.web_busy;
        let line = if waiting { "Waiting for Spotify in your browser…" } else { "Your Spotify library isn't connected." };
        let font = regular(super::FS_ROW);
        let w = text_width(&p, line, font.clone());
        text(&p, cx - w / 2.0, y, line, font, sp::TEXT_SECONDARY, rect.width() - 32.0);
        y += 16.0;

        // Connect, or Cancel while a sign-in waits. Your own app's sign-in can't be canceled
        // from here (it holds its own browser wait), so it shows only the line.
        let button = match (waiting, self.web_chain.is_some()) {
            (false, _) => Some("Connect with Spotify"),
            (true, true) => Some("Cancel"),
            (true, false) => None,
        };
        if let Some(label) = button {
            let bw = text_width(&p, label, regular(super::FS_SMALL)) + 20.0;
            let b = Rect::from_min_size(pos2(cx - bw / 2.0, y), vec2(bw, 22.0));
            let resp = ui.interact(b, Id::new("sp_library_connect"), Sense::click());
            hand(&resp);
            p.rect_filled(b, CornerRadius::same(2), if resp.hovered() { sp::MENU_HOVER } else { sp::CHIP });
            text(&p, b.min.x + 10.0, super::base(b.min.y, 22.0, super::FS_SMALL), label, regular(super::FS_SMALL), sp::TEXT, bw);
            if resp.clicked() {
                if waiting { self.cancel_web_chain() } else { self.connect_library() }
            }
            y += 22.0;
        }

        // The fallback when Connect with Spotify fails: Settings, Account, Your own developer app.
        let link = "Use your own developer app";
        let font = regular(super::FS_SMALL);
        let lw = text_width(&p, link, font.clone());
        let base = y + 20.0;
        let hit = Rect::from_min_max(pos2(cx - lw / 2.0 - 3.0, base - 11.0), pos2(cx + lw / 2.0 + 3.0, base + 4.0));
        let resp = ui.interact(hit, Id::new("sp_library_dev_app"), Sense::click());
        hand(&resp);
        let color = if resp.hovered() { sp::TEXT } else { sp::TEXT_TERTIARY };
        let r = text(&p, cx - lw / 2.0, base, link, font, color, lw + 1.0);
        if resp.hovered() {
            p.line_segment([pos2(r.min.x, base + 2.0), pos2(r.max.x, base + 2.0)], egui::Stroke::new(1.0, color));
        }
        if resp.clicked() {
            self.draft = self.settings.clone();
            self.settings_ui.open_tab(ACCOUNT_TAB);
            if !self.settings_ui.expanded.contains(&Row::DevApp) {
                self.settings_ui.expanded.push(Row::DevApp);
            }
            self.go(Page::Settings);
        }
    }
}

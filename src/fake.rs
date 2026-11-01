//! `--fake`: SpotPlayer without Spotify. The app opens on the bundled sample catalog (the fictional
//! artists, albums and playlists of the locked mockups, exported by `mockup/export_fixture.py`)
//! and a simulated player. Nothing touches the network or a real account: `Api` answers every
//! request from here (`exec`), `Backend` runs `player` instead of librespot, and covers load from
//! the fixture folder (`image`). The UI is unchanged; it gets the same messages as with Spotify.
//!
//! Flags: `--fake` turns it on; `--fake-dir <dir>` reads another fixture (default: the source
//! tree's `assets/fake`); `--fake-liked <n>` pads Liked Songs to `n` songs for the perf runs;
//! `--fake-profile <name>` uses its own settings folder (two instances side by side);
//! `--fake-albums <n>` pads the saved albums to `n` (big-library runs); `--fake-latency <ms>`
//! delays every answer like a network round trip (on the API threads, never the UI's);
//! `--fake-unconnected` opens with the library not connected: saved albums, liked songs and
//! followed artists come back empty, and Connect waits on a browser that never answers.
//! `--fake-releases <n>` gives the artist that's playing at launch `n` more releases you haven't
//! saved (an artist with a long discography, for the artist page's request batching).
//! `--fake-history <n>` adds `n` older plays to the play log (18d, the History tab's scroll);
//! `--fake-artists <n>` pads the Artists index to `n` (the live library's shape: about half of the
//! added artists followed, the rest there through one saved album each).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Deserialize;
use tokio::sync::mpsc;

use crate::api::{Req, Resp};
use crate::backend::{Cmd, Event};
use crate::bus::{Msg, UiTx};
use crate::model::*;

/// Image URLs that `images.rs` reads from the fixture folder instead of downloading.
pub const SCHEME: &str = "fake:";

static WORLD: OnceLock<World> = OnceLock::new();
/// `--fake-profile <name>`: a second fake instance (the perf script runs two side by side) keeps
/// its settings apart from the first.
static PROFILE: OnceLock<String> = OnceLock::new();
/// `--fake-latency <ms>`: every request waits this long, like a round trip over the network.
static LATENCY: OnceLock<Duration> = OnceLock::new();
/// Extra wait for search requests only, in ms, set through the control channel
/// (`fake_search_latency`): the results page's loading state, and answers arriving out of order.
static SEARCH_LATENCY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn set_search_latency(ms: u64) {
    SEARCH_LATENCY.store(ms, std::sync::atomic::Ordering::Relaxed);
}

/// How long the simulated player takes to report a seek, in ms (`fake_seek_latency`): with it,
/// live scrubbing has a seek in flight to wait on, as with real audio.
static SEEK_LATENCY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn set_seek_latency(ms: u64) {
    SEEK_LATENCY.store(ms, std::sync::atomic::Ordering::Relaxed);
}

/// `--fake-unconnected`: the library isn't connected (see `library_connected`).
static UNCONNECTED: OnceLock<bool> = OnceLock::new();

/// Fake mode's settings folder name, or `None` with Spotify.
pub fn profile() -> Option<String> {
    enabled().then(|| match PROFILE.get() {
        Some(p) => format!("spotplayer-fake-{p}"),
        None => "spotplayer-fake".to_string(),
    })
}

/// Reads the `--fake` flags and loads the fixture. Runs first in `main`, before the settings
/// folders are chosen (`Paths::new` uses separate ones in fake mode).
pub fn init_from_args(args: &[String]) {
    if !args.iter().any(|a| a == "--fake") {
        return;
    }
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned());
    let dir = flag("--fake-dir").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fake")));
    let liked = flag("--fake-liked").and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
    let albums = flag("--fake-albums").and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
    if let Some(ms) = flag("--fake-latency").and_then(|n| n.parse::<u64>().ok()) {
        let _ = LATENCY.set(Duration::from_millis(ms));
    }
    let _ = UNCONNECTED.set(args.iter().any(|a| a == "--fake-unconnected"));
    if let Some(p) = flag("--fake-profile").filter(|p| p.chars().all(|c| c.is_ascii_alphanumeric())) {
        let _ = PROFILE.set(p);
    }
    let releases = flag("--fake-releases").and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
    let artists = flag("--fake-artists").and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
    let history = flag("--fake-history").and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
    match World::load(dir.clone(), liked, albums, releases, artists, history) {
        Ok(w) => {
            let _ = WORLD.set(w);
        }
        Err(e) => {
            eprintln!("--fake: can't load the fixture in {}: {e}", dir.display());
            std::process::exit(2);
        }
    }
}

pub fn enabled() -> bool {
    WORLD.get().is_some()
}

/// Whether the library reads as connected (always, unless `--fake-unconnected`).
pub fn library_connected() -> bool {
    !UNCONNECTED.get().copied().unwrap_or(false)
}

fn world() -> &'static World {
    WORLD.get().expect("fake mode isn't on")
}

/// The catalog's play history as (song, when it played in seconds since 1970): its days and times
/// of day taken from today, here, so TODAY and YESTERDAY stay true whenever it runs.
pub fn history() -> Vec<(Track, u64)> {
    use chrono::{Local, NaiveTime, TimeZone};
    let Some(w) = WORLD.get() else { return Vec::new() };
    let today = Local::now().date_naive();
    w.history
        .iter()
        .filter_map(|h| {
            let t = w.track(&h.track_id)?;
            let time = NaiveTime::parse_from_str(&h.time, "%H:%M").ok()?;
            let day = today - chrono::Days::new(u64::from(h.days_ago));
            let at = Local.from_local_datetime(&day.and_time(time)).earliest()?;
            Some((t, at.timestamp().max(0) as u64))
        })
        .collect()
}

/// The bytes of a fixture picture, for `fake:` URLs.
pub fn image(url: &str) -> Option<Vec<u8>> {
    let rel = url.strip_prefix(SCHEME)?;
    std::fs::read(WORLD.get()?.dir.join(rel)).ok()
}

// ------------------------------------------------------------------------------------------ fixture

#[derive(Deserialize)]
struct Catalog {
    user: CUser,
    artists: Vec<CArtist>,
    albums: Vec<CAlbum>,
    tracks: Vec<CTrack>,
    saved_albums: Vec<CSaved>,
    liked: Vec<CLiked>,
    playlists: Vec<CPlaylist>,
    now_playing: CNow,
    /// What played on this computer: logged at launch when the play log is empty (`history`).
    #[serde(default)]
    history: Vec<CPlayed>,
    /// Synced words by track id: (start in ms, words; an empty line is a stanza break).
    #[serde(default)]
    lyrics: HashMap<String, Vec<(u32, String)>>,
}

#[derive(Deserialize)]
struct CPlayed {
    track_id: String,
    days_ago: u32,
    /// "21:38", local time.
    time: String,
}

#[derive(Deserialize)]
struct CUser {
    id: String,
    name: String,
}

#[derive(Deserialize)]
struct CArtist {
    id: String,
    name: String,
    followed: bool,
    image: String,
}

#[derive(Deserialize)]
struct CAlbum {
    id: String,
    name: String,
    artist_ids: Vec<String>,
    year: u32,
    /// The full release date ("2019-03-08"), where the mockups give one (the release page, 21).
    #[serde(default)]
    released: Option<String>,
    #[serde(default)]
    genres: Vec<String>,
    #[serde(rename = "type")]
    kind: String,
    cover: String,
    tracks: Vec<String>,
    /// 18g: the record label and the P and C lines (the release page's footer, 55-58).
    #[serde(default)]
    record_label: Option<String>,
    #[serde(default)]
    copyrights: Vec<Copyright>,
}

#[derive(Deserialize)]
struct CTrack {
    id: String,
    name: String,
    album_id: String,
    artist_ids: Vec<String>,
    duration_ms: u32,
    track_number: u32,
    /// 18g: the disc it's on, for a release of several (Live at Harbor Hall, 56).
    #[serde(default)]
    disc_number: Option<u32>,
}

#[derive(Deserialize)]
struct CSaved {
    album_id: String,
    #[serde(default)]
    added_at: Option<String>,
}

#[derive(Deserialize)]
struct CLiked {
    track_id: String,
    added_at: String,
}

#[derive(Deserialize)]
struct CPlaylist {
    id: String,
    name: String,
    folder: Option<String>,
    owner: String,
    collaborative: bool,
    tracks: Vec<String>,
    cover_keys: Vec<String>,
}

#[derive(Deserialize)]
struct CNow {
    track_id: String,
    context_id: String,
    position_ms: u32,
    paused: bool,
}

struct World {
    dir: PathBuf,
    user: User,
    tracks: HashMap<String, Track>,
    /// Albums in catalog order, each with its tracks.
    albums: Vec<Album>,
    album_index: HashMap<String, usize>,
    artists: Vec<Artist>,
    followed: Mutex<HashSet<String>>,
    saved_albums: Mutex<Vec<String>>,
    /// When each saved album was saved (the catalog's dates; padding is older).
    album_added: HashMap<String, String>,
    /// (track id, date added), most recent first.
    liked: Mutex<Vec<(String, String)>>,
    /// Playlists with their track ids. SAVE in the queue adds one (`CreatePlaylist`, then
    /// `AddToPlaylist`), so the new playlist shows in the sidebar like a real library write.
    playlists: Mutex<Vec<(Playlist, Vec<String>)>>,
    /// The library's folders; 18f's folder menus change them (nothing reaches Spotify).
    folders: Mutex<Vec<Folder>>,
    start: CNow,
    sim: Mutex<Sim>,
    history: Vec<CPlayed>,
    lyrics: HashMap<String, Lyrics>,
}

fn image_at(path: &str, size: u32) -> Image {
    Image { url: format!("{SCHEME}{path}"), width: Some(size), height: Some(size) }
}

impl World {
    fn load(dir: PathBuf, pad_liked: usize, pad_albums: usize, pad_releases: usize, pad_artists: usize, pad_history: usize) -> Result<Self, String> {
        let text = std::fs::read_to_string(dir.join("catalog.json")).map_err(|e| e.to_string())?;
        let c: Catalog = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let artist_ref = |id: &str| {
            let a = c.artists.iter().find(|a| a.id == id);
            ArtistRef { id: Some(id.to_string()), name: a.map(|a| a.name.clone()).unwrap_or_default(), uri: Some(format!("spotify:artist:{id}")) }
        };
        let album_ref = |a: &CAlbum| AlbumRef {
            id: Some(a.id.clone()),
            name: a.name.clone(),
            uri: Some(format!("spotify:album:{}", a.id)),
            images: vec![image_at(&a.cover, 640)],
            artists: a.artist_ids.iter().map(|id| artist_ref(id)).collect(),
            release_date: Some(a.released.clone().unwrap_or_else(|| a.year.to_string())),
            total_tracks: Some(a.tracks.len() as u32),
            album_type: Some(a.kind.clone()),
        };
        let mut tracks = HashMap::new();
        for t in &c.tracks {
            let album = c.albums.iter().find(|a| a.id == t.album_id).ok_or_else(|| format!("track {} has no album", t.name))?;
            tracks.insert(
                t.id.clone(),
                Track {
                    id: Some(t.id.clone()),
                    uri: format!("spotify:track:{}", t.id),
                    name: t.name.clone(),
                    duration_ms: t.duration_ms,
                    artists: t.artist_ids.iter().map(|id| artist_ref(id)).collect(),
                    album: Some(album_ref(album)),
                    track_number: Some(t.track_number),
                    disc_number: t.disc_number,
                    is_playable: Some(true),
                    kind: Some("track".into()),
                    ..Default::default()
                },
            );
        }
        let mut albums: Vec<Album> = c
            .albums
            .iter()
            .map(|a| {
                let r = album_ref(a);
                let items: Vec<Track> = a.tracks.iter().filter_map(|id| tracks.get(id).cloned()).collect();
                Album {
                    id: a.id.clone(),
                    name: a.name.clone(),
                    uri: format!("spotify:album:{}", a.id),
                    images: r.images,
                    artists: r.artists,
                    release_date: r.release_date,
                    total_tracks: r.total_tracks,
                    album_type: r.album_type,
                    // As precise as the catalog's date: "2019-03-08" is a day, "2021" a year.
                    release_date_precision: a
                        .released
                        .as_deref()
                        .map(|d| ["year", "month", "day"][d.split('-').count().clamp(1, 3) - 1].to_string())
                        .or(Some("year".into())),
                    label: a.record_label.clone(),
                    copyrights: a.copyrights.clone(),
                    genres: a.genres.clone(),
                    tracks: Some(Paging { total: items.len() as u32, items, next: None }),
                    ..Default::default()
                }
            })
            .collect();
        // Padding for the big-library runs: saved albums of 8-14 songs on the catalog's artists and
        // covers, older than the real ones.
        let mut padded: Vec<String> = Vec::new();
        let base = albums.len();
        for n in 0..pad_albums.saturating_sub(c.saved_albums.len()) {
            let model = albums[n % base].clone();
            let id = format!("padalb{n:016}");
            let year = format!("{}", 1990 + n % 35);
            let count = 8 + n % 7;
            let r = AlbumRef {
                id: Some(id.clone()),
                name: format!("Sample Album {}", n + 1),
                uri: Some(format!("spotify:album:{id}")),
                images: model.images.clone(),
                artists: model.artists.clone(),
                release_date: Some(year.clone()),
                total_tracks: Some(count as u32),
                album_type: Some("album".into()),
            };
            let items: Vec<Track> = (0..count)
                .map(|k| {
                    let tid = format!("pt{n:010}{k:010}");
                    let t = Track {
                        id: Some(tid.clone()),
                        uri: format!("spotify:track:{tid}"),
                        name: format!("Track {}", k + 1),
                        duration_ms: 150_000 + ((n * 31 + k * 17) % 120) as u32 * 1000,
                        artists: model.artists.clone(),
                        album: Some(r.clone()),
                        track_number: Some(k as u32 + 1),
                        is_playable: Some(true),
                        kind: Some("track".into()),
                        ..Default::default()
                    };
                    tracks.insert(tid, t.clone());
                    t
                })
                .collect();
            albums.push(Album {
                id: id.clone(),
                name: r.name.clone(),
                uri: format!("spotify:album:{id}"),
                images: r.images.clone(),
                artists: r.artists.clone(),
                release_date: Some(year),
                total_tracks: Some(count as u32),
                album_type: Some("album".into()),
                tracks: Some(Paging { total: count as u32, items, next: None }),
                ..Default::default()
            });
            padded.push(id);
        }
        // A long discography for the artist playing at launch: unsaved albums, singles, EPs and
        // compilations of 1-12 songs, older than the real ones, on the catalog's covers.
        let start_artist = tracks.get(&c.now_playing.track_id).and_then(|t| t.artists.first().cloned());
        for n in 0..if start_artist.is_some() { pad_releases } else { 0 } {
            let model = albums[n % base].clone();
            let artist = vec![start_artist.clone().unwrap_or_default()];
            let id = format!("padrel{n:016}");
            let kind = ["album", "single", "ep", "compilation"][n % 4];
            let count = if kind == "single" { 1 + n % 3 } else { 4 + n % 9 };
            let year = format!("{}", 2011 - (n / 4) as i32 % 60);
            let r = AlbumRef {
                id: Some(id.clone()),
                name: format!("Sample Release {}", n + 1),
                uri: Some(format!("spotify:album:{id}")),
                images: model.images.clone(),
                artists: artist.clone(),
                release_date: Some(year.clone()),
                total_tracks: Some(count as u32),
                album_type: Some(kind.into()),
            };
            let items: Vec<Track> = (0..count)
                .map(|k| {
                    let tid = format!("rt{n:010}{k:010}");
                    let t = Track {
                        id: Some(tid.clone()),
                        uri: format!("spotify:track:{tid}"),
                        name: format!("Track {}", k + 1),
                        duration_ms: 150_000 + ((n * 23 + k * 11) % 120) as u32 * 1000,
                        artists: artist.clone(),
                        album: Some(r.clone()),
                        track_number: Some(k as u32 + 1),
                        is_playable: Some(true),
                        kind: Some("track".into()),
                        ..Default::default()
                    };
                    tracks.insert(tid, t.clone());
                    t
                })
                .collect();
            albums.push(Album {
                id: id.clone(),
                name: r.name.clone(),
                uri: format!("spotify:album:{id}"),
                images: r.images,
                artists: artist,
                release_date: Some(year),
                total_tracks: Some(count as u32),
                album_type: Some(kind.into()),
                tracks: Some(Paging { total: count as u32, items, next: None }),
                ..Default::default()
            });
        }
        let mut artists: Vec<Artist> = c
            .artists
            .iter()
            .map(|a| Artist {
                id: a.id.clone(),
                name: a.name.clone(),
                uri: format!("spotify:artist:{}", a.id),
                images: vec![image_at(&a.image, 320)],
                ..Default::default()
            })
            .collect();
        let mut followed: HashSet<String> = c.artists.iter().filter(|a| a.followed).map(|a| a.id.clone()).collect();
        let mut album_added: HashMap<String, String> = c.saved_albums.iter().filter_map(|s| Some((s.album_id.clone(), s.added_at.clone()?))).collect();
        // Padding for the Artists index (`--fake-artists`): new artists after the catalog's, every
        // other one followed; the rest (and every fourth followed one) with a saved album of eight
        // songs, saved before the catalog's albums.
        let index_now = c
            .artists
            .iter()
            .filter(|a| a.followed || c.saved_albums.iter().any(|s| c.albums.iter().any(|al| al.id == s.album_id && al.artist_ids.contains(&a.id))))
            .count();
        for k in 0..pad_artists.saturating_sub(index_now) {
            let model = &c.artists[k % c.artists.len()];
            let id = format!("padart{k:016}");
            let name = format!("Sample Artist {}", k + 1);
            let artist = ArtistRef { id: Some(id.clone()), name: name.clone(), uri: Some(format!("spotify:artist:{id}")) };
            artists.push(Artist { id: id.clone(), name, uri: format!("spotify:artist:{id}"), images: vec![image_at(&model.image, 320)], ..Default::default() });
            let follows = k % 2 == 0;
            if follows {
                followed.insert(id.clone());
            }
            if follows && k % 4 != 0 {
                continue;
            }
            let aid = format!("padaa{k:017}");
            let shape = albums[k % base].clone();
            let r = AlbumRef {
                id: Some(aid.clone()),
                name: format!("Sample Record {}", k + 1),
                uri: Some(format!("spotify:album:{aid}")),
                images: shape.images.clone(),
                artists: vec![artist.clone()],
                release_date: Some(format!("{}", 1995 + k % 30)),
                total_tracks: Some(8),
                album_type: Some("album".into()),
            };
            let items: Vec<Track> = (0..8)
                .map(|n| {
                    let tid = format!("at{k:010}{n:010}");
                    let t = Track {
                        id: Some(tid.clone()),
                        uri: format!("spotify:track:{tid}"),
                        name: format!("Track {}", n + 1),
                        duration_ms: 150_000 + ((k * 13 + n * 7) % 120) as u32 * 1000,
                        artists: vec![artist.clone()],
                        album: Some(r.clone()),
                        track_number: Some(n as u32 + 1),
                        is_playable: Some(true),
                        kind: Some("track".into()),
                        ..Default::default()
                    };
                    tracks.insert(tid, t.clone());
                    t
                })
                .collect();
            albums.push(Album {
                id: aid.clone(),
                name: r.name.clone(),
                uri: format!("spotify:album:{aid}"),
                images: r.images,
                artists: vec![artist],
                release_date: r.release_date,
                total_tracks: Some(8),
                album_type: Some("album".into()),
                tracks: Some(Paging { total: 8, items, next: None }),
                ..Default::default()
            });
            // Older than the catalog's, a day apart.
            album_added.insert(aid.clone(), (chrono::NaiveDate::from_ymd_opt(2024, 1, 1).unwrap() - chrono::Days::new(k as u64)).to_string());
            padded.push(aid);
        }
        let album_index = albums.iter().enumerate().map(|(i, a)| (a.id.clone(), i)).collect();
        let mut liked: Vec<(String, String)> = c.liked.iter().map(|l| (l.track_id.clone(), l.added_at.clone())).collect();
        // Padding for the perf runs: more liked songs, older than the real ones, on the catalog's albums.
        let mut n = 0;
        while liked.len() < pad_liked {
            let album = &c.albums[n % c.albums.len()];
            let id = format!("pad{:019}", n);
            tracks.insert(
                id.clone(),
                Track {
                    id: Some(id.clone()),
                    uri: format!("spotify:track:{id}"),
                    name: format!("Sample Song {}", n + 1),
                    duration_ms: 150_000 + (n as u32 * 7_919) % 150_000,
                    artists: album.artist_ids.iter().map(|id| artist_ref(id)).collect(),
                    album: Some(album_ref(album)),
                    track_number: Some(1),
                    is_playable: Some(true),
                    kind: Some("track".into()),
                    ..Default::default()
                },
            );
            liked.push((id, "2020-01-01".into()));
            n += 1;
        }
        // `--fake-history <n>`: n more songs played here before the catalog's history, 24 a day
        // from four days back, each its own song (the play log keeps one entry per song).
        let mut history = c.history;
        for k in 0..pad_history {
            let album = &c.albums[k % c.albums.len()];
            let id = format!("hist{:018}", k);
            tracks.insert(
                id.clone(),
                Track {
                    id: Some(id.clone()),
                    uri: format!("spotify:track:{id}"),
                    name: format!("Older Song {}", k + 1),
                    duration_ms: 150_000 + (k as u32 * 6_271) % 150_000,
                    artists: album.artist_ids.iter().map(|id| artist_ref(id)).collect(),
                    album: Some(album_ref(album)),
                    track_number: Some(1),
                    is_playable: Some(true),
                    kind: Some("track".into()),
                    ..Default::default()
                },
            );
            let minutes = 23 * 60 - (k % 24) as u32 * 38;
            history.push(CPlayed { track_id: id, days_ago: 4 + (k / 24) as u32, time: format!("{:02}:{:02}", minutes / 60, minutes % 60) });
        }
        let playlists = c
            .playlists
            .iter()
            .map(|p| {
                let owner_id = if p.owner == c.user.name { c.user.id.clone() } else { format!("user-{}", p.owner.to_lowercase().replace(' ', "-")) };
                let cover = p.cover_keys.first().map(|k| image_at(&format!("covers/{k}.png"), 640));
                (
                    Playlist {
                        id: p.id.clone(),
                        name: p.name.clone(),
                        uri: format!("spotify:playlist:{}", p.id),
                        images: cover.map(|i| vec![i]),
                        owner: Owner { display_name: Some(p.owner.clone()), id: Some(owner_id) },
                        tracks: Some(TracksRef { total: p.tracks.len() as u32 }),
                        public: Some(false),
                        collaborative: Some(p.collaborative),
                        ..Default::default()
                    },
                    p.tracks.clone(),
                )
            })
            .collect();
        let mut folders: Vec<Folder> = Vec::new();
        for p in &c.playlists {
            if let Some(name) = &p.folder {
                match folders.iter_mut().find(|f| &f.name == name) {
                    Some(f) => f.playlists.push(p.id.clone()),
                    None => folders.push(Folder { id: format!("folder-{}", name.to_lowercase()), name: name.clone(), playlists: vec![p.id.clone()] }),
                }
            }
        }
        Ok(Self {
            dir,
            user: User { display_name: Some(c.user.name.clone()), id: c.user.id.clone(), product: Some("premium".into()), images: Vec::new() },
            tracks,
            album_index,
            albums,
            artists,
            followed: Mutex::new(followed),
            album_added,
            saved_albums: Mutex::new(c.saved_albums.iter().map(|s| s.album_id.clone()).chain(padded).collect()),
            liked: Mutex::new(liked),
            playlists: Mutex::new(playlists),
            folders: Mutex::new(folders),
            start: c.now_playing,
            sim: Mutex::new(Sim::default()),
            history,
            lyrics: c
                .lyrics
                .into_iter()
                .map(|(id, lines)| {
                    let lines = lines.into_iter().map(|(start_ms, words)| LyricLine { start_ms, words, ..Default::default() }).collect();
                    (id.clone(), Lyrics { track_id: id, sync_type: "LINE_SYNCED".into(), lines, provider: "SpotPlayer sample".into() })
                })
                .collect(),
        })
    }

    fn track(&self, id: &str) -> Option<Track> {
        self.tracks.get(id).cloned()
    }

    fn album(&self, id: &str) -> Option<&Album> {
        self.album_index.get(id).map(|&i| &self.albums[i])
    }

    fn liked_tracks(&self) -> Vec<Track> {
        let liked = self.liked.lock().unwrap();
        liked
            .iter()
            .filter_map(|(id, at)| {
                let mut t = self.track(id)?;
                t.added_at = Some(at.clone());
                Some(t)
            })
            .collect()
    }

    fn playlist(&self, id: &str) -> Option<(Playlist, Vec<String>)> {
        self.playlists.lock().unwrap().iter().find(|(p, _)| p.id == id).cloned()
    }

    fn playlist_list(&self) -> Vec<Playlist> {
        self.playlists.lock().unwrap().iter().map(|(p, _)| p.clone()).collect()
    }

    fn artist_albums(&self, artist: &str) -> Vec<&Album> {
        self.albums.iter().filter(|a| a.artists.iter().any(|r| r.id.as_deref() == Some(artist))).collect()
    }

    /// The artist's releases by group, newest first, as the real metadata lists them: their own
    /// by type, then someone else's album with one of their songs on it ("appears on").
    fn artist_releases(&self, artist: &str) -> ReleaseGroups {
        let by = |refs: &[ArtistRef]| refs.iter().any(|r| r.id.as_deref() == Some(artist));
        let mut all: Vec<&Album> = self.albums.iter().filter(|a| !a.id.starts_with("padalb")).collect();
        all.sort_by(|a, b| b.release_date.cmp(&a.release_date));
        let mut g = ReleaseGroups::default();
        for a in all {
            let id = a.id.clone();
            if by(&a.artists) {
                match a.album_type.as_deref() {
                    Some("single") | Some("ep") => g.singles.push(id),
                    Some("compilation") => g.compilations.push(id),
                    _ => g.albums.push(id),
                }
            } else if a.tracks.iter().flat_map(|p| &p.items).any(|t| by(&t.artists)) {
                g.appears_on.push(id);
            }
        }
        g
    }

    /// The artist's songs: liked first (most recent first), then the rest of their albums.
    fn artist_tracks(&self, artist: &str) -> Vec<Track> {
        let by = |t: &Track| t.artists.iter().any(|r| r.id.as_deref() == Some(artist));
        let mut out: Vec<Track> = self.liked_tracks().into_iter().filter(by).collect();
        let seen: HashSet<String> = out.iter().filter_map(|t| t.id.clone()).collect();
        for a in &self.albums {
            for t in a.tracks.iter().flat_map(|p| &p.items) {
                if by(t) && !seen.contains(t.id.as_deref().unwrap_or("")) {
                    out.push(t.clone());
                }
            }
        }
        out
    }

    /// The track ids a context plays, by its URI.
    fn context_ids(&self, uri: &str) -> Vec<String> {
        let ids = |ts: Vec<Track>| ts.into_iter().filter_map(|t| t.id).collect::<Vec<_>>();
        if uri.ends_with(":collection") || uri.contains("collection:tracks") {
            return self.liked.lock().unwrap().iter().map(|(id, _)| id.clone()).collect();
        }
        if let Some(id) = uri.strip_prefix("spotify:album:") {
            return self.album(id).map(|a| ids(a.tracks.clone().map(|p| p.items).unwrap_or_default())).unwrap_or_default();
        }
        if let Some(id) = uri.strip_prefix("spotify:playlist:") {
            return self.playlist(id).map(|(_, t)| t.clone()).unwrap_or_default();
        }
        if let Some(id) = uri.strip_prefix("spotify:artist:") {
            return ids(self.artist_tracks(id));
        }
        Vec::new()
    }
}

// ------------------------------------------------------------------------------------------ player

/// The simulated player, shared by `player` (commands) and `exec` (queue and player state).
#[derive(Default)]
struct Sim {
    context: String,
    list: Vec<String>,
    index: usize,
    /// Songs added with Add to queue / Play next, ahead of the rest of the context.
    queued: Vec<String>,
    /// What's playing: from `list`, or a queued song taken out of `queued`.
    current: Option<String>,
    pos_ms: u32,
    /// Set while playing: `pos_ms` was the position at this instant.
    since: Option<Instant>,
    shuffle: bool,
    repeat_context: bool,
    repeat_track: bool,
}

impl Sim {
    fn position(&self) -> u32 {
        self.pos_ms + self.since.map(|t| t.elapsed().as_millis() as u32).unwrap_or(0)
    }
    fn playing(&self) -> bool {
        self.since.is_some()
    }
    fn pause(&mut self) {
        self.pos_ms = self.position();
        self.since = None;
    }
    fn play(&mut self) {
        if self.since.is_none() {
            self.since = Some(Instant::now());
        }
    }
    fn seek(&mut self, ms: u32) {
        self.pos_ms = ms;
        if self.since.is_some() {
            self.since = Some(Instant::now());
        }
    }
    /// Loading a context empties the queue, as Spirc's load does (`clear_next_tracks`); the app
    /// adds back what it keeps (`queue_rebuild`).
    fn load(&mut self, context: String, list: Vec<String>, index: usize) {
        self.queued.clear();
        self.context = context;
        self.index = index.min(list.len().saturating_sub(1));
        self.current = list.get(self.index).cloned();
        self.list = list;
        self.pos_ms = 0;
    }
    /// The next song: a queued one first, then the context. `false` at the end of the context.
    fn advance(&mut self) -> bool {
        self.pos_ms = 0;
        if self.repeat_track {
            return true;
        }
        if !self.queued.is_empty() {
            self.current = Some(self.queued.remove(0));
            return true;
        }
        if self.index + 1 < self.list.len() {
            self.index += 1;
        } else if self.repeat_context && !self.list.is_empty() {
            self.index = 0;
        } else {
            self.since = None;
            return false;
        }
        self.current = self.list.get(self.index).cloned();
        true
    }
    fn back(&mut self) {
        if self.position() > 3000 || self.index == 0 {
            self.seek(0);
            return;
        }
        self.index -= 1;
        self.current = self.list.get(self.index).cloned();
        self.seek(0);
    }
    /// Moves a queued song in front of `before` or, without it, behind `after` (`Spirc::move_next`
    /// for the songs you queued; what isn't queued stays where it is).
    fn move_next(&mut self, uri: &str, before: Option<&str>, after: Option<&str>) {
        let id = |u: &str| u.strip_prefix("spotify:track:").unwrap_or(u).to_string();
        let Some(from) = self.queued.iter().position(|x| *x == id(uri)) else { return };
        let song = self.queued.remove(from);
        let to = match (before, after) {
            (Some(b), _) => self.queued.iter().position(|x| *x == id(b)),
            (None, Some(a)) => self.queued.iter().position(|x| *x == id(a)).map(|i| i + 1),
            _ => None,
        }
        .unwrap_or(from)
        .min(self.queued.len());
        self.queued.insert(to, song);
    }

    /// What comes after the current song: the queued songs, then the rest of the context.
    fn upcoming(&self) -> Vec<String> {
        self.queued.iter().chain(self.list.iter().skip(self.index + 1)).cloned().collect()
    }
}

fn announce(ui: &UiTx, w: &World, sim: &Sim) {
    if let Some(t) = sim.current.as_deref().and_then(|id| w.track(id)) {
        ui.send(Msg::Backend(Event::TrackChanged(NowPlaying::from_track(&t))));
        // What the real player reports for Spotify's top quality, so the format chips show.
        ui.send(Msg::Backend(Event::AudioFormat(AudioInfo {
            uri: t.uri.clone(),
            format: Some("OGG_VORBIS_320".into()),
            codec: "Ogg Vorbis".into(),
            kbps: Some(320),
            sample_rate: 44_100,
            requested_kbps: Some(320),
            ..Default::default()
        })));
    }
    let position_ms = sim.position();
    ui.send(Msg::Backend(if sim.playing() { Event::Playing { position_ms } } else { Event::Paused { position_ms } }));
}

/// Stands in for `backend::run`: signs in a fictional user and plays the catalog on a clock, no audio.
pub async fn player(mut rx: mpsc::UnboundedReceiver<Cmd>, ui: UiTx) {
    let w = world();
    let send = |e: Event| ui.send(Msg::Backend(e));
    send(Event::LoggedIn {
        username: w.user.display_name.clone().unwrap_or_default(),
        device_id: "spotplayer-fake".into(),
        fresh: false,
        generation: 1,
    });
    {
        let mut s = w.sim.lock().unwrap();
        let context = format!("spotify:album:{}", w.start.context_id);
        let list = w.context_ids(&context);
        let index = list.iter().position(|id| *id == w.start.track_id).unwrap_or(0);
        s.load(context, list, index);
        s.pos_ms = w.start.position_ms;
        if !w.start.paused {
            s.play();
        }
        announce(&ui, w, &s);
    }
    send(Event::Volume(52_428));
    send(Event::Shuffle(false));
    send(Event::Repeat { context: false, track: false });
    loop {
        // Wakes only for a command or the end of the song: no ticking, no repaints in between.
        let left = {
            let s = w.sim.lock().unwrap();
            let dur = s.current.as_deref().and_then(|id| w.tracks.get(id)).map(|t| t.duration_ms).unwrap_or(0);
            s.playing().then(|| dur.saturating_sub(s.position()))
        };
        let song_end = async move {
            match left {
                Some(ms) => tokio::time::sleep(Duration::from_millis(ms as u64)).await,
                None => std::future::pending::<()>().await,
            }
        };
        tokio::select! {
            cmd = rx.recv() => {
                let Some(cmd) = cmd else { break };
                let mut s = w.sim.lock().unwrap();
                match cmd {
                    Cmd::Shutdown => {
                        send(Event::ShutdownDone);
                        break;
                    }
                    Cmd::Login { .. } => send(Event::LoggedIn {
                        username: w.user.display_name.clone().unwrap_or_default(),
                        device_id: "spotplayer-fake".into(),
                        fresh: false,
                        generation: 1,
                    }),
                    Cmd::Logout => send(Event::LoggedOut),
                    Cmd::LoadContext { uri, track_uri, index, shuffle, resume, .. } => {
                        let list = w.context_ids(&uri);
                        let at = track_uri
                            .as_deref()
                            .and_then(|u| u.strip_prefix("spotify:track:"))
                            .and_then(|id| list.iter().position(|x| x == id))
                            .or(index.map(|i| i as usize))
                            .unwrap_or(0);
                        s.shuffle = shuffle;
                        s.load(uri, list, at);
                        start(&mut s, resume);
                        announce(&ui, w, &s);
                    }
                    Cmd::LoadTracks { uris, index, shuffle, resume, context, .. } => {
                        let list = uris.iter().filter_map(|u| u.strip_prefix("spotify:track:").map(str::to_string)).collect();
                        s.shuffle = shuffle;
                        s.load(context.unwrap_or_default(), list, index.unwrap_or(0) as usize);
                        start(&mut s, resume);
                        announce(&ui, w, &s);
                    }
                    Cmd::Play => {
                        s.play();
                        announce(&ui, w, &s);
                    }
                    Cmd::Pause => {
                        s.pause();
                        announce(&ui, w, &s);
                    }
                    Cmd::PlayPause => {
                        if s.playing() { s.pause() } else { s.play() }
                        announce(&ui, w, &s);
                    }
                    Cmd::Next { .. } => {
                        if s.advance() {
                            s.play();
                        }
                        announce(&ui, w, &s);
                    }
                    Cmd::Prev => {
                        s.back();
                        announce(&ui, w, &s);
                    }
                    Cmd::Seek(ms) => {
                        count_player("Seek");
                        s.seek(ms);
                        // The player reports where it landed (librespot's `Seeked`), after
                        // `fake_seek_latency` if one is set: live scrubbing waits for this.
                        match SEEK_LATENCY.load(std::sync::atomic::Ordering::Relaxed) {
                            0 => send(Event::Position(ms)),
                            wait => {
                                let ui = ui.clone();
                                tokio::spawn(async move {
                                    tokio::time::sleep(Duration::from_millis(wait)).await;
                                    ui.send(Msg::Backend(Event::Position(ms)));
                                });
                            }
                        }
                    }
                    Cmd::MoveNext { uri, before, after } => {
                        count_player("MoveNext");
                        s.move_next(&uri, before.as_deref(), after.as_deref());
                    }
                    Cmd::Volume(v) => send(Event::Volume(v)),
                    Cmd::Shuffle(on) => {
                        s.shuffle = on;
                        send(Event::Shuffle(on));
                    }
                    Cmd::Repeat { context, track } => {
                        s.repeat_context = context;
                        s.repeat_track = track;
                        send(Event::Repeat { context, track });
                    }
                    // Everything else (warming, crossfade, audio settings, Connect transfers) has
                    // nothing to simulate.
                    _ => {}
                }
            }
            _ = song_end => {
                let mut s = w.sim.lock().unwrap();
                if s.advance() {
                    s.play();
                }
                announce(&ui, w, &s);
            }
        }
    }
}

fn start(s: &mut Sim, resume: Option<u32>) {
    match resume {
        Some(ms) => {
            s.pos_ms = ms;
            s.since = None;
        }
        None => {
            s.since = None;
            s.play();
        }
    }
}

// ------------------------------------------------------------------------------------------ api

/// Stands in for `Client::exec`. Every request gets an answer, so nothing waits forever; what the
/// fixture can't answer is an error the UI already knows how to show.
pub fn exec(req: &Req, ui: &UiTx) -> Result<Resp, String> {
    count(req);
    if let Some(d) = LATENCY.get() {
        std::thread::sleep(*d);
    }
    if matches!(req, Req::Search(_)) {
        let ms = SEARCH_LATENCY.load(std::sync::atomic::Ordering::Relaxed);
        if ms > 0 {
            std::thread::sleep(Duration::from_millis(ms));
        }
    }
    let w = world();
    let tracks_of = |ids: &[String]| ids.iter().filter_map(|id| w.track(id)).collect::<Vec<_>>();
    // Not connected: the library's own lists are empty (playlists come through the session).
    if !library_connected() {
        match req {
            Req::Liked | Req::LikedRecent => return Ok(Resp::Tracks { key: if matches!(req, Req::Liked) { "liked" } else { "liked_recent" }.into(), total: 0, tracks: Vec::new(), done: true }),
            Req::SavedAlbums => return Ok(Resp::SavedAlbums(Vec::new())),
            Req::FollowedArtists => return Ok(Resp::FollowedArtists(Vec::new())),
            _ => {}
        }
    }
    Ok(match req {
        Req::Me => Resp::Me(w.user.clone()),
        Req::User(id) => Resp::User(UserProfile {
            id: id.clone(),
            display_name: if *id == w.user.id { w.user.display_name.clone() } else { None },
            ..Default::default()
        }),
        Req::UserPlaylists(id) => Resp::UserPlaylists { user_id: id.clone(), playlists: Vec::new() },
        Req::Playlists => Resp::Playlists { list: w.playlist_list(), rootlist: false },
        Req::PlaylistsWeb => Resp::PlaylistsWeb(w.playlist_list()),
        Req::Rootlist => Resp::Folders(w.folders.lock().unwrap().clone()),
        Req::PlaylistMeta(id) => Resp::PlaylistMeta(w.playlist(id).map(|(p, _)| p.clone()).ok_or("no such playlist")?),
        Req::PlaylistTracks(id) => {
            let (_, ids) = w.playlist(id).ok_or("no such playlist")?;
            let tracks = tracks_of(&ids);
            Resp::Tracks { key: id.clone(), total: tracks.len() as u32, tracks, done: true }
        }
        Req::Liked => {
            let tracks = w.liked_tracks();
            Resp::Tracks { key: "liked".into(), total: tracks.len() as u32, tracks, done: true }
        }
        Req::LikedRecent => {
            let tracks: Vec<Track> = w.liked_tracks().into_iter().take(100).collect();
            let total = w.liked.lock().unwrap().len() as u32;
            Resp::Tracks { key: "liked_recent".into(), total, tracks, done: true }
        }
        Req::SavedAlbums => {
            let saved = w.saved_albums.lock().unwrap();
            Resp::SavedAlbums(
                saved
                    .iter()
                    .filter_map(|id| w.album(id))
                    .map(|a| Album { tracks: None, added_at: w.album_added.get(&a.id).cloned(), ..a.clone() })
                    .collect(),
            )
        }
        Req::FollowedArtists => {
            let followed = w.followed.lock().unwrap();
            Resp::FollowedArtists(w.artists.iter().filter(|a| followed.contains(&a.id)).cloned().collect())
        }
        Req::Album(id) => Resp::Album(w.album(id).cloned().ok_or("no such album")?),
        Req::Albums(ids) => Resp::Albums(ids.iter().filter_map(|id| w.album(id).cloned()).collect()),
        Req::Artist(id) => Resp::Artist(w.artists.iter().find(|a| &a.id == id).cloned().ok_or("no such artist")?),
        Req::ArtistThumbs(ids) => Resp::ArtistThumbs(w.artists.iter().filter(|a| ids.contains(&a.id)).cloned().collect()),
        Req::ArtistTop(id) => Resp::ArtistTop(w.artist_tracks(id).into_iter().take(10).collect()),
        Req::ArtistAlbums(id) => Resp::ArtistAlbums(w.artist_albums(id).into_iter().map(Album::to_ref).collect()),
        Req::ArtistView(id) => {
            let artist = w.artists.iter().find(|a| &a.id == id).ok_or("no such artist")?;
            let mut view = ArtistView { name: artist.name.clone(), ..Default::default() };
            let mut own: Vec<&Album> = w.artist_albums(id);
            own.sort_by(|a, b| b.release_date.cmp(&a.release_date));
            for a in own {
                match a.album_type.as_deref() {
                    Some("single") | Some("ep") => view.singles.push(a.to_ref()),
                    Some("compilation") => view.compilations.push(a.to_ref()),
                    _ => view.albums.push(a.to_ref()),
                }
            }
            // Appears on: someone else's album with one of this artist's songs.
            for a in &w.albums {
                let theirs = a.artists.iter().any(|r| r.id.as_deref() == Some(id));
                let has_song = a.tracks.iter().flat_map(|p| &p.items).any(|t| t.artists.iter().any(|r| r.id.as_deref() == Some(id)));
                if !theirs && has_song {
                    view.appears_on.push(a.to_ref());
                }
            }
            view.latest = view.albums.first().cloned();
            // As the real one does: the artist's popular songs go out first, on their own, as
            // `ArtistTop` (the page waits for them under "Popular").
            let top: Vec<Track> = w.artist_tracks(id).into_iter().take(10).collect();
            ui.send(Msg::Api(crate::api::ApiResult { req: Req::ArtistTop(id.clone()), result: Ok(Resp::ArtistTop(top)) }));
            Resp::ArtistView { id: id.clone(), view }
        }
        Req::ArtistReleases(id) => Resp::ArtistReleases { id: id.clone(), groups: w.artist_releases(id) },
        Req::ReleaseRefs(ids) => Resp::ReleaseRefs(ids.iter().filter_map(|id| w.album(id)).map(Album::to_ref).collect()),
        Req::TrackInfo(id) => Resp::TrackInfo(w.track(id).ok_or("no such track")?),
        Req::Search(q) => Resp::Search(search(w, q)),
        Req::PlayerState => {
            let s = w.sim.lock().unwrap();
            Resp::PlayerState(Some(PlaybackState {
                device: Some(device()),
                is_playing: s.playing(),
                progress_ms: Some(s.position()),
                item: s.current.as_deref().and_then(|id| w.track(id)),
                shuffle_state: s.shuffle,
                repeat_state: if s.repeat_track { "track" } else if s.repeat_context { "context" } else { "off" }.into(),
                // Without it the app restores just the song, as a one-song list with nothing after it.
                context: (!s.context.is_empty()).then(|| Context { uri: s.context.clone() }),
            }))
        }
        Req::Queue => {
            let s = w.sim.lock().unwrap();
            Resp::Queue(QueueResponse { currently_playing: s.current.as_deref().and_then(|id| w.track(id)), queue: tracks_of(&s.upcoming()) })
        }
        Req::AddToQueue(uri) => {
            let id = uri.strip_prefix("spotify:track:").ok_or("not a track")?;
            w.sim.lock().unwrap().queued.push(id.to_string());
            Resp::Done
        }
        Req::Devices => Resp::Devices(vec![device()]),
        Req::Save(ids) | Req::Unsave(ids) => {
            let saved = matches!(req, Req::Save(_));
            let mut liked = w.liked.lock().unwrap();
            liked.retain(|(id, _)| !ids.contains(id));
            if saved {
                for id in ids.iter().rev() {
                    liked.insert(0, (id.clone(), "2026-10-31".into()));
                }
            }
            Resp::Saved { ids: ids.clone(), saved }
        }
        Req::SaveAlbum(id) | Req::UnsaveAlbum(id) => {
            let saved = matches!(req, Req::SaveAlbum(_));
            let mut list = w.saved_albums.lock().unwrap();
            list.retain(|x| x != id);
            if saved {
                list.insert(0, id.clone());
            }
            Resp::AlbumSaved { id: id.clone(), saved }
        }
        Req::FollowContains { kind, ids } => {
            let followed = w.followed.lock().unwrap();
            Resp::FollowContains { kind, ids: ids.clone(), following: ids.iter().map(|id| followed.contains(id)).collect() }
        }
        Req::Follow { kind, id } | Req::Unfollow { kind, id } => {
            let on = matches!(req, Req::Follow { .. });
            let mut followed = w.followed.lock().unwrap();
            if on {
                followed.insert(id.clone());
            } else {
                followed.remove(id);
            }
            Resp::Followed { kind, id: id.clone(), following: on }
        }
        Req::Recent => Resp::Recent(Vec::new()),
        Req::RecentContexts => Resp::RecentContexts(Vec::new()),
        Req::RecentSearches => Resp::RecentSearches(Vec::new()),
        Req::HomeFeed => Resp::HomeFeed(Vec::new()),
        Req::LastPlayback => Resp::LastPlayback(None),
        Req::SavedShows => Resp::SavedShows(Vec::new()),
        Req::SavedAudiobooks => Resp::SavedAudiobooks(Vec::new()),
        Req::SavedEpisodes => Resp::SavedEpisodes(Vec::new()),
        Req::Lyrics { id, .. } | Req::LyricsPrefetch { id } => Resp::Lyrics(w.lyrics.get(id).cloned()),
        Req::Genres { key } => Resp::Genres { key: key.clone(), genres: Vec::new() },
        Req::LikedGenres { .. } => Resp::LikedGenres { tracks: Vec::new(), names: Vec::new(), pending: 0 },
        Req::JamCurrent => Resp::Jam(None),
        // A new playlist goes to the top of the library, as Spotify puts it; its id is made up.
        Req::CreatePlaylist { user_id, name, description, public, collaborative } => {
            let mut list = w.playlists.lock().unwrap();
            let id = format!("fakenew{:03}", list.len());
            let p = Playlist {
                id: id.clone(),
                name: name.clone(),
                uri: format!("spotify:playlist:{id}"),
                description: Some(description.clone()).filter(|d| !d.is_empty()),
                owner: Owner { display_name: w.user.display_name.clone(), id: Some(user_id.clone()) },
                tracks: Some(TracksRef { total: 0 }),
                public: Some(*public),
                collaborative: Some(*collaborative && !public),
                ..Default::default()
            };
            list.insert(0, (p.clone(), Vec::new()));
            Resp::PlaylistCreated(p)
        }
        Req::AddToPlaylist { id, uris } => {
            let mut list = w.playlists.lock().unwrap();
            let (p, ids) = list.iter_mut().find(|(p, _)| &p.id == id).ok_or("no such playlist")?;
            ids.extend(uris.iter().filter_map(|u| u.strip_prefix("spotify:track:")).map(str::to_string));
            p.tracks = Some(TracksRef { total: ids.len() as u32 });
            Resp::PlaylistChanged(id.clone())
        }
        // 18f: folders and playlist edits change the fake library, as Spotify's rootlist would:
        // a new folder goes to the top, deleting one leaves its playlists in the library.
        Req::FolderCreate { name, playlists } => {
            let mut folders = w.folders.lock().unwrap();
            for f in folders.iter_mut() {
                f.playlists.retain(|p| !playlists.contains(p));
            }
            let id = format!("fakefolder{:03}", folders.len());
            folders.insert(0, Folder { id, name: name.clone(), playlists: playlists.clone() });
            Resp::RootlistChanged
        }
        Req::FolderRename { id, name } => {
            let mut folders = w.folders.lock().unwrap();
            folders.iter_mut().find(|f| &f.id == id).ok_or("no such folder")?.name = name.clone();
            Resp::RootlistChanged
        }
        Req::FolderDelete(id) => {
            let mut folders = w.folders.lock().unwrap();
            let before = folders.len();
            folders.retain(|f| &f.id != id);
            if folders.len() == before {
                return Err("no such folder".into());
            }
            Resp::RootlistChanged
        }
        Req::FolderMove { playlist, folder } => {
            let mut folders = w.folders.lock().unwrap();
            for f in folders.iter_mut() {
                f.playlists.retain(|p| p != playlist);
            }
            if let Some(fid) = folder {
                folders.iter_mut().find(|f| &f.id == fid).ok_or("no such folder")?.playlists.push(playlist.clone());
            }
            Resp::RootlistChanged
        }
        Req::UpdatePlaylist { id, name, description, public, collaborative } => {
            let mut list = w.playlists.lock().unwrap();
            let (p, _) = list.iter_mut().find(|(p, _)| &p.id == id).ok_or("no such playlist")?;
            p.name = name.clone();
            p.description = Some(description.clone()).filter(|d| !d.is_empty());
            if let Some(public) = public {
                p.public = Some(*public);
            }
            p.collaborative = Some(*collaborative && p.public != Some(true));
            Resp::PlaylistChanged(id.clone())
        }
        Req::UnfollowPlaylist(id) => {
            w.playlists.lock().unwrap().retain(|(p, _)| &p.id != id);
            for f in w.folders.lock().unwrap().iter_mut() {
                f.playlists.retain(|p| p != id);
            }
            Resp::PlaylistChanged(id.clone())
        }
        Req::SetPlaylistImage { id, .. } => Resp::PlaylistChanged(id.clone()),
        Req::WarmMeta(_) | Req::SaveRecentSearches(_) | Req::RemoveRecentSearches(_) | Req::RemoveFromPlaylist { .. } => Resp::Done,
        other => return Err(format!("not in the sample catalog ({other:?})")),
    })
}

fn device() -> Device {
    Device { id: Some("spotplayer-fake".into()), name: "SpotPlayer".into(), is_active: true, kind: "Computer".into(), volume_percent: Some(80) }
}

/// Case-insensitive substring search over the catalog. Songs that start with the query come
/// first, then liked ones, then catalog order.
fn search(w: &World, q: &str) -> SearchResult {
    let q = q.trim().to_lowercase();
    let hit = |s: &str| !q.is_empty() && s.to_lowercase().contains(&q);
    let liked: HashSet<String> = w.liked.lock().unwrap().iter().map(|(id, _)| id.clone()).collect();
    // Spotify ranks by popularity; the fixture stands in with: the name starting with the query,
    // then songs you like, then songs by artists you follow, then catalog order.
    let followed = w.followed.lock().unwrap().clone();
    let mut songs: Vec<(bool, bool, bool, usize, Track)> = Vec::new();
    for (ai, a) in w.albums.iter().enumerate() {
        for (ti, t) in a.tracks.iter().flat_map(|p| &p.items).enumerate() {
            if hit(&t.name) {
                let id = t.id.clone().unwrap_or_default();
                let by_followed = t.artists.iter().any(|r| r.id.as_ref().is_some_and(|id| followed.contains(id)));
                songs.push((!t.name.to_lowercase().starts_with(&q), !liked.contains(&id), !by_followed, ai * 1000 + ti, t.clone()));
            }
        }
    }
    songs.sort_by_key(|(a, b, f, c, _)| (*a, *b, *f, *c));
    let tracks: Vec<Track> = songs.into_iter().map(|(.., t)| t).take(20).collect();
    let albums: Vec<Option<AlbumRef>> = w.albums.iter().filter(|a| hit(&a.name)).map(|a| Some(a.to_ref())).collect();
    let artists: Vec<Option<Artist>> = w.artists.iter().filter(|a| hit(&a.name)).cloned().map(Some).collect();
    let playlists: Vec<Option<Playlist>> = w.playlist_list().into_iter().filter(|p| hit(&p.name)).map(Some).collect();
    SearchResult {
        tracks: Some(Paging { total: tracks.len() as u32, items: tracks, next: None }),
        albums: Some(Paging { total: albums.len() as u32, items: albums, next: None }),
        artists: Some(Paging { total: artists.len() as u32, items: artists, next: None }),
        playlists: Some(Paging { total: playlists.len() as u32, items: playlists, next: None }),
        ..Default::default()
    }
}

/// Requests answered, by kind ("Album", "Albums", "Liked"…): the perf script reads them through
/// the control channel's `fake_stats` to see how many requests a scenario sends.
static COUNTS: Mutex<Option<HashMap<String, usize>>> = Mutex::new(None);

fn count(req: &Req) {
    let debug = format!("{req:?}");
    let kind = debug.split(['(', ' ', '{']).next().unwrap_or("").to_string();
    *COUNTS.lock().unwrap().get_or_insert_with(HashMap::new).entry(kind).or_insert(0) += 1;
}

/// Player commands counted with the requests (as `player:<name>`), e.g. how many seeks a drag sent.
fn count_player(name: &str) {
    *COUNTS.lock().unwrap().get_or_insert_with(HashMap::new).entry(format!("player:{name}")).or_insert(0) += 1;
}

pub fn stats() -> serde_json::Value {
    serde_json::to_value(COUNTS.lock().unwrap().clone().unwrap_or_default()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::Sim;

    fn sim(queued: &[&str]) -> Sim {
        Sim { queued: queued.iter().map(|s| s.to_string()).collect(), ..Default::default() }
    }

    /// `MoveNext` reorders the songs you queued, as the queue's move buttons ask.
    #[test]
    fn move_next_reorders_the_queue() {
        let mut s = sim(&["a", "b", "c"]);
        s.move_next("spotify:track:c", Some("spotify:track:a"), None);
        assert_eq!(s.queued, ["c", "a", "b"]);
        s.move_next("spotify:track:c", None, Some("spotify:track:b"));
        assert_eq!(s.queued, ["a", "b", "c"]);
        s.move_next("spotify:track:x", Some("spotify:track:a"), None);
        assert_eq!(s.queued, ["a", "b", "c"]);
    }

    /// Loading a context empties the queue, as Spirc's load does.
    #[test]
    fn load_clears_the_queue() {
        let mut s = sim(&["a"]);
        s.load("spotify:album:x".into(), vec!["t1".into(), "t2".into()], 0);
        assert!(s.queued.is_empty());
    }
}

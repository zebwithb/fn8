//! The separate sound tracks of a clip (WP-A4, `design/v2/spec.md` sections 6.13 and 13.4).
//!
//! The clip for Discord keeps one mixed AAC track. Next to it, `<clip name>.tracks.m4a` holds
//! one AAC track for each source that was on: [`TrackId::Game`], [`TrackId::Discord`] and
//! [`TrackId::Mic`], in this order. A source that was off has no track.
//!
//! Rules of the file:
//!
//! - Each track has the same time zero as the video of the MP4 (an edit list moves a track
//!   that starts later).
//! - The `handler_name` of a track (its title in FFmpeg and in players) is its [`TrackId::title`].
//! - The file metadata [`GAIN_METADATA_KEY`] holds the loudness gain in dB that
//!   `audio.normalize` applied to the mix (`0` when it applied none). The tracks hold the
//!   sound before this gain: the sum of the tracks with this gain gives the mix.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The end of the file name of the tracks file: `<clip name>.tracks.m4a`.
pub const TRACKS_SUFFIX: &str = ".tracks.m4a";

/// The file metadata key of the loudness gain in dB (a decimal number, for example `+3.50`).
pub const GAIN_METADATA_KEY: &str = "fn8_gain_db";

/// The lowest level in dB that a level reading gives. Silence reads as this value.
pub const LEVEL_FLOOR_DB: f32 = -96.0;

/// The tracks file of the clip at `clip`: `<folder>\<clip name>.tracks.m4a`.
pub fn tracks_path(clip: &Path) -> PathBuf {
    let stem = clip.file_stem().unwrap_or_default();
    let mut name = stem.to_os_string();
    name.push(TRACKS_SUFFIX);
    clip.with_file_name(name)
}

/// True if the file name of `path` ends with [`TRACKS_SUFFIX`] (any letter case).
pub fn is_tracks_path(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        n.len() > TRACKS_SUFFIX.len()
            && n.is_char_boundary(n.len() - TRACKS_SUFFIX.len())
            && n[n.len() - TRACKS_SUFFIX.len()..].eq_ignore_ascii_case(TRACKS_SUFFIX)
    })
}

/// One source of the clip sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackId {
    /// The game (process loopback), or all system audio when fn8 records system audio.
    Game,
    /// The voice of the running Discord clients.
    Discord,
    /// The microphone.
    Mic,
}

impl TrackId {
    /// All tracks in the order of the file and of the editor lanes.
    pub const ALL: [TrackId; 3] = [TrackId::Game, TrackId::Discord, TrackId::Mic];

    /// The track title in the file and in the editor: `Game`, `Discord` or `Mic`.
    pub const fn title(self) -> &'static str {
        match self {
            TrackId::Game => "Game",
            TrackId::Discord => "Discord",
            TrackId::Mic => "Mic",
        }
    }

    /// The track with the title `title`, or `None`.
    pub fn from_title(title: &str) -> Option<TrackId> {
        TrackId::ALL.into_iter().find(|id| id.title() == title)
    }

    /// The channels of the track: stereo for the game and Discord, mono for the microphone.
    pub const fn channels(self) -> u16 {
        match self {
            TrackId::Game | TrackId::Discord => 2,
            TrackId::Mic => 1,
        }
    }

    /// The AAC bitrate of the track in bits per second.
    pub const fn bitrate(self) -> u32 {
        match self {
            TrackId::Game | TrackId::Discord => 96_000,
            TrackId::Mic => 64_000,
        }
    }

    /// The position in [`TrackId::ALL`].
    pub const fn index(self) -> usize {
        match self {
            TrackId::Game => 0,
            TrackId::Discord => 1,
            TrackId::Mic => 2,
        }
    }
}

/// One track of the tracks file, as `ClipMeta::tracks` lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackInfo {
    /// The source.
    pub id: TrackId,
    /// The title in the file (`Game`, `Discord` or `Mic`).
    pub title: String,
    /// The channels in the file: 1 or 2.
    pub channels: u16,
}

impl TrackInfo {
    /// The track `id` with its title and `channels`.
    pub fn new(id: TrackId, channels: u16) -> TrackInfo {
        TrackInfo {
            id,
            title: id.title().to_string(),
            channels,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tracks_file_sits_next_to_its_clip() {
        let clip = Path::new(r"C:\clips\Overwatch\Overwatch 2026-12-05 21-30-33 (2).mp4");
        assert_eq!(
            tracks_path(clip),
            Path::new(r"C:\clips\Overwatch\Overwatch 2026-12-05 21-30-33 (2).tracks.m4a")
        );
        assert!(is_tracks_path(&tracks_path(clip)));
        assert!(is_tracks_path(Path::new("A.TRACKS.M4A")));
        assert!(!is_tracks_path(clip));
        assert!(!is_tracks_path(Path::new("A.m4a")));
        assert!(!is_tracks_path(Path::new(".tracks.m4a")));
    }

    #[test]
    fn ids_titles_and_json_names() {
        for id in TrackId::ALL {
            assert_eq!(TrackId::from_title(id.title()), Some(id));
            assert_eq!(TrackId::ALL[id.index()], id);
        }
        assert_eq!(TrackId::from_title("Mix"), None);
        let info = TrackInfo::new(TrackId::Mic, 1);
        let json = serde_json::to_string(&info).unwrap();
        assert_eq!(json, r#"{"id":"mic","title":"Mic","channels":1}"#);
    }
}

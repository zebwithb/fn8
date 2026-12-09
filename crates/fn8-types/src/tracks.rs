//! The separate sound tracks of a clip (WP-A4, `design/v2/spec.md` sections 6.13 and 13.4).
//!
//! The clip for Discord keeps one mixed AAC track. Next to it, `<clip name>.tracks.m4a` holds
//! one AAC track for each source that was on: [`TrackId::Game`], [`TrackId::Discord`],
//! [`TrackId::Music`] and [`TrackId::Mic`], in this order. A source that was off has no track.
//! A reader matches the tracks by their title, never by their position: files from before
//! WP-A6 have no `Music` track.
//!
//! Rules of the file:
//!
//! - Each track has the same time zero as the video of the MP4 (an edit list moves a track
//!   that starts later).
//! - The `handler_name` of a track (its title in FFmpeg and in players) is its [`TrackId::title`].
//! - The file metadata [`GAIN_METADATA_KEY`] holds the gain in dB of the whole mix: the
//!   loudness gain that `audio.normalize` applied, or the mix gain of `audio.balance` (`0`
//!   when no gain applied).
//! - The file metadata [`TrackId::gain_key`] of a track holds the gain in dB that
//!   `audio.balance` applied to this track before the mix. A file without this key has the
//!   gain `0` for this track: each file from before `audio.balance`, and each clip that was
//!   saved with it off.
//! - The tracks hold the sound before each gain. The sum of the tracks, each with its own
//!   gain, with the gain of the mix, gives the mix. With `audio.balance` the mix also went
//!   through the limiter of the export at -1 dBFS. The sum is then equal to the mix outside
//!   the few samples that the limiter changed.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The end of the file name of the tracks file: `<clip name>.tracks.m4a`.
pub const TRACKS_SUFFIX: &str = ".tracks.m4a";

/// The file metadata key of the gain of the whole mix in dB (a decimal number, for example
/// `+3.50`).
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
    /// The game (process loopback). In a clip without a game (Desktop), every app that is not
    /// Discord, a music app or fn8; on Windows without process loopback, all system audio.
    Game,
    /// The voice of the running Discord clients.
    Discord,
    /// The running music apps and browsers (WP-A6). The owner (2026-12-06): "in one of recent
    /// clips i could tell game audio, discord audio and music audio were all getting
    /// recorded, but i would like to split them all".
    Music,
    /// The microphone.
    Mic,
}

impl TrackId {
    /// All tracks in the order of the file and of the editor lanes.
    pub const ALL: [TrackId; 4] = [
        TrackId::Game,
        TrackId::Discord,
        TrackId::Music,
        TrackId::Mic,
    ];

    /// The track title in the file and in the editor: `Game`, `Discord`, `Music` or `Mic`.
    pub const fn title(self) -> &'static str {
        match self {
            TrackId::Game => "Game",
            TrackId::Discord => "Discord",
            TrackId::Music => "Music",
            TrackId::Mic => "Mic",
        }
    }

    /// The track with the title `title`, or `None`.
    pub fn from_title(title: &str) -> Option<TrackId> {
        TrackId::ALL.into_iter().find(|id| id.title() == title)
    }

    /// The channels of the track: stereo for the game, Discord and music, mono for the
    /// microphone.
    pub const fn channels(self) -> u16 {
        match self {
            TrackId::Game | TrackId::Discord | TrackId::Music => 2,
            TrackId::Mic => 1,
        }
    }

    /// The AAC bitrate of the track in bits per second.
    pub const fn bitrate(self) -> u32 {
        match self {
            TrackId::Game | TrackId::Discord | TrackId::Music => 96_000,
            TrackId::Mic => 64_000,
        }
    }

    /// The position in [`TrackId::ALL`].
    pub const fn index(self) -> usize {
        match self {
            TrackId::Game => 0,
            TrackId::Discord => 1,
            TrackId::Music => 2,
            TrackId::Mic => 3,
        }
    }

    /// The file metadata key of the gain in dB that `audio.balance` applied to this track
    /// before the mix (a decimal number, for example `+28.40`): [`GAIN_METADATA_KEY`], `_`
    /// and the JSON name of the track.
    pub const fn gain_key(self) -> &'static str {
        match self {
            TrackId::Game => "fn8_gain_db_game",
            TrackId::Discord => "fn8_gain_db_discord",
            TrackId::Music => "fn8_gain_db_music",
            TrackId::Mic => "fn8_gain_db_mic",
        }
    }
}

/// One track of the tracks file, as `ClipMeta::tracks` lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackInfo {
    /// The source.
    pub id: TrackId,
    /// The title in the file (`Game`, `Discord`, `Music` or `Mic`).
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
        assert_eq!(TrackId::from_title("Music"), Some(TrackId::Music));
        let mut sorted = TrackId::ALL;
        sorted.sort();
        assert_eq!(
            sorted,
            TrackId::ALL,
            "Ord is the file order (TrackRing sorts by it)"
        );
        assert_eq!(
            serde_json::to_string(&TrackId::Music).unwrap(),
            r#""music""#
        );
        let info = TrackInfo::new(TrackId::Mic, 1);
        let json = serde_json::to_string(&info).unwrap();
        assert_eq!(json, r#"{"id":"mic","title":"Mic","channels":1}"#);
        for id in TrackId::ALL {
            let name = serde_json::to_string(&id).unwrap();
            assert_eq!(
                id.gain_key(),
                format!("{GAIN_METADATA_KEY}_{}", name.trim_matches('"'))
            );
        }
    }
}

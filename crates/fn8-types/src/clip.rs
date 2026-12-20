//! Metadata of one saved clip. The MP4 file is the source of truth. The library
//! index (`fn8-library`) stores this record next to it.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::tracks::TrackInfo;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipMeta {
    pub path: PathBuf,
    /// Executable or display name of the game.
    pub game: String,
    /// Creation time, Unix milliseconds (UTC).
    pub created_unix_ms: i64,
    pub duration_ms: u32,
    /// Size of the MP4 file. The tracks file is not counted.
    pub bytes: u64,
    /// The limit the clip was made for, if any.
    pub limit_bytes: Option<u64>,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub favorite: bool,
    /// User title. `None` shows the game name. The UI shows the file name in the tooltip.
    pub title: Option<String>,
    /// The tracks of `<clip name>.tracks.m4a` (`crate::tracks`) in file order. Empty when
    /// the clip has no tracks file (a clip from before WP-A4, or an export).
    #[serde(default)]
    pub tracks: Vec<TrackInfo>,
    /// The presses of the mark key (WP-MD6) inside the clip, as milliseconds from the first
    /// video frame of the file, in time order. The editor shows a tick at each. Empty for a
    /// clip without a press, a clip from before WP-MD6, and an export.
    #[serde(default)]
    pub bookmarks: Vec<u32>,
}

//! The list `Highlights` in the window (WP-AC8, `design/v2/spec.md` section 20): the data of
//! the cards, the cap meter, the games with a detector, and the file holds of "In use".
//!
//! The recorder (`fn8.exe`) saves, replaces and expires the clips of the list in its own
//! process, on the same index (`fn8_library`, section "The list Highlights"). The app reads
//! the list, keeps clips, and tells the library when the user uses a clip
//! ([`fn8_library::Library::touch`]). A card can go away at any moment: a call for a clip that
//! is gone gives [`crate::BackendError::NotFound`].

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use fn8_types::config::{Config, SizeRule};
use fn8_types::highlight::{HighlightKind, HighlightLabel, HighlightMark};
use serde::{Deserialize, Serialize};

/// `Expires next` marks the clips that the cap takes when this many more clips arrive
/// (`design/v2/spec.md` section 20.5, "The cap", rule 6).
pub const EXPIRES_ROOM_CLIPS: u64 = 5;

/// The 2 lists of the library (section 20.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipList {
    /// Each clip that the user saved with F8, and each clip that the user kept.
    #[default]
    Clips,
    /// The clips that fn8 saved by itself and that the user did not keep.
    Highlights,
}

/// The highlight data of one card (`fn8_library::ClipHighlights` without `touched`). A card
/// has it when its clip is in the list `Highlights`, was kept, or has a label or marks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipHighlight {
    /// The label of the clip (`3 KILLS`), if it has one.
    pub label: Option<HighlightLabel>,
    /// The highlights that the clip shows: the marks of the editor.
    pub marks: Vec<HighlightMark>,
    /// The clip is in the list `Highlights`.
    pub listed: bool,
    /// The user moved the clip from the list `Highlights` to the list `Clips`.
    pub kept: bool,
}

impl From<fn8_library::ClipHighlights> for ClipHighlight {
    fn from(data: fn8_library::ClipHighlights) -> Self {
        let fn8_library::ClipHighlights {
            label,
            marks,
            listed,
            kept,
            touched: _,
        } = data;
        Self {
            label,
            marks,
            listed,
            kept,
        }
    }
}

/// The cap meter and `Expires next` of the list `Highlights` (the command
/// `highlights_usage`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HighlightsUsage {
    /// The size of the list: its clips with their tracks files and edited versions
    /// (`Library::highlights_bytes`).
    pub used_bytes: u64,
    /// The cap in effect (`HighlightsConfig::cap`).
    pub cap_bytes: u64,
    /// The count of the clips of the list.
    pub clip_count: usize,
    /// The clips that the cap takes when the next 5 clips arrive, oldest first
    /// (`Library::expiring_highlights` with [`expires_room`]).
    pub expiring: Vec<PathBuf>,
    /// The count of the clips over the cap now: the next save moves them to the Recycle Bin
    /// (the info bar `Clips expire` below the row `Cap`, spec 20.4, rule 5).
    pub over_count: usize,
    /// The size of these clips.
    pub over_bytes: u64,
    /// The folder of the list: `<clip folder>\Highlights`.
    pub folder: PathBuf,
}

/// A game with a detector, and the kinds of highlights that its detector gives now
/// (`fn8_highlights::GameDetector`). The rows of the kinds of Settings > Highlights follow
/// them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HighlightGame {
    /// The name of the game as the recorder knows it (`Status.game`).
    pub game: String,
    /// The kinds that the detector gives.
    pub kinds: Vec<HighlightKind>,
}

impl From<&fn8_highlights::GameDetector> for HighlightGame {
    fn from(detector: &fn8_highlights::GameDetector) -> Self {
        Self {
            game: detector.game.to_string(),
            kinds: detector.kinds.to_vec(),
        }
    }
}

/// Each game with a detector of this build, in the order of the list `Games`.
pub fn detector_games() -> Vec<HighlightGame> {
    fn8_highlights::games()
        .iter()
        .map(HighlightGame::from)
        .collect()
}

/// The room of `Expires next`: 5 times the limit of Settings > Clip. With no size limit
/// (Advanced `Bitrate` or `Quality`), 5 times the size of the newest clip of the list,
/// `newest_bytes` (the brief of WP-AC8, decision 6).
pub fn expires_room(config: &Config, newest_bytes: u64) -> u64 {
    let per_clip = match config.clip_encode().size {
        SizeRule::Limit(limit) => limit,
        SizeRule::Bitrate(_) | SizeRule::Quality(_) => newest_bytes,
    };
    per_clip.saturating_mul(EXPIRES_ROOM_CLIPS)
}

/// One open file of [`ClipHolds`] and the count of its holders.
#[derive(Debug)]
struct Hold {
    _file: File,
    count: usize,
}

/// The open files and the moves of the app since their hold.
#[derive(Debug, Default)]
struct HoldState {
    holds: HashMap<PathBuf, Hold>,
    /// A held clip that the app moved (`Keep`, rename): its old path and its new path. A
    /// holder that releases the old path releases the new one.
    moved: HashMap<PathBuf, PathBuf>,
}

/// "In use" (`design/v2/spec.md` section 20.5, "The cap", rule 9): while the editor shows a
/// clip of the list, and while an export job or a subtitles job reads one, the app keeps a
/// handle of its file that does not share delete access. Then the Recycle Bin move of the
/// cap and the delete of a replace fail for that file, and the library takes the next oldest
/// clip. A file that a program reads with delete sharing would move.
///
/// The app's own `Keep`, rename and delete must still work: they release the handle first
/// ([`ClipHolds::suspend`]) and hold the new path again after the move ([`ClipHolds::resume`]).
/// A holder that releases the old path later releases the new one.
#[derive(Debug, Default)]
pub struct ClipHolds {
    state: Mutex<HoldState>,
}

/// The holders of a path that [`ClipHolds::suspend`] released.
#[derive(Debug)]
#[must_use = "give it to ClipHolds::resume, or the hold ends"]
pub struct Suspended {
    path: PathBuf,
    count: usize,
}

/// One hold that ends when the guard drops: an export job or a subtitles job that reads the
/// clip ([`ClipHolds::guard`]).
#[derive(Debug)]
pub struct HoldGuard<'a> {
    holds: &'a ClipHolds,
    path: PathBuf,
}

impl Drop for HoldGuard<'_> {
    fn drop(&mut self) {
        self.holds.release(&self.path);
    }
}

impl ClipHolds {
    fn state(&self) -> std::sync::MutexGuard<'_, HoldState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hold the file at `path` (once more if it is held already). The file stays readable and
    /// writable for other programs, but nobody can move or delete it.
    pub fn hold(&self, path: &Path) -> io::Result<()> {
        let mut state = self.state();
        if let Some(hold) = state.holds.get_mut(path) {
            hold.count += 1;
            return Ok(());
        }
        let file = open_without_delete_sharing(path)?;
        state.holds.insert(
            path.to_path_buf(),
            Hold {
                _file: file,
                count: 1,
            },
        );
        Ok(())
    }

    /// A hold of `path` that ends when the guard drops.
    pub fn guard(&self, path: &Path) -> io::Result<HoldGuard<'_>> {
        self.hold(path)?;
        Ok(HoldGuard {
            holds: self,
            path: path.to_path_buf(),
        })
    }

    /// End one hold of `path`, or of the path that the app moved it to. The handle closes
    /// with the last hold.
    pub fn release(&self, path: &Path) {
        let mut state = self.state();
        let mut current = path.to_path_buf();
        let mut steps = state.moved.len();
        while !state.holds.contains_key(&current) {
            match state.moved.get(&current) {
                Some(next) if steps > 0 => current = next.clone(),
                _ => return,
            }
            steps -= 1;
        }
        let Some(hold) = state.holds.get_mut(&current) else {
            return;
        };
        hold.count -= 1;
        if hold.count == 0 {
            state.holds.remove(&current);
            state.moved.retain(|_, to| *to != current);
        }
    }

    /// True while `path` is held.
    pub fn is_held(&self, path: &Path) -> bool {
        self.state().holds.contains_key(path)
    }

    /// Close the handle of `path` for a move or a delete of the app itself. Give the result to
    /// [`ClipHolds::resume`] after the move.
    pub fn suspend(&self, path: &Path) -> Suspended {
        let removed = self.state().holds.remove(path);
        Suspended {
            path: path.to_path_buf(),
            count: removed.map_or(0, |hold| hold.count),
        }
    }

    /// Hold `path` again with the holders of `suspended`: the new path after a move, or the old
    /// path when the move failed. Nothing for a path that had no hold. A file that is gone (a
    /// delete) gets no hold.
    pub fn resume(&self, path: &Path, suspended: Suspended) {
        if suspended.count == 0 || !path.is_file() {
            return;
        }
        match open_without_delete_sharing(path) {
            Ok(file) => {
                let mut state = self.state();
                state.holds.insert(
                    path.to_path_buf(),
                    Hold {
                        _file: file,
                        count: suspended.count,
                    },
                );
                if suspended.path != path {
                    for to in state.moved.values_mut() {
                        if *to == suspended.path {
                            *to = path.to_path_buf();
                        }
                    }
                    state.moved.insert(suspended.path, path.to_path_buf());
                    // A move back (`Undo` of `Keep`) leaves no path that points to itself.
                    state.moved.retain(|from, to| from != to);
                }
            }
            Err(err) => tracing::warn!("cannot hold {} again: {err}", path.display()),
        }
    }
}

/// `FILE_SHARE_READ | FILE_SHARE_WRITE`: no `FILE_SHARE_DELETE`.
const SHARE_READ_WRITE: u32 = 0x1 | 0x2;

fn open_without_delete_sharing(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ_WRITE)
        .open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_file_does_not_move_and_a_released_file_does() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("clip.mp4");
        std::fs::write(&file, b"clip").unwrap();
        let moved = dir.path().join("moved.mp4");
        let holds = ClipHolds::default();
        holds.hold(&file).unwrap();
        holds.hold(&file).unwrap();
        assert!(std::fs::rename(&file, &moved).is_err());
        // Other programs still read it (the player of the window).
        assert_eq!(std::fs::read(&file).unwrap(), b"clip");
        holds.release(&file);
        assert!(
            std::fs::rename(&file, &moved).is_err(),
            "1 of 2 holds is left"
        );
        holds.release(&file);
        std::fs::rename(&file, &moved).unwrap();
        assert!(!holds.is_held(&file));
    }

    #[test]
    fn suspend_lets_the_app_move_the_file_and_resume_holds_the_new_path() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("clip.mp4");
        std::fs::write(&file, b"clip").unwrap();
        let moved = dir.path().join("kept.mp4");
        let holds = ClipHolds::default();
        holds.hold(&file).unwrap();
        let suspended = holds.suspend(&file);
        std::fs::rename(&file, &moved).unwrap();
        holds.resume(&moved, suspended);
        assert!(holds.is_held(&moved));
        assert!(std::fs::rename(&moved, &file).is_err());
        holds.release(&moved);
        std::fs::rename(&moved, &file).unwrap();
    }

    #[test]
    fn the_room_is_5_limits_or_5_newest_clips_without_a_limit() {
        let mut config = Config::default();
        config.clip.limit_bytes = 20_000_000;
        assert_eq!(expires_room(&config, 18_000_000), 100_000_000);
        config.advanced.enabled = true;
        config.advanced.size_mode = fn8_types::config::SizeMode::Quality;
        assert_eq!(expires_room(&config, 18_000_000), 90_000_000);
    }
}

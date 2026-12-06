//! The edited version of a clip (WP-L2): the file name rule and the types of the index.
//!
//! A clip has its original (the file that the recorder saved, never changed) and at most one
//! edited version: a render of the edits of the clip. The edited version lives next to the
//! original as `<clip name>.edit.mp4` ([`edited_path`]). A new render first goes to
//! `<clip name>.edit.mp4.new` ([`staged_edited_path`]); `Library::save_edited` then sends the
//! old edited version to the recycler and gives the new file its name. The scan never lists a
//! file whose name ends with `.edit.mp4` ([`is_edited_path`]) as a clip, and a clip name can
//! not end with `.edit`.

use std::path::{Path, PathBuf};

use fn8_types::clip::ClipMeta;
use fn8_types::edit::ClipEdits;

/// The end of the file name of an edited version: `<clip name>.edit.mp4`.
pub const EDITED_SUFFIX: &str = ".edit.mp4";

/// The end of the file name of a render before it replaces the edited version.
const STAGED_SUFFIX: &str = ".edit.mp4.new";

/// The edited version of the clip at `clip`: `<clip name>.edit.mp4` in the folder of the clip.
pub fn edited_path(clip: &Path) -> PathBuf {
    with_suffix(clip, EDITED_SUFFIX)
}

/// Where a new render of the clip at `clip` goes before it replaces the edited version:
/// `<clip name>.edit.mp4.new`. The scan never reads it (it is not an `.mp4` file).
pub fn staged_edited_path(clip: &Path) -> PathBuf {
    with_suffix(clip, STAGED_SUFFIX)
}

/// True if the file name of `path` ends with [`EDITED_SUFFIX`] (any letter case): the file is
/// an edited version, never a clip.
pub fn is_edited_path(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        n.len() > EDITED_SUFFIX.len()
            && n.is_char_boundary(n.len() - EDITED_SUFFIX.len())
            && n[n.len() - EDITED_SUFFIX.len()..].eq_ignore_ascii_case(EDITED_SUFFIX)
    })
}

fn with_suffix(clip: &Path, suffix: &str) -> PathBuf {
    let mut name = clip.file_stem().unwrap_or_default().to_os_string();
    name.push(suffix);
    clip.with_file_name(name)
}

/// What one render of the edits made: the facts of the file and the edits it applied.
#[derive(Clone, Debug, PartialEq)]
pub struct Render {
    /// The length of the file in milliseconds.
    pub duration_ms: u32,
    /// The picture width in pixels.
    pub width: u32,
    /// The picture height in pixels.
    pub height: u32,
    /// The frame rate.
    pub fps: u32,
    /// The size limit of the target of the render, if any.
    pub limit_bytes: Option<u64>,
    /// The edits that the render applied.
    pub edits: ClipEdits,
    /// The target of the render as its caller wrote it (opaque text, JSON in `fn8-ui`), if
    /// any. Only a `Save` changes it: a `Save as new` changes the last export target
    /// ([`ClipRecord::export_target`]) and never this one.
    pub target: Option<String>,
}

/// The edited version of a clip in the index.
#[derive(Clone, Debug, PartialEq)]
pub struct EditedVersion {
    /// The file: [`edited_path`] of the clip.
    pub path: PathBuf,
    /// The size of the file.
    pub bytes: u64,
    /// The facts of the render.
    pub render: Render,
}

/// One clip of the index with everything of the clip-versions model: the metadata of the
/// original, the stored edits, the edited version and the target of the last export.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipRecord {
    /// The metadata of the original.
    pub meta: ClipMeta,
    /// The stored edits (`Library::set_edits`), if any.
    pub edits: Option<ClipEdits>,
    /// The edited version, if the clip has one.
    pub edited: Option<EditedVersion>,
    /// The target of the last export of the clip (a `Save` or a `Save as new`) as its caller
    /// wrote it (opaque text, JSON in `fn8-ui`), if any. `Library::remove_edited` keeps it.
    pub export_target: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edited_names_sit_next_to_the_clip() {
        let clip = Path::new(r"C:\Users\Sam\Videos\fn8\Valorant\Valorant 2026-12-04 21-30-33.mp4");
        assert_eq!(
            edited_path(clip),
            clip.with_file_name("Valorant 2026-12-04 21-30-33.edit.mp4")
        );
        assert_eq!(
            staged_edited_path(clip),
            clip.with_file_name("Valorant 2026-12-04 21-30-33.edit.mp4.new")
        );
        assert!(is_edited_path(&edited_path(clip)));
        assert!(is_edited_path(Path::new("Ace.EDIT.MP4")));
        assert!(!is_edited_path(clip));
        assert!(!is_edited_path(&staged_edited_path(clip)));
        assert!(!is_edited_path(Path::new(".edit.mp4")));
        assert!(!is_edited_path(Path::new("Ace (edit).mp4")));
    }
}

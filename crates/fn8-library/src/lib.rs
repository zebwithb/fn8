//! Clip library: the index of saved clips.
//!
//! Work packages WP-L1 (`docs/workplan/WP-L1.md`), WP-A4 (the separate tracks file), WP-U3
//! (the edits of the editor) and WP-L2 (clip versions).
//! Platform-neutral. The MP4 files are the source of truth. The index is
//! `%LOCALAPPDATA%\fn8\library.db`.
//!
//! # Rules
//!
//! - fn8 never deletes a file permanently. Removal always goes through a [`Recycler`].
//! - Favorites are never removed by [`Library::enforce_cap`].
//! - The tracks file of a clip (`fn8_types::tracks::tracks_path`) follows its clip: remove,
//!   rename and the storage cap move both files, the storage size counts both, and the scan
//!   never lists a tracks file as a clip. `Library::set_tracks` records the tracks after the
//!   recorder wrote the file; `read_track_list` reads them from the file.
//! - The edits of a clip (`fn8_types::edit::ClipEdits`, schema 3) live in its index row:
//!   `Library::edits` and `Library::set_edits`. They follow a rename; `Library::add` keeps
//!   them; removing the clip removes them. The clip file never changes.
//! - Clip versions (schema 4, WP-L2): a clip has its original and at most one edited version,
//!   a render of its edits at [`edited_path`] (`<clip name>.edit.mp4`). A render goes to
//!   [`staged_edited_path`] first; [`Library::save_edited`] then sends the old edited version
//!   to the recycler and gives the render its name, so the old file goes only after the new
//!   one is complete. [`Library::remove_edited`] (`Original`) sends the edited version to the
//!   recycler and keeps the edits. Remove, rename and the storage cap move the edited version
//!   with its clip, the storage size counts it, and the scan never lists a file whose name
//!   ends with `.edit.mp4` as a clip (a clip name cannot end with `.edit`). An edited
//!   version file without an index entry (for example after the index was deleted) is not
//!   counted; the next `Save` of its clip sends it to the recycler.
//!   [`Library::record`] and [`Library::records`] give a clip with its edits, its edited
//!   version and the target of its last export ([`Library::set_export_target`]).
//! - The transcript of a clip (schema 5, WP-SB2): what the speech model found
//!   (`fn8_types::edit::Transcript`), kept outside the edits so `Remove subtitles` and `Reset
//!   edits` keep it: `Library::transcript`, `Library::set_transcript`. It follows a rename and
//!   goes with the clip. `Library::set_auto_subtitles` marks a clip that F8 saved while `Auto
//!   subtitles` was on; `Library::pending_auto_subtitles` gives the marked clips without a
//!   transcript (the automatic jobs to add again at the start of the app).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod db;
mod edited;
mod mp4;
mod naming;
mod recycler;

pub use db::{
    BUSY_TIMEOUT_MS, ClipFilter, LATEST_SCHEMA_VERSION, Library, LibraryError, ScanFailure,
    ScanReport,
};
pub use edited::{
    ClipRecord, EDITED_SUFFIX, EditedVersion, Render, edited_path, is_edited_path,
    staged_edited_path,
};
pub use mp4::{
    Mp4Error, Mp4Info, parse_mp4_bytes, parse_mp4_reader, read_mp4_info, read_track_list,
};
pub use naming::{LocalStamp, clip_path, sanitize_name};
pub use recycler::{Recycler, TrashRecycler};

//! Clip library: the index of saved clips.
//!
//! Work packages WP-L1 (`docs/workplan/WP-L1.md`), WP-A4 (the separate tracks file) and
//! WP-U3 (the edits of the editor).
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

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod db;
mod mp4;
mod naming;
mod recycler;

pub use db::{
    BUSY_TIMEOUT_MS, ClipFilter, LATEST_SCHEMA_VERSION, Library, LibraryError, ScanFailure,
    ScanReport,
};
pub use mp4::{
    Mp4Error, Mp4Info, parse_mp4_bytes, parse_mp4_reader, read_mp4_info, read_track_list,
};
pub use naming::{LocalStamp, clip_path, sanitize_name};
pub use recycler::{Recycler, TrashRecycler};

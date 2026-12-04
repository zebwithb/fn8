//! Clip library: the index of saved clips.
//!
//! Work package WP-L1 (`docs/workplan/WP-L1.md`). Platform-neutral.
//! The MP4 files are the source of truth. The index is `%LOCALAPPDATA%\fn8\library.db`.
//!
//! # Rules
//!
//! - fn8 never deletes a file permanently. Removal always goes through a [`Recycler`].
//! - Favorites are never removed by [`Library::enforce_cap`].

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
pub use mp4::{Mp4Error, Mp4Info, parse_mp4_bytes, parse_mp4_reader, read_mp4_info};
pub use naming::{LocalStamp, clip_path, sanitize_name};
pub use recycler::{Recycler, TrashRecycler};

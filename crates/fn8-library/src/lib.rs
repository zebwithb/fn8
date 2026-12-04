//! Clip library: the index of saved clips.
//!
//! Work package WP-L1 (`docs/workplan/WP-L1.md`). Platform-neutral.
//! The MP4 files are the source of truth. The index is `%LOCALAPPDATA%\fn8\library.db`.
//!
//! # API to deliver
//!
//! - `Library::open(db_path: &Path, clip_root: &Path) -> Result<Library, LibraryError>`:
//!   SQLite in WAL mode with a busy timeout, a schema version table and migrations.
//!   Two processes (recorder and UI) open the same file.
//! - `add(&self, meta: &ClipMeta)`, `get(&self, path)`, `list(&self, filter: &ClipFilter) -> Vec<ClipMeta>`
//!   (newest first, filter by game and by favorite), `set_favorite`, `set_title`,
//!   `rename_file(&self, path, new_stem)` (file and row together).
//! - `scan(&self) -> ScanReport`: adds MP4 files under `clip_root` that the index lacks and
//!   removes rows whose file is gone. Reads duration, width and height from the MP4
//!   `moov` boxes with a small pure-Rust box reader (no FFmpeg).
//! - `total_bytes(&self) -> u64` and
//!   `enforce_cap(&self, cap_bytes: u64, recycler: &dyn Recycler) -> Result<Vec<PathBuf>, LibraryError>`:
//!   removes the oldest clips that are not favorites until the total is at or below the cap.
//! - `remove(&self, path, recycler: &dyn Recycler)`.
//! - `clip_path(root: &Path, game: &str, stamp: LocalStamp) -> PathBuf`:
//!   `<root>\<Game>\<Game> 2026-12-04 21-30-05.mp4`. Removes characters that Windows
//!   forbids in names. Adds ` (2)`, ` (3)` on a name collision.
//! - `trait Recycler { fn recycle(&self, path: &Path) -> std::io::Result<()>; }` and
//!   `TrashRecycler` (sends to the Recycle Bin with the `trash` crate).
//!
//! # Rules
//!
//! - fn8 never deletes a file permanently. Removal always goes through a `Recycler`.
//! - Favorites are never removed by `enforce_cap`.

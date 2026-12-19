//! SQLite-backed clip library index, folder scan, and storage-cap enforcement.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use fn8_types::clip::ClipMeta;
use fn8_types::edit::{ClipEdits, Transcript};
use fn8_types::tracks::{TrackId, TrackInfo, tracks_path};
use rusqlite::{Connection, ErrorCode, OptionalExtension, Row, TransactionBehavior, params};

use crate::edited::{ClipRecord, EditedVersion, Render, edited_path, is_edited_path};
use crate::highlights::{
    MemoryRow, forget_memory, recall_memory, remember_highlights, restore_highlights,
};
use crate::mp4::{read_mp4_info, read_track_list};
use crate::naming::{HIGHLIGHTS_FOLDER, game_of_file_name, game_of_folder, sanitize_name};
use crate::recycler::Recycler;

/// SQLite busy timeout configured on every connection (2 seconds).
pub const BUSY_TIMEOUT_MS: u64 = 2_000;

/// Highest database schema version understood by this crate.
pub const LATEST_SCHEMA_VERSION: u32 = 7;

/// Ordered, numbered SQL migrations applied inside an `IMMEDIATE` transaction.
///
/// Version 2 (WP-A4): the tracks of the tracks file next to the clip (`Title:channels`,
/// comma-separated, in file order) and its size.
///
/// Version 3 (WP-U3): the edits of the editor (`fn8_types::edit::ClipEdits` as JSON).
/// `NULL`: no edits.
///
/// Version 4 (WP-L2): the edited version of the clip (`crate::edited`): its size, length,
/// picture, frame rate, limit and target (`edited_target`, opaque text), and the edits it
/// applied (`edited_edits`, JSON; `NULL`: no edited version). `export_target`: the target of
/// the last export of the clip (opaque text), a `Save` or a `Save as new`.
///
/// Version 5 (WP-SB2): the transcript of the clip (`fn8_types::edit::Transcript` as JSON;
/// `NULL`: no subtitles job ended), outside the edits, and `auto_subtitles` (1: F8 saved the
/// clip while `Auto subtitles` was on, so it gets an automatic subtitles job until it has a
/// transcript).
///
/// Version 6 (WP-AC6): the list `Highlights` (`crate::highlights`). `listed` (1: the clip is
/// in the list), `kept` (1: the user moved the clip from the list to `Clips`), `touched` (1:
/// the user or a job used the clip, so no clip replaces it; it never goes back to 0),
/// `highlight_label` (`fn8_types::highlight::HighlightLabel` as JSON) and `highlight_marks`
/// (a JSON array of `HighlightMark`). The table `highlight_memory` keeps the label and the
/// marks of a clip that went to the recycler, so that a restore brings them back.
///
/// Version 7 (WP-MD6): `bookmarks`, the presses of the mark key inside the clip
/// (`ClipMeta::bookmarks`): milliseconds from the first video frame, comma-separated, in time
/// order. Empty: no mark (each row of an older version).
const MIGRATIONS: &[(u32, &str)] = &[
    (
        1,
        r#"
    CREATE TABLE IF NOT EXISTS clips (
        path TEXT PRIMARY KEY NOT NULL,
        game TEXT NOT NULL,
        created_unix_ms INTEGER NOT NULL,
        duration_ms INTEGER NOT NULL,
        bytes INTEGER NOT NULL,
        limit_bytes INTEGER,
        width INTEGER NOT NULL,
        height INTEGER NOT NULL,
        fps INTEGER NOT NULL,
        favorite INTEGER NOT NULL DEFAULT 0,
        title TEXT
    );
    CREATE INDEX IF NOT EXISTS idx_clips_created
        ON clips (created_unix_ms DESC);
    CREATE INDEX IF NOT EXISTS idx_clips_game_created
        ON clips (game, created_unix_ms DESC);
    CREATE INDEX IF NOT EXISTS idx_clips_favorite_created
        ON clips (favorite, created_unix_ms ASC);
    "#,
    ),
    (
        2,
        r#"
    ALTER TABLE clips ADD COLUMN tracks TEXT NOT NULL DEFAULT '';
    ALTER TABLE clips ADD COLUMN tracks_bytes INTEGER NOT NULL DEFAULT 0;
    "#,
    ),
    (
        3,
        r#"
    ALTER TABLE clips ADD COLUMN edits TEXT;
    "#,
    ),
    (
        4,
        r#"
    ALTER TABLE clips ADD COLUMN edited_edits TEXT;
    ALTER TABLE clips ADD COLUMN edited_bytes INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE clips ADD COLUMN edited_duration_ms INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE clips ADD COLUMN edited_width INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE clips ADD COLUMN edited_height INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE clips ADD COLUMN edited_fps INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE clips ADD COLUMN edited_limit_bytes INTEGER;
    ALTER TABLE clips ADD COLUMN edited_target TEXT;
    ALTER TABLE clips ADD COLUMN export_target TEXT;
    "#,
    ),
    (
        5,
        r#"
    ALTER TABLE clips ADD COLUMN transcript TEXT;
    ALTER TABLE clips ADD COLUMN auto_subtitles INTEGER NOT NULL DEFAULT 0;
    "#,
    ),
    (
        6,
        r#"
    ALTER TABLE clips ADD COLUMN listed INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE clips ADD COLUMN kept INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE clips ADD COLUMN touched INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE clips ADD COLUMN highlight_label TEXT;
    ALTER TABLE clips ADD COLUMN highlight_marks TEXT;
    CREATE INDEX IF NOT EXISTS idx_clips_listed_created
        ON clips (listed, created_unix_ms ASC);
    CREATE TABLE IF NOT EXISTS highlight_memory (
        path TEXT PRIMARY KEY NOT NULL,
        game TEXT NOT NULL,
        created_unix_ms INTEGER NOT NULL,
        highlight_label TEXT,
        highlight_marks TEXT
    );
    "#,
    ),
    (
        7,
        r#"
    ALTER TABLE clips ADD COLUMN bookmarks TEXT NOT NULL DEFAULT '';
    "#,
    ),
];

/// Errors returned by [`Library`] operations.
#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    /// A SQLite operation failed.
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    /// A filesystem or recycler I/O operation failed.
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    /// The requested clip path is not present in the index.
    #[error("clip not found in index: {0}")]
    NotFound(PathBuf),
    /// A requested clip file name is invalid.
    #[error("invalid clip name: {0}")]
    InvalidName(String),
    /// The database was created by a newer schema version than this build supports.
    #[error("unsupported library schema version {found} (max supported: {supported})")]
    UnsupportedSchema {
        /// Schema version recorded in the database.
        found: u32,
        /// Highest schema version supported by this crate.
        supported: u32,
    },
    /// The internal connection mutex was poisoned by a panic on another thread.
    #[error("library database lock poisoned")]
    LockPoisoned,
    /// The stored edits, label or marks of a clip are not valid JSON for this build.
    #[error("the stored edits do not read: {0}")]
    Edits(#[from] serde_json::Error),
    /// The request needs a clip of the list `Highlights`, and this clip is not in it.
    #[error("the clip is not in the list Highlights: {0}")]
    NotListed(PathBuf),
    /// `Library::unkeep` needs a kept clip, and this clip is not one.
    #[error("the clip is not a kept clip: {0}")]
    NotKept(PathBuf),
    /// A clip of the list `Highlights` must be a file directly in the folder `Highlights` of
    /// the clip folder.
    #[error("the clip is not in the folder Highlights: {0}")]
    OutsideHighlights(PathBuf),
}

/// Filter options for [`Library::list`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipFilter {
    /// When `Some`, return only clips whose `game` equals this value.
    pub game: Option<String>,
    /// When `true`, return only clips marked as favorites.
    pub favorites_only: bool,
}

/// A file skipped during [`Library::scan`] because it could not be read or parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanFailure {
    /// Path of the unreadable or broken file.
    pub path: PathBuf,
    /// Human-readable reason the file was skipped.
    pub reason: String,
}

/// Summary of changes produced by [`Library::scan`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanReport {
    /// Newly discovered MP4 files inserted into the index.
    pub added: Vec<PathBuf>,
    /// Indexed clip rows removed because their files no longer exist on disk.
    pub removed: Vec<PathBuf>,
    /// Files that could not be read or parsed as valid MP4 clips.
    pub failed: Vec<ScanFailure>,
}

/// Shared SQLite index of saved clips under a clip root folder.
///
/// Safe to share across processes (recorder and UI) on the same database file:
/// uses SQLite WAL mode, a 2-second busy timeout, and `IMMEDIATE` write transactions.
#[derive(Debug)]
pub struct Library {
    conn: Mutex<Connection>,
    db_path: PathBuf,
    clip_root: PathBuf,
}

impl Library {
    /// Opens or creates the SQLite library database at `db_path` for clips under `clip_root`.
    ///
    /// Configures WAL journaling, a 2-second busy timeout, and applies all pending
    /// numbered schema migrations atomically.
    pub fn open(db_path: &Path, clip_root: &Path) -> Result<Self, LibraryError> {
        if let Some(parent) = db_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }

        let mut conn = Connection::open(db_path)?;
        conn.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))?;

        enable_wal_mode(&conn)?;
        conn.execute_batch("PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;")?;

        apply_migrations(&mut conn)?;

        Ok(Self {
            conn: Mutex::new(conn),
            db_path: db_path.to_path_buf(),
            clip_root: clip_root.to_path_buf(),
        })
    }

    /// Returns the path of the SQLite database file.
    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    /// Returns the root folder scanned for MP4 clips.
    pub fn clip_root(&self) -> &Path {
        &self.clip_root
    }

    /// Returns the highest applied schema migration version in the database.
    pub fn schema_version(&self) -> Result<u32, LibraryError> {
        let conn = self.lock_conn()?;
        let version: i64 = conn.query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_version",
            [],
            |row| row.get(0),
        )?;
        Ok(u32::try_from(version).unwrap_or(0))
    }

    /// Inserts or updates a clip metadata record in the index.
    ///
    /// The row keeps `meta.tracks` only while the tracks file of the clip
    /// (`fn8_types::tracks::tracks_path`) is on the disk, and counts its size.
    ///
    /// The list `Highlights` (WP-AC6): a clip directly in the folder `Highlights` (for
    /// example the `Undo` of a delete) is in the list, and touched. A clip whose path is in the
    /// memory of a recycled clip gets its label and its marks back.
    pub fn add(&self, meta: &ClipMeta) -> Result<(), LibraryError> {
        let tracks = TracksColumns::of(meta);
        let in_list = meta.path.parent() == Some(self.clip_root.join(HIGHLIGHTS_FOLDER).as_path());
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        upsert_clip(&tx, meta, &tracks)?;
        restore_highlights(&tx, &path_to_string(&meta.path), in_list)?;
        tx.commit()?;
        Ok(())
    }

    /// Sets the tracks of the clip at `path` after its tracks file was written, and counts the
    /// size of that file. Without the file on the disk, the clip gets no tracks.
    pub fn set_tracks(&self, path: &Path, tracks: &[TrackInfo]) -> Result<(), LibraryError> {
        let tracks_bytes = tracks_file_bytes(path);
        let tracks = if tracks_bytes > 0 {
            encode_tracks(tracks)
        } else {
            String::new()
        };
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE clips SET tracks = ?1, tracks_bytes = ?2 WHERE path = ?3",
            params![tracks, u64_to_i64(tracks_bytes), path_to_string(path)],
        )?;
        if updated == 0 {
            return Err(LibraryError::NotFound(path.to_path_buf()));
        }
        Ok(())
    }

    /// The edits of the clip at `path` (`design/v2/spec.md` section 6.8 rule 1), or `None`
    /// when the clip has no edits.
    pub fn edits(&self, path: &Path) -> Result<Option<ClipEdits>, LibraryError> {
        let conn = self.lock_conn()?;
        let text: Option<String> = conn
            .query_row(
                "SELECT edits FROM clips WHERE path = ?1",
                params![path_to_string(path)],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| LibraryError::NotFound(path.to_path_buf()))?;
        Ok(text.map(|t| serde_json::from_str(&t)).transpose()?)
    }

    /// Stores the edits of the clip at `path`. `None` removes them. The other values of the
    /// clip do not change.
    pub fn set_edits(&self, path: &Path, edits: Option<&ClipEdits>) -> Result<(), LibraryError> {
        let text = edits.map(serde_json::to_string).transpose()?;
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE clips SET edits = ?1, touched = 1 WHERE path = ?2",
            params![text, path_to_string(path)],
        )?;
        if updated == 0 {
            return Err(LibraryError::NotFound(path.to_path_buf()));
        }
        Ok(())
    }

    /// The clip at `path` with its stored edits, its edited version and the target of its
    /// last export, or `None` when it is not in the index.
    pub fn record(&self, path: &Path) -> Result<Option<ClipRecord>, LibraryError> {
        let raw = {
            let conn = self.lock_conn()?;
            conn.query_row(
                &format!("SELECT {RECORD_COLUMNS} FROM clips WHERE path = ?1"),
                params![path_to_string(path)],
                row_to_raw_record,
            )
            .optional()?
        };
        raw.map(RawRecord::parse).transpose()
    }

    /// Every clip of the index as a [`ClipRecord`], newest first (`created_unix_ms DESC`).
    pub fn records(&self) -> Result<Vec<ClipRecord>, LibraryError> {
        let raws = {
            let conn = self.lock_conn()?;
            let mut stmt = conn.prepare(&format!(
                "SELECT {RECORD_COLUMNS} FROM clips ORDER BY created_unix_ms DESC, path DESC"
            ))?;
            let rows = stmt.query_map([], row_to_raw_record)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        raws.into_iter().map(RawRecord::parse).collect()
    }

    /// `Save`: the complete render at `staged` (`crate::staged_edited_path`) becomes the edited
    /// version of the clip at `clip` (`crate::edited_path`), with the facts of `render`.
    ///
    /// The old edited version goes to `recycler` only now, after the new file is complete,
    /// never before. On an error the staged render is deleted (it was never shown), and the
    /// index never names a file that is gone. The stored edits do not change.
    pub fn save_edited(
        &self,
        clip: &Path,
        staged: &Path,
        render: &Render,
        recycler: &dyn Recycler,
    ) -> Result<EditedVersion, LibraryError> {
        let result = self.replace_edited(clip, staged, render, recycler);
        if result.is_err()
            && let Err(err) = fs::remove_file(staged)
            && err.kind() != io::ErrorKind::NotFound
        {
            return Err(err.into());
        }
        result
    }

    fn replace_edited(
        &self,
        clip: &Path,
        staged: &Path,
        render: &Render,
        recycler: &dyn Recycler,
    ) -> Result<EditedVersion, LibraryError> {
        self.require(clip)?;
        let bytes = fs::metadata(staged)?.len();
        let target = edited_path(clip);
        if target.is_file() {
            recycler.recycle(&target)?;
        }
        if let Err(err) = fs::rename(staged, &target) {
            // The old edited version is in the recycler: the row must not name it any more.
            self.write_edited(clip, None)?;
            return Err(err.into());
        }
        self.write_edited(clip, Some((render, bytes)))?;
        Ok(EditedVersion {
            path: target,
            bytes,
            render: render.clone(),
        })
    }

    /// Records `render` for the edited version file that is on the disk at
    /// `crate::edited_path(clip)` (for example after an undo brought it back), with its size.
    /// `None` forgets the edited version and leaves the files alone.
    pub fn set_edited(&self, clip: &Path, render: Option<&Render>) -> Result<(), LibraryError> {
        self.require(clip)?;
        match render {
            Some(render) => {
                let bytes = fs::metadata(edited_path(clip))?.len();
                self.write_edited(clip, Some((render, bytes)))
            }
            None => self.write_edited(clip, None),
        }
    }

    /// `Original`: the edited version of the clip at `clip` goes to `recycler`, and the clip
    /// shows its original again. The stored edits and the last export target stay, so the
    /// user can save again. Returns true when an edited version file went to the recycler.
    pub fn remove_edited(
        &self,
        clip: &Path,
        recycler: &dyn Recycler,
    ) -> Result<bool, LibraryError> {
        self.require(clip)?;
        let file = edited_path(clip);
        let had_file = file.is_file();
        if had_file {
            recycler.recycle(&file)?;
        }
        self.write_edited(clip, None)?;
        Ok(had_file)
    }

    /// Stores the target of the last export of the clip at `path` (opaque text). `None`
    /// removes it.
    pub fn set_export_target(&self, path: &Path, target: Option<&str>) -> Result<(), LibraryError> {
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE clips SET export_target = ?1, touched = 1 WHERE path = ?2",
            params![target, path_to_string(path)],
        )?;
        if updated == 0 {
            return Err(LibraryError::NotFound(path.to_path_buf()));
        }
        Ok(())
    }

    /// The transcript of the clip at `path` (WP-SB2), or `None` when no subtitles job ended
    /// for it. It stays when the edits change or go.
    pub fn transcript(&self, path: &Path) -> Result<Option<Transcript>, LibraryError> {
        let conn = self.lock_conn()?;
        let text: Option<String> = conn
            .query_row(
                "SELECT transcript FROM clips WHERE path = ?1",
                params![path_to_string(path)],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| LibraryError::NotFound(path.to_path_buf()))?;
        Ok(text.map(|t| serde_json::from_str(&t)).transpose()?)
    }

    /// Stores the transcript of the clip at `path`. `None` removes it. The other values of
    /// the clip do not change.
    pub fn set_transcript(
        &self,
        path: &Path,
        transcript: Option<&Transcript>,
    ) -> Result<(), LibraryError> {
        let text = transcript.map(serde_json::to_string).transpose()?;
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE clips SET transcript = ?1, touched = 1 WHERE path = ?2",
            params![text, path_to_string(path)],
        )?;
        if updated == 0 {
            return Err(LibraryError::NotFound(path.to_path_buf()));
        }
        Ok(())
    }

    /// Marks the clip at `path` for an automatic subtitles job (`Auto subtitles` was on when
    /// F8 saved it), or clears the mark.
    pub fn set_auto_subtitles(&self, path: &Path, on: bool) -> Result<(), LibraryError> {
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE clips SET auto_subtitles = ?1 WHERE path = ?2",
            params![i64::from(on), path_to_string(path)],
        )?;
        if updated == 0 {
            return Err(LibraryError::NotFound(path.to_path_buf()));
        }
        Ok(())
    }

    /// The clips with the mark of [`Library::set_auto_subtitles`] and no transcript, oldest
    /// first: the automatic jobs that the app adds again at its start.
    pub fn pending_auto_subtitles(&self) -> Result<Vec<PathBuf>, LibraryError> {
        let conn = self.lock_conn()?;
        let mut statement = conn.prepare(
            "SELECT path FROM clips WHERE auto_subtitles = 1 AND transcript IS NULL \
             ORDER BY created_unix_ms ASC, path ASC",
        )?;
        let paths = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .map(|p| p.map(PathBuf::from))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(paths)
    }

    /// [`LibraryError::NotFound`] when the clip at `path` is not in the index.
    fn require(&self, path: &Path) -> Result<(), LibraryError> {
        let conn = self.lock_conn()?;
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM clips WHERE path = ?1)",
            params![path_to_string(path)],
            |row| row.get(0),
        )?;
        if exists {
            Ok(())
        } else {
            Err(LibraryError::NotFound(path.to_path_buf()))
        }
    }

    /// Writes the edited version columns of the clip at `clip`: a render and its size, or
    /// none.
    fn write_edited(
        &self,
        clip: &Path,
        edited: Option<(&Render, u64)>,
    ) -> Result<(), LibraryError> {
        let edits = edited
            .map(|(render, _)| serde_json::to_string(&render.edits))
            .transpose()?;
        let (bytes, duration_ms, width, height, fps, limit, target) = match edited {
            Some((render, bytes)) => (
                u64_to_i64(bytes),
                i64::from(render.duration_ms),
                i64::from(render.width),
                i64::from(render.height),
                i64::from(render.fps),
                render.limit_bytes.map(u64_to_i64),
                render.target.as_deref(),
            ),
            None => (0, 0, 0, 0, 0, None, None),
        };
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            r#"
            UPDATE clips SET edited_edits = ?1, edited_bytes = ?2, edited_duration_ms = ?3,
                edited_width = ?4, edited_height = ?5, edited_fps = ?6, edited_limit_bytes = ?7,
                edited_target = ?8, touched = 1
            WHERE path = ?9
            "#,
            params![
                edits,
                bytes,
                duration_ms,
                width,
                height,
                fps,
                limit,
                target,
                path_to_string(clip)
            ],
        )?;
        if updated == 0 {
            return Err(LibraryError::NotFound(clip.to_path_buf()));
        }
        Ok(())
    }

    /// Looks up a single clip record by its file path.
    pub fn get(&self, path: &Path) -> Result<Option<ClipMeta>, LibraryError> {
        let conn = self.lock_conn()?;
        let path_key = path_to_string(path);
        let row = conn
            .query_row(
                r#"
                SELECT path, game, created_unix_ms, duration_ms, bytes,
                       limit_bytes, width, height, fps, favorite, title, tracks, bookmarks
                FROM clips
                WHERE path = ?1
                "#,
                params![path_key],
                row_to_clip_meta,
            )
            .optional()?;
        Ok(row)
    }

    /// Lists indexed clips matching `filter`, ordered newest first (`created_unix_ms DESC`).
    pub fn list(&self, filter: &ClipFilter) -> Result<Vec<ClipMeta>, LibraryError> {
        let conn = self.lock_conn()?;
        let mut results = Vec::new();

        match (&filter.game, filter.favorites_only) {
            (Some(game), true) => {
                let mut stmt = conn.prepare(
                    r#"
                    SELECT path, game, created_unix_ms, duration_ms, bytes,
                           limit_bytes, width, height, fps, favorite, title, tracks, bookmarks
                    FROM clips
                    WHERE game = ?1 AND favorite = 1
                    ORDER BY created_unix_ms DESC, path DESC
                    "#,
                )?;
                let rows = stmt.query_map(params![game], row_to_clip_meta)?;
                for row in rows {
                    results.push(row?);
                }
            }
            (Some(game), false) => {
                let mut stmt = conn.prepare(
                    r#"
                    SELECT path, game, created_unix_ms, duration_ms, bytes,
                           limit_bytes, width, height, fps, favorite, title, tracks, bookmarks
                    FROM clips
                    WHERE game = ?1
                    ORDER BY created_unix_ms DESC, path DESC
                    "#,
                )?;
                let rows = stmt.query_map(params![game], row_to_clip_meta)?;
                for row in rows {
                    results.push(row?);
                }
            }
            (None, true) => {
                let mut stmt = conn.prepare(
                    r#"
                    SELECT path, game, created_unix_ms, duration_ms, bytes,
                           limit_bytes, width, height, fps, favorite, title, tracks, bookmarks
                    FROM clips
                    WHERE favorite = 1
                    ORDER BY created_unix_ms DESC, path DESC
                    "#,
                )?;
                let rows = stmt.query_map([], row_to_clip_meta)?;
                for row in rows {
                    results.push(row?);
                }
            }
            (None, false) => {
                let mut stmt = conn.prepare(
                    r#"
                    SELECT path, game, created_unix_ms, duration_ms, bytes,
                           limit_bytes, width, height, fps, favorite, title, tracks, bookmarks
                    FROM clips
                    ORDER BY created_unix_ms DESC, path DESC
                    "#,
                )?;
                let rows = stmt.query_map([], row_to_clip_meta)?;
                for row in rows {
                    results.push(row?);
                }
            }
        }

        Ok(results)
    }

    /// Marks or unmarks a clip as a favorite.
    ///
    /// Favorites are protected from automatic removal by [`Library::enforce_cap`].
    pub fn set_favorite(&self, path: &Path, favorite: bool) -> Result<(), LibraryError> {
        let conn = self.lock_conn()?;
        let path_key = path_to_string(path);
        let updated = conn.execute(
            "UPDATE clips SET favorite = ?1 WHERE path = ?2",
            params![i64::from(favorite), path_key],
        )?;
        if updated == 0 {
            return Err(LibraryError::NotFound(path.to_path_buf()));
        }
        Ok(())
    }

    /// Sets or clears the user-defined title for a clip.
    pub fn set_title(&self, path: &Path, title: Option<&str>) -> Result<(), LibraryError> {
        let conn = self.lock_conn()?;
        let path_key = path_to_string(path);
        let updated = conn.execute(
            "UPDATE clips SET title = ?1, touched = 1 WHERE path = ?2",
            params![title, path_key],
        )?;
        if updated == 0 {
            return Err(LibraryError::NotFound(path.to_path_buf()));
        }
        Ok(())
    }

    /// Renames a clip file on disk and updates its index row together. The tracks file of
    /// the clip (`<new stem>.tracks.m4a`) and its edited version (`<new stem>.edit.mp4`), if
    /// any, get the same new name.
    ///
    /// `new_stem` is sanitized for Windows file name rules and preserves the clip's
    /// parent directory and extension. A name that ends with `.edit` is
    /// [`LibraryError::InvalidName`]: that file name belongs to an edited version. If a later
    /// step fails, the renames on disk are rolled back.
    pub fn rename_file(&self, path: &Path, new_stem: &str) -> Result<PathBuf, LibraryError> {
        let sanitized = sanitize_name(new_stem);
        if sanitized.is_empty() {
            return Err(LibraryError::InvalidName(format!(
                "clip name {new_stem:?} is empty after removing forbidden characters"
            )));
        }

        let parent = path.parent().unwrap_or_else(|| Path::new(""));
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
        let new_path = parent.join(format!("{sanitized}.{ext}"));
        if is_edited_path(&new_path) {
            return Err(LibraryError::InvalidName(format!(
                "clip name {new_stem:?} ends with .edit, the name of an edited version"
            )));
        }

        let old_key = path_to_string(path);
        let new_key = path_to_string(&new_path);

        let mut conn = self.lock_conn()?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;

        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM clips WHERE path = ?1)",
            params![&old_key],
            |row| row.get(0),
        )?;
        if !exists {
            return Err(LibraryError::NotFound(path.to_path_buf()));
        }

        if new_path == path {
            return Ok(new_path);
        }

        let target_in_db: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM clips WHERE path = ?1)",
            params![&new_key],
            |row| row.get(0),
        )?;
        if target_in_db {
            return Err(LibraryError::Io(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("an indexed clip already exists at {}", new_path.display()),
            )));
        }

        let case_only_rename = cfg!(windows) && old_key.eq_ignore_ascii_case(&new_key);
        if new_path.exists() && !case_only_rename {
            return Err(LibraryError::Io(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("target file already exists: {}", new_path.display()),
            )));
        }
        // The files that follow the clip: (old, new) for each one on the disk.
        let companions: Vec<(PathBuf, PathBuf)> = [
            (tracks_path(path), tracks_path(&new_path)),
            (edited_path(path), edited_path(&new_path)),
        ]
        .into_iter()
        .filter(|(old, _)| old.is_file())
        .collect();
        if let Some((_, taken)) = companions
            .iter()
            .find(|(_, new)| new.exists() && !case_only_rename)
        {
            return Err(LibraryError::Io(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("target file already exists: {}", taken.display()),
            )));
        }

        fs::rename(path, &new_path)?;
        for (moved, (old, new)) in companions.iter().enumerate() {
            if let Err(err) = fs::rename(old, new) {
                for (old, new) in &companions[..moved] {
                    let _ = fs::rename(new, old);
                }
                let _ = fs::rename(&new_path, path);
                return Err(LibraryError::Io(err));
            }
        }

        let update_res = tx
            .execute(
                "UPDATE clips SET path = ?1, touched = 1 WHERE path = ?2",
                params![&new_key, &old_key],
            )
            .and_then(|_| tx.commit());

        if let Err(err) = update_res {
            let _ = fs::rename(&new_path, path);
            for (old, new) in &companions {
                let _ = fs::rename(new, old);
            }
            return Err(LibraryError::Db(err));
        }

        Ok(new_path)
    }

    /// Scans `clip_root` to reconcile the index with MP4 files on disk.
    ///
    /// - Adds `.mp4` files under `clip_root` that are not yet indexed, extracting
    ///   duration and video dimensions with the pure-Rust MP4 box reader, and the tracks of
    ///   their tracks files (`<clip name>.tracks.m4a`, never listed as a clip).
    /// - Reads the tracks again for an indexed clip whose tracks file appeared, went away
    ///   or changed size.
    /// - Forgets the edited version of an indexed clip when its file
    ///   (`<clip name>.edit.mp4`) went away, and counts its size again when it changed. A file
    ///   whose name ends with `.edit.mp4` is never added as a clip.
    /// - Removes index rows whose files no longer exist on disk. The label and the marks of
    ///   such a clip go to the memory of `crate::highlights` first.
    /// - Skips unreadable or malformed MP4 files and reports them in [`ScanReport::failed`].
    ///   A broken tracks file is reported there too; its clip stays, without tracks.
    /// - A new file directly in the folder `Highlights` (any letter case) is a clip of the
    ///   list `Highlights`, with the game of its file name, and it is touched (no clip
    ///   replaces it). A new file whose path is in the memory gets its game, its time, its
    ///   label and its marks back. The folder `Highlights` is never a game.
    pub fn scan(&self) -> Result<ScanReport, LibraryError> {
        let indexed: Vec<(String, u64, Option<u64>)> = {
            let conn = self.lock_conn()?;
            let mut stmt = conn.prepare(
                "SELECT path, tracks_bytes, edited_edits IS NOT NULL, edited_bytes FROM clips",
            )?;
            let rows = stmt.query_map([], |row| {
                let tracks: i64 = row.get(1)?;
                let edited: bool = row.get(2)?;
                let edited_bytes: i64 = row.get(3)?;
                Ok((
                    row.get::<_, String>(0)?,
                    u64::try_from(tracks).unwrap_or(0),
                    edited.then(|| u64::try_from(edited_bytes).unwrap_or(0)),
                ))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };

        let mut report = ScanReport::default();
        let mut missing_paths: Vec<String> = Vec::new();
        let mut track_updates: Vec<(String, Vec<TrackInfo>, u64)> = Vec::new();
        // (clip, new size of its edited version; `None`: the file went away).
        let mut edited_updates: Vec<(String, Option<u64>)> = Vec::new();
        let mut existing_set: HashSet<String> = HashSet::with_capacity(indexed.len());
        for (path_str, tracks_bytes, edited_bytes) in indexed {
            let path = Path::new(&path_str);
            if path.is_file() {
                if tracks_file_bytes(path) != tracks_bytes {
                    let (tracks, bytes) = read_tracks_file(path, &mut report.failed);
                    track_updates.push((path_str.clone(), tracks, bytes));
                }
                if let Some(recorded) = edited_bytes {
                    let on_disk = fs::metadata(edited_path(path))
                        .ok()
                        .filter(fs::Metadata::is_file)
                        .map(|m| m.len());
                    if on_disk != Some(recorded) {
                        edited_updates.push((path_str.clone(), on_disk));
                    }
                }
                existing_set.insert(path_str);
            } else {
                missing_paths.push(path_str);
            }
        }

        let mut discovered_mp4s: Vec<PathBuf> = Vec::new();
        collect_mp4_files(&self.clip_root, &mut discovered_mp4s, &mut report.failed);

        let mut new_clips: Vec<NewClip> = Vec::new();
        for file_path in discovered_mp4s {
            let key = path_to_string(&file_path);
            if existing_set.contains(&key) {
                continue;
            }

            let file_meta = match fs::metadata(&file_path) {
                Ok(m) => m,
                Err(err) => {
                    report.failed.push(ScanFailure {
                        path: file_path,
                        reason: err.to_string(),
                    });
                    continue;
                }
            };

            let mp4_info = match read_mp4_info(&file_path) {
                Ok(info) => info,
                Err(err) => {
                    report.failed.push(ScanFailure {
                        path: file_path,
                        reason: err.to_string(),
                    });
                    continue;
                }
            };

            let created_unix_ms = file_meta
                .created()
                .or_else(|_| file_meta.modified())
                .ok()
                .map(system_time_to_unix_ms)
                .unwrap_or(0);

            let (game, listed) = classify(&self.clip_root, &file_path);
            let (tracks, tracks_bytes) = read_tracks_file(&file_path, &mut report.failed);
            new_clips.push(NewClip {
                meta: ClipMeta {
                    path: file_path,
                    game,
                    created_unix_ms,
                    duration_ms: mp4_info.duration_ms,
                    bytes: file_meta.len(),
                    limit_bytes: None,
                    width: mp4_info.width,
                    height: mp4_info.height,
                    fps: mp4_info.fps,
                    favorite: false,
                    title: None,
                    tracks,
                    bookmarks: Vec::new(),
                },
                tracks_bytes,
                listed,
            });
        }

        {
            let mut conn = self.lock_conn()?;
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;

            for missing in missing_paths {
                remember_highlights(&tx, &missing)?;
                let deleted = tx.execute("DELETE FROM clips WHERE path = ?1", params![&missing])?;
                if deleted > 0 {
                    report.removed.push(PathBuf::from(missing));
                }
            }

            for (path, tracks, bytes) in track_updates {
                tx.execute(
                    "UPDATE clips SET tracks = ?1, tracks_bytes = ?2 WHERE path = ?3",
                    params![encode_tracks(&tracks), u64_to_i64(bytes), path],
                )?;
            }

            for (path, bytes) in edited_updates {
                match bytes {
                    Some(bytes) => tx.execute(
                        "UPDATE clips SET edited_bytes = ?1 WHERE path = ?2",
                        params![u64_to_i64(bytes), path],
                    )?,
                    None => tx.execute(
                        r#"
                        UPDATE clips SET edited_edits = NULL, edited_bytes = 0,
                            edited_duration_ms = 0, edited_width = 0, edited_height = 0,
                            edited_fps = 0, edited_limit_bytes = NULL, edited_target = NULL
                        WHERE path = ?1
                        "#,
                        params![path],
                    )?,
                };
            }

            for NewClip {
                meta: mut clip,
                tracks_bytes,
                listed,
            } in new_clips
            {
                let key = path_to_string(&clip.path);
                // A clip that went to the recycler and came back gets its label, its marks,
                // its game and its time again.
                let memory = recall_memory(&tx, &key)?;
                let (label, marks) = match memory {
                    Some(MemoryRow {
                        game,
                        created_unix_ms,
                        label,
                        marks,
                    }) => {
                        clip.game = game;
                        clip.created_unix_ms = created_unix_ms;
                        (label, marks)
                    }
                    None => (None, None),
                };
                let inserted = tx.execute(
                    r#"
                    INSERT OR IGNORE INTO clips (
                        path, game, created_unix_ms, duration_ms, bytes,
                        limit_bytes, width, height, fps, favorite, title, tracks, tracks_bytes,
                        listed, touched, highlight_label, highlight_marks
                    )
                    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14,
                        ?15, ?16)
                    "#,
                    params![
                        key,
                        &clip.game,
                        clip.created_unix_ms,
                        i64::from(clip.duration_ms),
                        u64_to_i64(clip.bytes),
                        clip.limit_bytes.map(u64_to_i64),
                        i64::from(clip.width),
                        i64::from(clip.height),
                        i64::from(clip.fps),
                        i64::from(clip.favorite),
                        clip.title.as_deref(),
                        encode_tracks(&clip.tracks),
                        u64_to_i64(tracks_bytes),
                        i64::from(listed),
                        label,
                        marks,
                    ],
                )?;
                if inserted > 0 {
                    forget_memory(&tx, &key)?;
                    report.added.push(clip.path);
                }
            }

            tx.commit()?;
        }

        report.added.sort();
        report.removed.sort();
        report.failed.sort_by(|a, b| a.path.cmp(&b.path));

        Ok(report)
    }

    /// Returns the total size in bytes of the clips of the list `Clips` (each clip that is not
    /// in the list `Highlights`), with their tracks files and edited versions.
    pub fn total_bytes(&self) -> Result<u64, LibraryError> {
        let conn = self.lock_conn()?;
        let sum: i64 = conn.query_row(
            "SELECT COALESCE(SUM(bytes + tracks_bytes + edited_bytes), 0) FROM clips \
             WHERE listed = 0",
            [],
            |row| row.get(0),
        )?;
        Ok(u64::try_from(sum).unwrap_or(0))
    }

    /// Enforces a storage size cap on the list `Clips` by sending its oldest non-favorite
    /// clips (with their tracks files and edited versions) to `recycler`. It never counts or
    /// takes a clip of the list `Highlights` (`Library::enforce_highlights_cap` does).
    ///
    /// Stops once the total indexed size is at or below `cap_bytes` or no non-favorite
    /// clips remain. Favorite clips are never passed to `recycler`.
    pub fn enforce_cap(
        &self,
        cap_bytes: u64,
        recycler: &dyn Recycler,
    ) -> Result<Vec<PathBuf>, LibraryError> {
        let (mut total, candidates): (u64, Vec<(PathBuf, u64)>) = {
            let conn = self.lock_conn()?;
            let sum: i64 = conn.query_row(
                "SELECT COALESCE(SUM(bytes + tracks_bytes + edited_bytes), 0) FROM clips \
                 WHERE listed = 0",
                [],
                |row| row.get(0),
            )?;
            let total = u64::try_from(sum).unwrap_or(0);
            if total <= cap_bytes {
                return Ok(Vec::new());
            }

            let mut stmt = conn.prepare(
                r#"
                SELECT path, bytes + tracks_bytes + edited_bytes
                FROM clips
                WHERE favorite = 0 AND listed = 0
                ORDER BY created_unix_ms ASC, path ASC
                "#,
            )?;
            let rows = stmt.query_map([], |row| {
                let p: String = row.get(0)?;
                let b: i64 = row.get(1)?;
                Ok((PathBuf::from(p), u64::try_from(b).unwrap_or(0)))
            })?;

            let mut list = Vec::new();
            for row in rows {
                list.push(row?);
            }
            (total, list)
        };

        let mut removed = Vec::new();
        for (path, bytes) in candidates {
            if total <= cap_bytes {
                break;
            }

            recycle_clip(&path, recycler)?;
            self.forget_recycled(&path_to_string(&path), "favorite = 0 AND listed = 0")?;

            total = total.saturating_sub(bytes);
            removed.push(path);
        }

        Ok(removed)
    }

    /// Removes a single clip from the library by sending its file (with its tracks file and
    /// its edited version) to `recycler` and deleting its index row. The label and the marks
    /// of the clip go to the memory of `crate::highlights`, so that a restore brings them back.
    ///
    /// Never deletes the file permanently.
    pub fn remove(&self, path: &Path, recycler: &dyn Recycler) -> Result<(), LibraryError> {
        let key = path_to_string(path);
        let in_db: bool = {
            let conn = self.lock_conn()?;
            conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM clips WHERE path = ?1)",
                params![&key],
                |row| row.get(0),
            )?
        };

        if !in_db && !path.exists() {
            return Err(LibraryError::NotFound(path.to_path_buf()));
        }

        recycle_clip(path, recycler)?;
        self.forget_recycled(&key, "1")
    }

    /// Deletes the row of the clip at `key` after its files went to a recycler, if the SQL
    /// `condition` holds for the row. Its label and its marks go to the memory first, in the
    /// same transaction.
    fn forget_recycled(&self, key: &str, condition: &str) -> Result<(), LibraryError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let holds: bool = tx.query_row(
            &format!("SELECT EXISTS(SELECT 1 FROM clips WHERE path = ?1 AND {condition})"),
            params![key],
            |row| row.get(0),
        )?;
        if holds {
            remember_highlights(&tx, key)?;
            tx.execute("DELETE FROM clips WHERE path = ?1", params![key])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn lock_conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, LibraryError> {
        self.conn.lock().map_err(|_| LibraryError::LockPoisoned)
    }
}

/// Sends the tracks file and the edited version of `path` (if any), then the clip, to
/// `recycler`. A failure on the clip leaves the clip in place, and the next scan sees the
/// missing tracks file and edited version.
fn recycle_clip(path: &Path, recycler: &dyn Recycler) -> io::Result<()> {
    for companion in [tracks_path(path), edited_path(path)] {
        if companion.is_file() {
            recycler.recycle(&companion)?;
        }
    }
    recycler.recycle(path)
}

/// The tracks columns of a new row: the tracks of `meta` and the size of its tracks file, or
/// none when the file is not on the disk.
pub(crate) struct TracksColumns {
    tracks: String,
    bytes: u64,
}

impl TracksColumns {
    /// Reads the size of the tracks file of `meta` (outside the lock of the index).
    ///
    /// Skips the filesystem stat when `meta.tracks` is empty (such as a fresh save before
    /// the background tracks worker writes `<clip>.tracks.m4a`).
    pub(crate) fn of(meta: &ClipMeta) -> Self {
        if meta.tracks.is_empty() {
            return Self {
                tracks: String::new(),
                bytes: 0,
            };
        }
        let bytes = tracks_file_bytes(&meta.path);
        let tracks = if bytes > 0 {
            encode_tracks(&meta.tracks)
        } else {
            String::new()
        };
        Self { tracks, bytes }
    }
}

/// Inserts the row of `meta`, or updates the columns of `meta` in its row. The other columns
/// (edits, versions, transcript, the list `Highlights`) do not change.
pub(crate) fn upsert_clip(
    conn: &Connection,
    meta: &ClipMeta,
    tracks: &TracksColumns,
) -> rusqlite::Result<()> {
    conn.execute(
        r#"
        INSERT INTO clips (
            path, game, created_unix_ms, duration_ms, bytes,
            limit_bytes, width, height, fps, favorite, title, tracks, tracks_bytes, bookmarks
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
        ON CONFLICT(path) DO UPDATE SET
            game = excluded.game,
            created_unix_ms = excluded.created_unix_ms,
            duration_ms = excluded.duration_ms,
            bytes = excluded.bytes,
            limit_bytes = excluded.limit_bytes,
            width = excluded.width,
            height = excluded.height,
            fps = excluded.fps,
            favorite = excluded.favorite,
            title = excluded.title,
            tracks = excluded.tracks,
            tracks_bytes = excluded.tracks_bytes,
            bookmarks = excluded.bookmarks
        "#,
        params![
            path_to_string(&meta.path),
            &meta.game,
            meta.created_unix_ms,
            i64::from(meta.duration_ms),
            u64_to_i64(meta.bytes),
            meta.limit_bytes.map(u64_to_i64),
            i64::from(meta.width),
            i64::from(meta.height),
            i64::from(meta.fps),
            i64::from(meta.favorite),
            meta.title.as_deref(),
            &tracks.tracks,
            u64_to_i64(tracks.bytes),
            encode_bookmarks(&meta.bookmarks),
        ],
    )?;
    Ok(())
}

/// A file that [`Library::scan`] adds.
struct NewClip {
    meta: ClipMeta,
    tracks_bytes: u64,
    /// The file is directly in the folder `Highlights`.
    listed: bool,
}

/// The size of the tracks file of the clip at `clip`, or 0 when there is none.
fn tracks_file_bytes(clip: &Path) -> u64 {
    fs::metadata(tracks_path(clip))
        .ok()
        .filter(fs::Metadata::is_file)
        .map_or(0, |m| m.len())
}

/// The tracks and the size of the tracks file of `clip`. A file that does not parse keeps
/// its size (the storage counts it) with no tracks, and goes into `failed`.
fn read_tracks_file(clip: &Path, failed: &mut Vec<ScanFailure>) -> (Vec<TrackInfo>, u64) {
    let bytes = tracks_file_bytes(clip);
    if bytes == 0 {
        return (Vec::new(), 0);
    }
    let file = tracks_path(clip);
    match read_track_list(&file) {
        Ok(tracks) => (tracks, bytes),
        Err(err) => {
            failed.push(ScanFailure {
                path: file,
                reason: err.to_string(),
            });
            (Vec::new(), bytes)
        }
    }
}

/// `Game:2,Discord:2,Mic:1`: the `tracks` column.
fn encode_tracks(tracks: &[TrackInfo]) -> String {
    tracks
        .iter()
        .map(|t| format!("{}:{}", t.id.title(), t.channels))
        .collect::<Vec<_>>()
        .join(",")
}

/// The tracks of a `tracks` column. Unknown entries are skipped.
fn decode_tracks(text: &str) -> Vec<TrackInfo> {
    text.split(',')
        .filter_map(|item| {
            let (title, channels) = item.split_once(':')?;
            let id = TrackId::from_title(title)?;
            Some(TrackInfo::new(id, channels.parse().ok()?))
        })
        .collect()
}

/// `1200,15400`: the `bookmarks` column (milliseconds from the start of the clip).
fn encode_bookmarks(bookmarks: &[u32]) -> String {
    bookmarks
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// The marks of a `bookmarks` column. Entries that are no number are skipped.
fn decode_bookmarks(text: &str) -> Vec<u32> {
    text.split(',')
        .filter_map(|item| item.parse().ok())
        .collect()
}

fn is_sqlite_busy(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error {
                code: ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked,
                ..
            },
            _,
        )
    )
}

/// Switches the database into WAL mode, retrying transient `SQLITE_BUSY` errors up to
/// [`BUSY_TIMEOUT_MS`].
///
/// Switching a brand-new database from rollback journal mode to WAL upgrades a shared lock
/// to an exclusive lock, which SQLite can fail immediately with `SQLITE_BUSY` without waiting
/// for `busy_timeout` when two processes open the database at the exact same instant.
fn enable_wal_mode(conn: &Connection) -> Result<(), LibraryError> {
    let deadline = Instant::now() + Duration::from_millis(BUSY_TIMEOUT_MS);
    let mut attempt: u32 = 0;

    loop {
        match conn.query_row("PRAGMA journal_mode;", [], |row| row.get::<_, String>(0)) {
            Ok(mode) if mode.eq_ignore_ascii_case("wal") => return Ok(()),
            Ok(_) => {}
            Err(err) if is_sqlite_busy(&err) && Instant::now() < deadline => {
                attempt = attempt.saturating_add(1);
                thread::sleep(Duration::from_millis(u64::from(attempt.min(20))));
                continue;
            }
            Err(err) => return Err(LibraryError::Db(err)),
        }

        match conn.query_row("PRAGMA journal_mode = WAL;", [], |row| {
            row.get::<_, String>(0)
        }) {
            Ok(_) => return Ok(()),
            Err(err) if is_sqlite_busy(&err) && Instant::now() < deadline => {
                attempt = attempt.saturating_add(1);
                thread::sleep(Duration::from_millis(u64::from(attempt.min(20))));
            }
            Err(err) => return Err(LibraryError::Db(err)),
        }
    }
}

fn apply_migrations(conn: &mut Connection) -> Result<(), LibraryError> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS schema_version (
            version INTEGER PRIMARY KEY,
            applied_unix_ms INTEGER NOT NULL
        );
        "#,
    )?;

    let current_i64: i64 = tx.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_version",
        [],
        |row| row.get(0),
    )?;
    let current = u32::try_from(current_i64).unwrap_or(0);

    if current > LATEST_SCHEMA_VERSION {
        return Err(LibraryError::UnsupportedSchema {
            found: current,
            supported: LATEST_SCHEMA_VERSION,
        });
    }

    let now_ms = system_time_to_unix_ms(SystemTime::now());
    for &(version, sql) in MIGRATIONS {
        if version > current {
            tx.execute_batch(sql)?;
            tx.execute(
                "INSERT INTO schema_version (version, applied_unix_ms) VALUES (?1, ?2)",
                params![i64::from(version), now_ms],
            )?;
        }
    }

    tx.commit()?;
    Ok(())
}

fn row_to_clip_meta(row: &Row<'_>) -> rusqlite::Result<ClipMeta> {
    let path: String = row.get(0)?;
    let game: String = row.get(1)?;
    let created_unix_ms: i64 = row.get(2)?;
    let duration_ms: i64 = row.get(3)?;
    let bytes: i64 = row.get(4)?;
    let limit_bytes: Option<i64> = row.get(5)?;
    let width: i64 = row.get(6)?;
    let height: i64 = row.get(7)?;
    let fps: i64 = row.get(8)?;
    let favorite: i64 = row.get(9)?;
    let title: Option<String> = row.get(10)?;
    let tracks: String = row.get(11)?;
    let bookmarks: String = row.get(12)?;

    Ok(ClipMeta {
        path: PathBuf::from(path),
        game,
        created_unix_ms,
        duration_ms: u32::try_from(duration_ms).unwrap_or(0),
        bytes: u64::try_from(bytes).unwrap_or(0),
        limit_bytes: limit_bytes.map(|v| u64::try_from(v).unwrap_or(0)),
        width: u32::try_from(width).unwrap_or(0),
        height: u32::try_from(height).unwrap_or(0),
        fps: u32::try_from(fps).unwrap_or(0),
        favorite: favorite != 0,
        title,
        tracks: decode_tracks(&tracks),
        bookmarks: decode_bookmarks(&bookmarks),
    })
}

/// The columns of a [`ClipRecord`]: the columns of [`row_to_clip_meta`], then the edits, the
/// edited version and the last export target.
const RECORD_COLUMNS: &str = "path, game, created_unix_ms, duration_ms, bytes, limit_bytes, \
    width, height, fps, favorite, title, tracks, bookmarks, edits, edited_edits, edited_bytes, \
    edited_duration_ms, edited_width, edited_height, edited_fps, edited_limit_bytes, \
    export_target, edited_target";

/// A row of [`RECORD_COLUMNS`] before its JSON is read.
struct RawRecord {
    meta: ClipMeta,
    edits: Option<String>,
    edited_edits: Option<String>,
    edited: [i64; 5],
    edited_limit_bytes: Option<i64>,
    export_target: Option<String>,
    edited_target: Option<String>,
}

impl RawRecord {
    fn parse(self) -> Result<ClipRecord, LibraryError> {
        let edits = self
            .edits
            .map(|text| serde_json::from_str(&text))
            .transpose()?;
        let [bytes, duration_ms, width, height, fps] = self.edited;
        let edited = match self.edited_edits {
            Some(text) => Some(EditedVersion {
                path: edited_path(&self.meta.path),
                bytes: u64::try_from(bytes).unwrap_or(0),
                render: Render {
                    duration_ms: u32::try_from(duration_ms).unwrap_or(0),
                    width: u32::try_from(width).unwrap_or(0),
                    height: u32::try_from(height).unwrap_or(0),
                    fps: u32::try_from(fps).unwrap_or(0),
                    limit_bytes: self
                        .edited_limit_bytes
                        .map(|v| u64::try_from(v).unwrap_or(0)),
                    edits: serde_json::from_str(&text)?,
                    target: self.edited_target,
                },
            }),
            None => None,
        };
        Ok(ClipRecord {
            meta: self.meta,
            edits,
            edited,
            export_target: self.export_target,
        })
    }
}

fn row_to_raw_record(row: &Row<'_>) -> rusqlite::Result<RawRecord> {
    Ok(RawRecord {
        meta: row_to_clip_meta(row)?,
        edits: row.get(13)?,
        edited_edits: row.get(14)?,
        edited: [
            row.get(15)?,
            row.get(16)?,
            row.get(17)?,
            row.get(18)?,
            row.get(19)?,
        ],
        edited_limit_bytes: row.get(20)?,
        export_target: row.get(21)?,
        edited_target: row.get(22)?,
    })
}

fn collect_mp4_files(root: &Path, out: &mut Vec<PathBuf>, failed: &mut Vec<ScanFailure>) {
    if !root.exists() {
        return;
    }

    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(err) => {
                failed.push(ScanFailure {
                    path: dir,
                    reason: err.to_string(),
                });
                continue;
            }
        };

        for entry_res in entries {
            let entry = match entry_res {
                Ok(e) => e,
                Err(err) => {
                    failed.push(ScanFailure {
                        path: dir.clone(),
                        reason: err.to_string(),
                    });
                    continue;
                }
            };

            let path = entry.path();
            let file_type = match entry.file_type() {
                Ok(ft) => ft,
                Err(err) => {
                    failed.push(ScanFailure {
                        path,
                        reason: err.to_string(),
                    });
                    continue;
                }
            };

            if file_type.is_dir() {
                stack.push(path);
            } else if file_type.is_file() && is_mp4_path(&path) && !is_edited_path(&path) {
                out.push(path);
            }
        }
    }
}

fn is_mp4_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4"))
}

/// The game of a new file that the scan finds, and whether the file is in the list
/// `Highlights` (directly in the folder `Highlights` of `clip_root`). The folder `Highlights`
/// is never a game: a file in it gets the game of its file name.
fn classify(clip_root: &Path, file_path: &Path) -> (String, bool) {
    if let Ok(rel) = file_path.strip_prefix(clip_root) {
        let mut components = rel.components();
        if let Some(Component::Normal(first)) = components.next() {
            let depth = 1 + components.count();
            if depth >= 2 {
                return match game_of_folder(&first.to_string_lossy()) {
                    Some(game) => (game, false),
                    None => (game_of_file_name(file_path), depth == 2),
                };
            }
        }
    }
    ("Unknown".to_owned(), false)
}

pub(crate) fn path_to_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub(crate) fn u64_to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn system_time_to_unix_ms(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(dur) => i64::try_from(dur.as_millis()).unwrap_or(i64::MAX),
        Err(err) => {
            let before = i64::try_from(err.duration().as_millis()).unwrap_or(i64::MAX);
            before.saturating_neg()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_wal_busy_timeout_and_schema_version() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("sub").join("library.db");
        let clip_root = dir.path().join("clips");

        let lib = Library::open(&db_path, &clip_root).unwrap();
        assert_eq!(lib.schema_version().unwrap(), LATEST_SCHEMA_VERSION);

        let conn = lib.lock_conn().unwrap();
        let journal_mode: String = conn
            .query_row("PRAGMA journal_mode;", [], |row| row.get(0))
            .unwrap();
        assert_eq!(journal_mode.to_ascii_lowercase(), "wal");

        let busy_timeout: i64 = conn
            .query_row("PRAGMA busy_timeout;", [], |row| row.get(0))
            .unwrap();
        assert_eq!(busy_timeout, BUSY_TIMEOUT_MS as i64);

        let version_rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM schema_version;", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version_rows, i64::from(LATEST_SCHEMA_VERSION));
    }

    #[test]
    fn rejects_newer_schema_version() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("library.db");
        let clip_root = dir.path().join("clips");

        let lib = Library::open(&db_path, &clip_root).unwrap();
        {
            let conn = lib.lock_conn().unwrap();
            conn.execute(
                "INSERT INTO schema_version (version, applied_unix_ms) VALUES (99, 0)",
                [],
            )
            .unwrap();
        }
        drop(lib);

        let err = Library::open(&db_path, &clip_root).unwrap_err();
        assert!(matches!(
            err,
            LibraryError::UnsupportedSchema {
                found: 99,
                supported: LATEST_SCHEMA_VERSION
            }
        ));
    }

    /// A library of an older fn8 (schema 1) keeps every value of its clips when this build
    /// adds the tracks columns, and the first tracks write changes only the tracks.
    #[test]
    fn schema_1_rows_survive_the_tracks_migration_and_the_first_tracks_write() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("library.db");
        let clip_root = dir.path().join("clips");
        std::fs::create_dir_all(&clip_root).unwrap();
        let clip = clip_root.join("Old.mp4");
        std::fs::write(&clip, b"old clip").unwrap();
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE schema_version (version INTEGER PRIMARY KEY, \
                 applied_unix_ms INTEGER NOT NULL);
                 INSERT INTO schema_version VALUES (1, 0);",
            )
            .unwrap();
            conn.execute_batch(MIGRATIONS[0].1).unwrap();
            conn.execute(
                "INSERT INTO clips VALUES (?1, 'Valorant', 1234, 29000, 8, 20000000, 1280, 720, \
                 30, 1, 'Ace')",
                params![path_to_string(&clip)],
            )
            .unwrap();
        }

        let lib = Library::open(&db_path, &clip_root).unwrap();
        assert_eq!(lib.schema_version().unwrap(), LATEST_SCHEMA_VERSION);
        let expected = ClipMeta {
            path: clip.clone(),
            game: "Valorant".into(),
            created_unix_ms: 1234,
            duration_ms: 29_000,
            bytes: 8,
            limit_bytes: Some(20_000_000),
            width: 1280,
            height: 720,
            fps: 30,
            favorite: true,
            title: Some("Ace".into()),
            tracks: Vec::new(),
            bookmarks: Vec::new(),
        };
        assert_eq!(lib.get(&clip).unwrap().unwrap(), expected);
        assert_eq!(lib.total_bytes().unwrap(), 8);

        std::fs::write(tracks_path(&clip), b"tracks").unwrap();
        let tracks = vec![TrackInfo::new(TrackId::Game, 2)];
        lib.set_tracks(&clip, &tracks).unwrap();
        drop(lib);
        let lib = Library::open(&db_path, &clip_root).unwrap();
        assert_eq!(
            lib.get(&clip).unwrap().unwrap(),
            ClipMeta { tracks, ..expected }
        );
        assert_eq!(lib.total_bytes().unwrap(), 8 + 6);
    }

    /// A library of schema 2 (WP-A4) keeps every value of its clips when this build adds the
    /// edits column, and the first edits write changes only the edits.
    #[test]
    fn schema_2_rows_survive_the_edits_migration_and_the_first_edits_write() {
        use fn8_types::edit::{Speed, TextItem, TextSize, TrackMix};

        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("library.db");
        let clip_root = dir.path().join("clips");
        std::fs::create_dir_all(&clip_root).unwrap();
        let clip = clip_root.join("Valorant").join("Old.mp4");
        std::fs::create_dir_all(clip.parent().unwrap()).unwrap();
        std::fs::write(&clip, b"old clip").unwrap();
        std::fs::write(tracks_path(&clip), b"three tracks").unwrap();
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE schema_version (version INTEGER PRIMARY KEY, \
                 applied_unix_ms INTEGER NOT NULL);
                 INSERT INTO schema_version VALUES (1, 0);
                 INSERT INTO schema_version VALUES (2, 0);",
            )
            .unwrap();
            conn.execute_batch(MIGRATIONS[0].1).unwrap();
            conn.execute_batch(MIGRATIONS[1].1).unwrap();
            conn.execute(
                "INSERT INTO clips VALUES (?1, 'Valorant', 1234, 30000, 8, 50000000, 1600, 900, \
                 60, 1, 'Clutch 1v3', 'Game:2,Discord:2,Mic:1', 12)",
                params![path_to_string(&clip)],
            )
            .unwrap();
        }

        let lib = Library::open(&db_path, &clip_root).unwrap();
        assert_eq!(lib.schema_version().unwrap(), LATEST_SCHEMA_VERSION);
        let expected = ClipMeta {
            path: clip.clone(),
            game: "Valorant".into(),
            created_unix_ms: 1234,
            duration_ms: 30_000,
            bytes: 8,
            limit_bytes: Some(50_000_000),
            width: 1600,
            height: 900,
            fps: 60,
            favorite: true,
            title: Some("Clutch 1v3".into()),
            // A row of WP-A4: three tracks, no Music (WP-A6 matches tracks by title).
            tracks: [TrackId::Game, TrackId::Discord, TrackId::Mic]
                .into_iter()
                .map(|id| TrackInfo::new(id, id.channels()))
                .collect(),
            bookmarks: Vec::new(),
        };
        assert_eq!(lib.get(&clip).unwrap().unwrap(), expected);
        assert_eq!(lib.edits(&clip).unwrap(), None);
        assert_eq!(lib.total_bytes().unwrap(), 8 + 12);

        let mut edits = ClipEdits::new(30_000);
        edits.start_ms = 2_000;
        edits.parts[0].end_ms = 10_000;
        edits.parts.push(fn8_types::edit::Part {
            start_ms: 10_000,
            end_ms: 30_000,
            removed: false,
            speed: Speed::Half,
        });
        edits.crop_9x16 = Some(0.25);
        edits.texts.push(TextItem {
            start_ms: 3_000,
            end_ms: 6_000,
            text: "FINALLY".into(),
            x: 0.5,
            y: 0.7,
            size: TextSize::L,
        });
        edits.tracks.push(TrackMix {
            id: TrackId::Mic,
            gain_db: -6,
            muted: true,
        });
        edits.smooth = true;
        assert_eq!(edits.validate(30_000), Ok(()));
        lib.set_edits(&clip, Some(&edits)).unwrap();
        // A later index update of the clip (the recorder, a scan) keeps the edits.
        lib.add(&expected).unwrap();
        drop(lib);

        let lib = Library::open(&db_path, &clip_root).unwrap();
        assert_eq!(lib.get(&clip).unwrap().unwrap(), expected);
        assert_eq!(lib.edits(&clip).unwrap(), Some(edits));
        assert_eq!(lib.total_bytes().unwrap(), 8 + 12);
        let renamed = lib.rename_file(&clip, "Ace").unwrap();
        assert!(
            lib.edits(&renamed).unwrap().is_some(),
            "the edits follow a rename"
        );
        lib.set_edits(&renamed, None).unwrap();
        assert_eq!(lib.edits(&renamed).unwrap(), None);
        assert!(matches!(lib.edits(&clip), Err(LibraryError::NotFound(_))));
        assert!(matches!(
            lib.set_edits(&clip, None),
            Err(LibraryError::NotFound(_))
        ));
    }

    /// Moves recycled files into a `bin` folder, so a test can see them.
    struct BinRecycler(PathBuf);

    impl Recycler for BinRecycler {
        fn recycle(&self, path: &Path) -> io::Result<()> {
            fs::create_dir_all(&self.0)?;
            let name = format!(
                "{}-{}",
                fs::read_dir(&self.0)?.count(),
                path.file_name().unwrap().to_string_lossy()
            );
            fs::rename(path, self.0.join(name))
        }
    }

    /// A library of schema 3 (WP-U3) with a value that is not the default in every column
    /// opens as schema 4 with every value kept, and the first write of an edited version and a
    /// later index update of the recorder change only the new columns.
    #[test]
    fn schema_3_rows_survive_the_versions_migration_and_the_first_save() {
        use fn8_types::edit::{Speed, TextItem, TextSize, TrackMix};

        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("library.db");
        let clip_root = dir.path().join("clips");
        let clip = clip_root
            .join("Valorant")
            .join("Valorant 2026-12-04 21-30-33.mp4");
        fs::create_dir_all(clip.parent().unwrap()).unwrap();
        fs::write(&clip, b"old clip").unwrap();
        fs::write(tracks_path(&clip), b"four tracks").unwrap();

        let mut edits = ClipEdits::new(30_000);
        edits.start_ms = 1_500;
        edits.end_ms = 28_000;
        edits.parts[0].end_ms = 12_000;
        edits.parts.push(fn8_types::edit::Part {
            start_ms: 12_000,
            end_ms: 30_000,
            removed: false,
            speed: Speed::Double,
        });
        edits.crop_9x16 = Some(0.4);
        edits.texts.push(TextItem {
            start_ms: 2_000,
            end_ms: 5_000,
            text: "ACE".into(),
            x: 0.5,
            y: 0.8,
            size: TextSize::M,
        });
        edits.tracks.push(TrackMix {
            id: TrackId::Discord,
            gain_db: -4,
            muted: false,
        });
        edits.mix_gain_db = 3;
        edits.mix_muted = true;
        edits.smooth = true;
        assert_eq!(edits.validate(30_000), Ok(()));
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE schema_version (version INTEGER PRIMARY KEY, \
                 applied_unix_ms INTEGER NOT NULL);
                 INSERT INTO schema_version VALUES (1, 0);
                 INSERT INTO schema_version VALUES (2, 0);
                 INSERT INTO schema_version VALUES (3, 0);",
            )
            .unwrap();
            for (_, sql) in &MIGRATIONS[..3] {
                conn.execute_batch(sql).unwrap();
            }
            conn.execute(
                "INSERT INTO clips VALUES (?1, 'Valorant', 1796416233000, 30000, 8, 20000000, \
                 1600, 900, 60, 1, 'Clutch 1v3 on Ascent', 'Game:2,Discord:2,Music:2,Mic:1', \
                 11, ?2)",
                params![
                    path_to_string(&clip),
                    serde_json::to_string(&edits).unwrap()
                ],
            )
            .unwrap();
        }

        let lib = Library::open(&db_path, &clip_root).unwrap();
        assert_eq!(lib.schema_version().unwrap(), LATEST_SCHEMA_VERSION);
        let expected = ClipMeta {
            path: clip.clone(),
            game: "Valorant".into(),
            created_unix_ms: 1_796_416_233_000,
            duration_ms: 30_000,
            bytes: 8,
            limit_bytes: Some(20_000_000),
            width: 1600,
            height: 900,
            fps: 60,
            favorite: true,
            title: Some("Clutch 1v3 on Ascent".into()),
            tracks: TrackId::ALL
                .into_iter()
                .map(|id| TrackInfo::new(id, id.channels()))
                .collect(),
            bookmarks: Vec::new(),
        };
        let before = ClipRecord {
            meta: expected.clone(),
            edits: Some(edits.clone()),
            edited: None,
            export_target: None,
        };
        assert_eq!(lib.record(&clip).unwrap(), Some(before));
        assert_eq!(lib.total_bytes().unwrap(), 8 + 11);

        // The first write of the new columns: a Save, and the target of the export.
        let staged = crate::edited::staged_edited_path(&clip);
        fs::write(&staged, b"edited render").unwrap();
        let render = Render {
            duration_ms: 20_250,
            width: 1280,
            height: 720,
            fps: 60,
            limit_bytes: Some(20_000_000),
            edits: edits.clone(),
            target: Some(r#"{"kind":"fit_20mb"}"#.into()),
        };
        let recycler = BinRecycler(dir.path().join("bin"));
        lib.save_edited(&clip, &staged, &render, &recycler).unwrap();
        // A later Save as new with another target changes only the last export target.
        lib.set_export_target(&clip, Some(r#"{"kind":"fit_50mb"}"#))
            .unwrap();
        // The recorder updates the row of the clip (`add` on the same path).
        lib.add(&expected).unwrap();
        drop(lib);

        let lib = Library::open(&db_path, &clip_root).unwrap();
        let after = lib.record(&clip).unwrap().unwrap();
        assert_eq!(after.meta, expected);
        assert_eq!(after.edits, Some(edits));
        assert_eq!(
            after.edited,
            Some(EditedVersion {
                path: edited_path(&clip),
                bytes: 13,
                render,
            }),
            "the target of the edited version is still Fit 20 MB"
        );
        assert_eq!(
            after.export_target.as_deref(),
            Some(r#"{"kind":"fit_50mb"}"#)
        );
        assert_eq!(lib.total_bytes().unwrap(), 8 + 11 + 13);
    }

    /// Acceptance 6 of WP-SB2 on a copy of a schema 4 library with non-default values: the
    /// migration adds the transcript, and the first transcript and subtitles writes keep the
    /// favorite, the title, the tracks, the edits and the edited version.
    #[test]
    fn schema_4_rows_survive_the_transcript_migration_and_the_first_subtitles_write() {
        use fn8_types::edit::{
            Speed, SubtitleLine, SubtitleStyle, SubtitleWord, TextItem, TextSize, TrackMix,
            VoiceTrack,
        };

        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("library.db");
        let clip_root = dir.path().join("clips");
        let clip = clip_root.join("Valorant").join("Flick.mp4");
        fs::create_dir_all(clip.parent().unwrap()).unwrap();
        fs::write(&clip, b"old clip").unwrap();
        fs::write(tracks_path(&clip), b"four tracks").unwrap();
        let mut edits = ClipEdits::new(30_000);
        edits.end_ms = 28_000;
        edits.parts[0].end_ms = 12_000;
        edits.parts.push(fn8_types::edit::Part {
            start_ms: 12_000,
            end_ms: 30_000,
            removed: false,
            speed: Speed::Half,
        });
        edits.crop_9x16 = Some(0.4);
        edits.texts.push(TextItem {
            start_ms: 2_000,
            end_ms: 5_000,
            text: "ACE".into(),
            x: 0.5,
            y: 0.8,
            size: TextSize::L,
        });
        edits.tracks.push(TrackMix {
            id: TrackId::Mic,
            gain_db: 6,
            muted: false,
        });
        let edited_json = serde_json::to_string(&edits).unwrap();
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE schema_version (version INTEGER PRIMARY KEY, \
                 applied_unix_ms INTEGER NOT NULL);
                 INSERT INTO schema_version VALUES (1, 0);
                 INSERT INTO schema_version VALUES (2, 0);
                 INSERT INTO schema_version VALUES (3, 0);
                 INSERT INTO schema_version VALUES (4, 0);",
            )
            .unwrap();
            for (_, sql) in &MIGRATIONS[..4] {
                conn.execute_batch(sql).unwrap();
            }
            conn.execute(
                "INSERT INTO clips (path, game, created_unix_ms, duration_ms, bytes, \
                 limit_bytes, width, height, fps, favorite, title, tracks, tracks_bytes, edits, \
                 export_target) VALUES (?1, 'Valorant', 1796416233000, 30000, 8, 20000000, \
                 1600, 900, 60, 1, 'Flick on Ascent', 'Game:2,Discord:2,Mic:1', 11, ?2, \
                 '{\"kind\":\"fit_50mb\"}')",
                params![path_to_string(&clip), edited_json],
            )
            .unwrap();
        }
        // The test works on a copy of that database, as the brief asks.
        let copy = dir.path().join("library-copy.db");
        fs::copy(&db_path, &copy).unwrap();
        let lib = Library::open(&copy, &clip_root).unwrap();
        assert_eq!(lib.schema_version().unwrap(), LATEST_SCHEMA_VERSION);
        let before = lib.record(&clip).unwrap().unwrap();
        assert!(before.meta.favorite);
        assert_eq!(before.meta.title.as_deref(), Some("Flick on Ascent"));
        assert_eq!(lib.transcript(&clip).unwrap(), None);
        assert!(lib.pending_auto_subtitles().unwrap().is_empty());

        let line = SubtitleLine {
            start_ms: 9_000,
            end_ms: 10_800,
            words: vec![SubtitleWord {
                text: "low".into(),
                start_ms: 9_000,
                end_ms: 9_400,
            }],
            track: VoiceTrack::Discord,
            speaker: 2,
            unsure: None,
            share: None,
        };
        let transcript = Transcript {
            lines: vec![line],
            tracks: vec![VoiceTrack::Mic, VoiceTrack::Discord],
            split: None,
        };
        lib.set_auto_subtitles(&clip, true).unwrap();
        assert_eq!(lib.pending_auto_subtitles().unwrap(), vec![clip.clone()]);
        lib.set_transcript(&clip, Some(&transcript)).unwrap();
        assert!(lib.pending_auto_subtitles().unwrap().is_empty());
        let mut with_subtitles = edits.clone();
        with_subtitles.subtitles = transcript.subtitles(SubtitleStyle::default());
        lib.set_edits(&clip, Some(&with_subtitles)).unwrap();
        drop(lib);

        let lib = Library::open(&copy, &clip_root).unwrap();
        let after = lib.record(&clip).unwrap().unwrap();
        assert_eq!(after.meta, before.meta);
        assert_eq!(after.edited, before.edited);
        assert_eq!(after.export_target, before.export_target);
        let mut stored = after.edits.unwrap();
        assert!(stored.subtitles.is_some());
        stored.subtitles = None;
        assert_eq!(stored, edits, "every old edit is the same");
        assert_eq!(lib.transcript(&clip).unwrap(), Some(transcript.clone()));
        // `Remove subtitles` removes them from the edits; the transcript stays.
        lib.set_edits(&clip, Some(&edits)).unwrap();
        assert_eq!(lib.transcript(&clip).unwrap(), Some(transcript));
    }

    /// Acceptance 5 of WP-SB4 (decision 5 of `design/v2/spec.md` section 22.18): stored edits
    /// of an earlier build with subtitles in a color other than white, cuts, a speed, a crop,
    /// a text item and track volumes load with a speaker for each track in that color. The
    /// first write stores the speakers; a load of it gives each value again, and each value of
    /// the old JSON is in the stored JSON.
    #[test]
    fn the_first_speaker_write_keeps_each_old_edit() {
        use fn8_types::edit::VoiceTrack;

        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("library.db");
        let clip_root = dir.path().join("clips");
        let clip = clip_root.join("Overwatch 2").join("Team wipe.mp4");
        fs::create_dir_all(clip.parent().unwrap()).unwrap();
        fs::write(&clip, b"old clip").unwrap();
        let old = r##"{"start_ms":500,"end_ms":29000,"parts":[{"start_ms":0,"end_ms":10000,
            "removed":false,"speed":"2x"},{"start_ms":10000,"end_ms":12000,"removed":true,
            "speed":"1x"},{"start_ms":12000,"end_ms":30000,"removed":false,"speed":"0.5x"}],
            "crop_9x16":0.3,"texts":[{"start_ms":1000,"end_ms":3000,"text":"ACE","x":0.4,
            "y":0.2,"size":"l"}],"tracks":[{"id":"game","gain_db":-6,"muted":false},
            {"id":"discord","gain_db":4,"muted":false},{"id":"mic","gain_db":2,"muted":true}],
            "mix_gain_db":0,"mix_muted":false,"smooth":true,"subtitles":{"style":{"kind":"pop",
            "size":"s","font":"Impact","color":"#33E0FF","highlight":"#FF4D4D","position":{
            "x":0.3,"y":0.6}},"lines":[{"start_ms":1000,"end_ms":2000,"words":[{"text":"gg",
            "start_ms":1000,"end_ms":1200}],"track":"mic"},{"start_ms":2000,"end_ms":3500,
            "words":[{"text":"nice","start_ms":2000,"end_ms":2300},{"text":"one",
            "start_ms":2400,"end_ms":2600}],"track":"discord"}]}}"##;
        let old_transcript = r#"{"lines":[{"start_ms":2000,"end_ms":3500,"words":[{"text":
            "nice","start_ms":2000,"end_ms":2300}],"track":"discord"}],"tracks":["mic",
            "discord"],"language":"auto"}"#;
        {
            let lib = Library::open(&db_path, &clip_root).unwrap();
            let conn = lib.lock_conn().unwrap();
            conn.execute(
                "INSERT INTO clips (path, game, created_unix_ms, duration_ms, bytes, \
                 limit_bytes, width, height, fps, favorite, title, tracks, tracks_bytes, edits, \
                 transcript) VALUES (?1, 'Overwatch 2', 1796592633000, 30000, 8, 20000000, \
                 1920, 1080, 60, 1, 'Team wipe', 'Game:2,Discord:2,Mic:1', 0, ?2, ?3)",
                params![path_to_string(&clip), old, old_transcript],
            )
            .unwrap();
        }
        let lib = Library::open(&db_path, &clip_root).unwrap();
        let loaded = lib.record(&clip).unwrap().unwrap().edits.unwrap();
        assert_eq!(loaded.validate(30_000), Ok(()));
        let subs = loaded.subtitles.as_ref().unwrap();
        let speakers: Vec<(u8, &str, VoiceTrack, bool)> = subs
            .speakers
            .iter()
            .map(|s| (s.number, s.color.as_str(), s.source, s.hidden))
            .collect();
        assert_eq!(
            speakers,
            vec![
                (1, "#33E0FF", VoiceTrack::Mic, false),
                (2, "#33E0FF", VoiceTrack::Discord, false)
            ]
        );
        let transcript = lib.transcript(&clip).unwrap().unwrap();
        assert_eq!(transcript.lines[0].speaker, 2);
        assert!(transcript.needs_split(), "the info bar `Not split`");
        // The first write with the speakers.
        lib.set_edits(&clip, Some(&loaded)).unwrap();
        drop(lib);

        let lib = Library::open(&db_path, &clip_root).unwrap();
        let record = lib.record(&clip).unwrap().unwrap();
        assert_eq!(record.edits.as_ref(), Some(&loaded));
        assert!(record.meta.favorite);
        assert_eq!(record.meta.title.as_deref(), Some("Team wipe"));
        let stored: String = lib
            .lock_conn()
            .unwrap()
            .query_row("SELECT edits FROM clips", [], |row| row.get(0))
            .unwrap();
        let stored: serde_json::Value = serde_json::from_str(&stored).unwrap();
        let before: serde_json::Value = serde_json::from_str(old).unwrap();
        fn contains(new: &serde_json::Value, old: &serde_json::Value, at: &str) {
            match (old, new) {
                (serde_json::Value::Object(o), serde_json::Value::Object(n)) => {
                    for (key, value) in o {
                        let inner = n.get(key).unwrap_or_else(|| panic!("{at}.{key} is gone"));
                        contains(inner, value, &format!("{at}.{key}"));
                    }
                }
                (serde_json::Value::Array(o), serde_json::Value::Array(n)) => {
                    assert_eq!(o.len(), n.len(), "{at}");
                    for (i, (a, b)) in o.iter().zip(n).enumerate() {
                        contains(b, a, &format!("{at}[{i}]"));
                    }
                }
                _ => assert_eq!(new, old, "{at}"),
            }
        }
        contains(&stored, &before, "edits");
        assert_eq!(stored["subtitles"]["speakers"][1]["color"], "#33E0FF");
    }

    /// Acceptance 3 of WP-AC6 on a copy of a schema 5 library with a value that is not the
    /// default in each column: it opens as schema 6 with each old value the same, no clip is in
    /// the list `Highlights`, and the first writes of the feature (a touch, a label, the cap)
    /// keep each old value.
    #[test]
    fn schema_5_rows_survive_the_highlights_migration_and_the_first_highlights_write() {
        use crate::highlights::ClipHighlights;
        use fn8_types::edit::{SubtitleLine, SubtitleWord, TextItem, TextSize, VoiceTrack};
        use fn8_types::highlight::{HighlightKind, HighlightLabel, HighlightMark};

        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("library.db");
        let clip_root = dir.path().join("clips");
        let clip = clip_root
            .join("Valorant")
            .join("Valorant 2026-12-06 21-30-33.mp4");
        fs::create_dir_all(clip.parent().unwrap()).unwrap();
        fs::write(&clip, b"old clip").unwrap();
        fs::write(tracks_path(&clip), b"four tracks").unwrap();
        fs::write(edited_path(&clip), b"edited version").unwrap();
        let mut edits = ClipEdits::new(30_000);
        edits.start_ms = 4_000;
        edits.crop_9x16 = Some(0.3);
        edits.texts.push(TextItem {
            start_ms: 5_000,
            end_ms: 7_000,
            text: "CLUTCH".into(),
            x: 0.5,
            y: 0.75,
            size: TextSize::M,
        });
        let edits_json = serde_json::to_string(&edits).unwrap();
        let transcript = Transcript {
            lines: vec![SubtitleLine {
                start_ms: 9_000,
                end_ms: 10_000,
                words: vec![SubtitleWord {
                    text: "nice".into(),
                    start_ms: 9_000,
                    end_ms: 9_400,
                }],
                track: VoiceTrack::Mic,
                speaker: 1,
                unsure: None,
                share: None,
            }],
            tracks: vec![VoiceTrack::Mic],
            split: None,
        };
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE schema_version (version INTEGER PRIMARY KEY, \
                 applied_unix_ms INTEGER NOT NULL);",
            )
            .unwrap();
            for (version, sql) in &MIGRATIONS[..5] {
                conn.execute_batch(sql).unwrap();
                conn.execute(
                    "INSERT INTO schema_version VALUES (?1, 0)",
                    params![i64::from(*version)],
                )
                .unwrap();
            }
            conn.execute(
                "INSERT INTO clips (path, game, created_unix_ms, duration_ms, bytes, \
                 limit_bytes, width, height, fps, favorite, title, tracks, tracks_bytes, edits, \
                 edited_edits, edited_bytes, edited_duration_ms, edited_width, edited_height, \
                 edited_fps, edited_limit_bytes, edited_target, export_target, transcript, \
                 auto_subtitles) VALUES (?1, 'Valorant', 1796592633000, 30000, 8, 20000000, \
                 1600, 900, 60, 1, 'Sam clutch on Lotus', 'Game:2,Discord:2,Mic:1', 11, ?2, ?2, \
                 14, 26000, 1280, 720, 60, 20000000, '{\"kind\":\"fit_20mb\"}', \
                 '{\"kind\":\"fit_50mb\"}', ?3, 1)",
                params![
                    path_to_string(&clip),
                    edits_json,
                    serde_json::to_string(&transcript).unwrap()
                ],
            )
            .unwrap();
        }
        // The test works on a copy of that index, as the integrator does with the real one.
        let copy = dir.path().join("library-copy.db");
        fs::copy(&db_path, &copy).unwrap();
        let lib = Library::open(&copy, &clip_root).unwrap();
        assert_eq!(lib.schema_version().unwrap(), LATEST_SCHEMA_VERSION);
        let before = lib.record(&clip).unwrap().unwrap();
        assert!(before.meta.favorite);
        assert_eq!(before.meta.title.as_deref(), Some("Sam clutch on Lotus"));
        assert_eq!(before.meta.tracks.len(), 3);
        assert_eq!(before.edits, Some(edits.clone()));
        let edited = before.edited.clone().unwrap();
        assert_eq!((edited.bytes, edited.render.width), (14, 1280));
        assert_eq!(
            edited.render.target.as_deref(),
            Some(r#"{"kind":"fit_20mb"}"#)
        );
        assert_eq!(
            before.export_target.as_deref(),
            Some(r#"{"kind":"fit_50mb"}"#)
        );
        assert_eq!(lib.transcript(&clip).unwrap(), Some(transcript.clone()));
        // The mark of an automatic subtitles job stays (a transcript exists, so no job).
        let conn = lib.lock_conn().unwrap();
        let auto_subtitles: bool = conn
            .query_row("SELECT auto_subtitles FROM clips", [], |row| row.get(0))
            .unwrap();
        drop(conn);
        assert!(auto_subtitles);
        // No clip is in the list after the migration.
        assert_eq!(
            lib.highlights(&clip).unwrap(),
            Some(ClipHighlights::default())
        );
        assert!(lib.all_highlights().unwrap().is_empty());
        assert_eq!(lib.highlights_bytes().unwrap(), 0);
        assert_eq!(lib.total_bytes().unwrap(), 8 + 11 + 14);

        // The first writes of the feature: the recorder gives the F8 clip a label, the app
        // touches it, the cap of the list runs.
        let marks = [HighlightMark {
            kind: HighlightKind::Kill,
            at_ms: 26_000,
        }];
        lib.set_highlights(&clip, Some(HighlightLabel::Kill), &marks)
            .unwrap();
        lib.touch(&clip).unwrap();
        let recycler = BinRecycler(dir.path().join("bin"));
        assert!(lib.enforce_highlights_cap(0, &recycler).unwrap().is_empty());
        drop(lib);

        let lib = Library::open(&copy, &clip_root).unwrap();
        assert_eq!(lib.record(&clip).unwrap().unwrap(), before);
        assert_eq!(lib.transcript(&clip).unwrap(), Some(transcript));
        assert_eq!(
            lib.highlights(&clip).unwrap(),
            Some(ClipHighlights {
                label: Some(HighlightLabel::Kill),
                marks: marks.to_vec(),
                listed: false,
                kept: false,
                touched: true,
            })
        );
        assert!(clip.is_file() && edited_path(&clip).is_file());
    }

    /// WP-MD6 on a copy of a schema 6 library with a value that is not the default in each
    /// column: it opens as schema 7 with each old value the same and no mark, and the first
    /// writes of the feature (a new clip with marks, the `Undo` of a delete that adds the old
    /// row again, an old row that gets marks) keep each other value.
    #[test]
    fn schema_6_rows_survive_the_bookmarks_migration_and_the_first_bookmarks_write() {
        use crate::highlights::ClipHighlights;
        use fn8_types::edit::{SubtitleLine, SubtitleWord, VoiceTrack};
        use fn8_types::highlight::{HighlightKind, HighlightLabel, HighlightMark};

        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("library.db");
        let clip_root = dir.path().join("clips");
        let clip = clip_root
            .join("Valorant")
            .join("Valorant 2026-12-12 21-30-33.mp4");
        fs::create_dir_all(clip.parent().unwrap()).unwrap();
        fs::write(&clip, b"old clip").unwrap();
        fs::write(tracks_path(&clip), b"four tracks").unwrap();
        fs::write(edited_path(&clip), b"edited version").unwrap();
        let mut edits = ClipEdits::new(30_000);
        edits.start_ms = 4_000;
        edits.crop_9x16 = Some(0.3);
        let edits_json = serde_json::to_string(&edits).unwrap();
        let transcript = Transcript {
            lines: vec![SubtitleLine {
                start_ms: 9_000,
                end_ms: 10_000,
                words: vec![SubtitleWord {
                    text: "nice".into(),
                    start_ms: 9_000,
                    end_ms: 9_400,
                }],
                track: VoiceTrack::Mic,
                speaker: 1,
                unsure: None,
                share: None,
            }],
            tracks: vec![VoiceTrack::Mic],
            split: None,
        };
        let marks = vec![HighlightMark {
            kind: HighlightKind::Kill,
            at_ms: 26_000,
        }];
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE schema_version (version INTEGER PRIMARY KEY, \
                 applied_unix_ms INTEGER NOT NULL);",
            )
            .unwrap();
            for (version, sql) in &MIGRATIONS[..6] {
                conn.execute_batch(sql).unwrap();
                conn.execute(
                    "INSERT INTO schema_version VALUES (?1, 0)",
                    params![i64::from(*version)],
                )
                .unwrap();
            }
            conn.execute(
                "INSERT INTO clips (path, game, created_unix_ms, duration_ms, bytes, \
                 limit_bytes, width, height, fps, favorite, title, tracks, tracks_bytes, edits, \
                 edited_edits, edited_bytes, edited_duration_ms, edited_width, edited_height, \
                 edited_fps, edited_limit_bytes, edited_target, export_target, transcript, \
                 auto_subtitles, listed, kept, touched, highlight_label, highlight_marks) \
                 VALUES (?1, 'Valorant', 1797197433000, 30000, 8, 20000000, 1600, 900, 60, 1, \
                 'Sam clutch on Lotus', 'Game:2,Discord:2,Mic:1', 11, ?2, ?2, 14, 26000, 1280, \
                 720, 60, 20000000, '{\"kind\":\"fit_20mb\"}', '{\"kind\":\"fit_50mb\"}', ?3, \
                 1, 0, 1, 1, ?4, ?5)",
                params![
                    path_to_string(&clip),
                    edits_json,
                    serde_json::to_string(&transcript).unwrap(),
                    serde_json::to_string(&HighlightLabel::Kill).unwrap(),
                    serde_json::to_string(&marks).unwrap(),
                ],
            )
            .unwrap();
        }
        // The test works on a copy of that index, as the integrator does with the real one.
        let copy = dir.path().join("library-copy.db");
        fs::copy(&db_path, &copy).unwrap();
        let lib = Library::open(&copy, &clip_root).unwrap();
        assert_eq!(lib.schema_version().unwrap(), 7);
        let before = lib.record(&clip).unwrap().unwrap();
        assert!(before.meta.bookmarks.is_empty());
        assert!(before.meta.favorite);
        assert_eq!(before.meta.title.as_deref(), Some("Sam clutch on Lotus"));
        assert_eq!(before.meta.tracks.len(), 3);
        assert_eq!(before.edits, Some(edits.clone()));
        assert_eq!(before.edited.as_ref().map(|e| e.bytes), Some(14));
        assert_eq!(
            before.export_target.as_deref(),
            Some(r#"{"kind":"fit_50mb"}"#)
        );
        let highlights = ClipHighlights {
            label: Some(HighlightLabel::Kill),
            marks: marks.clone(),
            listed: false,
            kept: true,
            touched: true,
        };
        assert_eq!(lib.highlights(&clip).unwrap(), Some(highlights.clone()));
        assert_eq!(lib.total_bytes().unwrap(), 8 + 11 + 14);

        // The first writes: the recorder adds a new clip with 3 marks, the app adds the old
        // row again (the `Undo` of a delete), and the old row gets a mark.
        let new_clip = clip_root
            .join("Valorant")
            .join("Valorant 2026-12-19 20-01-02.mp4");
        fs::write(&new_clip, b"new clip").unwrap();
        let new_meta = ClipMeta {
            path: new_clip.clone(),
            created_unix_ms: 1_797_800_462_000,
            favorite: false,
            title: None,
            tracks: Vec::new(),
            bookmarks: vec![1_200, 15_400, 30_000],
            ..before.meta.clone()
        };
        lib.add(&new_meta).unwrap();
        lib.add(&before.meta).unwrap();
        assert_eq!(lib.record(&clip).unwrap().unwrap(), before);
        let marked = ClipMeta {
            bookmarks: vec![3_000],
            ..before.meta.clone()
        };
        lib.add(&marked).unwrap();
        drop(lib);

        let lib = Library::open(&copy, &clip_root).unwrap();
        let after = lib.record(&clip).unwrap().unwrap();
        assert_eq!(
            after,
            ClipRecord {
                meta: marked.clone(),
                ..before
            }
        );
        assert_eq!(lib.get(&clip).unwrap(), Some(marked));
        assert_eq!(lib.transcript(&clip).unwrap(), Some(transcript));
        assert_eq!(lib.highlights(&clip).unwrap(), Some(highlights));
        let conn = lib.lock_conn().unwrap();
        let auto_subtitles: bool = conn
            .query_row(
                "SELECT auto_subtitles FROM clips WHERE path = ?1",
                params![path_to_string(&clip)],
                |row| row.get(0),
            )
            .unwrap();
        drop(conn);
        assert!(auto_subtitles);
        assert_eq!(lib.get(&new_clip).unwrap(), Some(new_meta.clone()));
        let listed = lib.list(&ClipFilter::default()).unwrap();
        assert_eq!(listed.first(), Some(&new_meta));
        assert!(clip.is_file() && edited_path(&clip).is_file());
    }
}

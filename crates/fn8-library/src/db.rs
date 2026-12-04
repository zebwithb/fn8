//! SQLite-backed clip library index, folder scan, and storage-cap enforcement.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use fn8_types::clip::ClipMeta;
use rusqlite::{Connection, ErrorCode, OptionalExtension, Row, TransactionBehavior, params};

use crate::mp4::read_mp4_info;
use crate::naming::sanitize_name;
use crate::recycler::Recycler;

/// SQLite busy timeout configured on every connection (2 seconds).
pub const BUSY_TIMEOUT_MS: u64 = 2_000;

/// Highest database schema version understood by this crate.
pub const LATEST_SCHEMA_VERSION: u32 = 1;

/// Ordered, numbered SQL migrations applied inside an `IMMEDIATE` transaction.
const MIGRATIONS: &[(u32, &str)] = &[(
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
)];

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
    pub fn add(&self, meta: &ClipMeta) -> Result<(), LibraryError> {
        let conn = self.lock_conn()?;
        let path_key = path_to_string(&meta.path);
        conn.execute(
            r#"
            INSERT INTO clips (
                path, game, created_unix_ms, duration_ms, bytes,
                limit_bytes, width, height, fps, favorite, title
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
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
                title = excluded.title
            "#,
            params![
                path_key,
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
            ],
        )?;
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
                       limit_bytes, width, height, fps, favorite, title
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
                           limit_bytes, width, height, fps, favorite, title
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
                           limit_bytes, width, height, fps, favorite, title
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
                           limit_bytes, width, height, fps, favorite, title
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
                           limit_bytes, width, height, fps, favorite, title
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
            "UPDATE clips SET title = ?1 WHERE path = ?2",
            params![title, path_key],
        )?;
        if updated == 0 {
            return Err(LibraryError::NotFound(path.to_path_buf()));
        }
        Ok(())
    }

    /// Renames a clip file on disk and updates its index row together.
    ///
    /// `new_stem` is sanitized for Windows file name rules and preserves the clip's
    /// parent directory and extension. If updating the database fails after renaming
    /// on disk, the file rename is rolled back.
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

        fs::rename(path, &new_path)?;

        let update_res = tx
            .execute(
                "UPDATE clips SET path = ?1 WHERE path = ?2",
                params![&new_key, &old_key],
            )
            .and_then(|_| tx.commit());

        if let Err(err) = update_res {
            let _ = fs::rename(&new_path, path);
            return Err(LibraryError::Db(err));
        }

        Ok(new_path)
    }

    /// Scans `clip_root` to reconcile the index with MP4 files on disk.
    ///
    /// - Adds `.mp4` files under `clip_root` that are not yet indexed, extracting
    ///   duration and video dimensions with the pure-Rust MP4 box reader.
    /// - Removes index rows whose files no longer exist on disk.
    /// - Skips unreadable or malformed MP4 files and reports them in [`ScanReport::failed`].
    pub fn scan(&self) -> Result<ScanReport, LibraryError> {
        let indexed_paths: Vec<String> = {
            let conn = self.lock_conn()?;
            let mut stmt = conn.prepare("SELECT path FROM clips")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            let mut paths = Vec::new();
            for row in rows {
                paths.push(row?);
            }
            paths
        };

        let mut missing_paths: Vec<String> = Vec::new();
        let mut existing_set: HashSet<String> = HashSet::with_capacity(indexed_paths.len());
        for path_str in indexed_paths {
            if Path::new(&path_str).is_file() {
                existing_set.insert(path_str);
            } else {
                missing_paths.push(path_str);
            }
        }

        let mut report = ScanReport::default();
        let mut discovered_mp4s: Vec<PathBuf> = Vec::new();
        collect_mp4_files(&self.clip_root, &mut discovered_mp4s, &mut report.failed);

        let mut new_clips: Vec<ClipMeta> = Vec::new();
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

            let game = infer_game_name(&self.clip_root, &file_path);
            new_clips.push(ClipMeta {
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
            });
        }

        {
            let mut conn = self.lock_conn()?;
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;

            for missing in missing_paths {
                let deleted = tx.execute("DELETE FROM clips WHERE path = ?1", params![&missing])?;
                if deleted > 0 {
                    report.removed.push(PathBuf::from(missing));
                }
            }

            for clip in new_clips {
                let key = path_to_string(&clip.path);
                let inserted = tx.execute(
                    r#"
                    INSERT OR IGNORE INTO clips (
                        path, game, created_unix_ms, duration_ms, bytes,
                        limit_bytes, width, height, fps, favorite, title
                    )
                    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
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
                    ],
                )?;
                if inserted > 0 {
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

    /// Returns the total size in bytes of all clips currently in the index.
    pub fn total_bytes(&self) -> Result<u64, LibraryError> {
        let conn = self.lock_conn()?;
        let sum: i64 = conn.query_row("SELECT COALESCE(SUM(bytes), 0) FROM clips", [], |row| {
            row.get(0)
        })?;
        Ok(u64::try_from(sum).unwrap_or(0))
    }

    /// Enforces a storage size cap by sending the oldest non-favorite clips to `recycler`.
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
            let sum: i64 =
                conn.query_row("SELECT COALESCE(SUM(bytes), 0) FROM clips", [], |row| {
                    row.get(0)
                })?;
            let total = u64::try_from(sum).unwrap_or(0);
            if total <= cap_bytes {
                return Ok(Vec::new());
            }

            let mut stmt = conn.prepare(
                r#"
                SELECT path, bytes
                FROM clips
                WHERE favorite = 0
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

            recycler.recycle(&path)?;

            {
                let conn = self.lock_conn()?;
                let key = path_to_string(&path);
                conn.execute(
                    "DELETE FROM clips WHERE path = ?1 AND favorite = 0",
                    params![key],
                )?;
            }

            total = total.saturating_sub(bytes);
            removed.push(path);
        }

        Ok(removed)
    }

    /// Removes a single clip from the library by sending its file to `recycler` and
    /// deleting its index row.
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

        recycler.recycle(path)?;

        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM clips WHERE path = ?1", params![&key])?;
        Ok(())
    }

    fn lock_conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, LibraryError> {
        self.conn.lock().map_err(|_| LibraryError::LockPoisoned)
    }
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
            } else if file_type.is_file() && is_mp4_path(&path) {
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

fn infer_game_name(clip_root: &Path, file_path: &Path) -> String {
    if let Ok(rel) = file_path.strip_prefix(clip_root) {
        let mut components = rel.components();
        if let Some(Component::Normal(first)) = components.next()
            && components.next().is_some()
        {
            return first.to_string_lossy().into_owned();
        }
    }
    "Unknown".to_owned()
}

fn path_to_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn u64_to_i64(value: u64) -> i64 {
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
        assert_eq!(version_rows, 1);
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
}

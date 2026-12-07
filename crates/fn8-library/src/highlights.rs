//! The list `Highlights` (WP-AC6, `design/v2/spec.md` sections 20.3 and 20.5): the clips that
//! fn8 saved by itself, their label and their marks, `Keep`, the cap and the replace.
//!
//! The rules are in the doc comment of the crate (`lib.rs`), section "The list Highlights".

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use fn8_types::clip::ClipMeta;
use fn8_types::highlight::{HighlightLabel, HighlightMark};
use fn8_types::tracks::tracks_path;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};

use crate::db::{Library, LibraryError, TracksColumns, path_to_string, u64_to_i64, upsert_clip};
use crate::edited::edited_path;
use crate::naming::{HIGHLIGHTS_FOLDER, game_folder_for};
use crate::recycler::Recycler;

/// The count of recycled clips whose label and marks the index keeps for a restore: the
/// newest 2,000. A clip that the user restores after 2,000 newer clips with highlight data
/// went to the recycler comes back with no label and no marks.
pub const HIGHLIGHT_MEMORY_LIMIT: u32 = 2_000;

/// The highlight data of one clip of the index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipHighlights {
    /// The label of the clip (`3 KILLS`), if it has one.
    pub label: Option<HighlightLabel>,
    /// The highlights that the clip shows, in the order that the recorder gave: the marks of
    /// the editor.
    pub marks: Vec<HighlightMark>,
    /// The clip is in the list `Highlights` (not in the list `Clips`).
    pub listed: bool,
    /// The user moved the clip from the list `Highlights` to the list `Clips` ([`Library::keep`]).
    pub kept: bool,
    /// The user or a job used the clip ([`Library::touch`]): no clip replaces it. It never goes
    /// back to `false`.
    pub touched: bool,
}

/// The columns of [`ClipHighlights`], in the order of [`read_highlights`].
const HIGHLIGHT_COLUMNS: &str = "highlight_label, highlight_marks, listed, kept, touched";

/// A row of `highlight_memory`: what a restored file gets back.
pub(crate) struct MemoryRow {
    pub(crate) game: String,
    pub(crate) created_unix_ms: i64,
    /// The label as JSON.
    pub(crate) label: Option<String>,
    /// The marks as JSON.
    pub(crate) marks: Option<String>,
}

/// Keeps the game, the time, the label and the marks of the clip at `key` in the memory, if it
/// has a label or marks, before its row goes. Keeps the newest [`HIGHLIGHT_MEMORY_LIMIT`] rows.
pub(crate) fn remember_highlights(conn: &Connection, key: &str) -> rusqlite::Result<()> {
    let stored = conn.execute(
        r#"
        INSERT OR REPLACE INTO highlight_memory
            (path, game, created_unix_ms, highlight_label, highlight_marks)
        SELECT path, game, created_unix_ms, highlight_label, highlight_marks FROM clips
        WHERE path = ?1 AND (highlight_label IS NOT NULL OR highlight_marks IS NOT NULL)
        "#,
        params![key],
    )?;
    if stored > 0 {
        conn.execute(
            "DELETE FROM highlight_memory WHERE rowid IN (SELECT rowid FROM highlight_memory \
             ORDER BY rowid DESC LIMIT -1 OFFSET ?1)",
            params![HIGHLIGHT_MEMORY_LIMIT],
        )?;
    }
    Ok(())
}

/// The memory of the file at `key`, if the index has one.
pub(crate) fn recall_memory(conn: &Connection, key: &str) -> rusqlite::Result<Option<MemoryRow>> {
    conn.query_row(
        "SELECT game, created_unix_ms, highlight_label, highlight_marks FROM highlight_memory \
         WHERE path = ?1",
        params![key],
        |row| {
            Ok(MemoryRow {
                game: row.get(0)?,
                created_unix_ms: row.get(1)?,
                label: row.get(2)?,
                marks: row.get(3)?,
            })
        },
    )
    .optional()
}

/// Removes the memory of the file at `key`: the file has its row again.
pub(crate) fn forget_memory(conn: &Connection, key: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM highlight_memory WHERE path = ?1", params![key])?;
    Ok(())
}

/// After `Library::add` wrote the row of `key`: the label and the marks of the memory come
/// back, and a clip that `in_list` (directly in the folder `Highlights`) and not yet in the
/// list is in the list again, touched.
pub(crate) fn restore_highlights(
    conn: &Connection,
    key: &str,
    in_list: bool,
) -> rusqlite::Result<()> {
    if let Some(memory) = recall_memory(conn, key)? {
        conn.execute(
            "UPDATE clips SET highlight_label = ?1, highlight_marks = ?2 WHERE path = ?3",
            params![memory.label, memory.marks, key],
        )?;
        forget_memory(conn, key)?;
    }
    if in_list {
        conn.execute(
            "UPDATE clips SET listed = 1, touched = 1 WHERE path = ?1 AND listed = 0",
            params![key],
        )?;
    }
    Ok(())
}

/// The marks as JSON, or `NULL` for no marks.
fn encode_marks(marks: &[HighlightMark]) -> Result<Option<String>, LibraryError> {
    if marks.is_empty() {
        Ok(None)
    } else {
        Ok(Some(serde_json::to_string(marks)?))
    }
}

/// The raw columns of [`HIGHLIGHT_COLUMNS`], starting at column `first`.
struct RawHighlights {
    label: Option<String>,
    marks: Option<String>,
    listed: bool,
    kept: bool,
    touched: bool,
}

impl RawHighlights {
    fn read(row: &Row<'_>, first: usize) -> rusqlite::Result<Self> {
        Ok(Self {
            label: row.get(first)?,
            marks: row.get(first + 1)?,
            listed: row.get(first + 2)?,
            kept: row.get(first + 3)?,
            touched: row.get(first + 4)?,
        })
    }

    fn parse(self) -> Result<ClipHighlights, LibraryError> {
        Ok(ClipHighlights {
            label: self
                .label
                .map(|text| serde_json::from_str(&text))
                .transpose()?,
            marks: self
                .marks
                .map(|text| serde_json::from_str(&text))
                .transpose()?
                .unwrap_or_default(),
            listed: self.listed,
            kept: self.kept,
            touched: self.touched,
        })
    }
}

fn read_highlights(row: &Row<'_>) -> rusqlite::Result<RawHighlights> {
    RawHighlights::read(row, 0)
}

/// The first free path for the file name of `clip` in `dir`: the same name, or the name with
/// ` (2)`, ` (3)`, ... before the extension. A path is free when the clip, its tracks file and
/// its edited version are not on the disk and the index has no row for it.
fn free_target(tx: &Transaction<'_>, dir: &Path, clip: &Path) -> Result<PathBuf, LibraryError> {
    let stem = clip.file_stem().unwrap_or_default().to_string_lossy();
    let ext = clip
        .extension()
        .map_or_else(|| "mp4".to_owned(), |e| e.to_string_lossy().into_owned());
    for counter in 1u32.. {
        let name = if counter == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} ({counter}).{ext}")
        };
        let candidate = dir.join(name);
        let on_disk = [
            candidate.clone(),
            tracks_path(&candidate),
            edited_path(&candidate),
        ]
        .iter()
        .any(|p| p.exists());
        let indexed: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM clips WHERE path = ?1)",
            params![path_to_string(&candidate)],
            |row| row.get(0),
        )?;
        if !on_disk && !indexed {
            return Ok(candidate);
        }
    }
    Err(LibraryError::InvalidName(format!(
        "no free name for {} in {}",
        clip.display(),
        dir.display()
    )))
}

/// Moves the clip at `from` to `to`, with its tracks file and its edited version. If a move
/// fails, the moves before it go back.
fn move_with_companions(from: &Path, to: &Path) -> io::Result<()> {
    let companions: Vec<(PathBuf, PathBuf)> = [
        (tracks_path(from), tracks_path(to)),
        (edited_path(from), edited_path(to)),
    ]
    .into_iter()
    .filter(|(old, _)| old.is_file())
    .collect();
    fs::rename(from, to)?;
    for (moved, (old, new)) in companions.iter().enumerate() {
        if let Err(err) = fs::rename(old, new) {
            for (old, new) in &companions[..moved] {
                let _ = fs::rename(new, old);
            }
            let _ = fs::rename(to, from);
            return Err(err);
        }
    }
    Ok(())
}

/// Moves the files back after [`move_with_companions`] when the index write failed.
fn move_back(from: &Path, to: &Path) {
    let _ = move_with_companions(to, from);
}

impl Library {
    /// The folder of the list `Highlights`: `<clip folder>\Highlights`.
    pub fn highlights_folder(&self) -> PathBuf {
        self.clip_root().join(HIGHLIGHTS_FOLDER)
    }

    /// Adds a new clip of the list `Highlights` (or updates its row): the recorder calls it
    /// after it saved the file at [`crate::highlight_path`]. The clip gets `label` and `marks`.
    ///
    /// [`LibraryError::OutsideHighlights`] when `meta.path` is not directly in
    /// [`Library::highlights_folder`]. A touched row stays touched.
    pub fn add_highlight(
        &self,
        meta: &ClipMeta,
        label: HighlightLabel,
        marks: &[HighlightMark],
    ) -> Result<(), LibraryError> {
        if meta.path.parent() != Some(self.highlights_folder().as_path()) {
            return Err(LibraryError::OutsideHighlights(meta.path.clone()));
        }
        let tracks = TracksColumns::of(meta);
        let label = serde_json::to_string(&label)?;
        let marks = encode_marks(marks)?;
        let key = path_to_string(&meta.path);
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        upsert_clip(&tx, meta, &tracks)?;
        tx.execute(
            "UPDATE clips SET listed = 1, kept = 0, highlight_label = ?1, highlight_marks = ?2 \
             WHERE path = ?3",
            params![label, marks, &key],
        )?;
        // A memory of an older file with this name must not come back with this clip.
        forget_memory(&tx, &key)?;
        tx.commit()?;
        Ok(())
    }

    /// Sets the label and the marks of the clip at `path`: for an F8 clip of a game with a
    /// detector (spec 20.3, "F8 and a highlight", rule 3). `None` and no marks remove them. The
    /// list of the clip does not change.
    pub fn set_highlights(
        &self,
        path: &Path,
        label: Option<HighlightLabel>,
        marks: &[HighlightMark],
    ) -> Result<(), LibraryError> {
        let label = label.map(|l| serde_json::to_string(&l)).transpose()?;
        let marks = encode_marks(marks)?;
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE clips SET highlight_label = ?1, highlight_marks = ?2 WHERE path = ?3",
            params![label, marks, path_to_string(path)],
        )?;
        if updated == 0 {
            return Err(LibraryError::NotFound(path.to_path_buf()));
        }
        Ok(())
    }

    /// The highlight data of the clip at `path`, or `None` when it is not in the index. Each
    /// clip of the index has one (an F8 clip with no label gives the default values).
    pub fn highlights(&self, path: &Path) -> Result<Option<ClipHighlights>, LibraryError> {
        let raw = {
            let conn = self.lock_conn()?;
            conn.query_row(
                &format!("SELECT {HIGHLIGHT_COLUMNS} FROM clips WHERE path = ?1"),
                params![path_to_string(path)],
                read_highlights,
            )
            .optional()?
        };
        raw.map(RawHighlights::parse).transpose()
    }

    /// Each clip with highlight data (in the list `Highlights`, kept, or with a label or
    /// marks), in both lists, newest first (`created_unix_ms DESC`).
    pub fn all_highlights(&self) -> Result<Vec<(PathBuf, ClipHighlights)>, LibraryError> {
        let raws = {
            let conn = self.lock_conn()?;
            let mut stmt = conn.prepare(&format!(
                "SELECT path, {HIGHLIGHT_COLUMNS} FROM clips \
                 WHERE listed = 1 OR kept = 1 OR highlight_label IS NOT NULL \
                    OR highlight_marks IS NOT NULL \
                 ORDER BY created_unix_ms DESC, path DESC"
            ))?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    PathBuf::from(row.get::<_, String>(0)?),
                    RawHighlights::read(row, 1)?,
                ))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        raws.into_iter()
            .map(|(path, raw)| Ok((path, raw.parse()?)))
            .collect()
    }

    /// Marks the clip at `path` as touched (spec 20.3, rule 7): the user opened, copied,
    /// renamed or selected it, or a job reads it. From now on no clip replaces it. The app
    /// calls it before it opens, copies or reads the file.
    pub fn touch(&self, path: &Path) -> Result<(), LibraryError> {
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE clips SET touched = 1 WHERE path = ?1",
            params![path_to_string(path)],
        )?;
        if updated == 0 {
            return Err(LibraryError::NotFound(path.to_path_buf()));
        }
        Ok(())
    }

    /// `Keep` (spec 20.5): the clip at `path`, its tracks file and its edited version move from
    /// the folder `Highlights` to `<clip folder>\<Game>\` with the same name (a name that is
    /// taken gets ` (2)`, ` (3)`, ...). The clip leaves the list, is kept and touched, and keeps
    /// all its other values. It does not set the favorite. Returns the new path.
    ///
    /// [`LibraryError::NotListed`] when the clip is not in the list. [`LibraryError::NotFound`]
    /// when the clip is not in the index, or when its file is gone (the cap moved it to the
    /// recycler first): then nothing moves. The clip folder is the folder above the folder of
    /// the clip, so a clip of an older clip folder stays there.
    pub fn keep(&self, path: &Path) -> Result<PathBuf, LibraryError> {
        let key = path_to_string(path);
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let row: Option<(String, bool)> = tx
            .query_row(
                "SELECT game, listed FROM clips WHERE path = ?1",
                params![&key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((game, listed)) = row else {
            return Err(LibraryError::NotFound(path.to_path_buf()));
        };
        if !listed {
            return Err(LibraryError::NotListed(path.to_path_buf()));
        }
        let root = path
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| LibraryError::OutsideHighlights(path.to_path_buf()))?;
        let dir = root.join(game_folder_for(&game));
        fs::create_dir_all(&dir)?;
        let target = free_target(&tx, &dir, path)?;
        if let Err(err) = move_with_companions(path, &target) {
            // The file system is the judge: the cap moved the clip first, so it is gone.
            if err.kind() == io::ErrorKind::NotFound && !path.exists() {
                return Err(LibraryError::NotFound(path.to_path_buf()));
            }
            return Err(err.into());
        }
        let written = tx
            .execute(
                "UPDATE clips SET path = ?1, listed = 0, kept = 1, touched = 1 WHERE path = ?2",
                params![path_to_string(&target), &key],
            )
            .and_then(|_| tx.commit());
        if let Err(err) = written {
            move_back(path, &target);
            return Err(err.into());
        }
        Ok(target)
    }

    /// `Undo` of [`Library::keep`]: the kept clip at `path`, its tracks file and its edited
    /// version move back to the folder `Highlights` (a name that is taken gets ` (2)`, ...).
    /// The clip is in the list again, at its old place in the order (the order is the time of
    /// the clip). It stays touched. Returns the new path.
    ///
    /// [`LibraryError::NotKept`] when the clip is not a kept clip.
    pub fn unkeep(&self, path: &Path) -> Result<PathBuf, LibraryError> {
        let key = path_to_string(path);
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let kept: Option<bool> = tx
            .query_row(
                "SELECT kept FROM clips WHERE path = ?1",
                params![&key],
                |row| row.get(0),
            )
            .optional()?;
        match kept {
            None => return Err(LibraryError::NotFound(path.to_path_buf())),
            Some(false) => return Err(LibraryError::NotKept(path.to_path_buf())),
            Some(true) => {}
        }
        let root = path
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| LibraryError::NotKept(path.to_path_buf()))?;
        let dir = root.join(HIGHLIGHTS_FOLDER);
        fs::create_dir_all(&dir)?;
        let target = free_target(&tx, &dir, path)?;
        move_with_companions(path, &target)?;
        let written = tx
            .execute(
                "UPDATE clips SET path = ?1, listed = 1, kept = 0 WHERE path = ?2",
                params![path_to_string(&target), &key],
            )
            .and_then(|_| tx.commit());
        if let Err(err) = written {
            move_back(path, &target);
            return Err(err.into());
        }
        Ok(target)
    }

    /// The size of the list `Highlights`: its clips with their tracks files and edited
    /// versions, as the index has them.
    pub fn highlights_bytes(&self) -> Result<u64, LibraryError> {
        let conn = self.lock_conn()?;
        Ok(listed_bytes(&conn)?)
    }

    /// The cap of the list `Highlights` (spec 20.5, "The cap"): while the list is over
    /// `cap_bytes`, its oldest clip (with its tracks file and edited version) goes to
    /// `recycler`. A clip whose file does not move (the editor or a job has it open) stays,
    /// and the next oldest clip goes. Returns the paths of the clips that went, oldest first.
    ///
    /// A clip of the list whose file is no longer on the disk loses its row and counts no
    /// more; it is not in the result. No lock of the index is held while a file moves: the
    /// recycler runs between 2 short `IMMEDIATE` transactions (read, then remove the row), so
    /// an F8 save, a `Keep` or a [`Library::touch`] never waits for a move. The file system
    /// is the judge between the cap and a `Keep` at the same moment: when `Keep` moved the
    /// file first, the clip is a kept clip and is not in the result. When the cap moved it
    /// first, `Keep` gives [`LibraryError::NotFound`] and the row goes.
    pub fn enforce_highlights_cap(
        &self,
        cap_bytes: u64,
        recycler: &dyn Recycler,
    ) -> Result<Vec<PathBuf>, LibraryError> {
        let candidates = {
            let conn = self.lock_conn()?;
            if listed_bytes(&conn)? <= cap_bytes {
                return Ok(Vec::new());
            }
            listed_oldest_first(&conn)?
        };
        let mut removed = Vec::new();
        for (key, _) in candidates {
            {
                let conn = self.lock_conn()?;
                if listed_bytes(&conn)? <= cap_bytes {
                    break;
                }
                let still_listed: bool = conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM clips WHERE path = ?1 AND listed = 1)",
                    params![&key],
                    |row| row.get(0),
                )?;
                if !still_listed {
                    continue;
                }
            }

            // The move, with no lock of the connection and no open transaction.
            let path = PathBuf::from(&key);
            let went = path.is_file() && recycler.recycle(&path).is_ok();
            if went {
                for companion in [tracks_path(&path), edited_path(&path)] {
                    // A companion in use stays on the disk with no row; the scan never lists
                    // it as a clip.
                    if companion.is_file() {
                        let _ = recycler.recycle(&companion);
                    }
                }
            } else if path.exists() {
                // In use: the clip stays with its row.
                continue;
            }

            let mut conn = self.lock_conn()?;
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if !went && path.exists() {
                // A `Keep` that failed moved the file back: the clip stays with its row.
                continue;
            }
            // The cap moved the file: its row goes in each case. The file was gone before
            // the move (or `Keep` moved it first): only a row that still points to the list
            // goes, and a row that `Keep` moved stays.
            let goes = went
                || tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM clips WHERE path = ?1 AND listed = 1)",
                    params![&key],
                    |row| row.get(0),
                )?;
            if !goes {
                continue;
            }
            remember_highlights(&tx, &key)?;
            tx.execute("DELETE FROM clips WHERE path = ?1", params![&key])?;
            tx.commit()?;
            if went {
                removed.push(path);
            }
        }
        Ok(removed)
    }

    /// `Expires next` (spec 20.5, rule 6): the clips of the list that the cap takes when
    /// `room_bytes` more arrive (the caller gives 5 times the clip limit), oldest first. Empty
    /// when the list has that room under `cap_bytes`.
    pub fn expiring_highlights(
        &self,
        cap_bytes: u64,
        room_bytes: u64,
    ) -> Result<Vec<PathBuf>, LibraryError> {
        let conn = self.lock_conn()?;
        let total = listed_bytes(&conn)?;
        let need = total.saturating_add(room_bytes).saturating_sub(cap_bytes);
        let mut freed = 0u64;
        let mut expiring = Vec::new();
        if need == 0 {
            return Ok(expiring);
        }
        for (key, bytes) in listed_oldest_first(&conn)? {
            expiring.push(PathBuf::from(key));
            freed = freed.saturating_add(bytes);
            if freed >= need {
                break;
            }
        }
        Ok(expiring)
    }

    /// The replace (spec 20.3, rules 6 to 8, and 20.15 decision 16): the clip at `new` takes
    /// the place of each clip of `old`, and the files of each replaced clip are deleted for
    /// good (no recycler). The recorder decides `old` (`fn8_highlights::replaced`), after it
    /// saved `new` and added it with [`Library::add_highlight`].
    ///
    /// The guards. The clip at `new` must be in the index and in the list, and its file must
    /// be on the disk with the size of its row (more than 0 bytes): else nothing is deleted.
    /// A clip of `old` is deleted only if it is not `new`, is directly in
    /// [`Library::highlights_folder`], is in the index and in the list, is not touched, is not
    /// newer than `new`, has 1 mark or more, and has no label `Death`. A clip that fails a
    /// guard, or whose file does not delete, stays. Each clip has its own `IMMEDIATE`
    /// transaction that reads the guards and removes the row, so a `Keep` or a [`Library::touch`]
    /// at the same moment wins. Returns the paths that were deleted.
    pub fn replace_highlights(
        &self,
        new: &Path,
        old: &[PathBuf],
    ) -> Result<Vec<PathBuf>, LibraryError> {
        let folder = self.highlights_folder();
        let new_key = path_to_string(new);
        let mut deleted = Vec::new();
        for old_path in old {
            if old_path == new || old_path.parent() != Some(folder.as_path()) {
                continue;
            }
            let mut conn = self.lock_conn()?;
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let new_row: Option<(i64, bool, i64)> = tx
                .query_row(
                    "SELECT bytes, listed, created_unix_ms FROM clips WHERE path = ?1",
                    params![&new_key],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?;
            let Some((new_bytes, true, new_created)) = new_row else {
                return Ok(deleted);
            };
            let on_disk = fs::metadata(new)
                .ok()
                .filter(fs::Metadata::is_file)
                .map(|m| u64_to_i64(m.len()));
            if new_bytes <= 0 || on_disk != Some(new_bytes) {
                return Ok(deleted);
            }

            let key = path_to_string(old_path);
            let old_row: Option<(i64, RawHighlights)> = tx
                .query_row(
                    &format!(
                        "SELECT created_unix_ms, {HIGHLIGHT_COLUMNS} FROM clips WHERE path = ?1"
                    ),
                    params![&key],
                    |row| Ok((row.get(0)?, RawHighlights::read(row, 1)?)),
                )
                .optional()?;
            let Some((created, raw)) = old_row else {
                continue;
            };
            if !raw.listed || raw.touched || created > new_created {
                continue;
            }
            // Label or marks that do not read: the clip stays.
            let Ok(data) = raw.parse() else {
                continue;
            };
            if data.marks.is_empty() || data.label == Some(HighlightLabel::Death) {
                continue;
            }
            if fs::remove_file(old_path).is_err() {
                continue;
            }
            for companion in [tracks_path(old_path), edited_path(old_path)] {
                // A companion that does not delete stays with no row; the scan never lists
                // it as a clip.
                if companion.is_file() {
                    let _ = fs::remove_file(&companion);
                }
            }
            tx.execute("DELETE FROM clips WHERE path = ?1", params![&key])?;
            tx.commit()?;
            deleted.push(old_path.clone());
        }
        Ok(deleted)
    }
}

/// The size of the list `Highlights` in the index.
fn listed_bytes(conn: &Connection) -> rusqlite::Result<u64> {
    let sum: i64 = conn.query_row(
        "SELECT COALESCE(SUM(bytes + tracks_bytes + edited_bytes), 0) FROM clips \
         WHERE listed = 1",
        [],
        |row| row.get(0),
    )?;
    Ok(u64::try_from(sum).unwrap_or(0))
}

/// Each clip of the list with its size, oldest first.
fn listed_oldest_first(conn: &Connection) -> rusqlite::Result<Vec<(String, u64)>> {
    let mut stmt = conn.prepare(
        "SELECT path, bytes + tracks_bytes + edited_bytes FROM clips WHERE listed = 1 \
         ORDER BY created_unix_ms ASC, path ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        let bytes: i64 = row.get(1)?;
        Ok((row.get::<_, String>(0)?, u64::try_from(bytes).unwrap_or(0)))
    })?;
    rows.collect()
}

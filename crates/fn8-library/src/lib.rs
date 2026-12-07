//! Clip library: the index of saved clips.
//!
//! Work packages WP-L1 (`docs/workplan/WP-L1.md`), WP-A4 (the separate tracks file), WP-U3
//! (the edits of the editor), WP-L2 (clip versions) and WP-AC6 (the list `Highlights`).
//! Platform-neutral. The MP4 files are the source of truth. The index is
//! `%LOCALAPPDATA%\fn8\library.db`.
//!
//! # Rules
//!
//! - fn8 never deletes a file permanently. Removal always goes through a [`Recycler`]. The
//!   one exception is the replace of the list `Highlights` ([`Library::replace_highlights`],
//!   below).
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
//!
//! # The list Highlights (schema 6, WP-AC6)
//!
//! The clips that fn8 saves by itself at a kill, a multi-kill or a death of the player
//! (`design/v2/spec.md` sections 20.3 and 20.5). The owner: "An \"Auto\" list with a size cap.
//! The oldest automatic clips expire. One key keeps a clip for good." Two programs use it at
//! the same time: the recorder adds, replaces and applies the cap (also while the app is
//! closed); the app reads, keeps and touches. Each write that checks a rule and changes a row
//! is one `IMMEDIATE` transaction (WAL, busy timeout [`BUSY_TIMEOUT_MS`]). The cap holds no
//! lock of the index while a file moves to the recycler, so an F8 save never waits for it:
//! the file system is the judge between the cap and a `Keep` (whoever moves the file first
//! wins). No function scans the folder except [`Library::scan`].
//!
//! The API:
//!
//! | Function | Caller | What it does |
//! |---|---|---|
//! | [`highlight_path`] | recorder | `<clip folder>\Highlights\<Game> YYYY-MM-DD HH-MM-SS.mp4`, the collision rule of [`clip_path`] |
//! | [`Library::add_highlight`] | recorder | a new clip of the list, with its label and its marks |
//! | [`Library::replace_highlights`] | recorder | deletes the clips that the new clip replaces, behind the guards |
//! | [`Library::enforce_highlights_cap`] | recorder | the oldest clips of the list go to the recycler until the list is at the cap |
//! | [`Library::set_highlights`] | recorder | label and marks of an F8 clip |
//! | [`Library::highlights`], [`Library::all_highlights`] | both | [`ClipHighlights`]: label, marks, `listed`, `kept`, `touched` |
//! | [`Library::touch`] | app | the user opened, copied, renamed or selected the clip, or a job reads it |
//! | [`Library::keep`], [`Library::unkeep`] | app | `Keep` and its `Undo` |
//! | [`Library::highlights_bytes`], [`Library::expiring_highlights`] | app | the cap meter and `Expires next` |
//!
//! The order after each automatic save (spec 20.15, decision 16): save the file, then
//! [`Library::add_highlight`], then [`Library::replace_highlights`], then
//! [`Library::enforce_highlights_cap`]. If the save fails, nothing is replaced.
//!
//! The rules:
//!
//! 1. A clip of the list is a file directly in `<clip folder>\Highlights\`
//!    ([`HIGHLIGHTS_FOLDER`]), with its tracks file and its edited version next to it. The
//!    folder `Highlights` is never a game: the game `Highlights` saves to the folder
//!    `Highlights (game)` ([`clip_path`]), and the scan reads that folder back to the game
//!    `Highlights`.
//! 2. [`Library::list`], [`Library::records`] and [`Library::get`] give the clips of both lists.
//!    The list of a clip is [`ClipHighlights::listed`]. [`ClipRecord`] and
//!    `fn8_types::clip::ClipMeta` have no field for it.
//! 3. A label and marks can also belong to a clip of the list `Clips`: a kept clip keeps them,
//!    and an F8 clip can get them ([`Library::set_highlights`]).
//! 4. Touched (spec 20.3, rule 7): set by [`Library::touch`], by [`Library::keep`], by the
//!    writes of the user and of jobs through the library ([`Library::set_title`],
//!    [`Library::rename_file`], [`Library::set_edits`], [`Library::save_edited`],
//!    [`Library::set_edited`], [`Library::remove_edited`], [`Library::set_export_target`],
//!    [`Library::set_transcript`]), and by the scan and [`Library::add`] for each file that
//!    they put into the list (fn8 did not save it there itself, so it never replaces it).
//!    It never goes back. The app calls [`Library::touch`] before it opens, copies or reads
//!    the file, so that a replace at the same moment cannot delete a file in use.
//! 5. `Keep` moves the files to `<clip folder>\<Game>\` with the same name (a taken name gets
//!    ` (2)`), and the clip keeps its label, marks, edits, transcript and title. It does not
//!    set the favorite. `Undo` ([`Library::unkeep`]) moves the files back into the list; the
//!    order of the list is the time of the clip, so the clip is at its old place.
//! 6. The cap counts only the clips of the list. [`Library::total_bytes`] and
//!    [`Library::enforce_cap`] are the storage of the list `Clips`: they never count or take
//!    a clip of the list `Highlights`. A kept clip is under the rules of `Clips`.
//! 7. A clip that goes to the recycler (the cap, [`Library::remove`], the storage cap) or
//!    whose file the scan finds gone leaves its game, its time, its label and its marks in a
//!    memory of the index (the newest [`HIGHLIGHT_MEMORY_LIMIT`]). When the user restores the
//!    file from the Recycle Bin, the next scan gives them back, so a restored clip of the
//!    list is one of the oldest again. [`Library::add`] of such a path (the `Undo` of a
//!    delete in the app) gives back the label and the marks too, and a clip that it adds
//!    directly in the folder `Highlights` is in the list. A file in the folder `Highlights`
//!    with no memory is a clip of the list with no label, no marks, and the game of its file
//!    name (`Unknown` for a name that does not fit).
//!
//! The replace deletes for good. This is the one exception to "fn8 never deletes a file
//! permanently", for this reason: the new clip shows each highlight of the replaced clip, and
//! no user touched the replaced clip, so nothing of the user is lost. The owner: "1 clip,
//! label 2 KILLS. The second clip shows both kills, so it replaces the first clip." A wrong
//! delete of a clip of the user is the worst error of the feature, so the library checks
//! again what it can, in the transaction that removes the row: the new clip is in the index
//! and in the list, and its file is on the disk with the size of its row (more than 0 bytes).
//! The old clip is in the list, directly in the folder `Highlights`, not touched, not kept,
//! not newer than the new clip, has 1 mark or more, and has no label `Death` (no clip
//! replaces a clip `DEATH`, spec 20.3 rule 6). A clip that fails a guard stays. Whether the
//! new clip shows each highlight of the old clip is the decision of the recorder
//! (`fn8_highlights::replaced`): the library cannot check it, because marks are times in the
//! clip and the index has no time of the match.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod db;
mod edited;
mod highlights;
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
pub use highlights::{ClipHighlights, HIGHLIGHT_MEMORY_LIMIT};
pub use mp4::{
    Mp4Error, Mp4Info, parse_mp4_bytes, parse_mp4_reader, read_mp4_info, read_track_list,
};
pub use naming::{HIGHLIGHTS_FOLDER, LocalStamp, clip_path, highlight_path, sanitize_name};
pub use recycler::{Recycler, TrashRecycler};

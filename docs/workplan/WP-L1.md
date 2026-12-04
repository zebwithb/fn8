# WP-L1: clip library index

Lane: Gemini 4 Neon, thought level high (agy). Wave 1. Depends on: nothing. Platform-neutral.

## Goal

Keep an index of saved clips that the recorder and the UI share, and delete old clips safely. Outplayed users lost whole folders to automatic deletion, so fn8 never deletes a file permanently and never removes favorites.

## Your files

- `crates/fn8-library/**`

## Read first

1. `docs/PLAN.md` section 5.8.
2. `docs/research/ui-ux.md` question 3 (the storage cleanup complaints).
3. The API and rules in `crates/fn8-library/src/lib.rs` and `fn8_types::clip::ClipMeta`.

## Deliver

The API in `crates/fn8-library/src/lib.rs`. Details:

1. SQLite (`rusqlite`, bundled) in WAL mode, `busy_timeout` 2 s, a `schema_version` table and numbered migrations.
2. The MP4 box reader reads `moov/mvhd` (duration, timescale) and the video `trak/tkhd` (width, height). Only safe code, with bounds checks. A broken file gives an error for that file, never a panic.
3. `clip_path` removes the characters `<>:"/\|?*` and control characters, avoids reserved names (`CON`, `PRN`, `AUX`, `NUL`, `COM1` to `COM9`, `LPT1` to `LPT9`) and trailing dots and spaces.
4. `LocalStamp` is a plain struct (year, month, day, hour, minute, second). The caller gets the local time.

## Acceptance (tests that fail when a limit is exceeded)

1. Index tests in temp folders: add, get, list (newest first, by game, favorites only), set favorite, set title, rename file and row together.
2. `scan`: finds new MP4 files, removes rows of deleted files, skips broken files and reports them.
3. Box reader tests with MP4 bytes built in the test (ftyp, moov with mvhd and a video trak, mdat), including version 0 and version 1 `mvhd`, and truncated files.
4. `enforce_cap` with a fake recycler: the total ends at or below the cap, or only favorites remain. Favorites are never passed to the recycler. Oldest first.
5. Two `Library` instances on one database, writing from 2 threads at the same time for 1 s: no `database is locked` error.
6. `clip_path` tests: forbidden characters, reserved names, collisions give ` (2)` and ` (3)`.

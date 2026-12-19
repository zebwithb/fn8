# WP-MD6: bookmark key and marks on the timeline

Lane: Opus 5.5, thinking high (omp). Read `COMMON.md`, then `WP-MD.md`, then this file. Wave 2: starts from `main` after WP-MD1 (key chords) merged.

## Goal

Medal has a bookmark key ("Bookmark moment in recording"): a press marks the moment, and the marks show in the editor. fn8 has no marks, so a long clip (WP-MD1 long key) is hard to trim. Gap rating: A.

## Change

1. **Setting.** `hotkey.bookmark: Option<KeyChord>` (default `None`). Reuse `KeyChord`, `ChordMatcher` and `KeyRecorder.svelte` of WP-MD1.
2. **Recorder.** A press stores the press time in a small in-memory list (the last 64 presses, older than the longest ring dropped). It writes no file and plays the save sound at a lower volume only if `Sound` is on (Settings > Save). A save (F8, long key, Highlights) writes the presses inside the clip window into the clip metadata as offsets in ms from the clip start.
3. **Library.** Add the marks to `ClipMeta` (`fn8-library`, a schema step only if the metadata needs a new column; say which). Old clips have no marks.
4. **Editor.** Each mark is a short vertical tick on the timeline above the video lane, with the keys `M` / `Shift+M` for next and previous mark (check `editor_keys.ts` for a free key first, and update the key list). No new panel.
5. **Settings > Save.** Row `Mark key` after `Long length`: the key recorder with `Change`, `Off`, `Test`. A clash with another key shows `Same key`.

## Your files

- `crates/fn8-input/**`, `crates/fn8/**`, `crates/fn8-library/**`
- `crates/fn8-types/src/config.rs` (`HotkeyConfig.bookmark`), the clip metadata type in `fn8-types` if it lives there, the fixtures and the TypeScript contract
- `crates/fn8-ui/**`, `ui/**`
- `design/v2/spec.md` (the rows and the timeline marks only)

## Acceptance

- Tests: the press list (limit, age), the offsets of a save (inside, outside and at the edges of the clip window), the schema step keeps old rows (COMMON.md 4 and the integrator's first-write rule: an old record with nondefault values keeps them after the first write), next and previous mark in the editor.
- The usual checks, and screenshots of the row and of the editor with 3 marks, dark and light.

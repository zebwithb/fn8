# WP-U3: build the editor v2.1 (lanes, cuts, speed, crop, text, Smooth)

Lane: Opus 5.5, thinking high (omp). Wave 3. Depends on: WP-D4 (design, approved), WP-X1, WP-U2F, WP-A4, WP-E1 (merged). Contract on master: `crates/fn8-types/src/edit.rs` (`ClipEdits`, commit `a76ba46`). WP-X2 builds the export of these edits at the same time.

## Goal

The owner asked (2026-12-04): "in the editor is it possible to do more eidting, also seeing the spectograms like in fl studio to see the audio levels/activity through different audio tracks?". The owner chose all 5 edits (cuts, volume and mute per track, speed, 9:16 crop, text) and waveform lanes, one per track (Game, Discord, Mic), like the FL Studio playlist. The owner approved the design: "the editor design is a good upgrade", and the smooth export: "the smooth demo is nice". Earlier editor feedback that stays: "i want to be able to click on the whole pin" and "'split' should be able to be removed" (built in WP-U2F, keep it).

The app stays on Tauri + Svelte: the owner tried a native CPUI window and said "the cpui native seemed worse".

The look is design v2: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)", "Make it more minimalist ... explanation can be solved with little symbols or helps symbols". The target is the mockups `design/v2/screens/editor*.html` and `design/v2/spec.md` sections 6, 10.3 and 13 (all decisions there are approved: keys `S`, `X`, `[`/`]`, `C`, `T`, `Shift+1-3`, `Ctrl+Z`, `Ctrl+Y`; speeds 0.5x, 1x, 2x, 4x; one text style with sizes S, M, L; the smaller player).

## Your files

- `ui/**`
- `crates/fn8-ui/**`, except the body of `RealBackend::export_clip` and `predict_export` in `real.rs` beyond the request mapping (WP-X2 owns the export engine)
- `crates/fn8-library/**` (store the edits with the clip)
- `design/v2/spec.md` (only to add the `Smooth` control of item 6 and its texts)

Read-only: everything else, also `crates/fn8-types` (contract change requests in your report) and `crates/fn8-export` (WP-X2).

## Deliver

1. **Edits model:** the editor state is a `ClipEdits` (TypeScript type and contract test from the Rust type). `ExportRequest` carries `edits: ClipEdits` instead of `segments`. Until WP-X2 lands, `RealBackend::export_clip` passes `edits.kept_segments()` (at 1x) to the current `fn8_export` job, so cuts keep working; WP-X2 then passes the whole edits.
2. **Store the edits** with the clip in the library (`fn8-library`, a schema 3 migration with an `edits` JSON column, `None` = no edits). Save automatically (debounced) while the user edits; load them when the clip opens. Undo and Redo (`Ctrl+Z`, `Ctrl+Y`) over the edit history of the open clip.
3. **Timeline and lanes** (spec 6.3, 6.13): the filmstrip, a lane per track of `ClipMeta.tracks` (Game, Discord, Mic), or one `Mix` lane for an old clip. Waveforms from `fn8_media::track_levels` (peak and RMS per column, computed once and kept per clip and lane width). Mute toggle (`aria-pressed`), volume slider -24 to +12 dB, peak level per spec 6.13 rule 5.
4. **Playback of the mix** (spec 13.4 rule 10): for a clip with tracks, decode each track through the backend (`fn8_media::decode_track`) and play the tracks with Web Audio (gain and mute per lane, the stored `fn8_gain_db` applied), with the video element muted and in sync (seek, pause, speed parts, removed parts skipped). For an old clip, the video's own sound with the `Mix` gain.
5. **Edit tools:** Split/Join and Remove (keep WP-U2F behavior), Speed per part (spec 6.10, the player plays the part at that speed), Crop 9:16 frame (spec 6.11), Text items with the text lane (spec 6.12, drawn in the player at their place and size).
6. **Smooth:** a `Smooth` switch in the export panel with a `?` tooltip of 1 sentence (for example `Blends extra frames for fluid motion; the export takes longer.`). Off by default. It sets `ClipEdits.smooth`. Add the row to the spec.
7. **Prediction:** the predicted length is `output_ms`; the size comes from `predict_export` (WP-X2 makes it crop- and smooth-aware). Show `Save copy` only when `is_cuts_only()` (spec 13.4 rule 4).

## Rules

COMMON.md applies. Do not start the Tauri window; check in `bun run dev:mock` with a headless browser. No sound output in tests (Web Audio in headless tests must use an `OfflineAudioContext` or a muted context). Never touch the owner's clips or library; use temporary folders.

## Acceptance (fail when a limit is exceeded)

1. `bun run check`, `bun run build`, `bun test`, `bun run timeline-check` and `bun run design-check` pass. The design check covers every editor mockup state of `design/v2/screens/editor*.html` (dark and light), and side-by-side sheets (app next to mockup) are in `scratch/u3/`.
2. `bun test`: the edits model (split, join, remove, speed, crop, text, track mix, undo and redo) produces valid `ClipEdits` (the same rules as `ClipEdits::validate`), and the export request carries them.
3. Rust tests: `track_levels` through the backend command for a synthetic tracks file; the edits round trip through the library; the schema 3 migration keeps every value of schema 2 rows (favorite, title, tracks) and the first edits write keeps them too.
4. A headless player test with a synthetic clip with 3 tracks: muting a lane removes that track from the played mix (measure with an `OfflineAudioContext` render of the mix graph), and a 2x part plays in half the time.
5. `cargo clippy -p fn8-ui -p fn8-library --all-targets -- -D warnings` and `cargo test -p fn8-ui -p fn8-library` pass.
6. In the final report, show 4 side-by-side sheets (app next to mockup): the 3 lanes, cuts with speed, crop with text, the old clip with one `Mix` lane.

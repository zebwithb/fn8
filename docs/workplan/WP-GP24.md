# WP-GP24: the mixed sound of a clip with no sound tracks

Lane: Opus 5.5, thinking medium (omp). Depends on: master with the 10 screen packages merged.

## Goal

The new editor (GPUI) plays the sound of a clip from its separate sound tracks: the backend decodes each track (`decode_track`) and the editor mixes them with the gain and the mute of each lane. A clip with no separate tracks has no sound in the new editor: a clip of an old fn8 version, a clip whose sidecar file is gone, and an MP4 from another program. The old editor (Svelte) plays the sound of the video file itself for such a clip. The new window replaces the old one in the next release, so this gap must close first. You build the backend call. The editor side is another package (WP-GP21): it calls what you build.

## The contract (both packages build to it; do not change it)

1. `Backend::decode_mix(&self, path: &Path) -> Result<TrackAudio, BackendError>`: the mixed sound of the clip at `path`, in the same form, sample rate and channel count as `decode_track` gives for a track, so that the editor can play it through the same path. It is the sound that the Svelte editor plays for a clip with no tracks: the default audio stream of the video file.
2. `AppState::decode_mix(&self, path: &Path) -> AppResult<TrackAudio>`, next to `AppState::decode_track`.
3. The mock backend gives a short sample sound for a sample clip with no tracks, as it does for `decode_track`, and an error for a path that it does not know.

## Your files

`crates/fn8-ui/src/backend.rs` (the trait and the mock), `crates/fn8-ui/src/real.rs`, `crates/fn8-ui/src/app.rs`, `crates/fn8-media/src/` (the decode), the tests of these 2 crates, and 1 row in `docs/workplan/GPUI-KIT.md` section 2. No other file. No Tauri command and no change of `ui/`: the old window does not need the call.

## What to build

1. Read first how `decode_track` works end to end: `real.rs` (`decode_track`), `fn8_media::decode_track`, the type `TrackAudio`, and how `mix_levels` reads the mixed sound for the waveform of the lane `Mix`. Reuse the decode and the resample code: no second copy.
2. The real call: open the clip file with a share mode that lets another program rename or delete it while it is open (the player and the export do this already: read `crates/fn8-player/src/media.rs` `open_shared` and the note in `docs/workplan/WP-GP16.md`), decode the default audio stream to the form of contract point 1, and close the file. A clip with no audio stream gives an error that says so.
3. The length. A 5 minute clip is the longest that fn8 saves. Say in your report how much memory `decode_mix` holds for a 5 minute clip and how long the decode takes (measure it on a clip that the tests of the crate make with the FFmpeg of `.dev`; never a clip of the owner).
4. Tests: a clip with 1 audio stream gives sound of the right length (within 1 frame), rate and channel count; the first second of a clip that has a tone is not silent; a clip with no audio stream gives the error; the file can be renamed while the decode runs (the test of WP-GP16 shows how); the mock gives its sample and its error.

## Not in this round

The editor (`crates/fn8-app/`): WP-GP21 plays the sound. The export: it reads the file itself.

## Acceptance

1. The contract is built as written.
2. `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass for `fn8-ui` and `fn8-media`, and `cargo clippy -p fn8-app --all-targets -- -D warnings` still passes (a new trait method needs each implementation of `Backend`: find them all).
3. Each test above fails without the code that it tests.

# WP-A4: separate audio tracks (game, Discord, mic) next to each clip

Lane: Opus 5.5, thinking high (omp). Wave 3. Depends on: WP-REC, WP-A5 (merged). Design: `design/v2/spec.md` sections 6.13 and 13.4 (WP-D4, approved by the owner: "the editor design is a good upgrade").

## Goal

The owner asked (2026-12-04): "in the editor is it possible to do more eidting, also seeing the spectograms like in fl studio to see the audio levels/activity through different audio tracks?". The owner chose waveform lanes, one for each track: Game, Discord, Mic, each with volume and mute. Today fn8 mixes the 3 sources into one AAC track, so the editor can show only one `Mix` lane.

Keep each source as its own track, so a later package (WP-U3) can show 3 lanes and WP-X2 can export a new mix. Rules that do not change:

- The clip for Discord stays one MP4 with one mixed audio track (Discord plays only the first track), at the same size. The separate tracks go into a small extra file next to the clip.
- The FPS cost is fn8's main goal (target 2 to 3%): the extra work is audio only (CPU), never GPU. Measure it.
- Never open a microphone in tests. Tests use synthetic sources.

## Your files

- `crates/fn8-audio/**`, `crates/fn8-media/**`, `crates/fn8-library/**`
- `crates/fn8/src/**`, `crates/fn8/tests/**`: only the audio and save paths (`save.rs`, the audio start and audio ring code in `recorder.rs`). WP-E1 changes the video and settings paths of `crates/fn8` at the same time: keep your `recorder.rs` edits small and local.
- `crates/fn8-types/src/clip.rs` and a new `crates/fn8-types/src/tracks.rs`
- `crates/fn8-ui/src/real.rs` (only delete, undo delete, rename and the clip list: the extra file must follow its clip), `crates/fn8-ui/src/types.rs` only if `ClipMeta` changes force it
- `ui/src/lib/fixtures/clips.json` and `ui/src/lib/types.ts` / `ui/src/lib/contract.test.ts` only for the `ClipMeta` change

Read-only: everything else. WP-E1 owns `crates/fn8-types/src/config.rs` and `budget.rs`, `config_store.rs`, `Settings.svelte` and the config and prediction fixtures.

## Deliver

1. **Recorder:** keep each active source (game, Discord voice, mic) as its own AAC stream in the ring, next to the mix (for example 96 kbps each, stereo for game and Discord, mono for the mic). A source that is off (for example the mic switch) has no track. The mix track stays exactly as today.
2. **Save:** the MP4 is unchanged. Next to it, `<clip name>.tracks.m4a` holds one AAC track per source with the same time zero as the MP4 video, a track title (`Game`, `Discord`, `Mic`), and the same loudness gain that `audio.normalize` applied to the mix (WP-A3). Store that gain in the file metadata, so the editor and the export can undo it. The extra file must not delay the F8 save line: write it after the MP4 is on the disk.
3. **Contract:** `fn8_types::tracks` with the file name rule, the track ids and titles, and `ClipMeta.tracks: Vec<TrackInfo>` (`id`, `title`, `channels`), empty for clips without the extra file (old clips).
4. **Library:** the folder scan pairs each `.tracks.m4a` with its clip and never lists it as a clip. Delete and undo, rename and the storage cap move the extra file together with its clip (through the `Recycler`, never a permanent delete). The storage bar counts it.
5. A read API for the editor: `fn8_media::track_levels(path, track_id, columns) -> Vec<(peak_db, rms_db)>`, computed in one decode pass, for the waveform lanes (spec section 13.4 rule 7).

## Rules

COMMON.md applies. Synthetic audio only (`--synthetic`, fake sources). Tests that touch live Windows audio are `live_` and `#[ignore]`, and never open a capture device.

## Acceptance (fail when a limit is exceeded)

1. A synthetic recorder test with 3 sources (each a distinct tone) saves a clip: the MP4 has 1 audio track, the size equals today's within 1%, and the `.tracks.m4a` has 3 tracks with the right titles; each track's dominant frequency matches its source; the start of each track lines up with the MP4 video within 1 audio frame (21 ms).
2. With the mic off: 2 tracks. With only game audio: 1 track (or no extra file; say which and why).
3. The loudness gain in the metadata equals the mix gain; applying it to the summed tracks gives the mix level within 1 dB.
4. Extra CPU during recording: report the recorder CPU time over 60 s with and without the separate tracks (limit: 2% of one core more). Ring memory growth: report it.
5. F8 save line timing: the time to the save line does not grow by more than 20 ms (measure 5 saves each way).
6. Library tests with a fake recycler: delete, undo, rename and the cap move both files; the scan never lists a `.tracks.m4a` as a clip.
7. `track_levels` test: a known tone at -12 dBFS gives peak -12 dB within 0.5 dB.
8. `cargo clippy -p fn8-types -p fn8-audio -p fn8-media -p fn8-library -p fn8 -p fn8-ui --all-targets -- -D warnings`, `cargo test` for those crates, `bun run check`, `bun test` pass.
9. Report the owner test: save one Overwatch clip with Discord voice and the mic on, and the extra file holds 3 tracks.

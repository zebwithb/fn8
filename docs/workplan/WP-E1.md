# WP-E1: encoding profiles (Fluid, Sharp, Classic) with AV1

Lane: Opus 5.5, thinking high (omp). Wave 3. Depends on: WP-Q2 (measurement, merged: `docs/research/1080p60-budget.md`), WP-X1, WP-REC, WP-UP1 (merged).

## Goal

The owner asked whether clips can stay 1080p60 inside the Discord limit "even with smart compression methods". WP-Q2 measured it: AV1 at 1080p60 with the live NVENC settings scores VMAF 82.2 against 75.1 for today's H.264 at 900p60, inside the same 20 MB for 30 s, with a lower GPU time per frame (0.85 ms against 1.20 ms). Discord plays AV1 on all platforms since July 2025.

The owner then said (2026-12-05): "av1 should be an option, seems like it is better. we should have different types of encoding profiles based on what the user wants, come up with some good names".

The integrator chose 3 profiles. Replace the `clip.codec` setting with `clip.profile`:

| Profile | Codec | Order (`budget::pick_output`) | For | Tooltip (1 sentence) |
|---|---|---|---|---|
| `Fluid` (default) | AV1 | every height at 60 fps first, then 30 fps (today's order) | Fast games, the owner plays Overwatch | `AV1 at 60 fps, and long clips get a smaller picture.` |
| `Sharp` | AV1 | every frame rate at the largest height first (1440p30 before 1080p60) | Slow games, text, detail | `AV1 with the largest picture, and long clips drop to 30 fps.` |
| `Classic` | H.264 | today's order | Old phones and old PCs | `H.264 plays on every phone and PC.` |

Size floors: H.264 keeps `MIN_BITS_PER_PIXEL = 0.05`. AV1 uses `0.035` (WP-Q2 recommendation). Example for a 2560x1440 source: 20 MB / 30 s gives Fluid 1080p60, Sharp 1440p30, Classic 900p60; 20 MB / 60 s gives 720p60, 1080p30, 900p30.

When the GPU has no AV1 encoder (`av1_nvenc` fails to open, for example on an RTX 30 card), Fluid and Sharp use H.264 with their own order and the H.264 floor, and the UI shows it (see Deliver 5).

The FPS cost stays fn8's main goal (target 2 to 3%, the ShadowPlay level): use the AV1 live settings that WP-Q2 measured (`docs/research/1080p60-budget.md`), no extra GPU work during play. The UI look is design v2: black and white, square corners, few words (labels of 1 to 3 words, explanations in a `?` tooltip), symbols for states.

## Your files

- `crates/fn8-types/src/config.rs` (only `ClipConfig` and a new `EncodeProfile` enum) and `crates/fn8-types/src/budget.rs`
- `crates/fn8-encode/**`
- `crates/fn8/src/**` and `crates/fn8/tests/**`: only the video and settings paths (`settings.rs`, the encoder and `pick_output` call sites in `recorder.rs` and `app.rs`, the status lines). WP-A4 changes the audio and save paths of `crates/fn8` at the same time: keep your `recorder.rs` edits small and local.
- `crates/fn8-export/**`
- `crates/fn8-ui/src/config_store.rs`, `crates/fn8-ui/src/types.rs` and the prediction code in `crates/fn8-ui/src/` (not `real.rs` delete, rename or undo code: WP-A4 edits those)
- `ui/src/lib/screens/Settings.svelte`, `ui/src/lib/types.ts`, `ui/src/lib/contract.test.ts`, `ui/src/lib/budget.ts`, `ui/src/lib/mock.ts`, `ui/src/lib/fixtures/config.json`, `ui/src/lib/fixtures/predictions.json`
- `scripts/check_clip_playback.py` (AV1 support), `design/v2/spec.md` (only the Clip settings rows in sections 7.2 and 10.6)

Read-only: everything else. Skill-level notes for the config field: plain `serde` (no `deny_unknown_fields`), so an old `codec = "h264"` key in the owner's file is ignored; the UI writer (`config_store.rs`) must write `profile` and remove `codec` from the file. Fixture regeneration (`FN8_UPDATE_FIXTURES=1 cargo test -p fn8-ui`) rewrites every fixture with LF endings: commit only the files whose content changed.

## Deliver

1. `EncodeProfile { Fluid, Sharp, Classic }` (serde `fluid`, `sharp`, `classic`), `ClipConfig.profile` (default `Fluid`), `clip.codec` removed everywhere (clean cutover, no alias).
2. `budget`: a codec-specific floor and the 2 orders. Keep the pure functions tested: a table test that pins the example formats above and the H.264 table of `docs/PLAN.md` section 5.6 for Classic.
3. Recorder: the profile picks the codec, order and floor. AV1 open failure falls back to H.264 once per pipeline start, prints one line, and reports it in `Status.encoder` (for example `h264_nvenc (no AV1) 1600x900 60 fps 4.94 Mbps`). A profile change in a config reload rebuilds the pipeline, like a codec change today.
4. Export: Fit 20 MB, Fit 50 MB, Custom and Original re-encodes use the profile of the config at export time. `plan()` uses the same rules, so the editor prediction matches. Save copy keeps the source codec.
5. Settings, section Clip: the `Format` row becomes `Profile`, a segmented control `Fluid`, `Sharp`, `Classic` with a `?` per option (the tooltips above) and the output format as data next to it (for example `1920 x 1080 · 60 fps` for the current length and limit). When the recorder reports no AV1, show a warning mark and `No AV1` with the tooltip `This graphics card has no AV1 encoder, so fn8 uses H.264.`
6. `scripts/check_clip_playback.py`: AV1 clips pass the format checks (codec `av1`, profile `main`, 8-bit 4:2:0, BT.709), H.264 checks stay as they are.

## Rules

COMMON.md applies. GPU runs (invisible) under 60 s each, tests named `gpu_` and `#[ignore]`. The owner plays Overwatch on this PC: keep GPU tests short. Do not start the Tauri window (check UI in `bun run dev:mock`, headless).

## Acceptance (fail when a limit is exceeded)

1. Budget table test passes for the 3 profiles and both floors.
2. `gpu_` test: the synthetic recorder with each profile saves a 10 s clip; Fluid and Sharp files are AV1, Classic is H.264; each is under its limit and passes `scripts/check_clip_playback.py` (Edge decodes AV1).
3. `gpu_` test: a forced AV1 open failure (test hook) gives an H.264 clip and the `no AV1` encoder line.
4. Export: Fit 20 MB of a 30 s 1440p synthetic clip with Fluid is AV1 1080p60 and at or under 20,000,000 bytes; `plan()` is within 10% of the result.
5. `cargo clippy -p fn8-types -p fn8-encode -p fn8 -p fn8-export -p fn8-ui --all-targets -- -D warnings`, `cargo test` for those crates (and `-- --ignored` for your `gpu_` tests), `bun run check`, `bun test`, `bun run design-check` pass.
6. In the final report: a headless screenshot of Settings > Clip with the Profile row (mock mode, dark), and a table of the measured clip sizes per profile.
7. Report the owner tests: an Overwatch FPS run with Fluid against Classic (`scripts/perf-ab.ps1`), and one Fluid clip opened in Discord on a phone.

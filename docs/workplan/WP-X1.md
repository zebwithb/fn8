# WP-X1: export engine (trim, cuts, Fit 20/50 MB)

Lane: Opus 5.5, thinking high (omp). Wave 2. Depends on: WP-V1, WP-M1, WP-U2 (merged).

## Goal

The editor in `fn8-ui.exe` (WP-U2, merged) has Export, Save copy and Fit, but they show "Export failed": no export engine exists. Build it, and connect it to the editor.

The owner's words: clips must fit Discord ("clips under 50mb for easy sharing on discord"): 20 MB for free accounts, 50 MB for Nitro Basic, 1 MB = 1,000,000 bytes. For the editor the owner asked for "more editing"; the first of those is **cuts**: remove the boring middle, several cuts in one clip. Later packages add speed, 9:16 crop, text and separate track volumes on top of this engine, so keep the job description open for them (a list of segments, one target).

## Your files

- `crates/fn8-export/**` (new crate, scaffold and API contract on master: read its `lib.rs` first)
- `crates/fn8-ui/**` (the export path: `RealBackend::export_clip`, `predict_export`, progress and cancel)
- `ui/**` (only what the export needs: progress, cancel, error states, cuts as segments in the request)

Read-only: everything else. The owner's look rules for any UI change: black and white only, square corners, few words (labels of 1 to 3 words, explanations in a `?` tooltip), as in `design/v2/spec.md`. `bun run design-check` must still pass.

## Read first

1. `crates/fn8-export/src/lib.rs` (the contract).
2. `docs/PLAN.md` sections 3.3, 5.4, 5.6.
3. `design/v2/spec.md` section 6 (editor) and the mockups `design/v2/screens/editor*.html`.
4. `crates/fn8-types/src/budget.rs`, `crates/fn8-media/src/lib.rs` (mux, AAC), `crates/fn8-encode/src/nvenc.rs` (NVENC settings).
5. `crates/fn8-ui/src/{backend,real,types}.rs`, `ui/src/lib/screens/Editor.svelte`.

## Deliver

1. The API in `crates/fn8-export/src/lib.rs`, with FFmpeg through `rsmpeg`.
2. **Keyframe copy** (Save copy): remux only, segment starts snap back to keyframes, joined segments get continuous timestamps. Instant.
3. **Re-encode** (Export with Original, Fit 20 MB, Fit 50 MB, Custom): GPU decode (NVDEC through FFmpeg `d3d11va` or `cuvid`), scale on the GPU when the budget needs a smaller size, `h264_nvenc` with the settings of `docs/PLAN.md` section 5.4 and the bitrate of `fn8_types::budget` for the kept length. Exact cut points.
4. **Size retry** as in the contract: the result never exceeds the limit.
5. **Editor:** Save copy, Export, card Fit and Export with copy work. Cuts: the editor can split the timeline at the playhead and remove a part, and sends the kept parts as segments. Progress and Cancel during a re-encode. The result appears in the library as a new clip (the source stays), with its size badge.
6. Predicted size in the editor uses `plan()`, so prediction and result use the same rules.

## Rules

- COMMON.md applies. GPU runs are allowed (invisible), each under 60 s, tests named `gpu_` and `#[ignore]`. No clipboard writes in tests.
- Test input: make clips with the synthetic source (`fn8.exe --synthetic ... --out-dir <your scratch>`) or with FFmpeg test sources. Do not read or copy the owner's clips.
- Do not start the Tauri window. Check UI changes in `bun run dev:mock` with a headless browser.

## Acceptance (fail when a limit is exceeded)

1. Size: for 30 s and 60 s synthetic clips with high detail (noise), Fit 20 MB and Fit 50 MB results are at or below 20,000,000 and 50,000,000 bytes. Report each size and the number of retries.
2. Cuts: a 30 s clip with 2 removed parts gives the summed length of the kept parts within 1 frame (re-encode) or within 1 GOP per segment (keyframe copy). The joined file passes `scripts/check_clip_playback.py` (no timestamp gaps, audio and video in sync within 1 frame).
3. Keyframe copy of a 30 s clip takes under 1 s. Re-encode of a 30 s 900p60 clip to Fit 20 MB takes under 15 s on the owner's RTX 4070 (report the time).
4. Cancel during a re-encode stops within 500 ms and leaves no `.part` file.
5. `plan()` predicted bytes are within 10% of the real result for each Fit target.
6. `cargo clippy -p fn8-export -p fn8-ui --all-targets -- -D warnings`, `cargo test -p fn8-export -p fn8-ui` (and `-- --ignored` for `gpu_` tests), `bun run check`, `bun test`, `bun run design-check` pass.
7. Report the owner tests: export one clip with Fit 20 MB and paste it into Discord; make 2 cuts and watch the result.

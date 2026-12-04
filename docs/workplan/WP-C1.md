# WP-C1: first clip test build (console recorder)

Lane: Opus 5.5, thinking high (omp). Wave 2, first slice of WP-REC. Depends on: wave 1 (merged).

## Goal

The owner asked: "can i test it to take clips". Build the first version of `fn8.exe` that the owner can run in a terminal while playing Overwatch: the buffer runs, F8 saves the last 30 s as an MP4 under the Discord limit, the save sound plays, and the clip is on the clipboard for Ctrl+V in Discord. No tray, no UI, no game detection yet: WP-REC adds those later on top of this code.

The owner's taste: lean and fast (the FPS cost is the main goal), clips that fit Discord (20 MB free, 50 MB Nitro Basic, 1 MB = 1,000,000 bytes), F8 as the save key, and the game must still receive F8.

## Your files

- `crates/fn8/**` (new crate, binary `fn8`). Put the recorder core in a library module (for example `src/recorder.rs`) and keep `main.rs` small, so WP-REC can add the tray and IPC without a rewrite.
- `scripts/make-test-build.ps1`
- `docs/clip-test.md`
- In `crates/fn8-encode`: you may add a synthetic video source option to `VideoPipeline`, and the counter `frames_pool_recreated` in `PipelineStats` (counted where `fn8-capture` calls `Recreate`; WP-T2 asked for it). Keep the existing API working for the spike.

## Read first

1. `docs/PLAN.md` sections 3.2, 5.1 to 5.7 and 5.10.
2. `docs/workplan/wave1-review.md`: every "For wave 2 (WP-REC)" line. They are requirements for this package.
3. The public APIs of `fn8-capture`, `fn8-encode`, `fn8-ring`, `fn8-media`, `fn8-audio`, `fn8-input`, `fn8-shell`, `fn8-library`, and `fn8_types::{config, budget}`.
4. `crates/fn8-encode/examples/spike.rs` (a working capture and encode setup).

## Deliver

1. `fn8 [--game <exe name>] [--seconds N] [--limit-mb N] [--out-dir <path>] [--library-db <path>] [--no-sound] [--no-clipboard] [--synthetic] [--save-after <s>] [--run-for <s>]`.
   - Defaults come from `%APPDATA%\fn8\config.toml` (`fn8_types::config::Config`, a missing file gives the defaults). Flags override them.
   - Clip folder default: `%USERPROFILE%\Videos\fn8`. Library default: `%LOCALAPPDATA%\fn8\library.db`.
2. Video: primary monitor through `VideoPipeline`. Output size and fps from `fn8_types::budget::pick_output` for the limit and the clip length. Encoder settings from PLAN 5.4. Open the encoder at start.
3. Audio: with `--game <exe>`, wait for that process and record game-only audio (process loopback). Without it, record system audio. AAC through `fn8_media::AacSink` into the same `PacketRing`. Stop the audio when the video pipeline stops (ring growth note in wave1-review).
4. F8 through `HotkeyListener` (the key from the config). On a key press:
   1. Wait for a video packet after the press time (`PacketRing::wait_for`, at most 1 s).
   2. `PacketRing::clip(press, seconds)`.
   3. `fn8_media::save_within_limit` to `fn8_library::clip_path(<out-dir>, <game name or "Desktop">, <local time>)`.
   4. Add the clip to the library index.
   5. Copy it to the clipboard (unless `--no-clipboard` or `copy_to_clipboard = false`).
   6. Play `assets/sounds/saved.wav` at the config volume (unless `--no-sound`). Play `error.wav` on any failure.
   7. Print one line: path, size in MB against the limit, duration, GOPs dropped, save time in ms.
   Run the save on its own thread. A second F8 during a save is ignored with a console line.
5. Console status every 10 s on one line: buffer seconds, ring MB, frames captured, encoded, repeated, held, ticks missed, process working set. Ctrl+C stops capture, audio and the hotkey cleanly.
6. FFmpeg logs: set the level to warning and route them to `tracing` (no raw FFmpeg lines in the console).
7. `--synthetic` uses the synthetic source instead of the screen. `--save-after <s>` saves one clip after that many seconds without a key press. `--run-for <s>` exits after that time. These are for tests.
8. `scripts/make-test-build.ps1`: build release, then copy `fn8.exe`, the FFmpeg DLLs and nothing else into `scratch\fn8-test\`. A copy outside the repo build folder runs without the cargo runner. Print the exact command for the owner.
9. `docs/clip-test.md`, Simplified Technical English (numbered steps, one action each, no idioms, no em dashes): build, start `fn8.exe --game Overwatch.exe` in a terminal, press F8, find the clip, Ctrl+V into Discord, stop with Ctrl+C, what to paste back when something fails.

## Rules for this package

- COMMON.md desktop rules apply. Every run of yours uses `--no-sound --no-clipboard` and an `--out-dir` and `--library-db` in `scratch/`. Never simulate F8 (`SendInput`): use `--save-after`.
- Live capture: only with `FN8_ALLOW_LIVE_CAPTURE=1` set for that command, 15 s or less in total (use `--seconds 10 --save-after 12 --run-for 14`). Delete the clips after the check.
- Start the spike or `fn8.exe` from Git Bash only with the FFmpeg DLLs next to the exe (a POSIX `PATH` entry does not reach the Windows DLL loader), or through `cargo run` (the runner sets `PATH`).

## Acceptance (fail when a limit is exceeded)

1. `cargo clippy -p fn8 -p fn8-encode --all-targets -- -D warnings`, `cargo test -p fn8 -p fn8-encode` pass.
2. Synthetic end to end: `fn8 --synthetic --seconds 30 --limit-mb 20 --save-after 35 --run-for 40 --no-sound --no-clipboard --out-dir scratch/c1 --library-db scratch/c1/lib.db` saves one clip. Then `python scripts/check_clip_playback.py <clip> --limit-bytes 20000000` passes, the duration is 30 s plus or minus 1 s, and the library index has the row. Repeat with `--limit-mb 50`.
3. Live: the short live run in the rules above saves a 10 s clip that passes `check_clip_playback.py` with audio (system audio is fine).
4. A test (or a measured run in the report) shows the process working set at or below 150 MB at 50 MB / 30 s.
5. `scripts/make-test-build.ps1` produces `scratch\fn8-test\fn8.exe`, and `scratch\fn8-test\fn8.exe --synthetic --seconds 5 --save-after 7 --run-for 8 --no-sound --no-clipboard --out-dir scratch/c1b --library-db scratch/c1b/lib.db` runs from that folder.
6. Report the save time (press to file on disk) for 20 MB / 30 s and 50 MB / 30 s.

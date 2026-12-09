# Performance audit: fn8-ui and its effect on a running game

Status: read-only code audit, 2026-12-09. Base commit: `89def43`.
Scope: `crates/fn8-ui`, `ui/`, and the UI-triggered job paths in `crates/fn8-export`, `crates/fn8-subtitles`, `crates/fn8-library`, and `crates/fn8-update`.
Out of scope: the recorder (`fn8.exe`), the F8 save path, and the thumbnail cache (`crates/fn8-ui/src/thumbs.rs`, `ui/src/lib/components/Thumb.svelte`, and thumbnail logic in `Library.svelte`).

## 1. Findings (ranked by effect on the owner's goal)

Ranking order: FPS cost during play first, then latency, then CPU and memory.

### 1. Export threads run at normal priority, `wait_for_game` defaults to off, and waiting jobs poll `config.toml` every second

- **Location:**
  - `crates/fn8-ui/src/export_queue.rs:73, 667-678, 708-785` (`GAME_CHECK`, `ExportQueue::start_worker`, `Shared::game_state`, `Shared::next_job`)
  - `crates/fn8-export/src/reencode.rs:1105-1116` (`encode_video`, thread `fn8-export-decode`)
  - `crates/fn8-export/src/run.rs:289-294` (`reencode`, thread `fn8-export-audio`)
  - `crates/fn8-types/src/config.rs:414-421` (`UiConfig::wait_for_game`, derived `Default` is `false`)
- **Cost now:**
  - By default (`UiConfig::wait_for_game == false`), queued exports start immediately while a game runs, including after the user closes the window and `CloseRule::Hide` keeps `fn8-ui.exe` alive (`crates/fn8-ui/src/lib.rs:387-391`). Each re-encode runs NVDEC, `scale_cuda`, and NVENC (or D3D11 and AMF) on the same GPU as the game for 2.7 to 5.0 s per 30 s clip (`docs/research/export-speed.md:145-155`), or runs RIFE on Vulkan for 25 to 180 s (`crates/fn8-export/src/lib.rs:93`).
  - Unlike `thumbs.rs:392-405` (`THREAD_MODE_BACKGROUND_BEGIN`), `fn8-subtitles/src/threads.rs:75-103` (`THREAD_PRIORITY_BELOW_NORMAL`), and `fn8-export/src/smooth.rs:47, 496` (`BELOW_NORMAL_PRIORITY_CLASS`), the worker `fn8-export-queue` and its helper threads `fn8-export-decode` and `fn8-export-audio` run at normal Windows thread priority (`THREAD_PRIORITY_NORMAL`). Audio decode, mixing, `atempo` resampling, AAC encoding, DirectWrite text rendering, and CPU frame uploads compete with the game at equal CPU priority. [INFERENCE] A concurrent re-encode on the game GPU adds 5 to 15% FPS cost and frame-time spikes while the job runs.
  - When `wait_for_game` is on or an `AutoSubtitles` job waits for a game, `Shared::next_job` wakes every 1 s (`GAME_CHECK = Duration::from_secs(1)`) on `fn8-export-queue` and calls `Shared::game_state()`. That call reads and parses `%APPDATA%\fn8\config.toml` from disk (`real.rs:645-647`) and queries `backend.status()` once per second for the entire gaming session, even though `lib.rs:313-314` (`UiEvent::Status`) and `commands.rs:291` (`write_config`) already call `exports().wake()` on every status or config change.
- **Fix:**
  - Set `THREAD_PRIORITY_BELOW_NORMAL` on `fn8-export-queue` (`crates/fn8-ui/src/export_queue.rs:672-675`), `fn8-export-decode` (`crates/fn8-export/src/reencode.rs:1105-1116`), and `fn8-export-audio` (`crates/fn8-export/src/run.rs:290-294`).
  - Change `UiConfig::default()` (`crates/fn8-types/src/config.rs:414-428`) so `wait_for_game` defaults to `true`, keeping the `Run now` override button in `Queue.svelte:199`. (Requires owner confirmation and a contract change for `crates/fn8-types`.)
  - Remove the 1 s disk-read loop in `Shared::next_job` (`crates/fn8-ui/src/export_queue.rs:73, 708-785`): wait on `self.wake` without a 1 s timeout while the recorder pipe is connected (using a 15 s fallback only when disconnected), and cache `wait_for_game` / recording state or refresh it only on `wake()`.
- **Measure:**
  - Run `scripts/auto-fps-ab.ps1` (heavy load in `crates/fn8-bench`) and `scripts/perf-ab.ps1` with a queued `Fit 20 MB` export running beside the game, comparing normal vs below-normal priority and `wait_for_game` off vs on.
  - Add a unit test in `crates/fn8-ui/src/export_queue.rs` that checks `GetThreadPriority` on `fn8-export-queue` equals `THREAD_PRIORITY_BELOW_NORMAL` and counts `read_config()` calls while a job waits for a game (limit: at most 1 call per wake, 0 calls during 3 s of idle waiting).
- **Risk:**
  - Setting `wait_for_game` default to `true` delays exports queued during play until the game exits or the user clicks `Run now`; existing `config.toml` files that store `wait_for_game = false` keep their setting.
  - Do not use `THREAD_MODE_BACKGROUND_BEGIN` on active exports when no game runs, because background I/O mode slows normal disk writes. No GPU driver path, clip size budget, or A/V sync logic changes.
- **Size:** 4 files (`crates/fn8-ui/src/export_queue.rs`, `crates/fn8-export/src/reencode.rs`, `crates/fn8-export/src/run.rs`, `crates/fn8-types/src/config.rs`), about 65 lines.

### 2. WebView2 runs with default process/feature flags and never suspends or trims memory when hidden, minimized, or unfocused beside a game

- **Location:**
  - `crates/fn8-ui/tauri.conf.json:13-24` (`app.windows[0]`, no `additionalBrowserArgs`)
  - `crates/fn8-ui/src/lib.rs:340-342, 374-402, 514-549` (`setup` event emit, `on_window_event`, `exit_from_tray`, `show_window`)
  - `crates/fn8-ui/src/window.rs:12-48` (native window helpers)
- **Cost now:**
  - Measured in `docs/research/cpui-spike.md:13, 29-33, 41`: an open idle `fn8-ui.exe` runs **8 processes**, **339 MB private memory**, and **475 MB working set**, and its WebView2 GPU process creates a D3D11 device on the same GPU that the game uses.
  - `tauri.conf.json` sets no `additionalBrowserArgs`. WebView2 uses default Edge/Chromium arguments that spawn spare renderer processes and keep unused browser features active (`SpareRendererForSitePerProcess`, `BackForwardCache`, `Translate`, `OptimizationHints`).
  - When the user closes the window while exports wait or run (`CloseRule::Hide`, `lib.rs:387-391`), or when the user minimizes or alt-tabs away to a game, `window.hide()` only hides the Win32 frame. As `docs/research/ui-ux.md:24` notes (`tauri#16618`), the hidden WebView2 renderer stays resident, keeps running scripts, and keeps receiving every `handle.emit(UI_EVENT, event)` (`lib.rs:340`: status updates, 101 export progress events per job, clip saves).
  - [INFERENCE] Passing targeted `additionalBrowserArgs` removes 1 to 2 helper/spare processes; calling `ICoreWebView2_3::TrySuspend` on hide/minimize and `ICoreWebView2_19::SetMemoryUsageTargetLevel(LOW)` on unfocus during play cuts idle WebView2 RAM by roughly 40 to 70% and stops all hidden renderer JS and compositor work.
- **Fix:**
  - Add `additionalBrowserArgs` to `app.windows[0]` in `crates/fn8-ui/tauri.conf.json` while keeping `wry`'s default disabled features: `"--renderer-process-limit=1 --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,SpareRendererForSitePerProcess,BackForwardCache,Translate,OptimizationHints"`. Keep GPU acceleration enabled so `<video>` hardware decode continues to work.
  - Add `webview2-com` (already `0.39.1` in `Cargo.lock` via `tauri`/`wry`) to `[workspace.dependencies]` and `crates/fn8-ui/Cargo.toml`.
  - In `crates/fn8-ui/src/window.rs` and `crates/fn8-ui/src/lib.rs`, use `window.with_webview(...)`:
    - Call `ICoreWebView2_3::TrySuspend` when `CloseRule::Hide` hides the window (`lib.rs:389, 515`) or when the window minimizes, and skip `handle.emit(UI_EVENT, ...)` while suspended. Call `ICoreWebView2_3::Resume` on `show_window` (`lib.rs:536`) and restore/focus (`lib.rs:399`).
    - Call `ICoreWebView2_19::SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW)` when the window loses focus (`WindowEvent::Focused(false)`) while visible and a game runs, and restore `NORMAL` on `WindowEvent::Focused(true)`. Do not mix `TrySuspend` and `SetMemoryUsageTargetLevel` on the same state transition.
- **Measure:**
  - Sample `fn8-ui.exe` and its `msedgewebview2.exe` child tree once per second (`PrivateMemorySize64`, `WorkingSet64`, process count, `TotalProcessorTime`, and `\GPU Engine(pid_*)\Utilization Percentage`, matching `docs/research/cpui-spike.md:22`) in three states: open idle, minimized, and hidden during a queued export.
  - Measure game FPS and 1% low FPS in `scripts/auto-fps-ab.ps1` and `scripts/perf-ab.ps1` with `fn8-ui.exe` open and minimized/hidden beside the game.
- **Risk:**
  - Setting `additionalBrowserArgs` overrides `wry`'s built-in argument string, so `msWebOOUI,msPdfOOUI,msSmartScreenProtection` must remain in the list.
  - While `TrySuspend` is active, JS event listeners do not run. On `Resume`, the frontend must refresh `status`, `exportJobs`, and clips once (see Finding 3).
  - Adding `webview2-com` directly to `crates/fn8-ui/Cargo.toml` requires a workspace dependency entry (contract request under `docs/workplan/COMMON.md` 3.4).
- **Size:** 5 files (`crates/fn8-ui/tauri.conf.json`, `Cargo.toml`, `crates/fn8-ui/Cargo.toml`, `crates/fn8-ui/src/window.rs`, `crates/fn8-ui/src/lib.rs`), about 95 lines.

### 3. Update checks, normal-priority PC checks, and full library reloads run while a game is active

- **Location:**
  - `crates/fn8-ui/src/commands.rs:624-635` (`check_update`) and `crates/fn8-ui/src/system.rs:172-192` (`check_update` spawns `fn8-update.exe --check`; `crates/fn8-update/src/package.rs:97-125, 235` runs SHA-256 verification)
  - `crates/fn8-ui/src/lib.rs:315-317` (`UiEvent::Status` calls `pc_check::run_in_background` on every new game)
  - `crates/fn8-ui/src/pc_check.rs:849-867` (`run_in_background` spawns `fn8-ui-pc-check` at normal priority)
  - `ui/src/lib/screens/Library.svelte:140-159, 608-620` (`onEvent` runs 4-IPC `refresh()` on every `clip_saved` and `highlight_saved`)
- **Cost now:**
  - **Update work during games:** When `check_update(manual = false)` runs at app start or on the hourly timer (`ui/src/lib/update_check.ts:9`) while a game runs (`game_runs == true`), `commands.rs:633-634` clears `--online` but still spawns `fn8-update.exe --check` at normal process priority. `fn8-update` scans local update and download folders and calls `package::verify` (`crates/fn8-update/src/package.rs:97-125, 235`), which computes SHA-256 over every file of a staged package (about 185 MB of binaries and FFmpeg DLLs). This breaks the rule in `docs/workplan/COMMON.md` section 1.3 ("no update work runs while a game runs").
  - **Normal-priority PC check at game start:** Whenever `UiEvent::Status` reports a new game, `lib.rs:315-317` spawns `fn8-ui-pc-check` at normal thread priority. `probe::gather` (`crates/fn8-ui/src/pc_check/probe.rs:27-77`) takes a process snapshot (`CreateToolhelp32Snapshot`), queries 32 display registry keys, enumerates DXGI adapters (`fn8_capture::adapters()`), reads OBS profile INI files, and spawns `fn8-ui-key-probe` to call `RegisterHotKey`/`UnregisterHotKey`.
  - **Per-save reload storm in `Library.svelte`:** Every F8 save or automatic Highlight save (about once every 12 s in active play per `scripts/auto-fps-ab.ps1:10`) emits `clip_saved` or `highlight_saved` to WebView2. `Library.svelte:608-619` immediately calls `refresh()`, firing 4 concurrent Tauri IPC calls (`list_clips` twice, `highlights_usage`, `storage_usage`). All 4 serialize on the SQLite `Library.conn` mutex (contending with `fn8.exe` WAL writes), read every clip and highlight row twice, run directory listings and SHA-256 hashes over the clip folders twice, and repaint the grid on the GPU, even when the window is hidden or minimized (`document.hidden === true`). [INFERENCE] During active Highlights recording with an open or hidden UI window, these periodic CPU, disk, and GPU bursts hurt 1% low FPS.
- **Fix:**
  - In `crates/fn8-ui/src/commands.rs:624-635`, return `Ok(None)` immediately when `!manual && game_runs` so no `fn8-update.exe` child process starts while a game runs.
  - In `crates/fn8-ui/src/pc_check.rs:852-855`, set `THREAD_PRIORITY_BELOW_NORMAL` (or `THREAD_MODE_BACKGROUND_BEGIN`) on `fn8-ui-pc-check`. Defer the `new_game` automatic PC check until the window is visible/focused, or delay it by 5 s at background priority so it never overlaps game launch.
  - In `ui/src/lib/screens/Library.svelte:608-620`, check `document.hidden` before calling `refresh()` on `clip_saved`, `highlight_saved`, or done export jobs; when hidden, set a `dirty` flag and run one `refresh()` in a `visibilitychange` listener when the window becomes visible again. (Sequence the `Library.svelte` edit after the in-flight thumbnail cache work and do not change thumbnail logic.)
- **Measure:**
  - Unit test in `crates/fn8-ui/src/commands.rs`: `check_update(false)` with a running game status returns `Ok(None)` without spawning `fn8-update.exe`.
  - Unit test in `crates/fn8-ui/src/pc_check.rs`: `fn8-ui-pc-check` runs below normal priority.
  - Run `scripts/auto-fps-ab.ps1` leg C (highlights saving every ~12 s) with `fn8-ui.exe` open and minimized/hidden, measuring `fn8-ui` + `msedgewebview2` CPU time and game 1% low FPS before and after.
- **Risk:**
  - Skipping `fn8-update.exe --check` during play delays detection of a manually dropped local package until after the game stops or the user clicks `Check`.
  - Deferring `Library.svelte` refresh while `document.hidden` delays the DOM update until the user switches back to the window (about 10 to 50 ms on focus). No correctness, size, or GPU risk.
- **Size:** 3 files (`crates/fn8-ui/src/commands.rs`, `crates/fn8-ui/src/pc_check.rs`, `ui/src/lib/screens/Library.svelte`), about 50 lines.

### 4. Startup blocks the main thread on synchronous `Library::scan()` and runs 3 redundant full `list_clips` calls before the first library view

- **Location:**
  - `crates/fn8-ui/src/lib.rs:299` (`backend.storage_usage()?.clip_folder` inside synchronous Tauri `.setup()`)
  - `crates/fn8-ui/src/real.rs:178-192, 431-446` (`RealBackend::library()` calls `Library::scan()` on first access; `RealBackend::storage_usage()` loads all clips and highlights just to count them)
  - `crates/fn8-library/src/db.rs:828-1039` (`Library::scan()`)
  - `ui/src/lib/app.svelte.ts:221-231` (`watchExports()` unconditionally calls `readClipNames()` -> `backend.listClips(...)` even when the export queue is empty)
  - `ui/src/lib/screens/Library.svelte:140-159` (`refresh()` calls `backend.listClips` twice in parallel with identical arguments on initial load)
- **Cost now:**
  - **Synchronous main-thread block before first paint:** `lib.rs:299` calls `backend.storage_usage()?.clip_folder` inside Tauri's synchronous `.setup()` closure only to add the clip folder to the asset protocol scope, even though `RealBackend::new` already resolved `folder` at `real.rs:135`. Calling `storage_usage()` triggers `self.library()` -> `Library::scan()` synchronously on the main thread before WebView2 finishes loading the page. For each indexed clip, `Library::scan()` runs 2 to 3 `stat`/`metadata` syscalls (`db.rs:855-868`), walks the entire clip directory tree (`db.rs:876`), parses MP4 boxes for new files, and opens an `IMMEDIATE` SQLite write transaction (which can stall up to `BUSY_TIMEOUT_MS = 2,000 ms` if `fn8.exe` is saving a clip). Then `storage_usage()` queries `all_highlights()` and `library.list()` (loading every clip row into memory just to call `.len()`) and discards every field except `clip_folder`.
  - **Redundant startup IPC storm:** On mount, `App.svelte:76` calls `watchExports()`, which unconditionally calls `readClipNames()` (`app.svelte.ts:229`) -> `list_clips` even though the queue starts empty (`app.jobs.length === 0`). Then `App.svelte:79-87` waits for `loadConfig()`, `isFirstRun()`, and `takeUpdated()` before mounting `<Library />`. Once `<Library />` mounts, `refresh()` (`Library.svelte:142-147`) calls `list_clips` **twice** in parallel (`filter()` and the unfiltered `{ list }` query are identical at startup), plus `highlights_usage()` and `storage_usage()`. Startup therefore executes **1 synchronous `Library::scan()`, 3 full `list_clips` IPC calls, 2 `storage_usage()` calls, and 1 `highlights_usage()` call**, all serialized behind `Library.conn: Mutex<Connection>`.
  - [INFERENCE] On a 500-clip library (the default 10 GB Highlights capacity in `config.rs:472`), synchronous `Library::scan()` (1,000 to 1,500 `stat` calls plus directory walk) and 3 redundant `list_clips` IPC round-trips add 150 to 600 ms to cold startup time (and up to 2 s under SQLite contention with a live save).
- **Fix:**
  - Add `Backend::clip_folder(&self) -> PathBuf` (`crates/fn8-ui/src/backend.rs`, `real.rs`) that reads `clip_root()` without scanning or querying SQLite. Use it in `crates/fn8-ui/src/lib.rs:299` and `crates/fn8-ui/src/commands.rs:292` (`write_config`).
  - Move the first-session `Library::scan()` off the first read into a low-priority background thread started after the window opens; emit a refresh event only when `report.added` or `report.removed` is non-empty (clips saved by `fn8.exe` are already in `library.db`).
  - Replace `library.all_highlights()` and `library.list()` in `RealBackend::storage_usage()` (`real.rs:434-440`) with a single `SELECT COUNT(*) FROM clips WHERE listed = 0` query in `fn8-library`.
  - Delete the unconditional `void readClipNames();` in `ui/src/lib/app.svelte.ts:229` (`takeJobs` at line 213 already calls `readClipNames()` whenever a job references an unknown clip path).
  - In `ui/src/lib/screens/Library.svelte:140-159`, call `backend.listClips` once when unfiltered and reuse that result for both `clips` and `all` (or filter `all` on the client for the active `list`). (Sequence after thumbnail cache work.)
- **Measure:**
  - Add a benchmark test in `crates/fn8-ui/src/real.rs` with 500 fixture clips asserting `clip_folder()` takes under 5 ms with zero `scan()` calls and measuring `storage_usage()` time before vs after.
  - Add a test in `ui/src/lib/mock.test.ts` asserting that mounting `App` + `Library` with an empty export queue invokes `listClips` once instead of 3 times.
  - Measure wall time from `main()` start to first `Library` paint via `fn8-ui.log` timestamps on a real library.
- **Risk:**
  - Running `Library::scan()` asynchronously means files added or deleted outside fn8 while the app was closed appear or disappear after the scan finishes (50 to 300 ms later) instead of before first paint.
  - Adding `clip_folder()` to `Backend` stays inside `crates/fn8-ui`; adding a `clips_count()` SQL helper to `fn8-library` is an additive public method (contract note if edited in a separate package).
- **Size:** 6 files (`crates/fn8-library/src/db.rs`, `crates/fn8-ui/src/backend.rs`, `crates/fn8-ui/src/real.rs`, `crates/fn8-ui/src/lib.rs`, `ui/src/lib/app.svelte.ts`, `ui/src/lib/screens/Library.svelte`), about 85 lines.

### 5. Opening a clip in the Editor re-lists the entire library, decodes all audio tracks on the UI thread with `DataView`, and runs 12 unaligned filmstrip seeks

- **Location:**
  - `ui/src/lib/screens/Editor.svelte:1284-1285` (calls `backend.listClips(...)` to look up 1 clip)
  - `ui/src/lib/screens/Editor.svelte:1353-1358` (eager `decodeTrack` for all tracks on mount)
  - `ui/src/lib/audio.ts:13-26` (`parseTrackAudio` loops `DataView.getFloat32` sample by sample)
  - `ui/src/lib/backend.ts:337-347` (`mediaLevels` fetches the full MP4 into JS RAM for old clips)
  - `ui/src/lib/components/Timeline.svelte:393-427` (second `<video preload="auto">` doing 12 sequential mid-GOP seeks + `drawImage`)
- **Cost now:**
  - On every clip open in the Editor:
    1. `Editor.svelte:1284` calls `list_clips` for the entire library (all clips, highlights, directory scans, SHA-256 hashes, full JSON IPC) just to find one clip by `path`, even though `RealBackend::clip(&path)` (`crates/fn8-ui/src/real.rs:424-427`) already exists.
    2. `Editor.svelte:1353-1358` immediately calls `decode_track` for every audio track (Game, Discord, Music, Mic) before the user presses Play. Each 30 s stereo track at 48 kHz is 11.5 MB of raw `f32` PCM (30 to 46 MB across 3 to 4 tracks). `RealBackend::decode_track` copies it into `TrackAudio::to_bytes()` (`types.rs:1106`), sends it over IPC, and `parseTrackAudio` (`audio.ts:18`) runs a synchronous JS loop of `view.getFloat32(header + i * 4, true)` **2.88 million times per stereo track** (up to ~10 million iterations across all tracks) on the WebView2 UI thread, followed by `deinterleave()` and `AudioBuffer.copyToChannel()`.
    3. For older clips without a `.tracks.m4a` file, `backend.ts:337-347` (`mediaLevels`) calls `fetch(url).arrayBuffer()`, loading the entire 20 to 50 MB MP4 video file into WebView2 renderer memory just to compute waveform bars.
    4. Simultaneously, `Timeline.svelte:395-416` opens a second `<video preload="auto">` for the same clip and performs 12 sequential seeks at `((index + 0.5) * durationMs) / 12`. Because those timestamps fall mid-GOP (fn8 uses 1 s GOPs, `docs/PLAN.md:238`), each seek decodes up to half a 60-frame GOP (up to ~360 full-resolution frames) on NVDEC/CPU and reads 12 frames back into `<canvas>`.
  - [INFERENCE] Together, these steps add 250 to 900 ms of editor open latency, block the WebView2 UI thread during `parseTrackAudio` + `deinterleave`, spike renderer RAM by ~100 MB, and create a burst of NVDEC and disk load if a game runs in the background.
- **Fix:**
  - Expose a `get_clip(path)` Tauri command backed by `Backend::clip(&path)` (`crates/fn8-ui/src/commands.rs`, `ui/src/lib/backend.ts`, `ui/src/lib/screens/Editor.svelte:1284`).
  - In `ui/src/lib/audio.ts:13-26`, replace the `DataView.getFloat32` loop with a zero-copy `new Float32Array(bytes, 24, count)` view on little-endian hosts (Windows x64/ARM64 is little-endian; keep `DataView` fallback only when big-endian). Start `decodeTrack` after first video paint (or on first Play) so opening a clip to trim, copy, or delete avoids decoding 40 MB of PCM.
  - Add a Rust `mix_levels(path, columns)` command using `fn8_media` to replace the full-MP4 `fetch()` in `ui/src/lib/backend.ts:337-347`.
  - In `ui/src/lib/components/Timeline.svelte:409-410`, snap each filmstrip seek time to the nearest whole second (`Math.round(wanted)`) so Chromium decodes 1 keyframe per thumbnail on 1 s GOP fn8 clips instead of 30 inter-frames per thumbnail.
- **Measure:**
  - Add a micro-benchmark in `ui/src/lib/audio.test.ts` timing `parseTrackAudio` on a 30 s stereo buffer (11.5 MB) before vs after (target: under 1 ms vs tens of milliseconds).
  - Extend `ui/scripts/player-check.ts` (headless Edge) to time Editor mount to first rendered video frame and record CDP `JSHeapUsedSize` on a 30 s multi-track clip.
- **Risk:**
  - Deferring `decodeTrack` until first Play can add ~100 ms latency on the first Spacebar press if not decoded asynchronously after first paint; scheduling decode via `requestIdleCallback` after the first video frame paints avoids both open stutter and Play latency.
  - Snapping filmstrip seeks to whole seconds shifts thumbnail timestamps by at most 0.5 s on a 30 s clip, which is negligible on 160x90 preview cells.
- **Size:** 5 files (`crates/fn8-ui/src/commands.rs`, `ui/src/lib/backend.ts`, `ui/src/lib/audio.ts`, `ui/src/lib/screens/Editor.svelte`, `ui/src/lib/components/Timeline.svelte`), about 85 lines.

### 6. Video player drives a 60 to 240 Hz reactive fan-out, per-frame subtitle `measureText`, layout-thrashing playhead, and infinite playback when hidden

- **Location:**
  - `ui/src/lib/player.ts:150-178` (`Player::follow` `requestAnimationFrame` loop and infinite loop restart; no `visibilitychange` pause)
  - `ui/src/lib/components/VideoSubs.svelte:42-73` (`shown` and `blocks` run on every `playheadMs` update)
  - `ui/src/lib/speakers.ts:195-262` (`shownAt` calls `placedLines(edits)` on every call)
  - `ui/src/lib/components/Timeline.svelte:832` (`style:left={percent(playheadMs)}` on `.playhead-grab`)
  - `ui/src/lib/screens/Editor.svelte:243-250, 1491, 1764` (`playheadMs` reactive dependents)
- **Cost now:**
  - The `<video>` decode path itself (`Editor.svelte:1618-1625`) uses WebView2's Chromium Media Foundation hardware decoder (NVDEC / D3D11VA for H.264 and AV1 on supported GPUs, with software `libdav1d` fallback for AV1 if hardware decode is absent).
  - However, while playing, `Player::follow` runs on every `requestAnimationFrame` (up to 240 Hz on gaming monitors, 4x the 60 fps video rate) and writes `playheadMs = ms` every tick (`Editor.svelte:1491`):
    1. In `VideoSubs.svelte:42-73`, every single `playheadMs` tick calls `shownAt(edits, playheadMs)`, which calls `placedLines(edits)` (`speakers.ts:242`) to filter, sort, and assign slots for all subtitle lines in the clip from scratch. Then `blocks` sets `canvas.getContext("2d").font`, calls `context.measureText()` for every word in every visible line, and runs `pieces()` line wrapping 60 to 240 times per second, even though displayed words change only 2 to 5 times per second.
    2. In `Timeline.svelte:832`, `.playhead-grab` updates `style:left={percent(playheadMs)}` every frame, triggering CSS layout recalculation on `.tl-over` at 60 to 240 Hz instead of a GPU compositor-only `transform`.
    3. `Editor.svelte:243-250, 1764` recomputes `partIndexAt`, `splitNear`, `textIndexAt`, `canToggleRemove`, and formats `clock(playheadMs)` (which only displays 0.1 s precision) every rAF tick.
    4. `Player` loops infinitely (`player.ts:156, 168`) and never pauses when `document.hidden` becomes `true`. Leaving a clip playing and minimizing or covering the window keeps hardware video decode (NVDEC), Web Audio mixing, and rAF running continuously during play.
  - [INFERENCE] On a 144 to 240 Hz monitor playing a clip with subtitles, the JS + `measureText` + layout work costs 3 to 8% of a CPU core and extra GPU compositing passes; leaving playback running behind a game steals NVDEC and CPU continuously.
- **Fix:**
  - In `ui/src/lib/player.ts`, add a `visibilitychange` listener while playing that calls `this.pause()` when `document.hidden` becomes `true`.
  - In `ui/src/lib/components/VideoSubs.svelte`, hoist `const placed = $derived(placedLines(edits))` so it runs only when `edits` changes (not on `playheadMs`), cache `pieces()` per `(line, emPx, font, exportW, shared)`, and derive `blocks` only when the active line indices or active word index changes.
  - In `ui/src/lib/components/Timeline.svelte:832`, position `.playhead-grab` using `transform: translateX(...)` (derived from `ResizeObserver` width) with `contain: layout style` on `.tl-over`.
  - In `ui/src/lib/player.ts` / `Editor.svelte`, throttle `onTime` UI state updates to the video frame rate (using `video.requestVideoFrameCallback` when present, or a 33 ms / 30 Hz floor for the timeline/clock while keeping audio sync checks in `follow`).
- **Measure:**
  - Extend `ui/scripts/player-check.ts` (headless Edge) with a 30-line subtitle fixture and record CDP `Performance.getMetrics` (`ScriptDuration`, `LayoutCount`, `RecalcStyleCount`) over 5 s of playback before and after.
  - Add a unit test in `ui/src/lib/audio.test.ts` (or `player.test.ts`) verifying `Player` pauses on `document.hidden === true`.
- **Risk:**
  - Pausing on `document.hidden` stops playback when minimized or fully occluded by a fullscreen app (visible playback on a second monitor keeps `document.hidden === false`).
  - Cached subtitle line wrapping in `VideoSubs.svelte` must invalidate on `edits`, `pictureW`, `pictureH`, `frame`, and `previewFont` so font preview and resize remain exact (`ui/scripts/timeline-check.ts` and `ui/src/lib/subtitles.test.ts` verify this).
- **Size:** 4 files (`ui/src/lib/player.ts`, `ui/src/lib/components/VideoSubs.svelte`, `ui/src/lib/components/Timeline.svelte`, `ui/src/lib/screens/Editor.svelte`), about 95 lines.

### 7. Dragging trim handles or sliders fires 5 to 17 unthrottled `predict_export` IPC calls per pointer move, each reading `config.toml` from disk

- **Location:**
  - `ui/src/lib/screens/Editor.svelte:478-521` (`longest`, `$effect` calling `backend.predictExport`)
  - `crates/fn8-ui/src/backend.rs:200-211` (`Backend::predict_export` calls `self.read_config()?` and `self.status()?`)
  - `crates/fn8-ui/src/real.rs:645-647` (`RealBackend::read_config` reads and parses `config.toml` from disk)
- **Cost now:**
  - Every `pointermove` pixel while dragging a trim handle, split, crop frame, text box, or track volume slider calls `commit()` (`Editor.svelte:545`), mutating `edits` and `exportEdits`.
  - The `$effect` at `Editor.svelte:493-521` has no debounce or throttle. On every single pointer move (60 to 1,000 Hz mouse rate), it fires **4 parallel `predictExport` IPC calls** (one per target), plus **1 `predictExport` call for `keyframe_copy`**, plus up to **5 to 12 sequential binary-search `predictExport` calls** inside `longest()` (`Editor.svelte:478-488`) when the clip is over limit or drops to 30 fps.
  - Each IPC call serializes the full `ClipEdits` JSON (including all subtitles and word timestamps), sends it to Rust, and executes `Backend::predict_export` (`backend.rs:204-205`), which **reads and parses `config.toml` from disk** and locks `RecorderLink` (blocking up to `CONNECT_TIMEOUT = 150 ms` if the recorder is not running!).
  - [INFERENCE] One second of dragging a trim handle generates 300 to 1,000 disk reads and TOML parses of `config.toml` and hundreds of IPC round-trips, causing visible timeline scrubbing stutter and needless CPU/disk work.
- **Fix:**
  - Debounce the prediction `$effect` in `ui/src/lib/screens/Editor.svelte:493-521` (for example 50 ms during drags, or immediate on button clicks and 80 ms on handle/slider drags), and defer the binary-search `longest()` tooltip calls until edits settle for 200 ms.
  - Cache the parsed `Config` in `RealBackend` (`crates/fn8-ui/src/real.rs`, invalidated on `write_config` and by file `mtime` check) so `predict_export` and other read-only commands do not re-read and re-parse `config.toml` on every call.
- **Measure:**
  - Add a test in `ui/src/lib/mock.test.ts` (or `ui/scripts/timeline-check.ts`) simulating 30 rapid `setHandles` updates in 500 ms and asserting `predictExport` IPC count drops from > 150 calls to <= 15 calls.
  - Unit test in `crates/fn8-ui/src/real.rs` asserting repeated `read_config()` calls hit cache when `config.toml` mtime is unchanged and reload immediately after external edit or `write_config()`.
- **Risk:**
  - Caching `config.toml` with a `mtime` + size check preserves external hand-edits while avoiding TOML re-parses; if two writes happen within the same filesystem timestamp tick, `write_config` updates the cache directly so app writes never go stale.
  - A 50 ms debounce on predicted size updates is imperceptible while dragging and does not change the export request (which reads live `exportEdits`).
- **Size:** 2 files (`ui/src/lib/screens/Editor.svelte`, `crates/fn8-ui/src/real.rs`), about 55 lines.

### 8. Queued subtitles jobs waiting for a game keep 1.05 GB of ONNX models and worker threads loaded in RAM

- **Location:**
  - `crates/fn8-ui/src/export_queue.rs:727-786, 922-941` (`Shared::next_job`, `Shared::work`)
  - `crates/fn8-ui/src/real.rs:113-118, 916-927, 973-987, 1007-1010` (`engine`, `voice_engine`, `release_subtitle_model`)
- **Cost now:**
  - `Engine` (Parakeet + Silero VAD) uses about **0.9 GB of RAM** (`real.rs:113`, `crates/fn8-subtitles/src/asr.rs:77`) and spawns 4 ONNX threads (`asr.rs:21`). `VoiceEngine` (pyannote + CAM++) uses about **150 MB of RAM** (`crates/fn8-subtitles/src/diarize.rs:41`) and spawns 8 ONNX threads (`diarize.rs:57, 67`).
  - `Shared::work` (`export_queue.rs:930-936`) calls `self.backend.release_subtitle_model()` only when `!jobs.iter().any(Entry::is_unfinished_subtitles)`.
  - If two subtitles jobs (or `AutoSubtitles` jobs) are queued and a game starts while Job 1 finishes, Job 2 remains `ExportState::Queued` (waiting for the game to exit). Because Job 2 satisfies `is_unfinished_subtitles`, `release_subtitle_model()` is **not** called, and `Shared::next_job()` enters its wait loop (`export_queue.rs:779-784`) while holding **~1.05 GB of ONNX model RAM and 12 ONNX worker threads** for the entire gaming session.
- **Fix:**
  - In `crates/fn8-ui/src/export_queue.rs:779` (`Shared::next_job`), right before entering `self.wake.wait_timeout(...)` when no queued job may start because a game is recording (`records == true`), call `self.backend.release_subtitle_model()` (outside `self.state` lock).
- **Measure:**
  - Add a unit test in `crates/fn8-ui/src/export_queue.rs` with 2 queued subtitles jobs where a game starts while Job 1 runs, asserting `Backend::release_subtitle_model()` is called before the worker blocks waiting for the game.
- **Risk:**
  - When the game finishes, Job 2 reloads the model (2 to 3 s for Parakeet, 0.6 to 1.0 s for VoiceEngine per `asr.rs:87` and `diarize.rs:51`). That one-time reload happens after the game closes, so it has zero effect on gameplay.
- **Size:** 1 file (`crates/fn8-ui/src/export_queue.rs`), about 12 lines.

### 9. Clip grid mounts all cards into the DOM with no CSS containment (`content-visibility: auto`)

- **Location:**
  - `ui/src/lib/screens/Library.svelte:844-888` (renders every `ClipCard` for every clip in `groups`)
  - `ui/src/styles/app.css` and `ui/src/styles/components.css` (`.clip-card` has no `content-visibility`)
- **Cost now:**
  - The default 10 GB Highlights cap holds about 500 clips (`crates/fn8-types/src/config.rs:472`). `Library.svelte` mounts every clip card into the DOM at once (about 20 DOM nodes per card, ~10,000 live nodes for 500 clips).
  - Without CSS `content-visibility: auto` or list virtualization, Chromium runs style, layout, and paint calculations for every off-screen card on initial load, window resize, and every `refresh()`.
  - [INFERENCE] At 500 clips, full-grid layout and paint adds 80 to 200 ms to library load/filter latency and 30 to 60 MB of renderer layout memory.
- **Fix:**
  - Add `content-visibility: auto; contain-intrinsic-size: auto 240px auto 210px;` to `.clip-card` in `ui/src/styles/app.css` (keeping `components.css` compliant with `design/v2/check.py`), and set `content-visibility: visible;` on `.clip-card:has(.card-menu)` and `.clip-card:focus-within` so open card menus and focus outlines are never clipped. This is a CSS-only change and does not conflict with the thumbnail work in `Library.svelte`.
- **Measure:**
  - Add a Playwright check (`ui/scripts/library-scale-check.ts`) with 500 mock clips measuring initial render time, scroll frame time, and CDP `LayoutDuration` / `JSHeapUsedSize` before and after, and run `ui/scripts/design-check.ts` to verify card focus rings and open menus.
- **Risk:**
  - `content-visibility: auto` can cause minor scrollbar thumb size shifts if `contain-intrinsic-size` differs from the rendered card height. Using `auto <height>` remembers measured heights after scroll. Open `.card-menu` dropdowns overflow the card box and would be clipped unless exempted with `.clip-card:has(.card-menu) { content-visibility: visible; }`.
- **Size:** 1 file (`ui/src/styles/app.css`), about 10 lines.

---

## 2. Already lean (do not change)

1. **Two-process split with exit-on-close (`crates/fn8-ui/src/lib.rs:384-397`, `crates/fn8-ui/src/close_rule.rs`):** With an empty export queue, closing the window exits `fn8-ui.exe` and every `msedgewebview2.exe` child process, leaving zero UI overhead during play.
2. **Zero idle CSS repaints (`ui/src/styles/tokens.css:117-124`, `ui/src/styles/components.css:1022, 2942`):** There are zero `@keyframes`, zero `animation` rules, zero `backdrop-filter`, and zero `will-change` declarations. Only two `100ms` width transitions exist on progress bars, so an idle window triggers no continuous repaint loop.
3. **Event-driven recorder IPC and no file watchers (`crates/fn8-ui/src/real.rs:1213-1283`):** `fn8-ui-recorder` blocks on `receiver.recv()` over the named pipe and wakes only on recorder events. `fn8-ui` runs no filesystem watcher on the clip folder.
4. **Hardware video decode and lazy `AudioContext` (`ui/src/lib/screens/Editor.svelte:1618-1625`, `ui/src/lib/player.ts:51-54`):** The `<video>` element uses WebView2 hardware decoding, and `AudioContext` starts only on the first Play click, so opening the editor creates no idle audio output stream.
5. **Priority controls on subtitles, Smooth, and thumbnails (`crates/fn8-subtitles/src/threads.rs:45-103`, `crates/fn8-export/src/smooth.rs:47, 496`, `crates/fn8-ui/src/thumbs.rs:392-405`):** ONNX speech and voice threads run at `THREAD_PRIORITY_BELOW_NORMAL` (CPU only, 4 threads), RIFE spawns with `BELOW_NORMAL_PRIORITY_CLASS`, and thumbnail decoding runs on 1 CPU thread in `THREAD_MODE_BACKGROUND_BEGIN`.
6. **Throttled progress events (`crates/fn8-ui/src/export_queue.rs:944-1005`):** Export and subtitle progress emit at most 1 `UiEvent::Exports` per whole percent (at most 101 events per job), preventing IPC flooding during active jobs.
7. **System monospace fonts (`ui/src/styles/tokens.css:14-18, 70`):** Using Windows built-in `Cascadia Mono` and `Consolas` eliminates web-font loading, decoding, and layout shift at startup.

---

## 3. Rejected findings

1. **Pass `--disable-gpu` to WebView2 (`crates/fn8-ui/tauri.conf.json`):** Removes the WebView2 GPU process, but disables hardware `<video>` decoding in the editor and forces CPU video decode (CPUI spike measured 54% of one core at 900p60 in `docs/research/cpui-spike.md:15, 37`).
2. **Replace Tauri with `cpui` (`docs/research/cpui-spike.md:5`):** Already prototyped and rejected by the owner on 2026-12-05 because CPU drawing scaled poorly at 2560x1440 and required rewriting all 4 screens.
3. **3 s `STATUS_POLL_MS` interval (`ui/src/lib/app.svelte.ts:11, 322-324`):** While `fn8.exe` runs, `app.status` is non-null so the timer returns immediately without IPC; CPU impact is negligible compared to the findings above.
4. **Unbounded `LevelCache` in `RealBackend` (`crates/fn8-ui/src/real.rs:49, 108, 810-822`):** Each waveform entry holds at most 4,096 `(f32, f32)` pairs (32 KB max, usually 3 to 6 KB), so 100 entries use under 1 MB.
5. **Thumbnail cache worker (`crates/fn8-ui/src/thumbs.rs`, `ui/src/lib/components/Thumb.svelte`):** Out of scope (another agent edits it now) and already constrained to 1 CPU thread in Windows background mode.
6. **Set Tauri `backgroundThrottling` in `tauri.conf.json`:** Tauri maps `backgroundThrottling` to WebKit `inactiveSchedulingPolicy` on macOS/iOS only; it is a no-op on Windows WebView2, which needs `TrySuspend` and `SetMemoryUsageTargetLevel` instead.
7. **Vite build minification (`ui/vite.config.ts:16-20`):** Release builds already target `es2022`, enable minification, and disable source maps; frontend bundle parsing is minor compared to WebView2 startup and synchronous `Library::scan()`.
8. **Synchronous `set_frame_theme` command (`crates/fn8-ui/src/commands.rs:686-689`):** Runs only on theme changes, must execute on the UI thread for `DwmSetWindowAttribute`, and takes under 1 ms.

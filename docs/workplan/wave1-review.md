# Wave 1 review notes

The integrator writes one entry for each merged work package. Wave 2 briefs use these notes.

## WP-S1: tray, sounds, clipboard, autostart

- Merged in `a80db4a`. Model reported: `gemini-4-neon-high`.
- Checks on `master`: clippy clean, 16 tests passed. The test key `HKCU\Software\fn8-test` is removed after the run.
- `Sounds` stops the current sound before it frees a scaled buffer (safe `SND_MEMORY | SND_ASYNC` use).
- The crate exports general HKCU helpers (`write_hkcu_string`, `delete_hkcu_key`). Wave 2 code uses only `set_start_with_windows`.

## WP-I1: save hotkey and game detection

- Merged in `287142d`. Model reported: `gemini-4-neon-high`.
- Checks on `master`: clippy clean, 18 tests passed, 2 live tests passed (`live_game_watcher_starts` 1.3 ms, `live_hotkey_listener_starts` 110 ms with no spurious events).
- Raw Input uses `RIDEV_INPUTSINK` only, on a message-only window.
- For wave 2 (WP-REC): `GameWatcher` tracks every process that was in the foreground, not only games, and checks all of them every 250 ms (`PID_CHECK_INTERVAL`) until they exit. The cost is small, but the recorder wakes 4 times a second during play. WP-REC must use an unbounded channel or drain it, because the watcher drops events when a bounded channel is full (`try_send`). Wave 3 review: limit tracking to the processes that armed the buffer.

## WP-R1: packet ring buffer

- Merged in `df5f738`. Model reported: `gemini-4-neon-high`.
- Checks on `master`: clippy clean, 15 tests passed (64-case property tests, 2 s concurrency test with a watchdog).
- Measured by the agent: median `push` 100 ns (the QPC resolution), p99 500 ns, 100,000 pushes into a 30 s ring.
- Eviction keeps the span from the second keyframe to the newest video packet at or below the clip length, and keeps at least 2 keyframes. This matches the brief.
- For wave 2 (WP-REC): audio that arrives before the first video keyframe is kept without a limit, because eviction runs only on video pushes. If the video pipeline fails while audio runs, the ring grows by about 16 KB/s. WP-REC must stop audio capture when video stops, or the ring must cap audio when there is no video. Wave 3 review.

## WP-L1: clip library index

- Merged in `1c74003`. Model reported: `gemini-4-neon-high`.
- Checks on `master`: clippy clean, 8 tests passed (2 unit, 6 integration). The agent measured 2,811 writes from 2 instances in 1.1 s with 0 lock errors.
- `#![forbid(unsafe_code)]`. The MP4 box reader returned an error, not a panic, for every truncation of its fixtures.
- `enforce_cap` selects only rows with `favorite = 0`, oldest first, and stops when the total is at or below the cap.
- The agent moved the API list from the `lib.rs` header into item docs. `TrashRecycler` was not run against the real Recycle Bin (desktop rule).

## Failures and restarts

- WP-A1 on agy `gemini-4-carbon-high` stopped with "Individual quota reached ... Resets in 4h40m25s" (Google AI plan). Its unfinished work (about 1,600 lines) is committed as `6d6ab61` on `t3/wp-a1-audio-capture`. The restart runs on omp Opus 5.5 high and starts by merging that branch.
- WP-U1 on agy `gemini-4-neon-high` stopped on the same quota (it covers Neon too, so it is one quota for the agy plan, not one per model). Its unfinished work (35 files, no `ui/src` yet) is committed as `242dcbd` on `t3/wp-u1-ui-app-skeleton`. The restart runs on omp Opus 5.5 medium and starts by merging that branch.
- WP-P1 on agy `gemini-4-hydrogen-high` stopped on the same quota. Its unfinished work (about 300 lines: `codec.rs`, `win.rs`) is committed as `5cfb3ee` on `t3/wp-p1-ipc-transport`. The restart runs on omp Opus 5.5 medium and starts by merging that branch.
- WP-T1 on agy `gemini-4-hydrogen-high` stopped on the same quota. Its unfinished work (`perf-ab.ps1` 811 lines, `owner-tests.md`, 891 KB of fixtures) is committed as `2fd9d56` on `t3/owner-test-kit`. The restart runs on omp Opus 5.5 low, merges that branch first and shrinks the fixtures.
- WP-M1 on agy `gemini-4-carbon-high` stopped on the same quota. Its unfinished work (about 2,100 lines: `mux.rs`, `aac.rs`, `error.rs`, `tests/acceptance.rs`) is committed as `7ea799e` on `t3/wp-m1-mp4-mux-aac-encoder`. The restart runs on omp Opus 5.5 high and merges that branch first.

## agy quota lesson for wave 2

- One agy Gemini quota covered 4 finished packages (WP-S1, WP-I1, WP-R1, WP-L1, all Neon) and partial work on 5 more. Then all agy agents stopped within a few minutes. The reset is about 2026-12-04 10:15 CET.
- Wave 2: give agy at most 2 or 3 packages at a time, prefer Neon and Hydrogen over Carbon, and keep the critical path (WP-REC, WP-X1) on omp.

## WP-T1: owner test kit

- Merged after the restart on omp Opus 5.5 low (branch `t3/owner-test-kit-1`, head `f264c59`). It includes the Gemini WIP commit `2fd9d56`.
- Checks on `master`: `perf-ab.ps1 -SelfTest` 8 of 8 cases pass, each fail set gives only its own reason. `-WhatIf` started nothing and wrote nothing.
- The restart fixed megabytes to 1,000,000 bytes and shrank the fixtures from 891 KB to 36 KB.
- The integrator checked the pinned `PresentMon-2.6.0-x64.exe`: the SHA-256 matches, and its `--help` lists every flag that the script uses. `--terminate_existing_session` appears only in cleanup paths, which is correct (that flag stops the session and exits). PresentMon starts with `-NoNewWindow`, so no console window takes focus from the game.
- Not verified: the v2.6 CSV column names (`FrameTime` first, with fallbacks). Owner test 1 shows them.

## WP-P1: IPC transport

- Merged after the restart on omp Opus 5.5 medium (branch `t3/wp-p1-ipc-transport-1`, head `1f3ef3a`). It includes the Gemini WIP commit `5cfb3ee`.
- Checks on `master`: clippy clean, 12 tests passed. The agent ran the suite 28 times with 0 failures.
- Raw Win32 only builds the current-user DACL (`D:P(A;;GA;;;<user SID>)`). 10 `unsafe` blocks, 10 `SAFETY` comments. Everything else uses `interprocess`.
- Additions beside the contract: `Server::bind_to`, `Client::connect_to` (unique names for tests), a one-line handshake (`ok` or `busy`).
- For wave 2 (WP-REC): `EventSender::send` blocks while the pipe buffer is full. Send events from the IPC thread or a thread that may wait, never from the video or audio thread.
- Not verified: that a second Windows user cannot open the pipe. The test checks the descriptor that the server passes, not the live pipe.

## WP-A1: audio capture

- Merged after the restart on omp Opus 5.5 high (branch `t3/wp-a1-audio-capture-1`, head `5f67b7c`). It includes the Gemini WIP commit `6d6ab61`.
- Checks on `master`: clippy clean, fmt clean, 14 tests passed, 4 live tests passed. Agent measurements: system loopback 143,969 of 144,000 frames (0.022%), process loopback 96,025 of 96,000 (0.026%), largest hole 0.71 ms.
- 15 `unsafe` blocks, 15 `SAFETY` comments.
- Integrator fix: the tone test (`live_process_loopback_self_tone_is_on_qpc_clock`) rendered a -120 dBFS tone to the owner's default output. It is inaudible, but it is an output stream that appears in the Volume Mixer. It now runs only with `FN8_ALLOW_AUDIO_RENDER=1`. COMMON.md desktop rule 1 now names audio output streams.
- For wave 2 (WP-REC): the capture does not reopen the stream when the output device changes (for example, a headset is plugged in). It then delivers only silence. WP-REC must detect the device change and restart capture, or wave 3 adds it to `fn8-audio`.
- Owner tests: a clip from a real game has only game audio and is in sync. A device switch during recording.

## WP-M1: MP4 mux with size check, AAC encoder

- Merged after the restart on omp Opus 5.5 high (branch `t3/mp4-mux-aac-encoder`, head `20dbba2`). It includes the Gemini WIP commit `7ea799e`.
- Checks on `master`: fmt and clippy clean, 8 tests passed with `--include-ignored` (also `gpu_nvenc_round_trip`, 3 s of 720p60 on NVENC). No `.part` file remains.
- The restart fixed a real bug in the Gemini work: each size attempt replaced `<out>`, so a failed retry left an over-limit file. Now every attempt writes `<out>.part`, and only the last attempt is renamed.
- The agent proved the onset test with a mutation: a one-frame AAC priming error made it fail (0.5215 s against a 3 ms limit). Measured audio onset: 0.500208 s for a tone at 0.5 s.
- `AacEncoder::flush` returns `Result<Vec<Packet>, MediaError>` (the `lib.rs` header says only `flush(&mut self)`). The names match.
- For wave 2 (WP-REC): FFmpeg logs to stderr. The recorder sets the FFmpeg log level (`av_log_set_level`) and sends FFmpeg logs to `tracing`. The first 21 ms of audio in a clip can sound like a short fade-in, because the AAC decoder has no previous packet.
- Owner test: play a saved clip in the Discord preview.

## WP-V1: capture and NVENC encode (M0)

- Merged in this commit's parent merge (branch `t3/wp-v1-capture-nvenc-encode`, head `acf80f4`). Model: omp Opus 5.5 high.
- Checks on `master`: fmt and clippy clean, 14 tests passed, 8 GPU tests passed (`--ignored --test-threads=1`): BT.709 colors and black bars, blit timing, synthetic encode, noise budget, repeated frames, AV1. `live_pipeline_primary_monitor` skips its checks without `FN8_ALLOW_LIVE_CAPTURE=1`.
- Agent measurements: NVENC open 65 to 105 ms. Encode call at 60 fps pacing 0.34 ms mean, 0.45 ms p95. `VideoProcessorBlt` 2560x1440 to 1600x900: 0.15 to 0.35 ms mean on the GPU.
- `unsafe`: every block has a `SAFETY` comment. The 2 `unsafe impl Send` have one too.
- Accepted contract changes inside its own crates: `VideoPipeline::start(device, target, cursor, settings, sink)`, `on_frame` gets a `CapturedFrame` (texture, QPC time, content size), `frames_held` in the stats.
- Budget guard: NVENC VBR stayed at 5.94 Mbps for a 4.94 Mbps target on full-frame noise. The guard repeats the last frame while the 0.75 s token bucket is empty. On noise it held 601 of 1800 frames and kept 99.1% of the budget. PLAN 5.4 now has the guard and a rule: more than 1% held frames in a real game means M2 tunes the encoder. Owner test 1 now asks for `frames_held`.
- Not verified (live): WGC capture, `Recreate`, border off, `MinUpdateInterval`, exclusive fullscreen. Owner test 1 covers the first ones.

## WP-D1: UI/UX design

- Merged in `21998c5`. Model: omp Fable 5.2 high. 94 files (5.1 MB of PNG screenshots) under `design/`, `assets/tray/`, `assets/sounds/`.
- Checks on `master`: `python design/check.py` passes 5 of 5 (contrast 86 pairs per theme, lowest 4.83:1; ICO sizes 16/20/24/32; sounds 180 and 190 ms at -6 dBFS; 0 color literals in `components.css`; 19 mockups, 38 headless renders, 0 problems). The agent showed that each check fails on bad input.
- The integrator compared the trim mockup with `fn8_types::budget`: 34 s at Fit 20 MB gives 4.34 Mbps and 1600x900 at 60 fps, the same as the code.
- Contract changes applied by the integrator in `fn8-types`: `Request::CancelHotkeyTest`, a 10 s end for `TestHotkey`, `Config.ui.theme` (`dark`, `light`, `system`), and the `ClipMeta.title` doc (untitled clips show the game name). WP-U1 started before these changes: WP-U2 adds them to the TypeScript types.
- Design decisions approved by the integrator (spec section 12): a tray click opens the menu and never toggles the buffer; untitled clips show the game name; the size badge compares with the clip's own limit; "Export and copy" copies without a second click; the first run shows when `config.toml` is missing; the first-run encoder check turns the buffer on for a short time.
- Owner tests: listen to the 2 sounds, look at the 4 tray icons on the real taskbar, open `design/screens/index.html`.

## WP-U1: UI app skeleton (Tauri + Svelte)

- Merged in `a51a527` after the restart on omp Opus 5.5 medium (branch `t3/ui-app-skeleton-tauri-svelte`, head `7b818ef`). It includes the Gemini WIP commit `242dcbd`.
- The merge had a `Cargo.lock` conflict. The integrator took the WP-U1 lock (it has the Tauri tree) and let Cargo update it.
- Contract request applied: `tauri-plugin-drag` is removed from the workspace. Its gtk-rs crates need a different `gdk-3` version than `tauri` 2.13, and Cargo rejects that on every platform. Drag-out uses `SHDoDragDrop` with copy only, so a drop never moves a clip.
- The integrator added `Config.ui.theme` (from WP-D1) to the config writer, the TypeScript types, the contract test and the fixtures. The config writer destructures `Config` fully, so a new field stops the build until the writer handles it. That check worked.
- Not tested (needs the visible window): drag-out, the asset protocol player, single instance in a real session, exit on close. Owner test: `cd ui && bun run tauri dev`.
- For wave 2 (WP-U2): Windows shell thumbnails (now `<video preload="metadata">`), live status (now it refreshes on focus), bring the first window to the front when a second `fn8-ui.exe` starts, the theme control in Settings, and `CancelHotkeyTest` in the hotkey test. Release builds need `bun run tauri build`, because `cargo build --release` does not include the frontend files.
- Integrator live check (owner said "live ok", 2026-12-04): `spike --seconds 10` (release) on the primary monitor, 2560x1440 to 1600x900 at 60 fps, 4.94 Mbps target. NVENC open 86 ms. Captured 162 frames (WGC sends frames only on change), encoded 158, repeated 444, dropped 4, held for bitrate 0, ticks missed 8, encode call mean 0.118 ms (max 0.885 ms). ffprobe: h264 High, 1600x900, 60/1, 602 frames, 10.03 s, 1.59 MB, BT.709 tv, keyframe every 60 frames, boxes `ftyp moov free mdat`. Picture: YMAX 238, so the frames hold real screen content (dark theme). The file was deleted after the check.
- For wave 2: the pacer missed 8 of about 610 ticks on an idle desktop. WP-REC checks the timer (a high-resolution waitable timer) before the FPS test in a game. Not checked live: the border (the owner sees it), cursor capture, `Recreate` on a resolution change, exclusive fullscreen.
- Owner answer about the 10 s live capture: "nop didt see" a yellow border. `IsBorderRequired = false` works for the unpackaged spike on this PC (Windows build 26200).

## WP-T3: automatic clip playback check (wave 1b)

- Merged after review (branch `t3/wp-t3-auto-clip-playback-check`, head `f4f5284`). Model reported: `gemini-4-neon-high`.
- Integrator checks on `master`: clippy clean for `fn8-media`. A new `sample_clip` (h264_mf + AAC, 15 s) passed all 15 checks in `check_clip_playback.py`: H.264 High level 4.2, yuv420p, BT.709, CFR 60, `moov` before `mdat`, AAC-LC 48 kHz stereo, headless Edge 158 played 123 frames in 2 s with 0 dropped, audio decoded and the tone found at 2.0 s. The 3 bad files (no faststart, HEVC, over the limit) each failed for their own reason.
- Cosmetic: the tone delta prints 227.9 dB because the silent part has an RMS of 0 and the floor is very small. The pass logic is correct (tone RMS 0.247, at least 20 dB).
- Still manual: the real Discord upload, embed and Ctrl+V.

## WP-T4: live system checks (wave 1b)

- Merged after review (branch `t3/wp-t4-live-system-checks`, head `6d29458`). Model reported: `gemini-4-neon-high`. The agent reported BLOCKED for the cursor test only.
- Integrator checks on `master`: clippy clean for `fn8-ipc`, `fn8-library`, `fn8-capture`. `live_pipe_denies_other_principal` passed: a restricted token (user SID deny-only) gets `ERROR_ACCESS_DENIED`, and the live pipe DACL reads `D:P(A;;FA;;;<user SID>)`. The agent's mutation (DACL with Everyone) made it fail. `live_trash_recycler_round_trip` passed and purged only its own item.
- agy finding: agy runs shell commands on an isolated desktop (`exebox-...`), not `WinSta0\Default`. `GetCursorPos` returns `ERROR_ACCESS_DENIED` there. Tests that need the owner's input state (cursor, `GetLastInputInfo`, foreground window) must run from the integrator's shell or an omp agent.
- The cursor test passed from the integrator's shell (3 of 3, 125 changed pixels near the cursor, 0 in the control region). The integrator's mutation (both captures without the cursor) still passed, because the owner moved the mouse and hover effects changed the region. The integrator fixed the test: each attempt now captures A (cursor on), B (off), C (on); only attempts where the mouse did not move and A equals C count; every such attempt must show the toggle; with fewer than 2 stable attempts out of 8 it prints "skipped".
- Not yet done: the fixed test and its mutation with a still mouse. The integrator runs both before the idle FPS run.

## WP-T2: synthetic game and automatic FPS A/B (wave 1b)

- Merged after review (branch `t3/synthetic-game-fps-ab`, head `5b15719`). Model: omp Opus 5.5 high. Scope clean. Each `unsafe` block in `crates/fn8-bench` has a `SAFETY` comment, except one in `win/guard.rs` and one in `win/window.rs` (wave 3 review).
- Integrator checks on `master`: clippy clean for `fn8-bench` and `fn8-encode`, 15 tests passed (also the display-restore guard on the panic path), release binaries built, `fn8-bench --smoke-hidden` exit 0 with 60 presents, tearing supported, no focus change. `auto-fps-ab.ps1 -SelfTest` 7 of 7, `-WhatIf` started nothing.
- Agent measurement: offscreen heavy load varies by 2.5 to 3.0% (CV) between 10 s runs on a busy PC. That spread is as large as the 3% limit. Integrator change: the script now computes the cost of each paired round and its 95% interval (Student t). A pooled cost inside 3.0% with an interval that reaches above 3.0% gives `INCONCLUSIVE_FPS_COST`, not a pass. Default 5 rounds of 45 s (minimum 3). New fixture `fail-inconclusive`. A full run now takes about 20 minutes.
- NVIDIA Instant Replay is on (`ShareSettings.json` `settings.video.irEnabled = true`, `nvsphelper64.exe` runs). A run with it on is "not valid for Gate 1". The owner turns it off before the run.
- Contract request (count frame pool recreations in `PipelineStats` instead of a tracing message): accepted for WP-REC in wave 2. The spike counter works until then.
- Not yet proven (needs the owner's yes for a visible window): `borderless` and `exclusive` modes, the stop within 100 ms on input, the display restore after `exclusive --resolution 1920x1080`.

## WP-C1: first clip test build (wave 2)

- Merged after review (branch `t3/first-clip-test-build`, head `b615493`). Model: omp Opus 5.5 high. Scope clean.
- Integrator checks on `master`: fmt and clippy clean, 17 tests passed for `fn8` and `fn8-encode`. `scripts/make-test-build.ps1` built `scratch\fn8-test\fn8.exe` (3.0 MiB, 7 FFmpeg DLLs). A synthetic 10 s run from that folder saved a clip in 66 ms (RAM 34 MB) that passed `check_clip_playback.py` with an AAC track.
- Agent measurements: save time 91 ms (18.9 MB clip, 20 MB / 30 s) and 129 ms (46.7 MB, 50 MB / 30 s); working set 98.9 MB at 50 MB / 30 s after a one-time trim; a 30 s clip is about 29.25 s because it starts on a keyframe.
- The audio setup is one function, `recorder::start_audio_capture`, ready for the WP-A2 `AudioPlan`. The microphone is on by default (owner choice); `--mic off` turns it off.
- Not tested by agents: the microphone, a real F8 press, the clipboard, the save sound, a device change. The owner's first run tests them.

## WP-A2: game + Discord voice + mic audio (wave 2)

- Merged after review (branch `t3/wp-a2-game-discord-mic-audio`, head `7f4b6c3`). Model reported: `gemini-4-neon-high`. Scope clean. Agent: 26 tests and 7 live tests pass; 2 Discord roots found on this PC (Discord.exe, DiscordPTB.exe); live frame counts within 0.03%.
- Integrator integration in `crates/fn8`: `recorder::start_audio_capture` now builds an `AudioPlan` (game or system, `discord_voice`, `microphone`); new flag `--discord on|off`; the `Buffer on` line names the attached Discord clients. `docs/clip-test.md` updated.
- Integrator checks: clippy clean for `fn8` and `fn8-audio`, 15 + 26 tests pass. Live 14 s run with `--game Overwatch.exe --mic off`: both Discord clients attached at start, label `game audio + Discord voice (Discord.exe, DiscordPTB.exe) + microphone off`, a 10 s clip of 13.45 MB saved in 68 ms and passed `check_clip_playback.py` with AAC; RAM 52 MB. The clip was deleted.
- The owner's first `fn8.exe` (WP-C1 build) was running from `scratch\fn8-test` during this work, so the new build went to `scratch\fn8-test-next` instead of overwriting it. `make-test-build.ps1` fails on a running exe: wave 3 adds a check.
- Not verified: the microphone in the mix, a real call with friends, a Discord restart during recording, a device change.

## WP-A3: clip loudness on save (wave 2)

- Merged after review (branch `t3/even-out-clip-loudness`, head `ef9a928`). Model reported: `gemini-4-carbon-high`. Scope clean. BS.1770-4 within 0.04 LU of FFmpeg `ebur128` on 3 signals; A/V onset after normalization 0.167 ms off (limit 3 ms).
- Integrator fixes: (1) the agent passed `audio.normalize` to the save through a global `AtomicBool` set in `settings::resolve`, because `app.rs` was not its file. Replaced by `SaveTarget.normalize`; `save_clip_with_normalize` removed. (2) Save time: the re-encode used the `twoloop` AAC coder (about 500 ms for 30 s). The re-encode now uses `AacEncoder::new_fast` (`aac_coder=fast`); the live encoder keeps `twoloop`. Release, 30 s clip, +30 dB: 20 MB 700 -> 363 ms, 50 MB 814 -> 532 ms (`save::tests::gpu_save_time_...`, limit 1 s, enforced).
- Open: `tests/gpu.rs` saves with a live CPU noise source and other agent builds running took 1113 to 1183 ms (no limit in that test; it did not change with the fast coder, so the cost is elsewhere under CPU contention). The owner's `Saved` lines in a real game give the real number.
- WP-S2 (tray) on agy `gemini-4-neon-high` stopped on the agy quota again ("Resets in 1h6m35s"), with WP-A3 on Carbon running at the same time. Its unfinished work (tray.rs 1,024 lines, app.rs +861) is committed as `5ed096f` on `t3/tray-icon-clip-test`. The restart runs on omp Opus 5.5 high and merges that branch into a master that already has WP-A3.

## WP-S2: tray icon in the clip test build (wave 2)

- Merged after review (branch `t3/tray-icon-clip-test-1`, head `23622c4`). The owner asked to hand the work to a fast agent: omp Opus 5.5 with thinking `low` finished it, on top of the Gemini WIP `5ed096f`. A cancelled Opus `high` retry had only started the merge; the integrator aborted that merge in its worktree.
- Integrator checks on `master`: fmt and clippy clean, 26 tests passed (state machine, tooltips with the surrogate-pair cut, menu commands with a fake recorder, `config.toml` creation that never overwrites). A release synthetic run with `--no-tray` saved a clip in 368 ms that passed all 14 playback checks.
- Code check: the main loop waits in `MsgWaitForMultipleObjects` with a deadline (no busy loop); the only sleep is the 20 ms poll while a save drains at shutdown. "Settings" creates `config.toml` with `create_new` only. `unsafe` blocks all have `SAFETY` comments.
- Not verified: idle CPU of the main loop alone (acceptance 3), and everything visible (icon, states, menu, flash, Quit). The owner checks the visible parts; the integrator samples the CPU of the owner's running fn8.

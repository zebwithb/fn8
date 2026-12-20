# fn8 work plan for parallel agents

Status, 2026-12-04: wave 1 is merged (11 of 11 packages). 5 packages finished on agy Gemini or omp in their first run. 5 agy packages stopped on the agy quota and finished on omp Opus. Gate 1 automated checks passed (fmt, clippy, 141 tests, 15 GPU and live tests, UI check, test, build and screenshots, design checks). Gate 1 waits for owner test 1 (FPS A/B with the spike). Review notes: [workplan/wave1-review.md](workplan/wave1-review.md).

This plan splits [PLAN.md](PLAN.md) into work packages (WPs) that agents build at the same time, each in its own git worktree. The main thread is the integrator: it writes the briefs, merges the branches, runs the gates and commits. Agents never push.

## 1. Lanes

The owner asked for Fable 5.2 for UI/UX design, for Gemini models on all agy agents, and for agy and omp agents to use as many tokens as possible. Two subscriptions run in parallel:

| Lane | T3 provider | Model | Quota | Work |
|---|---|---|---|---|
| omp-fable | `acpRegistry_ohmp` | `anthropic/claude-fable-5-2` | Anthropic plan | UI/UX design (WP-D1), design review (WP-D2) |
| omp-opus | `acpRegistry_ohmp` | `anthropic/claude-opus-5-5` | Anthropic plan | Critical path (WP-V1), integration (wave 2) |
| agy-carbon | `antigravity` | `gemini-4-carbon` | Google AI plan | Hard modules with long test loops (WP-M1, WP-A1) |
| agy-neon | `antigravity` | `gemini-4-neon` | Google AI plan | Normal modules (WP-R1, WP-I1, WP-S1, WP-L1, WP-U1) |
| agy-hydrogen | `antigravity` | `gemini-4-hydrogen` | Google AI plan | Small jobs (WP-P1, WP-T1) |

Google describes the 3 models like this ([Choosing a model](https://aistudio.google.com/docs/choosing-a-model)): Hydrogen is fast and fits routine code edits and parallel worker agents. Neon fits multi-file software engineering. Carbon fits long background runs and deep checks against tests, and is the escalation when Neon gets stuck.

Rules:

1. agy agents use Gemini models only. The owner said: "for agy subagents/harness make sure to use gemini models". Claude models through agy also hit "Third-party quota reached" in the wave 0 smoke test.
2. The thinking level is `high` for every agy package (the Gemini default for coding). omp levels are in `docs/workplan/launch.json`.
3. If an agy agent gets stuck or fails twice, start the same brief one lane higher: Hydrogen to Neon, Neon to Carbon, Carbon to omp-opus (`escalation` in `launch.json`).
4. If the Google AI plan quota runs out, the waiting packages move to the omp-opus lane.

## 2. Machines

| Machine | State | Use |
|---|---|---|
| Desktop (this PC): Windows 11, RTX 4070, 16 threads, 32 GB, 120 GB free on C: | T3 linked, all providers | All work. GPU tests. The only machine with agy (Gemini). |
| build server: Ubuntu 24.04, 32 cores, 125 GB, 2 x RTX 3090 | SSH works, not linked to T3, no Rust | Optional: the platform-neutral crates (WP-R1, WP-L1, WP-P1) and long test runs. Needs a T3 link, a Rust install and a git remote first. |
| VPS: 4 cores, 7 GB | T3 linked, disk 99% full | No builds. |
| Laptop | Offline | None now. |

Desktop limits: at most 8 agents at once. Each worktree builds its own `target` folder (several GB each). Cargo uses 6 jobs per build (`.cargo/config.toml`).

## 3. Git and worktrees

1. `master` is the integration branch. Only the main thread commits to it.
2. Each WP runs as a T3 delegate with `isolation: "worktree"`. T3 makes a new checkout and branch from the `master` commit at launch time. Commit wave 0 before the launch, because uncommitted files do not reach the worktrees.
3. Each new checkout needs `scripts/dev-setup.ps1` once. The T3 project runs it when it makes a worktree. The brief also tells the agent to run it if `.dev` is missing.
4. The agent commits on its own branch. Its last line gives the branch and the head commit.
5. File ownership: one WP owns each path (the "Your files" list in each brief). `crates/fn8-types`, the root `Cargo.toml`, `.cargo/`, `rust-toolchain.toml`, `scripts/dev-setup.ps1` and `docs/` belong to the integrator.
6. Merge order after a wave: the leaf crates first (WP-R1, WP-P1, WP-L1, WP-M1, WP-A1, WP-I1, WP-S1), then WP-V1, WP-U1, WP-D1, WP-T1. Use `git merge --no-ff`. If `Cargo.lock` conflicts, keep the `master` version, run `cargo check --workspace`, and commit the regenerated file.
7. A contract change request goes to the integrator. The integrator changes `fn8-types` on `master` and sends the change to the running agents that it affects.
8. CAUTION: before `git worktree remove`, run `scripts/dev-setup.ps1` in the main checkout. An old `.dev` junction makes Git delete the shared tools (see `docs/dev-setup.md`).

## 4. Waves

```mermaid
flowchart TB
  W0["Wave 0 (done)<br/>contracts in fn8-types, crate scaffold,<br/>dev setup, briefs"]
  subgraph W1["Wave 1: 11 work packages in parallel"]
    V1["WP-V1 capture + NVENC<br/>omp Opus high"]
    D1["WP-D1 UI/UX design<br/>omp Fable high"]
    M1["WP-M1 mux + size check + AAC<br/>agy Gemini Carbon"]
    A1["WP-A1 audio capture<br/>agy Gemini Carbon"]
    R1["WP-R1 ring buffer<br/>agy Gemini Neon"]
    I1["WP-I1 hotkey + game detection<br/>agy Gemini Neon"]
    S1["WP-S1 tray, sound, clipboard<br/>agy Gemini Neon"]
    L1["WP-L1 clip library<br/>agy Gemini Neon"]
    U1["WP-U1 UI skeleton<br/>agy Gemini Neon"]
    P1["WP-P1 IPC<br/>agy Gemini Hydrogen"]
    T1["WP-T1 owner test kit<br/>agy Gemini Hydrogen"]
  end
  G1{"Gate 1<br/>merge, checks,<br/>owner M0 FPS test"}
  subgraph W2["Wave 2: integration"]
    REC["WP-REC recorder fn8.exe"]
    U2["WP-U2 UI from design"]
    X1["WP-X1 trim + export"]
    Q1["WP-Q1 end-to-end tests"]
    D2["WP-D2 design review (Fable)"]
  end
  G2{"Gate 2<br/>owner tests 2 to 4"}
  W3["Wave 3: reviews and fixes"]
  W4["Wave 4: reach (M4)<br/>HDR, DDA, AV1, AMD/Intel,<br/>admin mode, controller, window capture"]
  W0 --> W1 --> G1 --> W2 --> G2 --> W3 --> W4
```

### Wave 1

| WP | Title | Lane, level | Your files | Key check |
|---|---|---|---|---|
| [WP-V1](workplan/WP-V1.md) | Capture and NVENC encode (M0) | omp Opus, high | `crates/fn8-capture`, `crates/fn8-encode` | 30 s noise encode stays inside the bitrate budget |
| [WP-D1](workplan/WP-D1.md) | UI/UX design | omp Fable, high | `design/`, `assets/tray/`, `assets/sounds/` | Contrast, icon sizes and sound limits checked by scripts |
| [WP-M1](workplan/WP-M1.md) | MP4 mux, size check, AAC | agy Gemini Carbon, high | `crates/fn8-media` | File at or below the limit whenever `over_limit` is false |
| [WP-A1](workplan/WP-A1.md) | Audio capture | agy Gemini Carbon, high | `crates/fn8-audio` | 3 s loopback within 1% of 48 kHz, silence filled |
| [WP-R1](workplan/WP-R1.md) | Ring buffer | agy Gemini Neon, high | `crates/fn8-ring` | Property tests: keyframe at front, 2 keyframes kept |
| [WP-I1](workplan/WP-I1.md) | Hotkey and game detection | agy Gemini Neon, high | `crates/fn8-input` | Arm rules, raw key parser |
| [WP-S1](workplan/WP-S1.md) | Tray, sounds, clipboard, autostart | agy Gemini Neon, high | `crates/fn8-shell` | `DROPFILES` bytes, volume scaling |
| [WP-L1](workplan/WP-L1.md) | Clip library index | agy Gemini Neon, high | `crates/fn8-library` | Cap never removes favorites, 2 writers without lock errors |
| [WP-U1](workplan/WP-U1.md) | UI skeleton | agy Gemini Neon, high | `crates/fn8-ui`, `ui/` | Mock-mode screens without console errors |
| [WP-P1](workplan/WP-P1.md) | IPC transport | agy Gemini Hydrogen, high | `crates/fn8-ipc` | Split client without deadlock |
| [WP-T1](workplan/WP-T1.md) | Owner test kit | agy Gemini Hydrogen, high | `scripts/perf-ab.ps1`, `docs/owner-tests.md` | `-SelfTest` fails on each exceeded limit |

Launch order: the 8 packages with priority 1 in `launch.json` start at once. WP-U1, WP-P1 and WP-T1 start when a slot is free.

Gate 1:

1. All wave 1 branches are merged.
2. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.
3. `cargo test --workspace -- --ignored` passes on the desktop (GPU and live tests).
4. For the app (`crates/fn8-app`, `fn8-ui.exe`): `cargo clippy -p fn8-app --all-targets -- -D warnings`, `cargo test -p fn8-app`, `python design/v2/check.py`, and the hidden release check `fn8-ui.exe --smoke` on a scratch profile. The WP-D1 check scripts pass.
5. The FPS cost in live capture meets PLAN section 7. Wave 1b measures it automatically with a synthetic game (WP-T2). The comparison with ShadowPlay needs Instant Replay on for one session, so it stays an owner step or uses the published 2 to 3%. If the cost fails, the fallback order in PLAN.md section 6 applies before wave 2.

### Wave 1b: automatic owner tests

The owner asked: "can you autonomously test most of these?" These packages turn owner tests into automatic tests.

| WP | Title | Lane, level | Your files | Key check |
|---|---|---|---|---|
| [WP-T2](workplan/WP-T2.md) | Synthetic game and automatic FPS A/B | omp Opus, high | `crates/fn8-bench`, `scripts/auto-fps-ab.ps1`, spike stats | Runs only when the owner is idle, stops on input, enforces the PLAN 7 limits |
| [WP-T3](workplan/WP-T3.md) | Clip playback check (Discord preview proxy) | agy Gemini Neon, high | `scripts/check_clip_playback.py`, `fn8-media` example | Headless Edge plays the clip, audio decodes, bad files fail |
| [WP-T4](workplan/WP-T4.md) | Live system checks | agy Gemini Neon, high | 3 `live_` test files | Other principal cannot open the pipe, Recycle Bin round trip, cursor in capture |

Still manual after wave 1b: Ctrl+V into Discord, F8 in a real (and an elevated) game, the sounds and the look, a headset switch during recording.

### Wave 2

The main thread writes these briefs after it reviews the wave 1 results, because they depend on what wave 1 delivers.

| WP | Title | Lane | Depends on |
|---|---|---|---|
| [WP-C1](workplan/WP-C1.md) | First clip test build: console `fn8.exe`, F8 saves the last 30 s with audio, sound and clipboard | omp Opus, high | V1, M1, R1, A1, I1, S1, L1 |
| [WP-A2](workplan/WP-A2.md) | Game + Discord voice + microphone in one track, each switchable | agy Gemini Neon, high | A1 |
| [WP-S2](workplan/WP-S2.md) | Tray icon in the clip test build | agy Gemini Neon, high | C1, S1, D1 |
| [WP-G1](workplan/WP-G1.md) | Game detection and game-window capture | omp Opus, medium | C1, I1, S2, A2, A3 |
| [WP-D3](workplan/WP-D3.md) | UI design v2: black and white, terminal style, square corners, Medal-like library and editor | omp Fable, high | D1 |
| [WP-REC](workplan/WP-REC.md) | Recorder IPC server, config reload, recovery (also audio device change), single instance | omp Opus, high | C1, P1, S2, G1 |
| [WP-U2](workplan/WP-U2.md) | UI screens from design v2, real backend | omp Opus, high | D3, U1, L1, P1, S1 |
| [WP-X1](workplan/WP-X1.md) | Export engine `fn8-export`: keyframe copy, cuts, NVDEC to NVENC re-encode, size retry; wired into the editor | omp Opus, high | V1, M1, U2 |
| [WP-U2F](workplan/WP-U2F.md) | Editor fixes: grab the whole playhead, remove a split | omp Opus, low | X1 |
| [WP-Q2](workplan/WP-Q2.md) | Measurement: 1080p60 inside 20 MB (H.264, AV1, HEVC; live and export settings; VMAF) | omp Opus, low | none |
| [WP-A5](workplan/WP-A5.md) | Choose the microphone (input device) in Settings; recorder opens it by ID | omp Opus, medium | REC, U2, X1 |
| [WP-D5](workplan/WP-D5.md) | App icon: a clean "F8", black and white, square corners, 16 to 256 px | omp Fable, high | D3 |
| [WP-UP2](workplan/WP-UP2.md) | Settings > App: `Check` button for updates; automatic check at start and hourly | omp Opus, low | UP1 |
| [WP-E1](workplan/WP-E1.md) | Encoding profiles Fluid (AV1, 60 fps first), Sharp (AV1, resolution first), Classic (H.264); AV1 live and export | omp Opus, high | Q2, X1, REC, UP1 |
| [WP-N1](workplan/WP-N1.md) | Spike: native fn8 app with CPUI (library, player, design v2 theme), measured against Tauri + WebView2; decides a move | omp Opus, high | none Decided: stay on Tauri (owner: "the cpui native seemed worse"); crate removed |
| [WP-D6](workplan/WP-D6.md) | App icon: terminal-style spin-offs of variant B (not like 7-Zip) | omp Fable, high | D5 (branch) Decided: not merged (owner: "B is nicest"); fn8 keeps variant B |
| [WP-D7](workplan/WP-D7.md) | App icon experiment: 4 more modern versions of the key cap (variant B) on a preview sheet; nothing that ships changes | omp Fable, high | D5 Decided: the owner chose B2 ("this one"); WP-D9 makes it the icon that ships |
| [WP-UP1](workplan/WP-UP1.md) | Install folder, one `fn8` shortcut, no console window, in-app update from a local channel | omp Opus, high | REC, U2, A5 |
| [WP-D4](workplan/WP-D4.md) | Editor design v2.1: cuts, track volume and mute, speed, 9:16 crop, text, waveform lanes | omp Fable, high | D3 |
| [WP-R2](workplan/WP-R2.md) | Research: smooth motion (interpolation, frame blending) with demos on an owner clip | omp Opus, low | none |
| [WP-A4](workplan/WP-A4.md) | Separate audio tracks: game, Discord, mic in a `.tracks.m4a` next to each clip (the Discord clip stays one track); library moves it with the clip; `track_levels` | omp Opus, high | REC, A5 |
| [WP-U3](workplan/WP-U3.md) | Build editor v2.1 in `ui/`: lanes, cuts, speed, crop, text, Smooth switch; edits stored with the clip; Web Audio mix | omp Opus, high | D4, X1, U2F, A4, E1; N1 decided: stay on Tauri |
| [WP-X2](workplan/WP-X2.md) | Export of every `ClipEdits` field (speed, crop, text, track mix) and the Smooth export (RIFE 4x + 4-frame blend; owner: "the smooth demo is nice") | omp Opus, high | X1, A4, E1, R2 |
| [WP-I2](workplan/WP-I2.md) | Connect the editor (U3) to the new export (X2): one `edits` request shape, real `plan_source` prediction, Smooth availability, text preview rule | omp Opus, medium | U3, X2 |
| [WP-H1](workplan/WP-H1.md) | AMD GPUs (FFmpeg AMF, the VCN encoder that AMD ReLive uses) and the resolution and advanced settings in the recorder: size modes, speed, frame rate up to 240, GPU choice, `--self-test` for a friend with an AMD card | omp Opus, high | E1, contract "resolution, advanced mode" |
| [WP-X3](workplan/WP-X3.md) | Faster export (measured first, at least 30% on 3 reference exports), the D3D11 path for AMD, the resolution and advanced settings in the export | omp Opus, high | X2, contract "resolution, advanced mode" |
| [WP-X4](workplan/WP-X4.md) | Export queue: one worker, jobs with a settings snapshot, cancel, one event; editor and library move to it. Owner: "an export queue" | omp Opus, high | X2, contract "resolution, advanced mode" |
| [WP-D10](workplan/WP-D10.md) | Design: `Resolution`, Advanced mode, GPU choice, the export dialog targets and the export queue | omp Fable, high | D3 |
| [WP-U6](workplan/WP-U6.md) | Build the screens of WP-D10 (owner: `yes, b, wait yes format no, 1`): Resolution, Advanced, GPU list, export targets, the queue with `Wait for game`, hide-and-finish on close | omp Opus, high | D10, H1, X3, X4 |
| [WP-A6](workplan/WP-A6.md) | A `Music` track (Spotify, music players, browsers; in the clip mix by default) and Desktop clips split per app (`Game`, `Discord`, `Music`, `Mic`) through process loopback, no device change. Owner: "i would like to split them all" | omp Opus, high | A2, A4 |
| [WP-A7](workplan/WP-A7.md) | Measure a balance of the sound sources in a clip (the game, the friends in Discord, the music and the microphone at about the same level) and equal voices in the `Discord` track, on the clips of the owner: the levels, 2 tests of the track ring and of the encoder at a low level, the rules with their numbers, examples that the owner can hear, the place of the rule in fn8; no product code. Owner: "The sources, and also each friend in Discord: a quiet friend gets as loud as a loud friend." | omp Opus, high | A4, A6 |
| [WP-A8](workplan/WP-A8.md) | `Balance`: the sound sources of a clip about equally loud at a save (rule S of `docs/research/clip-sound-balance.md`, 1 gain for each source and 1 for the mix, from the tracks of the clip, 1 encode), the gain of each track in the tracks file, the export and the editor sound with these gains, a proof that the Rust rule gives the numbers of the reference. Off by default. Owner, after the examples: "Build the rule for the sources" | omp Opus, high | A4, A6, A7 |
| [WP-A9](workplan/WP-A9.md) | The `Mic` track is all zeros for the rest of a session: find the cause (a lost endpoint, a regression), log the loss, open the microphone again, tests with synthetic streams only. Owner: "a lot of my recent clips don't pick up my microphone anymore" | omp Opus, low | A8 |
| [WP-L2](workplan/WP-L2.md) | Clip versions: Save renders the edits into the clip (one card), Original goes back, Save as new; the edited version replaces the original on the clipboard; Ctrl+C on an edited clip saves and copies. Owner: "would need some kind of 'original version' and save as new functions" | omp Opus, high | X4, U6 |
| [WP-D11](workplan/WP-D11.md) | Design: Save, Save as new, Original, Copy of an edited clip (editor, card, snackbars, queue) | omp Fable, high | D10 |
| [WP-U7](workplan/WP-U7.md) | Build the screens of WP-D11 on WP-L2 (owner: look yes, Save does not copy, keep quick cut, Fit does a Save) | omp Opus, high | D11, L2 |
| [WP-G3](workplan/WP-G3.md) | The buffer follows the games (`capture.auto_buffer`, default on: a manual Off ends with the game), desktop capture between games (`capture.desktop`), seamless switch, `Status.watching`. Owner: "upon game detection it would be nice if the buffer turns on or off automatically" | omp Opus, high | G2 |
| [WP-D12](workplan/WP-D12.md) | Design: top bar `Off` / `Auto` / `On`, the 2 Settings rows, tray | omp Fable, high | D10 |
| [WP-U8](workplan/WP-U8.md) | Build the screens of WP-D12 on WP-G3 (owner: words yes, 2-cell switch, own `Auto` tray icon, rows in Capture) | omp Opus, high | D12, G3 |
| [WP-SB1](workplan/WP-SB1.md) | Measure 2 local speech models for subtitles (Parakeet TDT v3 through sherpa-onnx, Whisper large-v3-turbo through whisper.cpp) on 5 of the owner's clips, CPU only, and a blind review page. Owner: "asr speech transcription locally hosted customisable subtitles" | omp Opus, low | A4 |
| [WP-D13](workplan/WP-D13.md) | Design: subtitles in the editor (lane, edit, `Line` and `Word pop` styles, size, position, color, font), the automatic setting (default off), the model download | omp Fable, high | D11 |
| [WP-SB2](workplan/WP-SB2.md) | Subtitles engine: Parakeet TDT v3 + Silero VAD through sherpa-onnx on the CPU, model download with resume and SHA-256, lines from mic and Discord, queue job, `Auto subtitles` (lines only), `Line` and `Word pop` burned into the export. Owner: "i think parakeet might be the best" | omp Opus, high | SB1, D13 |
| [WP-U9](workplan/WP-U9.md) | Build the screens of WP-D13 (spec section 18) on the API of WP-SB2; remove the `Language` select and its engine plumbing (owner: "Remove the Language select") | omp Opus, high | D13, SB2 |
| [WP-AC1](workplan/WP-AC1.md) | Measure the detector for automatic clips in Valorant: kill, multi-kill, ace, clutch and death from fn8's own recording (picture regions and game sound) on labelled clips; found, false, delay, cost; no product code. Owner: "new feature: auto-clipping" | omp Opus, high | A6 |
| [WP-D15](workplan/WP-D15.md) | Design: automatic clips (main switch, a switch for each moment, the detection state of each game, the list with a size cap and the key that keeps a clip, markers in the editor) | omp Fable, high | D13 |
| [WP-AC2](workplan/WP-AC2.md) | Design revision of automatic clips after the owner's answers: the word `Highlights`, the label counts the kills that the clip shows and a newer clip replaces an older clip with the same kills, cap 10 GB, a clip over the cap goes to the Recycle Bin | omp Fable, high | D15 |
| [WP-AC3](workplan/WP-AC3.md) | Highlights, step 1: the crate `fn8-highlights` with the kill feed detector for Valorant (kill and death of the player from a picture of the kill feed region) and the clip rule of spec section 20.3 (wait, label, replace, F8); no GPU code. Owner: "Step 1 now: Kill, Multi-kill and Death" | omp Opus, high | AC1, AC2 |
| [WP-AC4](workplan/WP-AC4.md) | Measure the detector of Highlights, round 2: Ace, Clutch, round boundaries, the misses of the kill and death rows, a test for `No detection`, more modes and settings; no product code | omp Opus, high | AC1 |
| [WP-AC5](workplan/WP-AC5.md) | Highlights, step 1: read a region of the captured BGRA frame into memory in `fn8-capture` (a copy into a staging texture and a map with no wait), the one new GPU step. Owner: "Yes. fn8 may read this part of the picture." | omp Opus, high | V1 |
| [WP-AC6](workplan/WP-AC6.md) | Highlights, step 1: the list `Highlights` in `fn8-library` (the folder, label and marks, touched, `Keep` and its undo, the cap with the Recycle Bin, expires next, restore, the replace that deletes a clip for good with its guards), schema 6 | omp Opus, high | L2, SB2 |
| [WP-AC9](workplan/WP-AC9.md) | Highlights, step 1: the region tap of the video pipeline in `fn8-encode` (the reader of WP-AC5 on the thread `fn8-video`: a copy 2 times each second, a read with no wait, a repeat for a still picture, on and off with no new pipeline). It starts when WP-AC5 is on master. | omp Opus, high | AC5 |
| [WP-AC7](workplan/WP-AC7.md) | Highlights, step 1: the recorder watches the kill feed (the thread of the detector and the clip rule), saves the clip into the list with F8 first, applies the replace and the cap, and gives its state (`Status.highlights`, line 2 of the tray menu, log lines); the cost proxies and the FPS leg of `auto-fps-ab.ps1`. Contract `98d968b`. It starts when WP-AC9, WP-AC10 and WP-AC11 are on master. | omp Opus, high | AC3, AC6, AC9, AC10, AC11, R3 |
| [WP-AC8](workplan/WP-AC8.md) | Highlights, step 1: the screens of spec section 20 (Settings > Highlights, the 2 lists of the library, `Keep`, the cap meter, the detection state, the highlights lane of the editor). The kinds follow the data: 3 rows in step 1. It starts when WP-AC6 is on master. | omp Opus, high | AC2, AC6, contract `98d968b` |
| [WP-AC10](workplan/WP-AC10.md) | Highlights, step 1: the cap of the list does not hold the lock of the index while a file moves to the Recycle Bin, so an F8 save and a `Keep` of the app never wait for it (found at the review of WP-AC6) | omp Opus, medium | AC6 |
| [WP-AC11](workplan/WP-AC11.md) | Highlights, step 1: port the 4 rule changes of the second measurement to `fn8-highlights` (row life 5.0 s, a second kill test, hold 4 samples, self-revive rows): 75.1% to 91.5% of the kills on all labelled data (proxy). The synthetic pictures become a public module behind the feature `synthetic`. | omp Opus, high | AC3, AC4 |
| [WP-AC12](workplan/WP-AC12.md) | Measure the detector of Highlights, round 3: full matches with labels, the false and second events that the review found (the strong box test, the COMBAT REPORT panel, the tracker), a moved or stretched kill feed; no product code | omp Fable, high | AC4 |
| [WP-AC13](workplan/WP-AC13.md) | Highlights, step 1: port the rule of the third measurement to `fn8-highlights` (the arrow as the own mark, the side from the order of the plates, the plate boundary in the tracker): on 4 full matches 59 of 60 kills with 2 false and 31 of 36 deaths with 0 false, against 56 with 5 and 27 with 7 (proxy). With a confirm limit of 3.0 s, the lower box limit as a second set for the log only, and the layout test for the log only. | omp Opus, high | AC11, AC12 |
| [WP-AC14](workplan/WP-AC14.md) | Measure the detector of Highlights, round 4: the rule and the lower box limit on new full matches (both fixed before the run), the enemy colour setting of the game, a short own name, a picture stretched by 1.33, a 1440p source; no product code | omp Fable, high | AC12 |
| [WP-AC15](workplan/WP-AC15.md) | Measure the detector of Highlights, round 5: the 2 rows that look like an own row since the game patch of 2026-03-17 (the player as a helper of a kill, a teammate with a yellow portrait), a test for each, the box limit again, a proof on new matches with both look-alikes (the candidate fixed before the run); no product code | omp Fable, high | AC14 |
| [WP-AC16](workplan/WP-AC16.md) | Measure a detector of Highlights for Overwatch 2, round 1: the notice below the crosshair (eliminations), the kill feed with a match of the name to the HUD at the bottom left (final blows and deaths; owner: "matching the user down left and top right should be a good hint to see the character's hero and name"), a proof on matches that nobody looked at (the rule fixed before the run), the parts of the picture, the count of clips for each hour; no product code. Owner: "how effective is our method for ow2" | omp Fable, high | AC15 |
| [WP-AC17](workplan/WP-AC17.md) | Measure the detector of Highlights for Overwatch 2, round 2: a `Kill` is a final blow (owner: "Only my final blows: I made the last hit."), so the own row of the kill feed is the main work (a row tracker, the name and the hero of the hint of the owner), the death box, a proof on new matches from 3 uploaders or more with no rule change after the labels; no product code. Owner: "Start round 2 now" | omp Fable, high | AC16 |
| [WP-AC18](workplan/WP-AC18.md) | Measure the detector of Highlights for Overwatch 2, round 3: a `Multi-kill` follows the multi-kill line of the game (owner: "Follow the game: a clip when the game shows DOUBLE KILL or more."), so the main work is the chain of the elimination boxes and the line itself, a view test that holds on a bright scene (the fault that the review of round 2 found), the death box again, a proof on 8 new matches or more from 4 uploaders or more; no kill feed, no name test; no product code. Owner: "Round 3 now" | omp Fable, high | AC17 |
| [WP-AC19](workplan/WP-AC19.md) | Highlights for Overwatch 2: `Multi-kill` (the multi-kill line of the game) and `Death`. The port of the rule of round 3 to `fn8-highlights` with a proof that it is equal to the Python rule, the read of 2 parts of the picture 4 times each second in the region tap (owner: "Yes, 4 times each second."), the recorder with the detector of the game that records, a test with no game. No single `Kill`, no text change of the app. Owner: "Build it now. 1 agent builds Multi-kill and Death for Overwatch 2 into fn8. You get a test package and test 1 match." | omp Opus, high | AC18 |
| [WP-AC20](workplan/WP-AC20.md) | Measure Highlights on 4:3 and 16:10 pictures for Valorant and Overwatch 2: which picture each game draws for each setting, which frames fn8 gets, a place rule for the approved parts, and a proof of the unchanged rules on public matches in these shapes; a shape with no proof keeps `No detection`; no product code. Owner: "keep it to the most common matches, 4:3 and 16:10 should be added" | omp Opus, high | AC19 |
| [WP-AC21](workplan/WP-AC21.md) | Highlights on 4:3 and 16:10: the places of WP-AC20 (Valorant 4:3 `fill` measured; Valorant and Overwatch 16:10 as a guess marked in the log), a test for bars above and below, test B from the place in use; other shapes keep `picture_shape`. Owner: "4:3 and 16:10 should be added", "can't we just guess where the ui is going to be?" | omp Opus, high | AC20 |
| [WP-AC22](workplan/WP-AC22.md) | Remove the bar test above and below of WP-AC21 (2 strips of 8 rows across the frame that the owner did not approve); places, gate, status log line and test B stay. Owner: "No: remove them (a letterbox picture then gives missed kills, not a warning)" | omp Opus, medium | AC21 |
| [WP-LG1](workplan/WP-LG1.md) | Log export engine: `fn8-ui.log`, one log line per F8 press, last press in `Status`, a zip with summary, logs, settings, PC facts and state, user and PC name replaced, to Downloads and the clipboard. Owner: "a log export in case clipping doesn't work despite the buffering being on" | omp Opus, medium | REC |
| [WP-D14](workplan/WP-D14.md) | Design: Settings > App row `Logs` (folder, `Open`, `Export`), snackbars | omp Fable, high | D3 |
| [WP-U10](workplan/WP-U10.md) | Build the rows `Last F8` and `Logs` of WP-D14 (spec section 19) on the API of WP-LG1 (owner: look yes, keep `Last F8`, `Folder`) | omp Opus, medium | LG1, D14 |
| [WP-R3](workplan/WP-R3.md) | The buffer that always runs: fix Auto not arming, log every state change with its reason, health watchdog (no video 5 s: restart, then Error), no false arm on `msrdc.exe`, Valorant window capture, tray = the app (`fn8`, `Open fn8`, `Buffer` Off/Auto/On, `Settings` opens the window, `Restart`, `Exit`), recorder restart after an update. Owner: "Turning the buffer on and off also sometimes works, sometimes doesn't" | omp Opus, high | G3, U8, LG1 |
| [WP-R4](workplan/WP-R4.md) | The monitor capture of a game takes 1 monitor, never the whole desktop (a tester log: `source 3840x1200` with 2 monitors) | omp Opus, low | R3 |
| [WP-R5](workplan/WP-R5.md) | The window capture finds the new main window of a game when the old handle is stale (`0x80070057` at the start of exclusive fullscreen); the monitor fallback of WP-R4 stays. Owner: "Fix it: 1 delegate" | omp Opus, medium | R4 |
| [WP-PC1](workplan/WP-PC1.md) | PC check engine: other recorders, F8 conflicts and elevated games, overlays and mixers, PC state, anti-cheat (info); at app start and game start; in the log export. Owner: "so I can also check why my version is running and why my friend's one is not running well" | omp Opus, medium | LG1 |
| [WP-D16](workplan/WP-D16.md) | Design: Settings `PC check`, first run, buffer health, tray menu (spec section 21) | omp Fable, high | D14 |
| [WP-U11](workplan/WP-U11.md) | Build section 21 in the window: Settings `PC check`, first-run line, `Restarting` / `No video`, the 3-cell switch `Off` / `Auto` / `On` (row `Follow games` and `capture.auto_buffer` go away) | omp Opus, medium | R3, PC1, D16 |
| [WP-SB3](workplan/WP-SB3.md) | Measure the speaker split (sherpa-onnx diarization) of the Discord track, 1 to 6 speakers, Discord-like audio, CPU only, and voice memory. Owner: "the subtitles track must include editing for multiple speakers" | omp Opus, medium | SB2 |
| [WP-D17](workplan/WP-D17.md) | Design: several speakers and the `Subtitles` workspace (speaker lanes, fold, rename, merge, keys 1 to 7, colors, stacked lines; spec section 22) | omp Fable, high | D13 |
| [WP-SB4](workplan/WP-SB4.md) | Engine of several speakers: CAM++ + pyannote voice split (auto count), line rule R1 with unsure lines, voice memory at 0.55, 2 lines at once in the export, voice model download, speaker commands | omp Opus, high | SB3, D17 |
| [WP-U12](workplan/WP-U12.md) | Build section 22 on the API of WP-SB4: the `Subtitles` workspace, 7 speaker lanes, fold, rename, merge, keys 1 to 7, stacked lines, voices, and a color wheel for each color (owner: "the colours should have a color wheel option") | omp Opus, high | SB4, D17 |
| [WP-U13](workplan/WP-U13.md) | The switch `Balance` in Settings > Audio (the name and the help text are the owner's choice), `Loudness` disabled while it is on, the rows of the spec and the mockup | omp Opus, medium | A8 contract (`2315e29`) |
| [WP-D18](workplan/WP-D18.md) | Design: a microphone level bar in Settings > Audio (states: speech, loud, muted, no packets, no device, buffer off, `Microphone` off; spec section 25), with the owner's choice of where the level comes from. Owner: "also would like to add a mic check", form: "A level bar in Settings > Audio that moves when you speak" | omp Opus, high | A9 |
| [WP-U15](workplan/WP-U15.md) | Build the `Mic level` bar of section 25 with way 2: `fn8-ui` opens its own microphone stream while Settings > Audio is open (a lease of 15 s), peak in dB 10 times each second, the states and the number. Owner: "B: the app opens the mic while Settings > Audio is open", "Yes", "Yes: build it" | omp Opus, high | D18, A9 |
| [WP-U14](workplan/WP-U14.md) | The pictures of the clip cards from a cache: one small JPEG for each clip, made one time on the CPU by `fn8-ui`, an `<img>` in the card and no video player for each card. Owner: "switching from game to editor makes it look a little slow, the thumbnails load in" | omp Opus, high | none |
| WP-F1 (later) | Smaller FFmpeg: drop `avdevice` (unused, 5 MB) and build a minimal LGPL FFmpeg with only fn8's codecs and filters; ship the LGPL text and the source link | omp Opus, medium | X2 |
| [WP-UP3](workplan/WP-UP3.md) | Install and update from GitHub Releases: signed manifest (Ed25519), delta download, `fn8-setup.exe`, `Online check` opt-out | omp Opus, high | UP1, UP2 |
| [WP-G2](workplan/WP-G2.md) | Game index: a data file of games and non-games, the games of the PC from launcher data (Steam, Epic, Riot, Battle.net, Ubisoft, EA, GOG, Xbox), game folders (`games.folders`), game names, and the row `Folders`. Owner: "need to work on game detection index, directory and adding executables" | omp Opus, high | G1, REC, U2 |
| [WP-D8](workplan/WP-D8.md) | Design: Settings > Games with the game list (sources, a switch for each game, folders, add a program) | omp Fable, high | D3 |
| [WP-U4](workplan/WP-U4.md) | Build the game list of WP-D8 in `ui/` and `fn8-ui` on the engine of WP-G2: the index with a switch for each game, `Add game`, `Ignore`, `Add folder`, search; folders that are not game folders are refused. The owner approved the screens (2026-12-06). | omp Opus, high | G2, D8 |
| [WP-D9](workplan/WP-D9.md) | App icon B2 (the key cap with a gray front side, the owner's choice from WP-D7) as the icon that ships: a variant of the generator, the chosen pixels at 16, 24 and 32 px, a new 20 px drawing, letters without the font, checks | omp Fable, high | D5, D7 |
| [WP-U5](workplan/WP-U5.md) | The window gives Windows the icon pictures of the icon file: a small and a large icon from the icon resource at the sizes that Windows asks for (today: one 32 px picture that Windows shrinks) | omp Opus, low | UP1 |
| WP-Q1 | End-to-end tests: synthetic source to saved clip under each limit | agy Gemini Neon, high | REC |
| WP-D2 | Design review of the built UI against design v2 | omp Fable, high | U2, U3 |

Gate 2: owner tests 2 to 4 in `docs/owner-tests.md` (Discord paste, F8 in an elevated game, tray and sounds).

### Waves 3 and 4

- Wave 3: one review agent for each area (capture and encode, media and ring, shell and input, UI), then fixes. The main thread fixes small findings itself.
- Wave 4: the 7 features of milestone M4 as independent WPs, at most 4 at once.

## 5. Launch procedure

1. Commit wave 0 on `master`.
2. Read `docs/workplan/launch.json`.
3. For each package: call `delegate_task` with the lane provider and model, the options, `isolation: "worktree"`, `mode: "async"`, a unique `clientRequestId`, and the `taskTemplate` with `{id}` and `{title}` filled in.
4. Save each `taskId` and thread link to `scratch/runs/wave-<n>.json`.
5. Wait for the completion messages. Do not poll.
6. Review each report. Then merge (section 3) and run the gate.

## 6. Risks

1. Not tested: long Gemini agent runs on Windows Rust builds through agy. The wave 0 smoke tests cover only a short run.
2. Load on the desktop: 8 agents that compile at once slow the PC, and GPU tests use NVENC. If the owner wants to play, the main thread stops the agents with `task_cancel`.
3. Disk: each worktree `target` folder takes several GB. Remove merged worktrees after each gate.
4. Contract drift: two WPs can read a contract in different ways. The integrator finds this at merge time and fixes it in wave 2.

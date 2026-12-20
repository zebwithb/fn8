# fn8 implementation plan

Status: draft 1, 2026-12-04. Scope: UI/UX, stack and backend.
Out of scope for now: name registration, domains, license choice, installer signing.

The research behind each decision is in [docs/research](research/). Each claim there has a source URL.

## 1. Goal

fn8 is a Windows clip recorder in Rust. Press **F8**, and fn8 saves the last 30 s of the game as an MP4 that fits the Discord upload limit.

Requirements from the owner:

1. The FPS cost is close to NVIDIA Instant Replay (ShadowPlay). Independent tests measured 2 to 3% for ShadowPlay. Medal costs an estimated 5 to 20%.
2. Clips fit Discord: 20 MB (free) or 50 MB (Nitro Basic). 1 MB = 1,000,000 bytes.
3. F8 is the default save key. The game still receives F8.
4. fn8 injects nothing into game processes, because anti-cheat software can flag injection.
5. fn8 has no uploads, no accounts and no ads. Its only network use is the signed update from GitHub Releases (the app and the updater, never the recorder), and the user can turn the automatic check off.

Not in v1:

- AMD and Intel encoders (planned for M4).
- Live streaming, cloud sharing, social features.
- macOS and Linux.

Added after v1 (2026-12-07): `Highlights`. fn8 saves a clip by itself at a multi-kill, an ace or a clutch (and at each kill or death, if the user turns these on). It reads only its own recording and shows nothing during a match. Off by default. Design: `design/v2/spec.md` section 20. Research: [research/auto-clipping.md](research/auto-clipping.md). Not built. The detector is measured for kills and deaths, and not yet for aces and clutches: [research/auto-clip-detector.md](research/auto-clip-detector.md).

Assumptions (the owner did not decide these yet):

- Build option 1: fn8 has its own capture and encode pipeline. It does not wrap ShadowPlay and does not fork Backsight.
- Both size targets exist as presets: 20 MB and 50 MB. The limit is a setting, because Discord says that it is "experimenting with various file upload size limits".
- The default clip length is 30 s.

## 2. Decisions

| Area | Decision | Reason |
|---|---|---|
| Process model | Two programs. `fn8.exe` is the recorder and tray icon, with no window library. `fn8-ui.exe` is the app with its window. It starts on request and exits when the window closes. | A closed app costs nothing during play. Hindsight and Rewind use the same split. The app was a Tauri window with a web page until WP-GP25; a hidden WebView2 window kept about 73 MB and kept running scripts (tauri#16618). |
| Capture | Windows.Graphics.Capture (WGC) through the `windows` crate. Monitor capture by default. | ShadowPlay uses the same API since NVIDIA removed NVFBC. The `windows-capture` crate does not let fn8 select the GPU or read encoded packets. |
| Color conversion | `ID3D11VideoProcessor`: one blit scales and converts BGRA to NV12. | The frame stays on the GPU. Backsight, Hindsight and Rewind all use it. |
| Video encoder | FFmpeg 8 LGPL shared DLLs with D3D11 hardware frames, through the raw FFI of `rsmpeg`: `h264_nvenc` and `av1_nvenc` on NVIDIA, `h264_amf` and `av1_amf` on AMD (section 5.4). | No copy from the GPU texture. Full control of bitrate and keyframes. NVENC and AMF are legal in an LGPL build and need no extra download. Intel uses the same API later. |
| MP4 mux | libavformat from the same FFmpeg, with `movflags=+faststart`. | FFmpeg is already loaded for the encoder, so one dependency does both jobs. The pure-Rust `muxide` crate is the fallback if fn8 stops using FFmpeg. |
| Audio | `wasapi` process loopback for the game process. Optional microphone. One mixed AAC-LC track at 256 kbps (FFmpeg `aac` encoder). | Players praise game-only audio in Steam Game Recording. Discord plays only the first audio track. |
| Ring buffer | Encoded packets in RAM. Eviction removes whole GOPs and keeps at least 2 keyframes (the OBS design). GOP = 1 s. | A save is a copy of packet references plus a remux. There is no re-encode. |
| Size fit | Encode the ring at the target bitrate. After the mux, measure the file. If it is too large, remove the oldest GOP and mux again. | The size limit becomes a check that can fail, not a hope. |
| Hotkey | Raw Input with `RIDEV_INPUTSINK` on a message-only window. | Raw Input only listens. `RegisterHotKey` (used by the `global-hotkey` crate) takes F8 away from the game. |
| Game detection | `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` and the game index of `fn8-games`: the games of the launchers (read from local files and the registry), the game folders of the user, an index file, the allow list and the deny list, and a fullscreen test for unknown programs. | It reacts to events, so idle CPU is near zero. |
| UI framework | GPUI 0.3.0, the Rust UI framework of the Zed editor: Win32 windows, Direct3D 11, DirectWrite text, no web view (`docs/workplan/GPUI.md`). The clip player decodes on the CPU with FFmpeg (`fn8-player`). | The owner: "need to swarm a refactor to get rid of html to zed's rust ui framework which is fully in rust". 1 process instead of 8, and an idle window draws no frame. Until WP-GP25 the app was Tauri 2 with Svelte 5. |
| Save confirmation | A short sound and a tray icon flash. | Windows Do Not Disturb moves toasts to the notification center during games. |
| Discord share | Copy the clip file to the clipboard (`CF_HDROP`). Drag a clip out of the library. | The user pastes into Discord with Ctrl+V. One manual paste test is still necessary. |

The audio research recommended `muxide` and the Media Foundation AAC encoder. It assumed that fn8 has no FFmpeg. fn8 loads FFmpeg for NVENC, so libavformat and the FFmpeg `aac` encoder replace both. This keeps one media library.

## 3. UI/UX

### 3.1 Rules

1. Show the buffer state in the tray icon at all times. Never fail without a signal. ShadowPlay users lose clips when Instant Replay turns off without a message.
2. Confirm each save with a sound and a tray flash. Do not use a toast.
3. Show the file size next to each clip and each export, for example "18.4/20 MB". A clip that fits has a check mark. A clip over the limit has an inverted badge with a cross (`design/v2/spec.md` section 3.8). The UI has no hue.
4. Give one-click "Fit 20 MB" and "Fit 50 MB" export presets.
5. Give Copy and drag-out on each clip. Never upload.
6. Delete old clips only when the user sets a storage cap. Send them to the Recycle Bin. Never delete favorites.
7. Record game-only audio by default.
8. Start the buffer when a game gets focus. One tray click stops it.

### 3.2 Save flow

1. A game gets focus. fn8 starts the buffer. The tray icon changes to "buffering".
2. The user presses F8.
3. fn8 saves the last 30 s to the clip folder.
4. fn8 plays the save sound and flashes the tray icon. It puts the clip on the clipboard (setting, on by default).
5. The user opens Discord and presses Ctrl+V.

The save does not re-encode, so the game sees no extra GPU work.

### 3.3 Trim and export flow

1. The user opens the library from the tray.
2. The user selects a clip. The trim screen opens.
3. The user drags the start and end handles.
4. The user selects one target: Original, Fit 20 MB, Fit 50 MB, or Custom.
5. fn8 shows the predicted size and the output resolution before the export starts.

"Save copy" cuts on keyframes without a re-encode, so it is instant. The cut points snap to 1 s steps. An exact cut or a smaller size needs a re-encode.

### 3.4 Screens

| Screen | Where | Main controls |
|---|---|---|
| Tray menu | `fn8.exe`, native menu | Status line ("Buffering: Valorant, 30 s, 20 MB"), Save clip (F8), Buffer on/off, Open library, Settings, Quit |
| Library | `fn8-ui.exe` | Thumbnail grid grouped by day. Each card: game, length, size badge. Card actions: Copy, drag, Favorite, Rename, Delete with undo. Filter by game. Storage bar. |
| Trim and export | `fn8-ui.exe` | Video player, filmstrip with start and end handles, Save copy (instant), targets Original / Fit 20 MB / Fit 50 MB / Custom, predicted size, Copy after export |
| Settings | `fn8-ui.exe` | Capture (monitor, fps), Clip (length, size limit, codec), Audio (game only, all system audio, microphone), Hotkey (F8, conflict warning), Confirmation (sound, volume), Storage (folder, cap), Games (auto start, game folders, allow list, deny list), Start with Windows |
| First run | `fn8-ui.exe`, once | Encoder check, Discord tier (20 or 50 MB), F8 test press with the save sound |

### 3.5 Tray states and sounds

| State | Tray icon (`design/v2/spec.md` section 4) | Sound |
|---|---|---|
| Off | An empty square frame | None |
| Buffering | A square frame with a solid square in the center | None |
| Saving | A solid square with a down arrow, for 1 s | Save sound when the file is on disk |
| Error | A solid triangle with an exclamation mark | Error sound once, at the time of the error |

The tooltip gives the reason for an error, for example "Encoder stopped" or "No frames: use borderless mode".

## 4. Stack

### 4.1 Workspace layout

```
fn8/
  Cargo.toml              Cargo workspace; [workspace.dependencies] pins every version
  rust-toolchain.toml     Rust 1.100.1
  crates/
    fn8-types/            shared contracts: packets, time, size budget, config, events, IPC messages
    fn8-ring/             RAM ring buffer of packets (platform-neutral)
    fn8-ipc/              named-pipe transport (platform-neutral)
    fn8-library/          clip index, folder scan, storage cap (platform-neutral)
    fn8-media/            MP4 mux with size check, AAC encoder (FFmpeg, no GPU API)
    fn8-capture/          D3D11 device, WGC capture, pacer, NV12 conversion (Windows)
    fn8-encode/           NVENC and AMF through FFmpeg D3D11 frames, video pipeline (Windows)
    fn8-audio/            WASAPI process loopback, microphone mix (Windows)
    fn8-input/            Raw Input hotkey, game detection (Windows)
    fn8-shell/            tray, sounds, clipboard, autostart (Windows)
    fn8/                  binary fn8.exe: recorder and tray, no window library (wave 2)
    fn8-ui/               the backend of the app: library, export queue, config, logs, PC check
    fn8-view/             the rules of the screens with no window
    fn8-player/           the clip player: FFmpeg CPU decode into a GPUI image
    fn8-app/              binary fn8-ui.exe: the GPUI window (theme, kit, shell, screens)
  design/                 UI/UX design: tokens, screen mockups, icons, sounds
  scripts/
    dev-setup.ps1         downloads the pinned FFmpeg LGPL build and libclang, links them into .dev
    perf-ab.ps1           PresentMon A/B test that the owner runs
  docs/
```

One crate for each work package keeps the file owners apart, so parallel agents do not edit the same files. See [WORKPLAN.md](WORKPLAN.md).

### 4.2 Rust crates

| Use | Crate | Version (2026-12-04) | License |
|---|---|---|---|
| Win32 and WinRT | `windows` | 0.62.2 (the version that `wasapi` 0.28 and `trash` 5.4 require) | MIT OR Apache-2.0 |
| FFmpeg bindings | `rsmpeg` | 0.18.0+ffmpeg.8.0 | MIT |
| Audio capture | `wasapi` | 0.28.0 | MIT |
| Tray icon and menu | `tray-icon`, `muda` | 0.28.0, 0.22.1 | MIT OR Apache-2.0 |
| Clipboard file copy | `clipboard-win` | 5.4.3 | BSL-1.0 |
| Recycle Bin | `trash` | 5.4.0 | MIT |
| Clip index | `rusqlite` (feature `bundled`) | 0.43.0 | MIT |
| Config file | `toml_edit` | 0.25.21 | MIT OR Apache-2.0 |
| Named pipe | `interprocess` | 2.4.11 | 0BSD OR Apache-2.0 |
| UI | `gpui`, `gpui_platform` (exact pin; drag-out of a clip uses the Windows shell `SHDoDragDrop`, copy only) | 0.3.0 | Apache-2.0 |
| Logs and errors | `tracing`, `tracing-appender`, `anyhow`, `thiserror` | 0.1.44, 0.2.5, 1.0.105, 2.0.21 | MIT or dual |

Run `cargo tree -d` in M0. If two `windows` versions appear in the recorder, align them before M1.

### 4.3 FFmpeg

- Use an FFmpeg 8.x LGPL shared build. `scripts/dev-setup.ps1` pins the exact build and its SHA-256.
- Ship the DLLs unchanged next to `fn8.exe`. The LGPL notice and a source link go into the license step later.
- `rsmpeg` generates bindings with bindgen, so the build needs libclang. `scripts/dev-setup.ps1` gets it without a system install. See [dev-setup.md](dev-setup.md).
- Do not use a GPL build. fn8 does not need x264.

### 4.4 Toolchain

- Rust stable with the MSVC toolchain and the Windows 11 SDK. A release build of GPUI compiles its shaders with `fxc.exe` of the SDK.
- No web page, no JavaScript toolchain: each program of fn8 is Rust.
- Clip files play in the app through `fn8-player`, which reads only the clip that the editor opens.

## 5. Backend

### 5.1 Processes and threads

```mermaid
flowchart TB
  subgraph REC["fn8.exe: recorder and tray, always on"]
    HOOK["Game detection<br/>SetWinEventHook"] --> WGC["Windows.Graphics.Capture<br/>BGRA texture"]
    WGC --> PACE["QPC pacer<br/>1 frame per tick"]
    PACE --> VP["ID3D11VideoProcessor<br/>scale + NV12"]
    VP --> NVENC["h264_nvenc<br/>D3D11 frames, no copy"]
    WAS["WASAPI game loopback<br/>+ optional mic"] --> AAC["AAC 256 kbps"]
    NVENC --> RING["RAM ring buffer<br/>packets, 1 s GOPs"]
    AAC --> RING
    F8["F8 via Raw Input"] --> SAVE["Save thread<br/>mux MP4 + size check"]
    RING --> SAVE
    SAVE --> TRAY["Tray flash + sound"]
  end
  SAVE --> FILES[("Videos/fn8/*.mp4")]
  SAVE --> CB["Clipboard CF_HDROP<br/>Ctrl+V in Discord"]
  subgraph UI["fn8-ui.exe: GPUI window, only while open"]
    direction LR
    LIB["Library"] --- TRIM["Trim / Fit 20 or 50 MB"] --- SET["Settings"]
  end
  FILES --> LIB
  UI <-->|"named pipe"| REC
```

`fn8.exe` threads:

| Thread | Work |
|---|---|
| Main | Tray icon, message-only window for Raw Input, WinEvent hook, message loop |
| Video | WGC frame callback, pacer, video processor blit, NVENC send and receive, push to the ring |
| Audio | WASAPI event loop, mix, AAC encode, push to the ring |
| Save | Copy packet references, mux, size check, clipboard, storage cap |
| IPC | Named-pipe server for `fn8-ui.exe` |

### 5.2 GPU device and capture

1. Create the D3D11 device on the NVIDIA GPU with `IDXGIFactory6::EnumAdapterByGpuPreference`. Use the flags `BGRA_SUPPORT | VIDEO_SUPPORT`.
2. Call `ID3D11Multithread::SetMultithreadProtected(TRUE)`.
3. Capture the monitor that shows the game with `IGraphicsCaptureItemInterop::CreateForMonitor`.
4. Use `Direct3D11CaptureFramePool::CreateFreeThreaded` with 2 buffers.
5. Set `IsBorderRequired = false` and `IsCursorCaptureEnabled` from the settings. Guard both with `ApiInformation::IsPropertyPresent`.

Capture mode (owner choice, 2026-12-04: "if overwatch is on only capture overwatch video"): fn8 captures the game window (`CreateForWindow`), not the monitor. Other windows, notifications and the desktop stay out of the clip, also after an Alt+Tab. Window capture can fail in true exclusive fullscreen. When a window capture delivers no frames for 3 s while the game has focus, fn8 switches to the monitor of the game and says why. `capture.mode = "monitor"` always captures the monitor.

Game detection: `fn8-input::GameWatcher` reports the foreground window with the full path of its program. `fn8_games::GameIndex` decides with the rules of [games.md](games.md): the deny list, the allow list, the list of programs that are not games, the folders of installed games (Steam, Epic, Riot, Battle.net, Ubisoft Connect, the EA app, GOG, the Xbox app, and the game folders of the user), and a fullscreen test for unknown programs (2 pixels of slack at each edge). A known game starts the buffer in each window size. fn8 starts the buffer on that window, names the clip folder after the game, and records the audio of that process. The buffer stays on while the game runs, also when it loses focus, and stops when the game exits.

### 5.3 Frame pacing

A game can render 300 FPS, but the clip needs 60 fps.

1. Set `GraphicsCaptureSession.MinUpdateInterval` to half the output frame interval. This property needs build 26100 or later. The owner PC has build 26200. Thus WGC copies fewer frames.
2. Run a pacer on the QPC clock at the output frame rate.
3. On each tick, if a new frame arrived, blit it into a new NV12 frame and encode it.
4. If no new frame arrived, encode the last NV12 frame again. WGC sends frames only when the screen changes.
5. Use the tick number as the presentation timestamp. The output has a constant frame rate.

### 5.4 Encoder settings

| Option | Start value | Reason |
|---|---|---|
| `rc` | `vbr` | Calm scenes give smaller files. |
| `b`, `maxrate` | Target video bitrate (section 5.6) | The cap keeps the clip under the limit. |
| `bufsize` | Target bitrate × 1 s | Limits the overshoot. |
| Budget guard | Token bucket of 0.75 s at the target bitrate | NVENC VBR overshoots `maxrate` when the content is too detailed for the bitrate (WP-V1 measured 5.94 Mbps for a 4.94 Mbps target on full-frame noise, at the highest quantizer). While the bucket is empty, fn8 encodes the last frame again instead of a new frame. Thus every clip window stays at or below bitrate × (seconds + 1 s). The stream keeps its frame rate, but the picture updates less often. |
| `g` | Output fps (1 s GOP) | The ring cuts on keyframes, so this sets the cut precision. |
| `forced-idr` | `1` | Without it, a forced keyframe is not marked as a keyframe. |
| `bf` | `0` in M0 | Simple timestamps. M2 tests `2` for quality. |
| `preset`, `tune` | `p5`, `hq` (`Balanced`; see the speed table below) | M0 compares `p1`, `p4` and `p7` for FPS cost. |
| `spatial-aq`, `temporal-aq`, `rc-lookahead`, `multipass` | Off | These run on the GPU cores that the game uses. Backsight measured 0.8 to 1.6 FPS points for them. |
| `profile`, color | `high`, BT.709 limited range, tagged | Plays in every Discord client. |

The table is for NVIDIA with the default settings (Advanced off). WP-H1 checks it in a test: the options of the default config are byte-equal to the options of the builds before WP-H1.

**Encoders by GPU vendor (WP-H1).** The PCI vendor ID of the D3D11 adapter picks the encoder (`fn8_encode::EncoderFamily::for_vendor`):

| Vendor | Encoders | Options besides the bitrate |
|---|---|---|
| NVIDIA (0x10DE) | `h264_nvenc`, `av1_nvenc` | The table above. |
| AMD (0x1002) | `h264_amf`, `av1_amf` | `usage=transcoding`, `quality` (speed), `rc=vbr_peak` (or `qvbr`), `bf=0`, `preanalysis=0`, `preencode=0`, `filler_data=0`, `async_depth=4`. H.264: `profile=high`, `vbaq=0`, `frame_skipping=0`. AV1: `profile=main`, `aq_mode=none`, `skip_frame=0`. |
| Other (Intel, no GPU encoder) | None | The buffer does not start. The status shows `No video encoder on this GPU (<adapter>)` and fn8 runs on. Intel QSV is one more row of the vendor table later. |

AMD is the cheapest route on AMD cards: AMF drives the VCN encoder, the same fixed-function block that AMD ReLive uses. VCN 2.0 and 3.0 (RX 5000, RX 6600 and up) encode H.264, VCN 4.0 and 5.0 (RX 7000, RX 9000) also AV1. RX 6300 to 6500 (Navi 24) have no encoder: their H.264 open fails and gives the same error. AV1 that does not open falls back to H.264 with the `(no AV1)` mark, as on NVIDIA. Both families take frames of the same NV12 pool: FFmpeg 8.1 `amfenc` derives an AMF device from the `d3d11va` device and wraps each texture with `CreateSurfaceFromDX11Native` (no copy), and keeps a reference to the frame until its packet comes out. Pre-analysis and pre-encode are off for the same reason as AQ and lookahead on NVENC. `async_depth=4` keeps at most 4 frames in the encoder, as the budget guard assumes. No AMD PC was available: `fn8.exe --self-test` ([install.md](install.md)) checks an AMD card.

**Size rules** (`ClipEncode::size`, Advanced mode):

| Rule | Bitrate | Budget guard |
|---|---|---|
| `Limit` | The budget of section 5.6, then `budget::capped_bitrate`: at most 0.2 bits per pixel of the output (24.9 Mbps at 1080p60). A 1 GB limit gives a smaller file instead of bits nobody can see. | On |
| `Bitrate` | That bitrate, VBR with `maxrate` = bitrate. | On, so the ring memory stays bounded |
| `Quality` | No target. `maxrate` = 2 x 0.2 bits per pixel of the output (49.8 Mbps at 1080p60), so a noise frame cannot fill the memory. | On at that ceiling. NVENC in CQ mode drops the VBV buffer and then does not keep `maxrate`: WP-H1 measured 101 Mbps of noise for the 49.8 Mbps ceiling without the guard. Content inside the ceiling never meets it. |

Constant quality 1 to 100 (100 = best) maps linearly, rounded, to the quantizer of each encoder (`fn8_encode::QualityScale`):

| Encoder | Option | Scale | Quality 1 | Quality 80 | Quality 100 |
|---|---|---|---|---|---|
| `h264_nvenc` | `cq` with `rc=vbr` | 1 to 51, lower is better | 45 | 21 | 15 |
| `av1_nvenc` | `cq` with `rc=vbr` | 1 to 63, lower is better | 56 | 27 | 20 |
| `h264_amf`, `av1_amf` | `qvbr_quality_level` with `rc=qvbr` | 1 to 51, higher is better | 7 | 31 | 37 |

AMF QVBR: "1 to be the worst quality, and 51 to be the best quality" (AMF wiki, Rate Control Methods). So all rows span the H.264 quantizers 45 to 15.

**Encoder speed** (`advanced.encoder_speed`). `Balanced` is the setting of earlier builds. NVENC: `Fast` p3, `Balanced` p5, `Slow` p7. AMF: the `quality` option `speed`, `balanced`, `quality`. Measured on the owner PC (RTX 4070, `gpu_encoder_speeds_measure_the_encode_time`, 2 runs on 2026-12-06): 600 frames of the synthetic test pattern, 1080p60 at 12.5 Mbps, mean time of the `avcodec_send_frame` and `avcodec_receive_packet` calls per frame (p95 in brackets):

| Encoder | `Fast` | `Balanced` | `Slow` |
|---|---|---|---|
| `h264_nvenc` | 1.63 to 1.80 ms (3.6 to 5.0) | 3.55 to 5.70 ms (4.9 to 11.5) | 5.44 to 7.14 ms (9.2 to 13.4) |
| `av1_nvenc` | 1.54 to 2.21 ms (3.8 to 7.1) | 2.23 to 3.95 ms (3.8 to 11.4) | 2.69 to 4.18 ms (3.7 to 9.6) |

The test pattern is easy content; a game takes more encoder time. The encoder is a fixed-function block, so the time per frame is not FPS cost of the game; `Slow` can still raise it at 120 fps and more.

**GPU** (`advanced.gpu`). An adapter description that names a present adapter gives the D3D11 device, the capture frame pool and the encoder on that adapter. An absent or missing name gives the high-performance adapter (the default of earlier builds); a missing name gives one log line and the line `the GPU "<name>" is not present: fn8 uses <adapter>`. Windows.Graphics.Capture also delivers frames of a window or monitor that another adapter shows: Windows copies them between the GPUs through system memory, which is slower (Microsoft, Windows.UI.Composition-Win32-Samples issue 61). So a chosen adapter records, but it can cost more than the adapter that shows the game. `fn8_capture::adapters()` lists the hardware adapters for the GPU list of the app.

**Frame rate.** Advanced mode allows `capture.max_fps` up to 240. The pacer, the GOP (1 s) and the ring work at any rate; tests record 120 and 144 fps clips with a constant frame rate.

Implementation traps found by Backsight:

1. FFmpeg 8.1 `nvenc.c` does not lock the D3D11 device. Wrap `avcodec_send_frame` and `avcodec_receive_packet` in `ID3D11Multithread::Enter` and `Leave`.
2. Set `initial_pool_size = 0` on the hardware frame pool.
3. Call `avcodec_open2` directly. The `rsmpeg` 0.18 `open()` frees the options twice on failure.
4. Open the encoder when `fn8.exe` starts, not when F8 is pressed. Backsight reported 6 to 10 s for the first open. On the owner PC, WP-V1 measured about 100 ms.

The budget guard must not trigger in normal play. The recorder logs `frames_held`. Owner test 1 (live spike) reports it. If more than 1% of the frames are held in a real game, M2 lowers the encoder target or tests `rc=cbr`.

### 5.5 Audio

1. Get the game process ID from the game window (`GetWindowThreadProcessId`).
2. Open `AudioClient::new_application_loopback_client(pid, true)`. The `true` includes child processes.
3. Request 48 kHz, 32-bit float, stereo, with automatic conversion. In this mode `get_mixformat` does not work.
4. Read the QPC timestamp of each buffer. Insert silence where packets are missing, because loopback sends nothing during silence.
5. Mix the microphone in, if the setting is on (default off). Encode one AAC-LC track at 256 kbps.

If process loopback fails, fn8 records all system audio. The tray tooltip shows "Audio: system".

### 5.6 Size budget

Video bitrate = limit_bytes × 8 × 0.95 / clip_seconds − 256,000. The 256,000 is the sound of the clip in bits per second (128,000 until 2026-12-09).

The 0.95 margin covers the encoder buffer overshoot and about 1 KB/s of MP4 overhead. The output format is the largest one with at least 0.05 bits per pixel per frame. fn8 tries every height at 60 fps first, then every height at 30 fps. fn8 never scales up. `fn8_types::budget` implements this rule, and its tests pin this table.

| Limit | Clip length | Video bitrate | Output from a 1080p game | Output from a 1440p game |
|---|---|---|---|---|
| 20 MB | 15 s | 9.88 Mbps | 1080p60 | 1080p60 |
| 20 MB | 30 s | 4.81 Mbps | 900p60 | 900p60 |
| 20 MB | 60 s | 2.28 Mbps | 900p30 | 900p30 |
| 50 MB | 30 s | 12.4 Mbps | 1080p60 | 1440p60 |
| 50 MB | 60 s | 6.08 Mbps | 900p60 | 900p60 |

[INFERENCE] The 0.05 threshold is a start value. M2 tunes it with real clips that the owner watches.

Ring memory: 12.4 Mbps × 31 s = about 48 MB. 4.81 Mbps × 31 s = about 19 MB.

### 5.7 Ring buffer and save

Packet: `{ data: Bytes, pts, dts, t_qpc (100 ns), key: bool, stream: Video | Audio }` in a `VecDeque<Arc<Packet>>` behind a mutex.

Eviction: before each push, remove whole GOPs from the front while the buffer is longer than the clip length plus 1 GOP. Always keep at least 2 keyframes. The front packet is always a video keyframe.

Save:

1. Read the QPC time of the F8 key event.
2. Wait until a video packet with a later time arrives (at most 1 frame).
3. Find the first video keyframe at or after (press time − clip length).
4. Copy the packet references from that keyframe to the press time. Release the lock.
5. Set the first timestamp of each stream to zero. Sort by decode time.
6. Mux to `<name>.mp4.part` with `+faststart`. Rename it to `<name>.mp4`.
7. Measure the file. If it is over the limit, remove the oldest GOP and mux again (at most 3 times).
8. Add the clip to the index. Copy it to the clipboard. Play the save sound.

### 5.8 Clip library and storage

- Clip folder: `%USERPROFILE%\Videos\fn8\<Game>\<Game> 2026-12-04 21-30-05.mp4`. The MP4 files are the source of truth.
- Index: `%LOCALAPPDATA%\fn8\library.db` (SQLite, WAL mode). It holds game, length, size, limit, favorite and title. Both programs can write to it. When the library opens, a folder scan adds new files and removes missing files.
- Thumbnails: Windows shell thumbnails (`IShellItemImageFactory::GetImage`), cached in `%LOCALAPPDATA%\fn8\thumbs`. The UI makes them, not the recorder.
- Storage cap: off by default. If the user sets a cap, the recorder sends the oldest clips that are not favorites to the Recycle Bin after each save.

### 5.9 Config and IPC

- Config: `%APPDATA%\fn8\config.toml`. The UI edits it with `toml_edit`, which keeps comments and unknown keys. Then the UI sends `ReloadConfig`.
- The recorder checks the new values. If the bitrate or the resolution changed, it rebuilds the encoder, but not during a save.
- IPC: a named pipe for the current user, one JSON message per line.

| Direction | Messages |
|---|---|
| UI to recorder | `GetStatus`, `SetBuffer { on }`, `SaveNow`, `ReloadConfig`, `TestHotkey`, `CancelHotkeyTest` |
| Updater to recorder | `Quit` (the recorder finishes a running save, then exits; `fn8-update.exe` sends it before it replaces the program files) |
| Recorder to UI | `Status { state, game, clip_s, limit_mb, encoder, error }`, `ClipSaved { path, bytes }`, `HotkeyPressed` |

If `fn8-ui.exe` starts and the recorder does not run, the UI starts `fn8.exe`.

### 5.10 Errors and recovery

| Event | fn8 action |
|---|---|
| GPU device lost (driver update, driver reset) | Make the device, frame pool and encoder again. Show the error state until capture works. |
| Display resolution change | `Direct3D11CaptureFramePool::Recreate`. The output size stays the same. The video processor adds black bars if the shape changes. |
| No video packet for 2 s while the buffer is on | Restart the pipeline once. If it fails again, show the error state and play the error sound. |
| No frames from a fullscreen game | Show the hint "Use borderless mode". Exclusive fullscreen can freeze WGC on Windows 11 24H2 and later (OBS issue 14021). |
| F8 while the buffer is off | Play the error sound. The tooltip says "Buffer is off". |

## 6. Milestones

| Milestone | Result | Scope | Delegates | Gate |
|---|---|---|---|---|
| M0 Spike | 10 s MP4 from capture, NV12 and NVENC. No audio, no ring. | 3 modules (`gpu`, `capture`, `encode`), `examples/spike.rs`, 2 scripts | 1 (Opus 5.5, high effort) | FPS cost within 1 point of ShadowPlay on the owner PC (section 7) |
| M1 Recorder core | F8 saves a 30 s clip with game audio under the limit. Console mode, no tray. | 5 modules (`audio`, `ring`, `mux`, `sizefit`, `hotkey`) and the save thread | 3 in parallel: audio / ring + mux + sizefit / hotkey + save | Size tests pass. Owner pastes a clip into Discord. |
| M2 Tray app | fn8 starts with Windows, arms on game focus, shows its state. | 6 modules (tray, sounds, game detection, config, clipboard, storage) | 2 in parallel | Owner plays one session without opening a window |
| M3 UI | Library, trim and export, settings, first run. | 4 screens, IPC client, export module (NVDEC decode, NVENC re-encode) | 2 in parallel: library + settings + first run / trim + export | Export size tests pass. Owner exports one Fit 20 MB clip. |
| M4 Reach | HDR tone mapping, Desktop Duplication fallback, AV1 option, AMD and Intel encoders, admin mode for elevated games, controller button, window capture | 7 features, each independent | Up to 4 in parallel | Each feature has its own check |

[WORKPLAN.md](WORKPLAN.md) splits these milestones into work packages for parallel agents. The shared contracts are in `crates/fn8-types`.

If M0 fails the gate, try these in order: tune `MinUpdateInterval`, preset `p1`, 720p output, then a Desktop Duplication capture backend (1 more module). If the cost is still too high, the owner decides.

## 7. Verification

Each check fails when its limit is exceeded.

| Check | Limit | Method |
|---|---|---|
| FPS cost, GPU-limited game | Within 1 point of ShadowPlay, and 3% or less | `scripts/perf-ab.ps1`: PresentMon, 3 runs of 60 s each with fn8 off, ShadowPlay on, and fn8 on |
| 1% low FPS cost | 5% or less | Same runs |
| Clip size | At or below the limit for each preset in section 5.6 | Integration test with a random-noise video source (worst case for the encoder) |
| Recorder CPU while buffering | 1% of total CPU or less | `perf-ab.ps1` logs the CPU of `fn8.exe` |
| Recorder memory | 150 MB working set or less at 50 MB / 30 s | Same log |
| UI cost during play | No `fn8-ui.exe` from fn8 | `perf-ab.ps1` reads the process list |
| Save time | File on disk 1 s or less after F8, at 50 MB / 30 s | Recorder log timestamps |
| A/V sync | 1 frame or less | Test source that sends a white frame and a click at the same QPC time |

Unit tests: ring eviction (keyframe at the front, 2 keyframes kept), the save window, the size formula, the resolution rule, the fullscreen test.

Tests that only the owner can do, because fn8 must not start games on the desktop:

1. Run `scripts/perf-ab.ps1` in one GPU-limited game and one esports game (M0 and M2).
2. Paste a clip into Discord with Ctrl+V (M1).
3. Press F8 in a game that runs as administrator (M4).

## 8. Risks and open points

1. **WGC cost.** Backsight measured WGC alone at about 2.3% FPS, conversion at about 1.2 points more and NVENC at 2 to 3 points more (1440p, GPU-limited). That total is above ShadowPlay. The M0 gate measures this on the owner PC first.
2. **Exclusive fullscreen.** WGC can freeze. fn8 shows the borderless hint.
3. **Elevated games.** Raw Input probably gets no keys while a game that runs as administrator has focus. M4 adds an admin mode.
4. **Discord paste.** Reports disagree on whether Discord accepts a pasted `CF_HDROP` video. The M1 owner test decides. Drag-out is the fallback.
5. **Licenses of other clippers.** Backsight and Rewind are GPL-3. Hindsight is PolyForm Noncommercial. Read their code for ideas only. Do not copy it.

Owner decisions still open: build option 1, both presets, 30 s default, clipboard copy on save (default on), microphone off by default. Section 1 lists these as assumptions.

## 9. Sources

- Capture and encode: [research/capture-encode.md](research/capture-encode.md)
- Audio, ring buffer, mux, size fit, hotkey, clipboard: [research/audio-mux-hotkey.md](research/audio-mux-hotkey.md)
- UI framework, UX patterns, prior art, game detection: [research/ui-ux.md](research/ui-ux.md)
- Automatic clips (`Highlights`): [research/auto-clipping.md](research/auto-clipping.md), [research/auto-clip-detector.md](research/auto-clip-detector.md)
- FPS tests: [LTT Labs](https://www.lttlabs.com/articles/2026/08/24/your-screen-recorder-wants-to-steal-your-frames), [TechSpot](https://www.techspot.com/review/3140-nvidia-app-performance/)
- Discord limits: [File Attachments FAQ](https://support.discord.com/hc/en-us/articles/25444343291031-File-Attachments-FAQ)

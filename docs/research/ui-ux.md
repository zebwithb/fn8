# fn8 research: UI, UX, prior art, game detection

Checked 2026-12-04. Versions come from the crates.io API.

## 1. Recommendation table

| Choice | Crate/API + version | License | Maturity | Why |
|---|---|---|---|---|
| **Process model: two processes, one exe** | `fn8.exe` (recorder + tray) and `fn8.exe --ui` (spawned on demand, exits on close), IPC over a named pipe | n/a | Same split in Hindsight ([README](https://github.com/TheOriUHD/hindsight)) and Rewind ([README](https://github.com/BioBuch/Rewind)) | Zero UI cost in game. A crashed UI cannot kill the buffer. Backsight uses one process and destroys the WebView on close (80–150 MB freed) ([overview](https://raw.githubusercontent.com/backsight-app/backsight/main/docs/architecture/overview.md)). Two processes give the same result and stronger isolation. |
| **UI framework** | `tauri` 2.13.0 (`wry` 0.58.2, WebView2) | Apache-2.0/MIT | 2026-11-28, 50.7 M downloads ([crates.io](https://crates.io/crates/tauri)) | `<video>` plays H.264 and AV1 with hardware decoding at no extra cost. HEVC works only if the HEVC Video Extension is installed ([MS Learn](https://learn.microsoft.com/en-us/troubleshoot/microsoft-edge/development/video-playback-issues)). Hindsight and Backsight both use it for the library and trim screens. |
| Tray in recorder | `tray-icon` 0.28.0 + `muda` 0.22.1 | MIT/Apache | 2026-12-03, 50.6 M | No webview needed. `set_icon` gives an LED-style state change. |
| Save confirmation | `PlaySound(SND_ASYNC)` (winmm) + tray icon flash. Optional no-activate card with `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` | Win32 | [docs](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity) | Sound works in exclusive fullscreen. A card does not ([Hindsight FAQ](https://github.com/TheOriUHD/hindsight)). The affinity flag keeps the card out of later clips. NVIDIA's overlay toast showed up inside the next clip ([Reddit](https://www.reddit.com/r/techsupport/comments/1m5cdyf/is_there_a_way_to_make_the_instant_replay_saved/)). |
| Toast (errors only) | `tauri-winrt-notification` 0.8.1 | MIT/Apache | 2026-07-17, 14.3 M | Light WinRT toast from the recorder. Do Not Disturb hides it during games (see Risks). |
| Hotkey | Raw Input `RegisterRawInputDevices` + `RIDEV_INPUTSINK` | Win32 | [Backsight hotkeys.md](https://raw.githubusercontent.com/backsight-app/backsight/main/docs/architecture/hotkeys.md) | It does not swallow F8, so the game still gets the key. `global-hotkey` 0.11 uses `RegisterHotKey`, which takes the key away ([source](https://raw.githubusercontent.com/tauri-apps/global-hotkey/dev/src/platform_impl/windows/mod.rs)). |
| Copy clip for Discord paste | `clipboard-win` 5.4.3 `formats::FileList` (CF_HDROP) | BSL-1.0 | 2026-10-23, 86 M | `tauri-plugin-clipboard-manager` 2.5 handles only text, image and HTML ([source](https://raw.githubusercontent.com/tauri-apps/plugins-workspace/v2/plugins/clipboard-manager/src/desktop.rs)). CF_HDROP: [MS Learn](https://learn.microsoft.com/en-us/windows/win32/shell/clipboard). |
| Drag clip out of library | `tauri-plugin-drag` / `drag` 2.1.1 | Apache/MIT | 2026-05-01, 194 k | Starts an OS file drag from a Tauri window ([drag-rs](https://github.com/crabnebula-dev/drag-rs)). |
| Game detection | `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT)` + monitor-rect fullscreen test + user allow/deny list. Optional second signal: `GameBarPresenceWriter.exe` alive | Win32 | Rewind [game_detector.rs](https://raw.githubusercontent.com/BioBuch/Rewind/main/src/game_detector.rs). Presence writer measured in [GameModeExecutor](https://raw.githubusercontent.com/geeooff/GameModeExecutor/main/docs/design/00-detection.md) | Event-driven, so idle CPU is near zero. No process handles into games, which matters for anti-cheat. |
| Autostart / single instance | HKCU `Run` key from the recorder (`tauri-plugin-autostart` 2.7.0 only if the recorder links Tauri, which it should not) | | | The recorder must stay free of Tauri. |

**Why Tauri, not egui.** UI cost while a game runs is zero for either, because the UI process is closed. The choice therefore comes down to build cost. egui (`eframe` 0.38.0) has no maintained video widget: `egui-video` 0.9 was last released 2024-10. Rewind wrote its own Media Foundation `IMFSourceReader` + `ID3D11VideoProcessor` player and copies every frame back to the CPU into an egui `ColorImage` ([player.rs](https://raw.githubusercontent.com/BioBuch/Rewind/main/src/player.rs)). Rewind's egui UI measured 134 MB working set while open ([README](https://github.com/BioBuch/Rewind)). Backsight's WebView measured 80–150 MB, about the same range.

## 2. Rejected alternatives

- **Keep a hidden WebView2 alive in the tray:** a Tauri `WebviewWindow::hide()` keeps the renderer running (72.9 MB private). Only `TrySuspend` freed memory, after about 30 s, and Tauri does not expose it ([tauri#16618](https://github.com/tauri-apps/tauri/issues/16618)). Clypy's hidden windows used 16.6% of a CPU core until it fixed CSS animations, and kept about 250 MB of WebView2 resident ([Clypy](https://clypy.app/blog/webview2-hidden-window-cpu-usage)).
- **egui/eframe:** you must build the video player yourself (see above). It is a valid fallback if WebView2 becomes a problem.
- **iced 0.14:** video playback needs `iced_video_player` 0.6, which depends on GStreamer ([Cargo.toml](https://raw.githubusercontent.com/jazzfool/iced_video_player/master/Cargo.toml)). That means a large runtime to ship.
- **Slint 1.19.1:** no video widget. The royalty-free license requires a public attribution badge ([license](https://raw.githubusercontent.com/slint-ui/slint/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md)).
- **Plain Win32 + small webview:** this is what fn8 does in effect (recorder plus webview on demand). Hand-written Win32 settings screens add work for no benefit.
- **`SHQueryUserNotificationState` as the game signal:** it returns `QUNS_BUSY` instead of `QUNS_RUNNING_D3D_FULL_SCREEN` for borderless games and games using fullscreen optimizations ([MS Q&A](https://learn.microsoft.com/en-us/answers/questions/1086527/shqueryusernotificationstate-returns-quns-busy-ins)). Use it only as a hint, as PowerToys does ([game_mode.h](https://raw.githubusercontent.com/microsoft/PowerToys/main/src/common/utils/game_mode.h)).
- **`GameList` WinRT API:** restricted `gameList` capability, "calls to these APIs will fail at runtime" ([MS Learn](https://learn.microsoft.com/en-us/uwp/api/windows.gaming.preview.gamesenumeration.gamelist?view=winrt-28000)).
- **Game Mode `HasExpandedResources`:** deprecated, and callable only from inside the game process ([GameModeExecutor](https://raw.githubusercontent.com/geeooff/GameModeExecutor/main/docs/design/00-detection.md)).
- **Polling the process list:** more CPU than an event hook, and needs an exe list to maintain.

## 3. Risks and unknowns

- **VERIFIED:** with Do Not Disturb on (Windows can turn it on "when playing a game" or for any full-screen app), only alarms, reminders and allowed apps show banners. Everything else goes straight to the notification center ([MS Support](https://support.microsoft.com/en-us/windows/experience/notifications-and-do-not-disturb-in-windows)). So sound + tray icon must be the main save confirmation, never a toast.
- **VERIFIED:** a no-activate card cannot draw over exclusive fullscreen without injection ([Hindsight](https://github.com/TheOriUHD/hindsight), [Backsight overview](https://raw.githubusercontent.com/backsight-app/backsight/main/docs/architecture/overview.md)).
- **INFERENCE:** a topmost card over a borderless flip-model game could knock it out of independent flip into composed mode for the card's lifetime, at a small frame-time cost. Measure with PresentMon before turning the card on by default.
- **VERIFIED:** Raw Input does not fire while an elevated (admin) game has focus, unless fn8 is elevated too ([Backsight hotkeys.md](https://raw.githubusercontent.com/backsight-app/backsight/main/docs/architecture/hotkeys.md)).
- **VERIFIED:** Discord free uploads are 20 MB, Nitro Basic 50 MB, Nitro 1 GB. The size check runs before compression. Discord plays MP4 with H.264, HEVC or AV1 ([Discord FAQ](https://support.discord.com/hc/en-us/articles/25444343291031-File-Attachments-FAQ)). The FAQ also says Discord is "experimenting with various file upload size limits", so keep the limits in settings, not hard-coded.
- **VERIFIED:** HEVC clips may not play inside the WebView2 library without the Store extension ([MS Learn](https://learn.microsoft.com/en-us/troubleshoot/microsoft-edge/development/video-playback-issues)). This is one more reason to default to H.264.
- **VERIFIED:** the Game Bar presence writer covers only titles in Microsoft's Known Game List, and can start late until the game gets focus ([GameModeExecutor](https://raw.githubusercontent.com/geeooff/GameModeExecutor/main/docs/design/00-detection.md)).
- **VERIFIED (license):** Backsight, Rewind, HasteClip and echoclip are GPL-3.0. Hindsight is PolyForm Noncommercial. TR4IS/replay-buffer has no license. None of their code may be copied unless fn8 adopts a compatible license. ClipFlow (MIT, TS/Tauri) and clipcat (MPL-2.0, OBS-based) allow reuse (GitHub API, 2026-12-04). HasteClip also bundles OBS's game-capture hook, an injection fn8 rejects ([README](https://github.com/hasteclip/hasteclip)).

## 4. UX findings and rules

User reports:
- ShadowPlay / NVIDIA app: Instant Replay turns itself off silently and clips are lost. People build tray watchdogs for it ([Reddit](https://www.reddit.com/r/GeForceExperience/comments/1rp063e/i_built_a_small_app_to_stop_nvidia_instant_replay/), [Reddit](https://www.reddit.com/r/GeForceExperience/comments/1gjgzcl/nvidia_shadowplay_has_now_become_dogshit_poo_poo/)).
- OBS: users ask for a save sound because the popup does not show over the game ([Reddit](https://www.reddit.com/r/obs/comments/1fca6k4/notification_when_replay_buffer_is_saved/)).
- Medal: a measured 21% FPS loss, with ads and social features blamed ([Reddit](https://www.reddit.com/r/MedalTV/comments/1uyf2ef/21_performance_loss_with_medal_enables_and_lower/)). It also pushes clips to its own social network ([PC Gamer](https://www.pcgamer.com/games/steams-background-recording-feature-is-the-new-gold-standard-of-game-clipping/)).
- Steam Game Recording is praised for scrub-then-clip, small files, game-only audio and drag-the-MP4-to-Discord. It is criticised for too many clicks to turn recording off ([PC Gamer](https://www.pcgamer.com/games/steams-background-recording-feature-is-the-new-gold-standard-of-game-clipping/)). Its export has Original / File Size / Custom tabs, and H.264 Custom fixes Discord playback ([Reddit](https://www.reddit.com/r/Steam/comments/1itczip/steam_clips_broken_in_discord/)). Users asked it to show MB next to clip length ([Steam](https://steamcommunity.com/groups/SteamClientBeta/discussions/5/4416424597685927111/)).
- Outplayed: auto-delete wiped a user's recordings ([Reddit](https://www.reddit.com/r/Overwolf/comments/1nzaz34/outplayed_wiped_my_entire_local_video_folder/)), and auto-clips filled 1 TB ([Reddit](https://www.reddit.com/r/Windows11/comments/1vakhz8/just_found_out_that_one_software_has_been_taking/)).

Rules for fn8:
1. **Show buffer state at all times.** The tray icon shows "buffer on / off / error". If the encoder drops, show an error icon and play an error sound, never fail silently (ShadowPlay complaints).
2. **Confirm every save with a sound and a tray flash.** Toasts do not work in games. An optional card must be excluded from capture (OBS and NVIDIA threads).
3. **Show the file size next to every clip and export.** Show it as "18.4 / 20 MB" with a pass/fail color, before export (Steam request).
4. **Make "Fit to 20 MB" and "Fit to 50 MB" one-click presets.** Use H.264 MP4, AAC and `+faststart`. Hindsight and Rewind do this (Hindsight [README](https://github.com/TheOriUHD/hindsight), Rewind [README](https://github.com/BioBuch/Rewind)).
5. **Offer Copy (CF_HDROP) and drag-out on every clip card.** Never upload anywhere (Steam praise, Medal criticism).
6. **Clean up storage safely.** Clean up only by a cap the user sets. Send files to the Recycle Bin, keep favorites, and offer undo (Outplayed incidents. Rewind has an 8 s undo, Hindsight protects favorites).
7. **Record game-only audio by default.** Use the per-process loopback (Steam praise).
8. **Arm the buffer on game focus, without the UI.** Turning the buffer off needs one tray click (Steam criticism).

## 5. Prior art summary

- **Backsight** (GPL-3, 1 star): Tauri 2 + Svelte, one process. The Rust engine always runs. The WebView exists only while the window is open. Slow jobs run in child processes of the same exe started with flags. Copy: the performance budget table, "Window closed = no `msedgewebview2.exe`", and the key-clash detection. Avoid: feature sprawl (AI, shorts, captions) and the bundled GPL FFmpeg ([overview](https://raw.githubusercontent.com/backsight-app/backsight/main/docs/architecture/overview.md)).
- **Hindsight PLAN/README** (PolyForm NC): Tauri, plain HTML/JS UI, `hindsight.exe --ui` over a named pipe. Default key is **F8**. Chime + card hidden from capture. Discord 20/50 MB export presets, copy to clipboard, storage limit to the Recycle Bin. Copy: the design ideas, not the code ([PLAN](https://raw.githubusercontent.com/TheOriUHD/hindsight/main/PLAN.md)).
- **Rewind** (GPL-3): `rewind-daemon.exe` tray daemon (77.5 MB with replay on) + egui UI that exits on close. Foreground-hook game detection.
- **HasteClip** (GPL-3, egui, cross-platform, uses the OBS hook). **ClipFlow** (MIT, Tauri v2, DXGI). **clipcat** (MPL-2.0, wraps OBS).

## 6. Screen list (max 5)

1. **Tray menu (recorder, native):** status line ("Buffer on: Valorant, 60 s, H.264 1080p60"), Save clip (F8), Buffer on/off, Open library, Settings, Quit.
2. **Library (UI):** grid of thumbnails grouped by day. Each card shows game, length and **MB with a 20/50 badge**. Card actions: Copy, drag, Favorite, Rename, Delete (undo). Filter by game. Storage bar ("41 / 50 GB cap").
3. **Trim/export (UI):** `<video>` player, filmstrip with I/O handles, keyframe-cut "Save copy" (instant). Target buttons: **Original / Fit 20 MB / Fit 50 MB / Custom**, with live predicted size and resolution/fps picked by the size budget. Export then Copy to clipboard.
4. **Settings (UI):** Capture (display, resolution, fps), Quality (target MB per clip length, codec H.264/AV1), Buffer length + RAM estimate, Audio (game only / all / mic), Hotkeys (F8, clash warning), Confirmation (sound, tray flash, optional card), Storage (folder, cap, Recycle Bin), Game list (auto-arm, allow/deny), Start with Windows.
5. **First run (UI, once):** encoder check, F8 test press with a sound preview, Discord tier choice (20 or 50 MB) that sets the default bitrate.

## 7. API names for the implementer

- Tray: `tray_icon::TrayIconBuilder`, `TrayIcon::set_icon`, `set_tooltip`, `muda::Menu`.
- Sound: `windows::Win32::Media::Audio::PlaySoundW` with `SND_ASYNC | SND_RESOURCE`.
- Card: `CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED)`, `SetWindowPos(SWP_NOACTIVATE)`, `SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)`.
- Toast: `tauri_winrt_notification::Toast`.
- Hotkey: `RegisterRawInputDevices(RAWINPUTDEVICE{usUsagePage:1, usUsage:6, dwFlags:RIDEV_INPUTSINK})`, `GetRawInputData`, `WM_INPUT` on a message-only window (`HWND_MESSAGE`).
- Game detection: `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, …, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)`, `GetForegroundWindow`, `GetWindowRect`, `MonitorFromWindow` + `GetMonitorInfoW`, `GetWindowThreadProcessId` + `QueryFullProcessImageNameW`, hint `SHQueryUserNotificationState`.
- Clipboard: `clipboard_win::set_clipboard(formats::FileList, &[path])`. Drag: `drag::start_drag(&window, DragItem::Files(..), Image::Raw(..), ..)`.
- UI lifecycle: spawn `fn8.exe --ui` with `CreateProcessW`, named pipe `\\.\pipe\fn8`, `tauri_plugin_single_instance` inside the UI only. Optional `ICoreWebView2_3::TrySuspend` is unnecessary because the UI exits.

//! `fn8.exe`, the clip recorder. Console test build (work package WP-C1,
//! `docs/workplan/WP-C1.md`), with the tray (WP-S2) and game detection with game-window
//! capture (WP-G1). WP-REC adds IPC on top of it.
//!
//! # API
//!
//! - `cli::parse_args(args) -> Result<Args, String>` and `cli::USAGE`: the flags of `fn8.exe`.
//! - `settings::{load_config, config_path, resolve}`: `%APPDATA%\fn8\config.toml`
//!   (`fn8_types::config::Config`, a missing file gives the defaults) with the flags on top,
//!   as one `RunSettings`.
//! - `recorder::start_audio_capture(audio: &AudioConfig, game_pid, sink) -> Result<Option<AudioCapture>, AudioError>`:
//!   the one place that turns the audio settings into a live capture: a `fn8_audio::AudioPlan`
//!   with the game (or system audio), `discord_voice` and `microphone`.
//! - `game::GameController`: pure arming rules. `on_event(&GameEvent) -> Option<GameCommand>`
//!   (`Arm`, `Switch`, `Disarm` of an `ArmedGame { pid, hwnd, exe }`), `set_enabled(bool)`
//!   (tray "Buffer on"), `release()`, `armed_has_focus()`, `force_next_foreground()`.
//! - `recorder::Recorder::start(RecorderConfig) -> anyhow::Result<Recorder>`: GPU device,
//!   NVENC (opened at start), video pipeline (`VideoInput::Capture { target, cursor }` of a
//!   window or a monitor, or synthetic) and audio (live through `start_audio_capture`, or a
//!   test tone) into one `fn8_ring::PacketRing`. The output format and the bitrate come from
//!   `fn8_types::budget` for the size limit, the clip length and the source size.
//!   `ring()`, `output()`, `source_size()`, `stats()`, `audio_label()`, `capture_label()`,
//!   `fallback()`, `video_input()`, `check_video(game_focused) -> Health` (stops audio when
//!   video stops; restarts both once; a window capture without frames for 3 s of focus, or
//!   one that does not start, switches to the monitor of the window), `restart_audio()`,
//!   `stop()`.
//! - `save::save_clip(ring, library, target, press) -> anyhow::Result<SavedClip>`: wait for a
//!   video packet after the press (at most 1 s), cut the clip, `fn8_media::save_within_limit`
//!   to `fn8_library::clip_path`, add the index row. `SavedClip::summary()` is the console line.
//! - `app::run(Args) -> anyhow::Result<ExitCode>`: the console program. Waits for a game
//!   through `fn8_input::GameWatcher` (event-driven, no polling), save key through
//!   `fn8_input::HotkeyListener`, one save thread, sound and clipboard through `fn8-shell`,
//!   a status line every 10 s, Ctrl+C stops cleanly.
//! - `ffmpeg_log::route_to_tracing()`: FFmpeg log level "warning", messages to `tracing`.
//! - `win`: WinRT apartment lifetime, CPU time, working set, local time, Ctrl+C.

pub mod cli;
pub mod settings;

#[cfg(windows)]
pub mod app;
#[cfg(windows)]
pub mod ffmpeg_log;
#[cfg(windows)]
pub mod game;
#[cfg(windows)]
pub mod recorder;
#[cfg(windows)]
pub mod save;
#[cfg(windows)]
pub mod synthetic_audio;
#[cfg(windows)]
pub mod win;

//! `fn8.exe`, the clip recorder. Console test build (work package WP-C1,
//! `docs/workplan/WP-C1.md`). WP-REC adds the tray, IPC and game detection on top of it.
//!
//! # API
//!
//! - `cli::parse_args(args) -> Result<Args, String>` and `cli::USAGE`: the flags of `fn8.exe`.
//! - `settings::{load_config, config_path, resolve}`: `%APPDATA%\fn8\config.toml`
//!   (`fn8_types::config::Config`, a missing file gives the defaults) with the flags on top,
//!   as one `RunSettings`.
//! - `recorder::start_audio_capture(audio: &AudioConfig, game_pid, sink) -> Result<Option<AudioCapture>, AudioError>`:
//!   the one place that turns the audio settings into a live capture (source, game PID,
//!   `microphone`). `discord_voice` is not used yet: the integrator switches this function
//!   to the multi-source `AudioPlan` of WP-A2.
//! - `recorder::Recorder::start(RecorderConfig) -> anyhow::Result<Recorder>`: GPU device,
//!   NVENC (opened at start), video pipeline (screen or synthetic) and audio (live through
//!   `start_audio_capture`, or a test tone) into one `fn8_ring::PacketRing`. The output format
//!   and the bitrate come from `fn8_types::budget` for the size limit and the clip length.
//!   `ring()`, `output()`, `stats()`, `audio_label()`, `check_video() -> Health` (stops audio
//!   when video stops; restarts both once), `restart_audio()`, `stop()`.
//! - `save::save_clip(ring, library, target, press) -> anyhow::Result<SavedClip>`: wait for a
//!   video packet after the press (at most 1 s), cut the clip, `fn8_media::save_within_limit`
//!   to `fn8_library::clip_path`, add the index row. `SavedClip::summary()` is the console line.
//! - `app::run(Args) -> anyhow::Result<ExitCode>`: the console program. Save key through
//!   `fn8_input::HotkeyListener`, one save thread, sound and clipboard through `fn8-shell`,
//!   a status line every 10 s, Ctrl+C stops cleanly.
//! - `ffmpeg_log::route_to_tracing()`: FFmpeg log level "warning", messages to `tracing`.
//! - `win`: process lookup by exe name, process exit, working set, local time, Ctrl+C.

pub mod cli;
pub mod settings;

#[cfg(windows)]
pub mod app;
#[cfg(windows)]
pub mod ffmpeg_log;
#[cfg(windows)]
pub mod recorder;
#[cfg(windows)]
pub mod save;
#[cfg(windows)]
pub mod synthetic_audio;
#[cfg(windows)]
pub mod win;

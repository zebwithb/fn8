//! `fn8.exe`, the clip recorder (work package WP-C1, `docs/workplan/WP-C1.md`), with the
//! tray (WP-S2), game detection with game-window capture (WP-G1), the IPC server, config
//! reload and recovery (WP-REC), the release build without a console window (WP-UP1), and
//! AMD and the advanced settings in the recorder (WP-H1).
//!
//! # API
//!
//! - `cli::parse_args(args) -> Result<Args, String>` and `cli::USAGE`: the flags of `fn8.exe`.
//!   Test flags: `--pipe <name>`, `--no-ipc`, `--test-fault <kind>@<s>` (`cli::TestFault`),
//!   `--test-vendor <id>`. `--console`: the lines go to stdout, not to the log file.
//!   `--self-test`: [`self_test::run`].
//! - `out::{say!, line, init, attach_parent_console}`: the program lines. With `--console`
//!   stdout and stderr, else `%LOCALAPPDATA%\fn8\logs\fn8.log` (`tracing-appender`; the folder
//!   and the rotation are `fn8_types::logs`: each start keeps the last `KEEP_LOGS` = 5 files).
//! - `press::{on_save_key, PressTarget, PressLog, SaveStart}`: one log line for each press of
//!   the save key (`Save key F8 pressed: buffer on (Valorant), the save starts.`), also with
//!   the buffer off and during the key test of the app, and one result line when its save
//!   ends. `PressLog::last()` is `Status::last_press`.
//! - `settings::{load_config, config_path, resolve}`: `%APPDATA%\fn8\config.toml`
//!   (`fn8_types::config::Config`, a missing file gives the defaults) with the flags on top,
//!   as one `RunSettings` (`encode`: `Config::clip_encode` after `--limit-mb`).
//!   `settings::ReloadPlan::between(old, new)`: what a config reload changes (new recorder,
//!   audio restart, library, save key).
//! - `recorder::start_audio_capture(audio: &AudioConfig, game_pid, sink, tracks) -> Result<Option<AudioCapture>, AudioError>`:
//!   the one place that turns the audio settings into a live capture: a `fn8_audio::AudioPlan`
//!   with the game (or each app on its own, WP-A6), `discord_voice`, `music` and
//!   `microphone`. Each source also goes on its own into `tracks` (`fn8_audio::TrackSink`,
//!   WP-A4).
//! - `game::GameController`: pure arming rules. `new(games, BufferRules { auto_buffer,
//!   desktop }, starter)`, `on_event(&GameEvent) -> Option<GameCommand>` (`Arm`, `Switch`,
//!   `Disarm` of an `ArmedGame { pid, hwnd, exe }`), `manual_on()` and `manual_off()` (the
//!   switch of the app, `SetBuffer`), `off_until_on()` and `auto()` (tray `Off` and `Auto`),
//!   `set_rules(BufferRules)` (config reload), `wanted() -> Wanted` (`Game`, `Desktop`,
//!   `Nothing`: what the buffer records now), `exit_watch()`, `is_enabled()` (fn8 watches for
//!   games), `window_closed()` (the armed window closed: the game stays armed on its newer
//!   window, else it is released), `release()`, `armed_has_focus()`,
//!   `force_next_foreground()`, `take_notes()` (one log line for each decision, with its
//!   reason).
//! - `control::{request, BufferControl, BufferAction, Source, Shown}`: the requests for the
//!   buffer from the tray and the app, each with one log line; the decision uses the real
//!   pipeline. `Shown::of(&Status).mode()` is the check mark of the tray, the same word as
//!   the top bar of the app.
//! - `health::Watchdog`: the health check of a running buffer. No fresh video packet for 5 s:
//!   one restart; a second stall: the error state (`Status.health`, `BufferHealth`).
//! - `buffer::Previous::retire(recorder, name)` and `buffer::save_source(live, previous,
//!   press)`: the switch between two sources. The new recorder starts first, the old one
//!   stops after it, and its ring serves the saves until the new ring holds
//!   `buffer::KEEP_OLD_RING` of video (`docs/games.md`, section "Seamless switch").
//! - `recorder::Recorder::start(RecorderConfig) -> anyhow::Result<Recorder>`: GPU device (the
//!   adapter of `encode.gpu`, else the high-performance adapter), the encoder of its vendor
//!   (`fn8_encode::EncoderFamily`: NVENC or AMF, opened at start; another vendor or an
//!   encoder that does not open gives `recorder::NoVideoEncoder`), video pipeline
//!   (`VideoInput::Capture { target, cursor }` of a window or a monitor, or
//!   `VideoInput::Synthetic { mode, size }`) and audio (live through `start_audio_capture`, or
//!   test tones: `AudioInput::Synthetic`, `AudioInput::SyntheticSources`) into one
//!   `fn8_ring::PacketRing`, and the separate tracks as 16-bit PCM (`source_tracks::RingTracks`)
//!   into a `fn8_media::TrackRing`. The output format and the rate come from
//!   `fn8_types::budget` for the size rule of `ClipEncode` (the budget capped at
//!   `MAX_BITS_PER_PIXEL`, a fixed bitrate, or constant quality), the clip length, the
//!   resolution, the frame rate and the source size.
//!   `ring()`, `tracks()`, `config()`, `output()`, `rate()`, `source_size()`, `stats()`,
//!   `encoder_line()`, `gpu_note()`, `audio_label()`, `capture_label()`, `fallback()`,
//!   `video_input()`,
//!   `check_video(game_focused) -> Health` (stops audio when video stops; restarts both once;
//!   a lost GPU device gets a new device and does not count as the restart; a window capture
//!   without frames for 3 s of focus, or one that does not start, switches to the monitor of
//!   the window), `set_audio_config(&AudioConfig)`, `audio_failed()`, `restart_audio()`
//!   (keeps the video ring; the gap becomes silence), `inject(Fault)` (tests), `stop()`.
//!   Each start reuses the GPU device of the last start while it is not removed (no new
//!   device for a switch); `recorder::release_device()` frees it when no buffer runs.
//! - `save::save_clip(ring, tracks, library, target, press) -> anyhow::Result<SavedClip>`: wait
//!   for a video packet after the press (at most 1 s), cut the clip and its separate tracks,
//!   `fn8_media::save_within_limit` to `fn8_library::clip_path` (no size check for a size
//!   rule without a limit), add the index row. `save::save_stopped_clip` (same arguments)
//!   skips the wait: for the ring of a recorder that stopped.
//!   `SavedClip::summary()` is the console line. After that line,
//!   `SavedClip::write_tracks(library)` writes `<clip name>.tracks.m4a` and its index tracks.
//! - `synthetic_audio`: the test tones (game 440 Hz, Discord 1000 Hz, mic 2500 Hz) through the
//!   mixer of the live capture (`ToneMixer`, `SyntheticAudio`, `SyntheticSources`).
//! - `app::run(Args) -> anyhow::Result<ExitCode>`: the program. One copy per user
//!   (`win::InstanceLock`; a second copy exits with code 2). Waits for a game through
//!   `fn8_input::GameWatcher` (event-driven, no polling), save key through
//!   `fn8_input::HotkeyListener`, one save thread, sound and clipboard through `fn8-shell`,
//!   the IPC server, a status line every 10 s. Ctrl+C, tray `Exit` and `Request::Quit` stop
//!   cleanly: a running save finishes first. Tray `Restart` starts fn8 again
//!   (`--after <pid>`). The tray (`app::tray`): `Open fn8` and a click on the icon show the
//!   app (`Event::ShowWindow`, or a start of `fn8-ui.exe`), `Settings` opens it on
//!   Settings, `Off`, `Auto` and `On` follow `Status` like the top bar of the app, `Exit`
//!   also closes the app (`Event::Exit`). `Status.version` is the version of `version.json`
//!   next to `fn8.exe`.
//! - `ipc::IpcHost`: the named-pipe server for `fn8-ui.exe` on its own threads. The main loop
//!   answers every `fn8_types::ipc::Request` and pushes `Event::Status` on each state change.
//! - `ffmpeg_log::route_to_tracing()`: FFmpeg log level "warning", messages to `tracing`.
//! - `win`: one-copy lock, WinRT apartment lifetime, CPU time, working set, local time, Ctrl+C.
//! - `self_test::run() -> ExitCode`: `fn8.exe --self-test` for a PC without a developer: lists
//!   the GPUs, encodes 3 s of 1080p60 test pattern with each codec of the GPU at `Fast` and
//!   `Balanced`, checks each file (duration, frames, codec, constant frame rate), deletes it,
//!   and prints a report. Console only; no window, no screen capture, no sound, no microphone.

pub mod cli;
pub mod health;
pub mod out;
pub mod press;
pub mod settings;

#[cfg(windows)]
pub mod app;
#[cfg(windows)]
pub mod buffer;
#[cfg(windows)]
pub mod control;
#[cfg(windows)]
pub mod ffmpeg_log;
#[cfg(windows)]
pub mod game;
#[cfg(windows)]
pub mod ipc;
#[cfg(windows)]
pub mod recorder;
#[cfg(windows)]
pub mod save;
#[cfg(windows)]
pub mod self_test;
#[cfg(windows)]
pub mod source_tracks;
#[cfg(windows)]
pub mod synthetic_audio;
#[cfg(windows)]
pub mod win;

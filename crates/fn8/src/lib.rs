//! `fn8.exe`, the clip recorder (work package WP-C1, `docs/workplan/WP-C1.md`), with the
//! tray (WP-S2), game detection with game-window capture (WP-G1), the IPC server, config
//! reload and recovery (WP-REC), the release build without a console window (WP-UP1),
//! AMD and the advanced settings in the recorder (WP-H1), and the highlights (WP-AC7).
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
//!   the save key or the long key (`Save key F8 pressed: buffer on (Valorant), the save
//!   starts.`, `Save key Ctrl+F9 pressed: ...`), also with the buffer off and during the key
//!   test of the app, and one result line when its save ends. `PressLog::last()` is
//!   `Status::last_press`.
//! - `bookmarks::{Bookmarks, offsets}` (WP-MD6): the presses of the mark key in memory (the
//!   last 64, none older than the longest ring), no file and no save, and only while a buffer
//!   runs. Each save (the save key, the long key, an automatic highlight) takes them at its
//!   request, and the presses inside the file become `ClipMeta::bookmarks` (ms from its first
//!   video frame). A press plays `assets/sounds/mark.wav` (the save sound 1.5 times higher) at
//!   half the volume while `Sound` is on.
//! - `disk::{DiskWatch, FreeSpace, SystemFreeSpace, FixedFreeSpace, expected_clip_bytes}`
//!   (WP-MD2): the free space of the drive of the clip folder, at the start of fn8, every
//!   30 s (also while no buffer runs) and right before each save. `Status.disk` is `ok`, `low` (under
//!   5 GB) or `full` (under the expected clip plus 500 MB). A save in `full` does not start:
//!   the error sound, a log line with the free bytes, and the press result `disk_full`
//!   (`press::SaveStart::DiskFull`). The tray tooltip starts with `fn8: disk low` or `fn8:
//!   disk full`. The test flag `--test-free-mb <n>` fixes the free space.
//! - `settings::{load_config, config_path, resolve}`: `%APPDATA%\fn8\config.toml`
//!   (`fn8_types::config::Config`, a missing file gives the defaults) with the flags on top,
//!   as one `RunSettings` (`encode`: `Config::clip_encode` after `--limit-mb`).
//!   `settings::ReloadPlan::between(old, new)`: what a config reload changes (new recorder,
//!   audio restart, library, save key, ring length). `RunSettings::ring_seconds`: the packet
//!   ring keeps `max(clip.seconds, clip.long_seconds)` while a long key is set (WP-MD1); the
//!   track ring keeps the clip length, so a long clip has the mixed sound only.
//! - `recorder::start_audio_capture(audio: &AudioConfig, game_pid, talk: &Arc<TalkSwitch>, sink, tracks) -> Result<Option<AudioCapture>, AudioError>`:
//!   the one place that turns the audio settings into a live capture: a `fn8_audio::AudioPlan`
//!   with the game (or each app on its own, WP-A6), `discord_voice`, `music` and
//!   `microphone`. Each source also goes on its own into `tracks` (`fn8_audio::TrackSink`,
//!   WP-A4). `talk` is the push-to-talk switch of the run (WP-MD5): the wake thread sets it
//!   at each edge of the push-to-talk key, a reload turns it on or off, and the gate of the
//!   microphone reads it, so a change needs no new capture. `Status::mic_held` shows it.
//! - `game::GameController`: pure arming rules. `new(games, BufferRules { desktop }, mode,
//!   starter)`, `on_event(&GameEvent) -> Option<GameCommand>` (`Arm`, `Switch`, `Disarm` of
//!   an `ArmedGame { pid, hwnd, exe }`), `set_mode(BufferMode)` (`Off`, `Auto`, `On`: the 3
//!   cells of the app and the tray), `mode()`, `set_rules(BufferRules)` (config reload),
//!   `wanted() -> Wanted` (`Game`, `Desktop`, `Nothing`: what the buffer records now),
//!   `exit_watch()`, `is_enabled()` (fn8 watches for games), `window_closed()` (the armed
//!   window closed: the game stays armed on its newer window, else it is released),
//!   `release()`, `armed_has_focus()`, `force_next_foreground()`, `take_notes()` (one log
//!   line for each decision, with its reason).
//! - `control::{request, mode_of_switch, BufferControl, Source, Shown}`: the requests for the
//!   buffer mode from the tray and the app, each with one log line; the decision uses the
//!   real pipeline. `Shown::of(&Status).mode` is the check mark of the tray, the same cell as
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
//!   skips the wait: for the ring of a recorder that stopped. The 2 steps are public:
//!   `save::cut_clip(ring, tracks, end, length) -> CutClip` takes the packets, and
//!   `save::write_clip(cut, path, target, since) -> (SavedClip, ClipMeta)` writes the MP4.
//!   `SavedClip::start` is the time of its first video frame (the time zero of its marks).
//!   `SavedClip::summary()` is the console line. After that line,
//!   `SavedClip::write_tracks(library)` writes `<clip name>.tracks.m4a` and its index tracks.
//!   WP-A8, `Balance`: `SaveTarget { .., normalize, balance }` (`normalize` from
//!   `AudioConfig::loudness_step()`, `balance` from `audio.balance` or `--balance on|off`).
//!   With `balance` on, `write_clip` runs `fn8_media::balance_audio` on the cut (before the
//!   size check) in place of the loudness step; `SavedClip::balance: Option<BalanceStep>`
//!   (`BalanceStep::NoTracks`, `BalanceStep::Ran(fn8_media::BalanceOutcome)`, or
//!   `BalanceStep::Failed(error)`: the clip then keeps its live sound) holds what
//!   it did, `PendingTracks::gains: fn8_media::TrackGains` the gains for the tracks file, and
//!   `SavedClip::balance_line() -> Option<String>` the log line of the whole report.
//! - `saver::{Saver, SaveQueue, SaveWork, PressStart, TracksSender}`: three save workers:
//!   `fn8-save` (F8 saves, normal priority), `fn8-auto-save` (automatic highlight saves,
//!   background mode), and `fn8-tracks` (separate audio tracks, background mode). An F8
//!   press starts at once even while an automatic save or a tracks job runs; while an F8
//!   save writes its clip, `fn8-auto-save` and `fn8-tracks` start no new job; a second F8
//!   press while an F8 save runs or waits is busy. `Saver::press_busy` is `saving` in
//!   `Status.state`: never for an automatic save or a tracks job.
//! - `highlights` (WP-AC7, `design/v2/spec.md` section 20; WP-AC19: Overwatch 2): with
//!   `highlights.enabled`, the recorder watches the parts of the picture of the game that
//!   records and saves clips by itself.
//!   - Each buffer gets the one `fn8_encode::RegionTap` of the run
//!     (`Recorder::start_with_tap(config, Some(&tap), highlights::RING_MARGIN)`; the ring
//!     keeps the clip length + 5 s while `Save highlights` is on at the start of the
//!     buffer). For the game that records, the tap reads `highlights::game_rects(game, width,
//!     height)` (the parts of `fn8_highlights::GameDetector::parts`: the kill feed of
//!     Valorant, or the notice part and the band part of Overwatch 2; nothing for a frame
//!     that is not 16:9) at the interval of the game (`tap.set_rects`, no new pipeline). It
//!     is off unless the state needs pictures (`highlights::state::Work::tap_on`). The log
//!     line `highlights::parts_line` names each rectangle and the rate.
//!   - `highlights::state::Detection`: the pure state of `Status.highlights` (spec 20.6):
//!     `fn8_highlights::watch_state` for the game that records, `Lost` with
//!     `picture_shape` (the tap gives `NoRegion`, or the buffer records a monitor that the
//!     game window does not fill) at once, or `black_bars` (the black bar test of the
//!     detector) at most 1 change in 10 s, and the rules of `lost`. `work()`: `Sleep` (tap
//!     off, no detector work), `Watch`, `Bars` (detector on, no plan), `Shape` (tap on with
//!     no rectangle: no GPU read, no detector work).
//!   - `highlights::worker::{HighlightThread, Worker, Command, Note}`: the thread
//!     `fn8-highlights` (below normal priority) owns the detector of the game
//!     (`fn8_highlights::GameWatch`, a new one for each game: `Command::Game`) and the clip
//!     rule (`fn8_highlights::ClipPlanner`), keeps the last tap pictures (`Repeat` samples
//!     them again with the new time), and gives each plan to the main loop with the count of
//!     the flushes before it (its epoch). `HighlightThread::flush`: the plans of the open
//!     groups at a stop or a change of the buffer, then a reset.
//!   - `highlights::auto::save_highlight`: the automatic save on the save thread, in the
//!     background mode of the thread; the label and the marks describe the file that
//!     exists. No clipboard, no `Event::ClipSaved`, no tray change, no `saving`, no
//!     `Status.last_press`; the save sound only with `highlights.sound`.
//!   - `highlights::list::{ListThread, ListBook, RecycleBin}`: after each whole automatic
//!     save, on the thread `fn8-highlights-list` (normal priority): the replace
//!     (`fn8_highlights::replaced` over the clips of this run, `Library::replace_highlights`),
//!     the cap (`Library::enforce_highlights_cap` with the Recycle Bin), then
//!     `Event::HighlightSaved`. The labels of F8 clips (`Library::set_highlights`).
//!   - The tray: line 2 of the menu (`tray::highlights_line`) and the end of the tooltip
//!     (`tray::HighlightTip`). The log lines start with `Highlights:` (a state, the read
//!     rectangles, a sign that the rule stopped (log only), the totals, a quiet tap) or
//!     `Highlight` (a highlight with its numbers, a plan, a save, a save that fn8 did not
//!     make).
//!   - The test flags `--kill-feed` and `--overwatch` (with `--synthetic`): the synthetic
//!     video shows the kill feed of `fn8_capture::SyntheticMode::KillFeed` or the 2 parts of
//!     `fn8_capture::SyntheticMode::Overwatch`, and the buffer counts as the game `VALORANT`
//!     (`highlights::KILL_FEED_GAME`) or `Overwatch` (`highlights::OVERWATCH_GAME`).
//!     `--synthetic-size <w>x<h>` sets its size.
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

pub mod bookmarks;
pub mod cli;
pub mod disk;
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
pub mod highlights;
#[cfg(windows)]
pub mod ipc;
#[cfg(windows)]
pub mod recorder;
#[cfg(windows)]
pub mod save;
#[cfg(windows)]
pub mod saver;
#[cfg(windows)]
pub mod self_test;
#[cfg(windows)]
pub mod source_tracks;
#[cfg(windows)]
pub mod synthetic_audio;
#[cfg(windows)]
pub mod win;

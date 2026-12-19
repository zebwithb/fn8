//! Tauri 2 desktop UI of fn8 (`fn8-ui.exe`). Work packages WP-U1, WP-U2 and WP-U3.
//!
//! The UI process starts on request and exits when its window closes, or after the last
//! export job when the window closed during exports. It never keeps a tray icon, so it costs
//! nothing during play.
//!
//! # API contract
//!
//! - [`Backend`]: every operation the screens need: status, buffer on/off
//!   ([`Backend::set_buffer`]) and the mode `off`, `auto`, `on` ([`Backend::set_buffer_mode`],
//!   the command `set_buffer_mode(mode)`, `Request::SetBufferMode`),
//!   save now, hotkey test, first run, clip list (filter, search, sort),
//!   storage usage, favorite, title, rename, delete through a [`Recycler`],
//!   undo delete, copy to clipboard, drag-out, open folder, read and write
//!   config, export prediction, the check and the run of one export
//!   ([`Backend::check_export`], [`Backend::run_export`]), the active microphones
//!   ([`Backend::list_input_devices`], WP-A5), the recorder events, and for the editor
//!   (WP-U3) the stored edits of a clip ([`Backend::clip_edits`],
//!   [`Backend::set_clip_edits`]), the waveform of a track ([`Backend::track_levels`],
//!   `fn8_media::track_levels`) and its decoded sound ([`Backend::decode_track`],
//!   [`TrackAudio`], sent as raw bytes by the command `decode_track`).
//! - Clip versions (WP-L2): a clip has its original and at most one edited version, a render
//!   of its edits (`fn8_library::edited_path`). The library shows one card for it
//!   ([`LibraryClip`]: the JSON of `ClipMeta` with `edited` and `last_target`; `path` is the
//!   original and the ID of the clip; the size, length, picture and limit are those of the
//!   current version; [`EditedVersion::original`] has the facts of the original and
//!   [`EditedVersion::target`] the target of the render, which a `Save as new` never changes).
//!   Copy and drag-out take the current version. An [`ExportRequest`] has an
//!   [`ExportOutput`]: `save` replaces the edited version (the old file goes to the recycler
//!   after the new one is complete; a new `Save` of a clip replaces its older `Save` job),
//!   `save_as_new` (the default of a request without the field) makes a new clip. The
//!   commands: `revert_to_original(path)` ([`ExportQueue::revert_to_original`], `Original`:
//!   the `Save` jobs of the clip stop, the edited version goes to the recycler, the edits
//!   stay) and `copy_clip(path, target)` ([`ExportQueue::copy_clip`], Ctrl+C of the editor:
//!   [`ClipCopy`], the clip at once or the ID of a `Save` job with a copy). The clipboard
//!   follows its clip: after a `Save` that did not copy, the edited version replaces the
//!   original of the same clip on the clipboard ([`Backend::swap_clipboard`]; the job then
//!   reports `copied`), and `Original` puts the original back in place of the edited
//!   version; any other content stays. Delete, rename and the storage cap take both files.
//! - [`ExportQueue`] (WP-X4, WP-U6): the exports of the editor and the library. One worker
//!   thread runs one job at a time, in the order of the queue; each job keeps the request and
//!   the config of its add ([`ExportTask`]). The commands: `queue_export(request)` (checks the
//!   request and returns the job ID at once), `export_jobs` (the list of [`QueuedExport`]:
//!   ID, clip, target, [`ExportState`], added time), `cancel_export_job(id)` (a queued job
//!   never runs, a running job stops within 1 s and deletes its `.part` file),
//!   `retry_export_job(id)` (a failed or cancelled job joins the end again with its first
//!   request and config), `run_exports_now` (the jobs that wait for the game start) and
//!   `clear_finished_exports`. `Wait for game` (`ui.wait_for_game`): no new job starts while
//!   the recorder records a game. The copy rule: only the last job with a copy copies. Each
//!   change sends [`UiEvent::Exports`] with the full list (at most one event for each 1% of a
//!   job). The queue lives in memory. A close of the window with unfinished jobs hides the
//!   window, and the app exits after the last job ([`close_rule`]); any other exit of the app
//!   cancels the jobs and waits for the running export to stop.
//! - [`gpus`] (WP-U6): the command `list_gpus` ([`GpuInfo`]): the graphics cards of
//!   `fn8_capture::adapters` with their encoders, for the row `GPU` of Settings > Clip. It
//!   opens no encoder.
//! - [`RealBackend`]: the release backend. Clip library (`fn8-library`), the
//!   config file, the clipboard (`fn8-shell`), the Recycle Bin ([`RecycleBin`]),
//!   the recorder pipe (`fn8-ipc`), the export engine (`fn8-export`) and the
//!   microphone list (`fn8_audio::list_input_devices`). Without the recorder,
//!   the status is `None` ("not running").
//! - [`MockBackend`] with sample clips, and [`RecordingRecycler`], a fake
//!   recycler, for tests and development.
//! - [`config_store`]: `config.toml` through `toml_edit`. Writes keep comments
//!   and unknown keys.
//! - [`games`] (WP-U4, Settings > Games): the commands `scan_games` ([`GameScan`]: the games
//!   of `fn8_games::scan` and the missing folders of `games.folders`), `game_programs` (the
//!   menu `Add game`: each program with a window that `fn8_games::GameIndex::offers_to_add`
//!   offers, as a [`GameProgram`] with its full path), `check_game_folder` (the folder rule
//!   `fn8_games::can_be_library`) and `pick_program` (the full path of a program). The list
//!   logic of the screen is in `ui/src/lib/games.ts`; it writes the config with `write_config`.
//! - [`types`]: request and response types of the commands, the recorder
//!   events ([`UiEvent`]), and [`predict_export_budget`], which plans with
//!   `fn8_export::plan_source`. Prediction and export requests carry the edits of the editor
//!   (`fn8_types::edit::ClipEdits`), and the export applies each of them (WP-X2, WP-I2).
//!   [`Backend::smooth_available`] tells the editor whether the Smooth export can run.
//! - [`SingleInstanceGuard`]: one `fn8-ui.exe` per user session. It does not
//!   touch `fn8.exe`. [`focus_running_window`]: a second start brings the open
//!   window to the front, and shows it when a close hid it for the export queue.
//! - [`run`] and [`run_with_backend`]: start the window. The window has
//!   square corners (`DWMWCP_DONOTROUND`) and a title bar in the theme color.
//!   [`run`] first starts `fn8.exe` from its own folder, hidden, when the
//!   recorder pipe is absent. Closing the window leaves the recorder running.
//!   `--screen settings` (the tray item `Settings` of `fn8.exe`) opens the window on
//!   Settings. The tray of the recorder sends `Event::ShowWindow` (the window comes to the
//!   front, on its screen) and `Event::Exit` (the app closes) to the running app
//!   ([`UiEvent::ShowWindow`], [`UiEvent::Exit`]: the window never gets them). An installed
//!   app starts a recorder of another version again, once (`Status.version`).
//! - Updates (WP-UP1, WP-UP3, `docs/install.md`): the app itself makes no
//!   network call; `fn8-update.exe` does. The commands: `check_update(manual)`
//!   (runs `fn8-update.exe --check` on the local update and download folders;
//!   with `--online` also on the signed GitHub release, when the click is
//!   `manual` or when `updates.check_online` is on and no game runs; only an
//!   installed app, from `<root>\app\`, checks), `install_update(online)`
//!   (downloads an online release with the event `UiEvent::UpdateProgress`,
//!   then starts the updater of the package and exits), `cancel_update` (stops
//!   the download) and `take_updated` (the version of `--updated <version>`,
//!   once). [`AppInfo`] has the version and git commit of `version.json`;
//!   [`UpdateInfo`] is one newer version.
//! - Subtitles (WP-SB2, `design/v2/spec.md` section 18; engine `fn8_subtitles`). The
//!   commands: `subtitle_model` (`fn8_subtitles::ModelState`, JSON tag `state`: `none {
//!   download_bytes, disk_bytes }`, `downloading { done_bytes, total_bytes }`, `failed {
//!   reason: network | check | disk_full, download_bytes, disk_bytes }`, `ready { disk_bytes
//!   }`), `download_subtitle_model` (`Download`, `Retry`: continues a `.part` file; each whole
//!   percent and the end send [`UiEvent::SubtitleModel`] `{ model }`),
//!   `cancel_subtitle_model_download` (deletes the `.part` files), `remove_subtitle_model`
//!   (the model goes away, its files after 8 s; `Auto subtitles` goes off),
//!   `undo_remove_subtitle_model` (within 8 s; `Auto subtitles` comes back),
//!   `start_subtitles(request: SubtitlesRequest { clip_path })` →
//!   [`SubtitlesStart`] (`transcript { edits }`: the lines of the stored transcript at once,
//!   or `queued { id }`: a job of the export queue; errors `NoModel`, `NoVoiceTrack`),
//!   `clip_transcript(path)` (`fn8_types::edit::Transcript` or `null`) and `font_families`
//!   (`fn8_export::FontFamily { name, bold }`, A to Z). No language: Parakeet finds it by
//!   itself (the owner: "Remove the Language select (editor and Settings)"). A subtitles
//!   job is a [`QueuedExport`] with [`QueuedExport::kind`] `subtitles` or `auto_subtitles`
//!   ([`JobKind`]): `running { done_ms, total_ms }` in clip time of the sound, then
//!   [`ExportState::Transcribed`] `{ lines, written }` (`lines` 0: `No speech`), `failed` or
//!   `cancelled`; `cancel_export_job`, `retry_export_job`, `run_exports_now` (not for an
//!   automatic job) and `clear_finished_exports` work for it. The end of a job stores the
//!   transcript with the clip and writes `ClipEdits::subtitles` into the stored edits when
//!   the clip has none; then the window reads
//!   the edits again (`get_clip_edits`). `Auto subtitles` (`subtitles.auto`): each
//!   [`UiEvent::ClipSaved`] adds an automatic job ([`ExportQueue::clip_saved`]), and the start
//!   of the app adds the jobs that a closed app left ([`ExportQueue::resume_auto_subtitles`]).
//! - Several speakers (WP-SB4, `design/v2/spec.md` section 22; engine `fn8_subtitles`). The
//!   voice model: `voice_model`, `download_voice_model`, `cancel_voice_model_download`,
//!   `remove_voice_model`, `undo_remove_voice_model` (the same `fn8_subtitles::ModelState` as
//!   the speech model; each change sends [`UiEvent::VoiceModel`] `{ model }`). A subtitles job
//!   runs the
//!   voice split after the speech part when the voice model is on the disk: `running {
//!   done_ms, total_ms, step }` with [`SubtitlesStep`] `{ step: transcribing | splitting,
//!   track, done_ms, total_ms }`, 1 percent for both parts, then [`ExportState::Transcribed`]
//!   `{ lines, written, split }` with [`SplitSummary`] `{ speakers, voices_found, recognized
//!   }`. A failed split stores the lines with the speaker of their track and fails the job
//!   (`Not split`). `split_voices(request: SubtitlesRequest)` → the job ID of a job of kind
//!   `split_voices` ([`JobKind::SplitVoices`]) that splits the lines of the edits again.
//!   `edit_speakers(path, edits, change: SpeakerChange)` → [`SpeakerEdit`] `{ edits, line }`
//!   (stores nothing: 1 step of `Undo`; [`SpeakerChange`] JSON tag `kind`: `move_lines {
//!   lines, speaker }`, `new_speaker { lines }`, `merge { from, into }`, `split_line { line,
//!   word }`, `rename { speaker, name }`, `take_voice { speaker, voice }`, `not_voice {
//!   speaker }`, `hide { speaker, hidden }`, `show_only { speaker }`, `color { speaker, color
//!   }`). The voices: `list_voices` (`fn8_subtitles::VoiceInfo { id, name, color, own, clips,
//!   last_unix_ms }`), `rename_voice(id, name)`, `remove_voice(id)`, `remove_all_voices`,
//!   `undo_remove_voices` (within 8 s). `set_clip_edits` also stores the prints of the named
//!   speakers with `Remember voices` on ([`speakers::store_edits`]); `get_clip_edits` drops a
//!   speaker with no line ([`speakers::edits_for_editor`]).
//! - Logs (WP-LG1, Settings > App, row `Logs`): [`app_log`] writes `fn8-ui.log` next to the
//!   recorder log, with the same rotation (5 files, `fn8_types::logs`), and to stderr when the
//!   app has one. The commands: `log_folder` (the path of `%LOCALAPPDATA%\fn8\logs`, not
//!   scrubbed; `FN8_LOG_DIR` when set), `open_log_folder` (File Explorer) and `export_logs` →
//!   [`LogExport`] `{ path, bytes, copied }` or [`LogExportError`] (JSON tag `kind`:
//!   `disk_full`, `no_access`, `other { message }`): [`log_export`] writes `fn8-logs-<YYYY-MM-DD-HHMMSS>.zip` into the
//!   Downloads folder (`summary.txt` first, `logs/` with every `fn8*.log`, `config.toml`,
//!   `system.txt` of [`pc_facts`], `status.json`; the user name and the PC name become
//!   `<user>` and `<pc>`) and puts it on the clipboard as a file (`copied` false when the
//!   clipboard does not take it; a failed export leaves no part of a zip and does not touch
//!   the clipboard; it works while the recorder does not run). The summary reads
//!   `Status::last_press` (`fn8_types::ipc::KeyPress`) for the last press of the save key.
//! - PC check (WP-PC1, Settings > `PC check`, the first run, the log export): [`pc_check`]
//!   looks for software and PC state that can conflict with fn8, in 5 groups (other
//!   recorders, the save key, overlays and audio mixers, the PC state, anti-cheat), from local
//!   facts only. The commands: `pc_check` → [`PcCheck`] `{ at_ms, findings }` (runs a check,
//!   within 2 s) and `last_pc_check` (the last [`PcCheck`] or `null`). A [`PcFinding`] is `{
//!   id, group, level, name, detail, fix }`; [`FindingLevel`] `blocks | may_affect | info`
//!   (the list is in this order), [`FindingGroup`] `recorders | hotkey | overlays | pc_state |
//!   anti_cheat`, `fix` is `null` when no action is needed. Each run ends with
//!   [`UiEvent::PcCheck`] `{ check }` (JSON type `pc_check`). The app runs a check at its start
//!   and when the recorder status names a new game. The log export runs one and adds the
//!   section `PC check` to `summary.txt` and `pc_check.json` to the zip. The button `Open` of
//!   a finding calls `open_windows_settings(page)` with a [`WindowsSettingsPage`] (a fixed
//!   list: `gaming_captures`).
//! - Highlights (WP-AC8, `design/v2/spec.md` section 20; the list of `fn8_library`, section
//!   "The list Highlights"): [`highlights`]. A card has [`LibraryClip::highlight`]
//!   ([`ClipHighlight`]: `label`, `marks`, `listed`, `kept`) when its clip has highlight data;
//!   [`ClipFilter::list`] ([`ClipList`] `clips` or `highlights`; absent: both lists) picks
//!   the list, and the search also finds the label. [`StorageUsage`] counts only the list
//!   `Clips`. The commands: `highlights_usage` → [`HighlightsUsage`] `{ used_bytes,
//!   cap_bytes, clip_count, expiring, over_count, over_bytes, folder }` (the cap meter,
//!   `Expires next` with the room of 5 clips of [`highlights::expires_room`], and the info
//!   bar `Clips expire`), `keep_clip(path)` and `unkeep_clip(path)`
//!   (the card at its new path), `touch_clip(path)` (a selected clip; `clip not found` when
//!   the recorder deleted it), `hold_clip(path)` and `release_clip(path)` (the editor: touch,
//!   then "In use", [`highlights::ClipHolds`]: a handle without delete sharing, so the cap of
//!   the recorder takes the next oldest clip) and `highlight_games` ([`HighlightGame`] `{
//!   game, kinds }` of `fn8_highlights::games`). A copy and a drag-out touch each clip first;
//!   an export job and a subtitles job touch and hold their clip while they read it; `Keep`,
//!   rename and delete release the hold for their own move and hold the new path again.
//! - Thumbnails (WP-U14): `thumbs` (crate-private). A card has [`LibraryClip::thumb`] (JSON
//!   `thumb`, absent without a picture): a cached JPEG of the version that the card shows, in
//!   `thumbs` next to `library.db`, made by `fn8_export::thumbnail` on the CPU in one background
//!   thread (Windows background mode, 1 picture at a time, the newest clip first). Only
//!   `list_clips` of [`RealBackend`] fills it and queues the clips without a picture; each new
//!   picture sends [`UiEvent::ThumbReady`] `{ path, thumb }` (JSON type `thumb_ready`; `path` is
//!   the clip of the card). [`Backend::thumb_folder`] is the folder that the asset protocol
//!   serves (not recursive). The mock makes no pictures.
//! - Mic level (WP-U15, `design/v2/spec.md` section 25, way 2): [`mic_level`]. The command
//!   `watch_mic(on: bool)`: with `on` true, the window visible and `audio.microphone` on, the
//!   app opens its own capture stream on the microphone of the config
//!   ([`fn8_audio::MicMeter`]) and sends [`UiEvent::MicLevel`] `{ health, peak_db }` (JSON type
//!   `mic_level`; [`MicHealth`] `open | muted | reopening | failed`) for each window of 100
//!   ms. The page asks every 5 s; the stream closes 15 s after the last ask
//!   ([`mic_level::MIC_LEASE`]), and at once on `on: false`, a new device or a new
//!   `audio.noise_suppression` (it opens again with it: WP-MD4, the bar then shows the level
//!   after the noise filter), a hide or a minimize of the window, and the exit of the app.
//!   Push-to-talk (WP-MD5, `audio.push_to_talk_vk`): the recorder sends `Status::mic_held` while
//!   its key is up, and the row shows `Held` instead of the bar. The command
//!   `test_hotkey(key: TestKey)` (`save | long | talk | bookmark`) tests each of the 4 keys.
//!
//! The frontend lives in `ui/`. `ui/src/lib/types.ts` mirrors the JSON of
//! these types, and `tests/contract.rs` writes the fixtures that its tests read.

#[cfg(not(windows))]
compile_error!("fn8-ui is a Windows app: it needs the Windows shell, clipboard and window manager");

pub mod app_log;
pub mod backend;
mod clipboard;
pub mod close_rule;
pub mod commands;
pub mod config_store;
mod drag;
pub mod error;
pub mod export_queue;
pub mod games;
pub mod gpus;
pub mod highlights;
pub mod log_export;
pub mod mic_level;
pub mod pc_check;
pub mod pc_facts;
pub mod real;
mod shell_icons;
pub mod single_instance;
pub mod speakers;
mod system;
mod thumbs;
pub mod types;
mod window;
pub mod window_icon;

use std::sync::Arc;

use fn8_types::config::Theme;
use fn8_types::ipc::Screen;
use tauri::{Emitter, Manager};

pub use backend::{Backend, EventSink, MockAuditLog, MockBackend, RecordingRecycler, Recycler};
pub use close_rule::{CloseAction, CloseRule};
pub use commands::AppState;
pub use error::BackendError;
pub use export_queue::{ExportQueue, ExportTask, SubtitlesTask};
pub use highlights::{ClipHighlight, ClipList, HighlightGame, HighlightsUsage};
pub use log_export::LogExportError;
pub use pc_check::{FindingGroup, FindingLevel, PcCheck, PcChecks, PcFinding, WindowsSettingsPage};
pub use real::{RealBackend, RealPaths, RecycleBin};
pub use single_instance::{SingleInstanceGuard, UI_INSTANCE_MUTEX, focus_running_window};
pub use types::{
    AppInfo, ClipCopy, ClipFilter, ClipSort, DeletedClip, EditedVersion, ExportOutput,
    ExportPrediction, ExportPredictionRequest, ExportRequest, ExportState, ExportTarget, FileFacts,
    GameProgram, GameScan, GpuInfo, HotkeyTestResult, InputDevice, JobKind, LibraryClip, LogExport,
    MicHealth, QueuedExport, RunningProgram, SpeakerChange, SpeakerEdit, SplitSummary,
    StorageUsage, SubtitlesRequest, SubtitlesStart, SubtitlesStep, TestKey, TrackAudio, UI_EVENT,
    UiEvent, UpdateInfo, edits_match, has_edits, predict_export_budget, profile_encoding,
    screen_hash,
};

/// Start the window with the [`RealBackend`] of the current Windows user.
/// Starts `fn8.exe` first when its pipe is absent. `updated`: the version that
/// `fn8-update.exe` just installed (`--updated <version>`). `screen`: the screen to open
/// (`--screen`).
pub fn run(
    updated: Option<String>,
    screen: Option<Screen>,
) -> Result<(), Box<dyn std::error::Error>> {
    if updated.is_some() {
        // Before the window opens: its taskbar button then gets the icon of this version.
        shell_icons::reload();
    }
    let backend = RealBackend::open_default()?;
    if !system::recorder_pipe_exists(&fn8_ipc::pipe_name())
        && let Err(err) = system::start_recorder()
    {
        tracing::warn!("cannot start the recorder: {err}");
    }
    run_with_backend(Arc::new(backend), updated, screen)?;
    Ok(())
}

/// Start the window with `backend`. Returns when the window closes.
///
/// The asset protocol serves only the clip folder (`$VIDEO/fn8` from
/// `tauri.conf.json`, plus the configured folder added here). The recorder
/// events of the backend and the events of the export queue go to the window as the event
/// [`UI_EVENT`]. `updated` is the version of a finished update (the command `take_updated`).
/// `screen`: the screen that the window opens on, when it names one.
/// A close of the window while exports run or wait hides the window; the app exits after the
/// last job ([`CloseRule`]). Each other exit of the app (an empty queue, an update that
/// installs, the system, `Exit` in the tray of the recorder) cancels the export jobs and
/// waits until the running export stopped and deleted its `.part` file.
pub fn run_with_backend(
    backend: Arc<dyn Backend>,
    updated: Option<String>,
    screen: Option<Screen>,
) -> Result<(), tauri::Error> {
    let app_state = AppState::new(Arc::clone(&backend), updated);
    let start_screen = std::sync::Mutex::new(screen);
    let scan_backend = std::sync::Mutex::new(Some(Arc::clone(&backend)));

    let app = tauri::Builder::default()
        .manage(app_state)
        .manage(CloseRule::default())
        .manage(PcChecks::default())
        .setup(move |app| {
            let folder = backend.clip_folder();
            app.asset_protocol_scope().allow_directory(&folder, true)?;
            // The cached pictures of the clip cards (WP-U14), not the folders below.
            if let Some(thumbs) = backend.thumb_folder() {
                app.asset_protocol_scope().allow_directory(&thumbs, false)?;
            }

            let handle = app.handle().clone();
            let mic_handle = handle.clone();
            app.manage(mic_level::MicWatch::real(move |event| {
                if let Err(err) = mic_handle.emit(UI_EVENT, event) {
                    tracing::warn!("cannot send the mic level to the window: {err}");
                }
            }));
            let sink: EventSink = Arc::new(move |event: UiEvent| {
                match &event {
                    // The tray of the recorder: the app handles it, the window never gets it.
                    UiEvent::ShowWindow { screen } => show_window(&handle, *screen),
                    UiEvent::Exit => exit_from_tray(&handle),
                    // A new recorder state: `Wait for game` can let a job start.
                    UiEvent::Status { status } => {
                        handle.state::<AppState>().exports().wake();
                        if handle.state::<PcChecks>().new_game(status.as_ref()) {
                            pc_check::run_in_background(handle.clone());
                        }
                    }
                    // `Auto subtitles` after a save with F8.
                    UiEvent::ClipSaved { path, .. } => {
                        if let Err(err) = handle.state::<AppState>().exports().clip_saved(path) {
                            tracing::warn!("cannot add the automatic subtitles job: {err}");
                        }
                    }
                    UiEvent::Exports { jobs } => {
                        // An automatic subtitles job does not keep the app open.
                        let unfinished = jobs.iter().any(|job| {
                            !job.state.is_finished() && job.kind != JobKind::AutoSubtitles
                        });
                        if handle.state::<CloseRule>().on_queue_change(unfinished) {
                            // The window hid for the exports, and the last job ended.
                            handle.exit(0);
                        }
                    }
                    _ => {}
                }
                if event.is_for_the_app() {
                    return;
                }
                if let Err(err) = handle.emit(UI_EVENT, event) {
                    tracing::warn!("cannot send an event to the window: {err}");
                }
            });
            backend.subscribe(Arc::clone(&sink));
            app.state::<AppState>().exports().subscribe(sink);
            if let Err(err) = app.state::<AppState>().exports().resume_auto_subtitles() {
                tracing::warn!("cannot add the automatic subtitles jobs: {err}");
            }
            pc_check::run_in_background(app.handle().clone());

            if let Some(window) = app.get_webview_window("main") {
                let dark = match backend.read_config().map(|c| c.ui.theme) {
                    Ok(Theme::Light) => false,
                    Ok(Theme::System) => window.theme().map_or(true, |t| t == tauri::Theme::Dark),
                    Ok(Theme::Dark) | Err(_) => true,
                };
                window::apply_frame_style(&window, dark)?;
                apply_window_icon(&window);
            }
            Ok(())
        })
        .on_page_load(move |webview, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                // Start the first folder scan after the window opens, on a background thread.
                if let Some(backend) = scan_backend
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take()
                {
                    backend.scan_library_in_background();
                }
                // `--screen`: the first page load opens that screen.
                if let Some(screen) = start_screen
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take()
                    && let Err(err) = webview.eval(open_screen_script(screen))
                {
                    tracing::warn!("cannot open the screen {screen:?}: {err}");
                }
            }
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                tauri::WindowEvent::ScaleFactorChanged { .. } => {
                    if let Some(window) = window.get_webview_window("main") {
                        apply_window_icon(&window);
                    }
                }
                // A minimized window shows no page: the mic meter closes its stream (spec
                // section 25.7 rule 7). The page asks again when the window comes back.
                tauri::WindowEvent::Resized(_) => {
                    if window.is_minimized().unwrap_or(false) {
                        window.state::<mic_level::MicWatch>().stop();
                    }
                }
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    window.state::<mic_level::MicWatch>().stop();
                    let queue = window.state::<AppState>();
                    let rule = window.state::<CloseRule>();
                    if rule.on_close(queue.exports().has_unfinished()) == CloseAction::Hide {
                        api.prevent_close();
                        if let Err(err) = window.hide() {
                            tracing::warn!("cannot hide the window: {err}");
                        }
                        // The last job can end between the check and the hide.
                        if rule.on_queue_change(queue.exports().has_unfinished()) {
                            window.app_handle().exit(0);
                        }
                    }
                }
                // A second start showed the hidden window: the app stays open.
                tauri::WindowEvent::Focused(true) => window.state::<CloseRule>().on_focus(),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::set_buffer,
            commands::set_buffer_mode,
            commands::save_now,
            commands::test_hotkey,
            commands::is_first_run,
            commands::complete_first_run,
            commands::list_clips,
            commands::get_clip,
            commands::get_storage_usage,
            commands::set_favorite,
            commands::set_title,
            commands::rename_clip,
            commands::delete_clip,
            commands::undo_delete,
            commands::copy_to_clipboard,
            commands::copy_clip,
            commands::revert_to_original,
            commands::start_drag,
            commands::open_folder,
            commands::highlights_usage,
            commands::keep_clip,
            commands::unkeep_clip,
            commands::touch_clip,
            commands::hold_clip,
            commands::release_clip,
            commands::highlight_games,
            commands::read_config,
            commands::write_config,
            commands::predict_export,
            commands::queue_export,
            commands::export_jobs,
            commands::cancel_export_job,
            commands::clear_finished_exports,
            commands::retry_export_job,
            commands::run_exports_now,
            commands::subtitle_model,
            commands::download_subtitle_model,
            commands::cancel_subtitle_model_download,
            commands::remove_subtitle_model,
            commands::undo_remove_subtitle_model,
            commands::start_subtitles,
            commands::clip_transcript,
            commands::voice_model,
            commands::download_voice_model,
            commands::cancel_voice_model_download,
            commands::remove_voice_model,
            commands::undo_remove_voice_model,
            commands::split_voices,
            commands::edit_speakers,
            commands::list_voices,
            commands::rename_voice,
            commands::remove_voice,
            commands::remove_all_voices,
            commands::undo_remove_voices,
            commands::font_families,
            commands::smooth_available,
            commands::get_clip_edits,
            commands::set_clip_edits,
            commands::track_levels,
            commands::mix_levels,
            commands::decode_track,
            commands::app_info,
            commands::set_frame_theme,
            commands::open_config,
            commands::start_recorder,
            commands::log_folder,
            commands::open_log_folder,
            commands::export_logs,
            commands::play_save_sound,
            commands::running_programs,
            commands::pc_check,
            commands::last_pc_check,
            commands::open_windows_settings,
            commands::scan_games,
            commands::game_programs,
            commands::check_game_folder,
            commands::list_input_devices,
            commands::watch_mic,
            commands::list_gpus,
            commands::pick_folder,
            commands::pick_program,
            commands::check_update,
            commands::install_update,
            commands::cancel_update,
            commands::take_updated,
        ])
        .build(tauri::generate_context!())?;
    app.run(|app, event| {
        if let tauri::RunEvent::Exit = event {
            app.state::<AppState>().exports().shutdown();
            app.state::<mic_level::MicWatch>().stop();
            app.state::<AppState>().backend().shutdown_subtitle_model();
        }
    });
    Ok(())
}

/// The script that opens `screen` in the window.
fn open_screen_script(screen: Screen) -> String {
    format!("location.hash = \"{}\";", screen_hash(screen))
}

/// `Exit` in the tray of the recorder: the app closes. With export jobs that run or wait,
/// the window hides and the app ends after the last job (rule 9 of `design/v2/spec.md`
/// section 15.8, section 21.8).
fn exit_from_tray(handle: &tauri::AppHandle) {
    let unfinished = handle.state::<AppState>().exports().has_unfinished();
    if handle.state::<CloseRule>().on_close(unfinished) == CloseAction::Exit {
        tracing::info!("Exit in the tray of the recorder: the app closes");
        handle.exit(0);
        return;
    }
    tracing::info!("Exit in the tray of the recorder: the app closes after its export jobs");
    handle.state::<mic_level::MicWatch>().stop();
    if let Some(window) = handle.get_webview_window("main")
        && let Err(err) = window.hide()
    {
        tracing::warn!("cannot hide the window: {err}");
    }
    // The last job can end between the check and the hide.
    if handle
        .state::<CloseRule>()
        .on_queue_change(handle.state::<AppState>().exports().has_unfinished())
    {
        handle.exit(0);
    }
}

/// Brings the window to the front (shows it when a close hid it, restores it when it is
/// minimized) and opens `screen` when it names one. The tray of the recorder gave the right
/// to take the focus (`AllowSetForegroundWindow`).
fn show_window(handle: &tauri::AppHandle, screen: Option<Screen>) {
    let Some(window) = handle.get_webview_window("main") else {
        return;
    };
    for (step, result) in [
        ("show", window.show()),
        ("unminimize", window.unminimize()),
        ("set_focus", window.set_focus()),
    ] {
        if let Err(err) = result {
            tracing::warn!("cannot {step} the window: {err}");
        }
    }
    if let Some(screen) = screen
        && let Err(err) = window.eval(open_screen_script(screen))
    {
        tracing::warn!("cannot open the screen {screen:?}: {err}");
    }
}

/// The icons that [`window_icon`] loaded for the window `main`.
static MAIN_ICONS: std::sync::Mutex<window_icon::WindowIcons> =
    std::sync::Mutex::new(window_icon::WindowIcons::new());

/// Give `window` the small and large icon of the icon resource at its DPI.
/// A failure writes 1 warning and keeps the current icon.
fn apply_window_icon(window: &tauri::WebviewWindow) {
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;

    let result = window
        .hwnd()
        .map_err(|err| err.to_string())
        .and_then(|hwnd| {
            // SAFETY: a null name gives the handle of the program; `hwnd` is the live window.
            let (module, dpi) = unsafe { (GetModuleHandleW(None), GetDpiForWindow(hwnd)) };
            let module = module.map_err(|err| err.to_string())?;
            let mut icons = MAIN_ICONS.lock().unwrap_or_else(|p| p.into_inner());
            icons
                .apply(hwnd, module, dpi)
                .map_err(|err| err.to_string())
        });
    if let Err(err) = result {
        tracing::warn!("cannot set the window icons: {err}");
    }
}

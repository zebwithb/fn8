//! The app of fn8 (`fn8-ui.exe`): its backend and, with the feature `webview`, its Tauri 2
//! window. Work packages WP-U1, WP-U2 and WP-U3; WP-GP2 (the backend with no web view).
//!
//! With the default feature `webview`, the crate is the Tauri app: the binary `fn8-ui`, the
//! Tauri commands (`commands`), `run` and `run_with_backend`. Without it
//! (`default-features = false`, for the GPUI app `fn8-app`), the crate is a library with no
//! Tauri, no `wry`, no `tao` and no WebView2 (`tests/no_webview.rs` fails on them): the same
//! backend, the same app rules, and 1 call for each command (section "API with no Tauri").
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
//! - `run` and `run_with_backend` (feature `webview`): start the window. The window has
//!   square corners (`DWMWCP_DONOTROUND`) and a title bar in the theme color.
//!   `run` first starts `fn8.exe` from its own folder, hidden, when the
//!   recorder pipe is absent ([`launch::open_backend`]). Closing the window leaves the
//!   recorder running.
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
//!
//! # API with no Tauri
//!
//! Each Tauri command is 1 call of this API, with the same name, and the Tauri app is a thin
//! layer on top of it. A window that is not a web page (the GPUI app) uses it in the same way.
//!
//! - Start ([`launch`]): [`Flags::parse`] (`--updated <version>`, `--screen
//!   library|settings`), [`claim_instance`] (the single instance and the log; a second start
//!   brings the open window to the front with [`focus_running_window`]), [`open_backend`] (the
//!   [`RealBackend`]; it starts `fn8.exe` when its pipe is absent, and a recorder of another
//!   version starts again through the backend, once).
//! - The app ([`app`]): [`AppState::new`] (or [`AppState::with_mic`] with a mic meter that
//!   opens no microphone, for tests and a demo), then [`AppState::start`] with an [`AppSink`]
//!   when the window exists ([`AppState::connect`] and the jobs of the start), and
//!   [`AppState::scan_library_once`] when it shows its first page.
//! - The events: the [`AppSink`] gets each [`AppEvent`]: [`AppEvent::Ui`] with each
//!   [`UiEvent`] for the window (status, clip saved, highlight saved, recorder error, exports,
//!   update progress, the model events, thumbnails, the mic level, the PC check), and the
//!   orders of the app rules: [`AppEvent::ShowWindow`], [`AppEvent::HideWindow`],
//!   [`AppEvent::Exit`].
//! - The window rules: [`AppState::close_requested`] (the close rule with the export queue:
//!   [`CloseAction`]; for [`CloseAction::Hide`] the shell keeps the window, hides it and then
//!   calls [`AppState::window_hidden`]), [`AppState::window_focused`],
//!   [`AppState::window_minimized`], [`AppState::shutdown`] (each exit of the app: after
//!   [`AppEvent::Exit`] and after [`CloseAction::Exit`]).
//! - The threads ([`app`], section "Threads"): the calls of [`AppState`] run on a background
//!   thread, and the [`AppSink`] gets its events on any thread and must not block.
//! - The commands: 1 method of [`AppState`] for each command, with the name of the command,
//!   for the recorder, the clips, the highlights, the config, the exports, the subtitles and
//!   voices, the editor, the updates, the logs, the PC check, the games, the microphones and
//!   the GPUs. [`AppResult`]: the error is the text of the command. Exceptions:
//!   `set_frame_theme` is [`window::apply_frame_style`], and the Tauri app adds the clip
//!   folder to the scope of its asset protocol after `write_config`.
//! - The calls that need the window take its handle ([`HWND`]): [`window::apply_frame_style`]
//!   (square corners, title bar), [`window::show`] and [`window::hide`] (what
//!   [`AppEvent::ShowWindow`] and [`AppEvent::HideWindow`] ask of a window with no Tauri),
//!   [`window_icon::apply_app_icons`] (the window icon at its
//!   DPI), [`drag::drag_files`] (the drag-out, on the window thread, with the files of
//!   [`AppState::start_drag`]), [`AppState::pick_folder`] and [`AppState::pick_program`] (the
//!   pickers owned by the window). [`focus_running_window`] finds the window by its title
//!   `fn8`, in `fn8-ui.exe` and in `fn8-app.exe`.

#[cfg(not(windows))]
compile_error!("fn8-ui is a Windows app: it needs the Windows shell, clipboard and window manager");

pub mod app;
pub mod app_log;
pub mod backend;
mod clipboard;
pub mod close_rule;
#[cfg(feature = "webview")]
pub mod commands;
pub mod config_store;
pub mod drag;
pub mod error;
pub mod export_queue;
pub mod games;
pub mod gpus;
pub mod highlights;
pub mod launch;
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
#[cfg(feature = "webview")]
mod webview;
pub mod window;
pub mod window_icon;

pub use app::{AppEvent, AppResult, AppSink, AppState, DEV_VERSION};
pub use backend::{Backend, EventSink, MockAuditLog, MockBackend, RecordingRecycler, Recycler};
pub use close_rule::{CloseAction, CloseRule};
pub use error::BackendError;
pub use export_queue::{ExportQueue, ExportTask, SubtitlesTask};
pub use highlights::{ClipHighlight, ClipList, HighlightGame, HighlightsUsage};
pub use launch::{Flags, claim_instance, open_backend};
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
#[cfg(feature = "webview")]
pub use webview::{run, run_with_backend};
/// The window handle of the calls that need the window, in the `windows` version of this crate.
pub use windows::Win32::Foundation::HWND;

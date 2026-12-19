//! Request and response data types shared between the Rust backend and Svelte UI.

use std::ops::Deref;
use std::path::{Path, PathBuf};

use fn8_export::{ExportMode, ExportSettings, SourceInfo, plan_source};
use fn8_subtitles::{JobStep, ModelState};
use fn8_types::budget::{
    DISCORD_FREE_LIMIT_BYTES, DISCORD_NITRO_BASIC_LIMIT_BYTES, Encoding, NO_AV1_MARK, OutputFormat,
    Resolution,
};
use fn8_types::clip::ClipMeta;
use fn8_types::config::{EncodeProfile, KeyChord, MAX_FPS};
use fn8_types::edit::{ClipEdits, Speed, VoiceTrack};
use fn8_types::ipc::{Screen, Status};
use serde::{Deserialize, Serialize};

use crate::error::BackendError;
use crate::highlights::{ClipHighlight, ClipList};
use crate::pc_check::PcCheck;

/// Sort order of the clip list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipSort {
    /// Newest clip first. The order when the window opens.
    #[default]
    Newest,
    /// Oldest clip first.
    Oldest,
    /// Largest file first.
    Largest,
    /// Smallest file first.
    Smallest,
}

/// Filter applied when listing clips in the library.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipFilter {
    /// Optional exact game name filter (case-insensitive).
    pub game: Option<String>,
    /// When true, return only clips marked as favorites.
    pub favorites_only: bool,
    /// Optional substring query matched against title, file name, game and the label of a
    /// highlight (`ace` finds each clip `ACE`). Not case-sensitive.
    pub query: Option<String>,
    /// Order of the result.
    pub sort: ClipSort,
    /// The list of the clips (`design/v2/spec.md` section 20.5). `None`: the clips of both
    /// lists (the editor and the queue find a clip by its path).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list: Option<ClipList>,
}

impl ClipFilter {
    /// Keep the clips that match this filter, in the order of [`ClipFilter::sort`]. The size
    /// sorts use the current version of each clip (what its card shows).
    ///
    /// Ties keep a stable order: the newer clip first, then the path.
    pub fn apply(&self, clips: Vec<LibraryClip>) -> Vec<LibraryClip> {
        let normalize = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_lowercase)
        };
        let game = normalize(&self.game);
        let query = normalize(&self.query);
        let mut clips: Vec<LibraryClip> = clips
            .into_iter()
            .filter(|clip| self.list.is_none_or(|list| clip.list() == list))
            .filter(|clip| !self.favorites_only || clip.favorite)
            .filter(|clip| game.as_ref().is_none_or(|g| clip.game.to_lowercase() == *g))
            .filter(|clip| {
                let Some(query) = &query else { return true };
                let file = clip
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                let label = clip
                    .highlight
                    .as_ref()
                    .and_then(|h| h.label)
                    .map(|label| label.text().to_lowercase());
                clip.game.to_lowercase().contains(query)
                    || file.contains(query)
                    || clip
                        .title
                        .as_deref()
                        .is_some_and(|t| t.to_lowercase().contains(query))
                    || label.is_some_and(|l| l.contains(query))
            })
            .collect();
        let newest_first = |a: &LibraryClip, b: &LibraryClip| {
            b.created_unix_ms
                .cmp(&a.created_unix_ms)
                .then_with(|| b.path.cmp(&a.path))
        };
        match self.sort {
            ClipSort::Newest => clips.sort_by(newest_first),
            ClipSort::Oldest => clips.sort_by(|a, b| newest_first(b, a)),
            ClipSort::Largest => {
                clips.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| newest_first(a, b)))
            }
            ClipSort::Smallest => {
                clips.sort_by(|a, b| a.bytes.cmp(&b.bytes).then_with(|| newest_first(a, b)))
            }
        }
        clips
    }
}

/// The facts of one file of a clip: the size, length, picture and limit of a version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileFacts {
    /// The size of the file.
    pub bytes: u64,
    /// The length in milliseconds.
    pub duration_ms: u32,
    /// The picture width in pixels.
    pub width: u32,
    /// The picture height in pixels.
    pub height: u32,
    /// The frame rate.
    pub fps: u32,
    /// The limit the file was made for, if any.
    pub limit_bytes: Option<u64>,
}

impl FileFacts {
    /// The file facts of `meta`.
    pub const fn of(meta: &ClipMeta) -> Self {
        Self {
            bytes: meta.bytes,
            duration_ms: meta.duration_ms,
            width: meta.width,
            height: meta.height,
            fps: meta.fps,
            limit_bytes: meta.limit_bytes,
        }
    }
}

/// The edited version of a clip (WP-L2, `fn8_library::edited_path`): a render of its edits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditedVersion {
    /// The file `<clip name>.edit.mp4`.
    pub path: PathBuf,
    /// True when the stored edits are the edits of this render ([`edits_match`]): the
    /// version shows the clip as the editor shows it.
    pub up_to_date: bool,
    /// The facts of the original. The facts of the card are the facts of the edited version.
    pub original: FileFacts,
    /// The target of this render (its `Save`). A `Save as new` changes
    /// [`LibraryClip::last_target`], never this one. `None`: a target that does not read.
    pub target: Option<ExportTarget>,
}

/// One clip of the library as its card shows it (WP-L2): one card for the original and its
/// edited version. The JSON is the JSON of [`ClipMeta`] with the fields `edited`,
/// `last_target`, for a clip with highlight data `highlight`, and for a clip with a cached
/// picture `thumb` (WP-U14).
///
/// `path` is the original, the ID of the clip in every command. The size, length, picture,
/// frame rate and limit are the facts of the current version: the edited version when it
/// exists, else the original. The editor edits the original: it takes
/// [`EditedVersion::original`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryClip {
    /// The clip with the facts of its current version.
    #[serde(flatten)]
    pub meta: ClipMeta,
    /// The edited version, if the clip has one.
    pub edited: Option<EditedVersion>,
    /// The target of the last export of the clip (Save or Save as new), if any. The target of
    /// the edited version is [`EditedVersion::target`].
    pub last_target: Option<ExportTarget>,
    /// The label, the marks and the list of a clip with highlight data (WP-AC8). Absent for
    /// each other clip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<ClipHighlight>,
    /// The cached picture of the version that the card shows (the edited version when the
    /// clip has one), a JPEG in `thumbs` next to `library.db` (WP-U14). Absent while the
    /// picture does not exist: the card then shows the frame of a video player.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb: Option<PathBuf>,
}

impl Deref for LibraryClip {
    type Target = ClipMeta;

    fn deref(&self) -> &ClipMeta {
        &self.meta
    }
}

impl From<ClipMeta> for LibraryClip {
    /// A clip with no edited version, no export yet and no highlight data.
    fn from(meta: ClipMeta) -> Self {
        Self {
            meta,
            edited: None,
            last_target: None,
            highlight: None,
            thumb: None,
        }
    }
}

impl LibraryClip {
    /// The card of the original `meta` with its stored `edits`, its edited version and the
    /// target of its last export.
    pub fn new(
        meta: ClipMeta,
        edits: Option<&ClipEdits>,
        edited: Option<&fn8_library::EditedVersion>,
        last_target: Option<ExportTarget>,
    ) -> Self {
        let Some(version) = edited else {
            return Self {
                meta,
                edited: None,
                last_target,
                highlight: None,
                thumb: None,
            };
        };
        let original = FileFacts::of(&meta);
        let render = &version.render;
        let up_to_date = edits_match(edits, &render.edits, meta.duration_ms);
        Self {
            meta: ClipMeta {
                bytes: version.bytes,
                duration_ms: render.duration_ms,
                width: render.width,
                height: render.height,
                fps: render.fps,
                limit_bytes: render.limit_bytes,
                ..meta
            },
            edited: Some(EditedVersion {
                path: version.path.clone(),
                up_to_date,
                original,
                target: render
                    .target
                    .as_deref()
                    .and_then(|text| serde_json::from_str(text).ok()),
            }),
            last_target,
            highlight: None,
            thumb: None,
        }
    }

    /// The card of a clip of the library index. A stored target that does not read (a newer
    /// build wrote it) counts as no target.
    pub fn from_record(record: &fn8_library::ClipRecord) -> Self {
        let last_target = record
            .export_target
            .as_deref()
            .and_then(|text| serde_json::from_str(text).ok());
        Self::new(
            record.meta.clone(),
            record.edits.as_ref(),
            record.edited.as_ref(),
            last_target,
        )
    }

    /// The card with the highlight data `highlight` of its clip.
    pub fn with_highlight(self, highlight: Option<ClipHighlight>) -> Self {
        Self { highlight, ..self }
    }

    /// The list of the clip: `Highlights` while it is in the list `Highlights`.
    pub fn list(&self) -> ClipList {
        match &self.highlight {
            Some(highlight) if highlight.listed => ClipList::Highlights,
            _ => ClipList::Clips,
        }
    }

    /// The facts of the original file.
    pub fn original(&self) -> FileFacts {
        self.edited
            .as_ref()
            .map_or_else(|| FileFacts::of(&self.meta), |v| v.original)
    }

    /// The file of the current version: the edited version when it exists, else the original.
    /// Copy and drag-out take this file.
    pub fn current_file(&self) -> &Path {
        self.edited.as_ref().map_or(&self.meta.path, |v| &v.path)
    }
}

/// True when `edits` change a clip of `duration_ms`: the rule of `hasEdits` in
/// `ui/src/lib/edits.ts` (the editor stores no edits when it is false).
pub fn has_edits(edits: &ClipEdits, duration_ms: u32) -> bool {
    let whole = match edits.parts.as_slice() {
        [part] => !part.removed && part.speed == Speed::Normal,
        _ => false,
    };
    !(whole && edits.start_ms == 0 && edits.end_ms == duration_ms && edits.is_cuts_only())
}

/// True when a render of `rendered` shows a clip of `duration_ms` with the stored edits
/// `stored`: the same edits, or no edits on both sides ([`has_edits`]).
pub fn edits_match(stored: Option<&ClipEdits>, rendered: &ClipEdits, duration_ms: u32) -> bool {
    let stored = stored.filter(|e| has_edits(e, duration_ms));
    match stored {
        Some(stored) => stored == rendered,
        None => !has_edits(rendered, duration_ms),
    }
}

/// The answer of `copy_clip` (Ctrl+C in the editor): the clip in its current state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ClipCopy {
    /// The clip went to the clipboard at once: no edits, or the edited version is the render
    /// of the stored edits. `path`: the file on the clipboard.
    Copied {
        /// The file on the clipboard.
        path: PathBuf,
    },
    /// The stored edits are not rendered yet: a `Save` job with a copy is in the export queue.
    /// The window follows it like any job.
    Queued {
        /// The job ID.
        id: u64,
    },
}

/// What an export makes (WP-L2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportOutput {
    /// `Save`: render the edits into the edited version of the clip; the clip keeps one card.
    /// The editor's `Export` asks for it.
    Save,
    /// `Save as new`: a new, separate clip with its own original (the render) and no edits.
    /// The behavior before WP-L2, and the output of a request without the field.
    #[default]
    SaveAsNew,
}

/// Something that happened in the recorder. The UI receives it as the
/// Tauri event [`UI_EVENT`].
// One event for each change, never in a hot loop: a `Box` would only change the patterns.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiEvent {
    /// The recorder status changed. `None`: the recorder is not running.
    Status {
        /// The new status, or `None` when the pipe closed.
        status: Option<Status>,
    },
    /// The recorder saved a clip and added it to the library.
    ClipSaved {
        /// The new clip file.
        path: PathBuf,
        /// Its size in bytes.
        bytes: u64,
    },
    /// The recorder saved a clip by itself into the list `Highlights` (`design/v2/spec.md`
    /// section 20). The app starts no subtitles job for it (section 20.15, decision 8).
    HighlightSaved {
        /// The new clip file.
        path: PathBuf,
        /// Its size in bytes.
        bytes: u64,
        /// The older clips of the list that the new clip replaced: fn8 deleted them for good.
        replaced: Vec<PathBuf>,
        /// The count of the oldest clips of the list that went to the Recycle Bin for the cap.
        expired: u32,
    },
    /// The recorder reported an error.
    RecorderError {
        /// The error text of the recorder.
        message: String,
    },
    /// The export queue changed: a job joined, started, moved 1% further, ended, or left.
    /// The full list, in the order of the queue ([`crate::ExportQueue`]).
    Exports {
        /// Every job of the queue, oldest first.
        jobs: Vec<QueuedExport>,
    },
    /// Progress of the download of an online update (`Install` of `Update ready`).
    UpdateProgress {
        /// Bytes downloaded.
        done_bytes: u64,
        /// Bytes to download in all (files that the installed app has are copied).
        total_bytes: u64,
    },
    /// The state of the speech model changed: a download step of 1%, its end, `Remove` or
    /// `Undo` (WP-SB2, `design/v2/spec.md` section 18.10). The tab `Subtitles` and Settings >
    /// Subtitles show the same value.
    SubtitleModel {
        /// The new state.
        model: ModelState,
    },
    /// The state of the voice model changed (WP-SB4, `design/v2/spec.md` section 22.18 need
    /// 8): the same steps as [`UiEvent::SubtitleModel`], for the row `Voice model` and the
    /// info bar `Voice model`.
    VoiceModel {
        /// The new state.
        model: ModelState,
    },
    /// A run of the PC check ended (`crate::pc_check`): at the start of the app, at a game
    /// start, and after the commands `pc_check` and `export_logs`.
    PcCheck {
        /// The result of the run.
        check: PcCheck,
    },
    /// The tray of the recorder asks to show the window (`Open fn8`, `Settings`, a click on
    /// the icon), on `screen` when it names one. The app process handles it
    /// ([`crate::AppState`]); the window never gets it.
    ShowWindow {
        /// The screen to show, or `None` for the screen that the window shows.
        screen: Option<Screen>,
    },
    /// The tray item `Exit` of the recorder: the app closes too. The app process handles it;
    /// the window never gets it.
    Exit,
    /// The worker of the cache made the picture of the clip `path` (WP-U14): the card shows
    /// `thumb` instead of the frame of a video player. `path` is the clip of the card (the
    /// original), also when the picture shows its edited version.
    ThumbReady {
        /// The clip of the card.
        path: PathBuf,
        /// The new picture file.
        thumb: PathBuf,
    },
    /// A background library scan added or removed clips on disk: the library refreshes.
    LibraryChanged,
    /// The mic meter of the app read 1 window of 100 ms (WP-U15, `design/v2/spec.md` section 25,
    /// way 2): about 10 events each second while Settings > Audio shows and asks for them
    /// ([`crate::mic_level::MicWatch`]).
    MicLevel {
        /// The state of the capture stream of the app.
        health: MicHealth,
        /// The peak of the window in dB below full scale, rounded, from -60 to 0 (-60 for only
        /// zeros, and in each state other than [`MicHealth::Open`]).
        peak_db: i8,
    },
}

/// The state of the capture stream of the mic meter (`design/v2/spec.md` section 25.10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MicHealth {
    /// The stream gives packets: the bar moves.
    Open,
    /// Only silent packets or only zero samples for 10 s: `Muted`.
    Muted,
    /// The first open, or a stop up to the first packet after it: `Reconnecting`.
    Reopening,
    /// The last open failed, and the meter tries again every 2 s: `Cannot open`.
    Failed,
}

impl UiEvent {
    /// True for the events that the app process handles and the window never gets.
    pub fn is_for_the_app(&self) -> bool {
        matches!(self, UiEvent::ShowWindow { .. } | UiEvent::Exit)
    }
}

/// The location of `screen` in the window (`ui/src/App.svelte`).
pub fn screen_hash(screen: Screen) -> &'static str {
    match screen {
        Screen::Library => "#/library",
        Screen::Settings => "#/settings",
    }
}

/// Name of the Tauri event that carries a [`UiEvent`].
pub const UI_EVENT: &str = "fn8://event";

/// Facts about the app for the Settings screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppInfo {
    /// The installed version from `version.json` next to `fn8-ui.exe`, else the version of
    /// `fn8-ui` (a development build), for example `0.1.412`.
    pub version: String,
    /// The short git commit from `version.json`, or `None` for a development build.
    pub sha: Option<String>,
    /// The config file, or `None` when the backend has no file.
    pub config_path: Option<PathBuf>,
}

/// The answer of the command `export_logs`: the log zip in the Downloads folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogExport {
    /// The zip, for example `C:\Users\Sam\Downloads\fn8-logs-2026-12-07-213005.zip`.
    pub path: PathBuf,
    /// Its size in bytes.
    pub bytes: u64,
    /// True when the zip is on the clipboard as a file (Ctrl+V in Discord attaches it).
    /// `false` when the clipboard was busy: the zip is still in the Downloads folder.
    pub copied: bool,
}

/// A newer version: the `update` of `fn8-update --check`. A complete package in the local
/// update or download folder, or the newest signed release on GitHub.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateInfo {
    /// The version, for example `0.1.413`.
    pub version: String,
    /// The short git commit.
    pub sha: String,
    /// The build time in UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub built_at: String,
    /// The subjects of the merge commits since the previous package.
    pub notes: Vec<String>,
    /// The package folder. `None`: the release on GitHub; `Install` downloads it first.
    pub package: Option<PathBuf>,
}

/// A program that runs now, for the warning `F8 clash` of the row `Key`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningProgram {
    /// Executable file name, for example `cs2.exe`.
    pub exe: String,
    /// True when the program has a visible top-level window.
    pub window: bool,
}

/// The scan for the index of Settings > Games: the command `scan_games`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameScan {
    /// The installed games, sorted by name (`fn8_games::scan`).
    pub games: Vec<fn8_games::Game>,
    /// The entries of `games.folders` that fn8 cannot open now: a drive that is not connected,
    /// or a folder that is gone. Their games come back with the drive.
    pub missing_folders: Vec<PathBuf>,
}

/// A program for the menu `Add game`: it has a window now, and fn8 does not record it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameProgram {
    /// Executable file name, for example `PathOfExile.exe`.
    pub exe: String,
    /// The full path of the program.
    pub path: PathBuf,
}

/// An active microphone (capture endpoint), for the `Mic device` setting.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputDevice {
    /// Endpoint ID, the value of `audio.microphone_device`.
    pub id: String,
    /// Full Windows name, for example `Sonar - Microphone (SteelSeries Sonar Virtual Audio
    /// Device)`.
    pub name: String,
    /// True for the Windows default input device.
    pub is_default: bool,
}

impl From<fn8_audio::InputDevice> for InputDevice {
    fn from(device: fn8_audio::InputDevice) -> Self {
        let fn8_audio::InputDevice {
            id,
            name,
            is_default,
        } = device;
        InputDevice {
            id,
            name,
            is_default,
        }
    }
}

/// Disk usage summary for the clip folder shown in the library storage bar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageUsage {
    /// Total bytes occupied by clips in the library.
    pub used_bytes: u64,
    /// Configured storage cap in bytes, or `None` when no cap is set.
    pub cap_bytes: Option<u64>,
    /// Number of clips currently in the library.
    pub clip_count: usize,
    /// Root folder where clips are stored (also used for Tauri asset protocol scope).
    pub clip_folder: PathBuf,
}

/// Export size target chosen on the trim and export screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExportTarget {
    /// Keep the source quality: no size limit.
    Original,
    /// Fit inside the Discord free upload limit (20,000,000 bytes).
    #[serde(rename = "fit_20mb")]
    Fit20Mb,
    /// Fit inside the Discord Nitro Basic upload limit (50,000,000 bytes).
    #[serde(rename = "fit_50mb")]
    Fit50Mb,
    /// Fit inside a user-specified decimal byte limit, with the fields `Resolution` and
    /// `FPS` of the `Custom` target.
    Custom {
        /// Target file size limit in bytes (1 MB = 1,000,000 bytes).
        limit_bytes: u64,
        /// The field `Resolution`: a fixed output height (720, 1080, 1440 or 2160), never
        /// above the source. `None`: `Auto`, the size budget picks the height.
        #[serde(default)]
        max_height: Option<u32>,
        /// The field `FPS`: the highest output frame rate. `None`: the frame rate of the
        /// settings.
        #[serde(default)]
        max_fps: Option<u32>,
    },
    /// A fixed video bitrate and no size limit: the `Custom` target with the size mode
    /// `Bitrate` (Advanced mode).
    Bitrate {
        /// Video bitrate in bits per second.
        video_bitrate: u32,
        /// The field `Resolution`, as in [`ExportTarget::Custom`].
        #[serde(default)]
        max_height: Option<u32>,
        /// The field `FPS`, as in [`ExportTarget::Custom`].
        #[serde(default)]
        max_fps: Option<u32>,
    },
    /// Constant quality 1 to 100 (100 = best) and no size limit: the `Custom` target with the
    /// size mode `Quality` (Advanced mode).
    Quality {
        /// Quality 1 to 100.
        quality: u8,
        /// The field `Resolution`, as in [`ExportTarget::Custom`].
        #[serde(default)]
        max_height: Option<u32>,
        /// The field `FPS`, as in [`ExportTarget::Custom`].
        #[serde(default)]
        max_fps: Option<u32>,
    },
}

impl ExportTarget {
    /// Return the byte limit for this target, or `None` for a target without one
    /// ([`ExportTarget::Original`], [`ExportTarget::Bitrate`], [`ExportTarget::Quality`]).
    pub const fn limit_bytes(self) -> Option<u64> {
        match self {
            ExportTarget::Original
            | ExportTarget::Bitrate { .. }
            | ExportTarget::Quality { .. } => None,
            ExportTarget::Fit20Mb => Some(DISCORD_FREE_LIMIT_BYTES),
            ExportTarget::Fit50Mb => Some(DISCORD_NITRO_BASIC_LIMIT_BYTES),
            ExportTarget::Custom { limit_bytes, .. } => Some(limit_bytes),
        }
    }

    /// The limit of the clip that an export to this target makes from a source with the limit
    /// `source_limit`: `Original` keeps the limit of the source, `Bitrate` and `Quality` make a
    /// clip with no limit.
    pub const fn clip_limit(self, source_limit: Option<u64>) -> Option<u64> {
        match self {
            ExportTarget::Original => source_limit,
            other => other.limit_bytes(),
        }
    }

    /// The target of a `Save` for a clip with no export yet (`copy_clip`): the Fit target of
    /// the limit of the clip (`Custom` for another limit), else `Fit 20 MB`.
    pub const fn for_limit(limit_bytes: Option<u64>) -> Self {
        match limit_bytes {
            None | Some(DISCORD_FREE_LIMIT_BYTES) => ExportTarget::Fit20Mb,
            Some(DISCORD_NITRO_BASIC_LIMIT_BYTES) => ExportTarget::Fit50Mb,
            Some(limit_bytes) => ExportTarget::Custom {
                limit_bytes,
                max_height: None,
                max_fps: None,
            },
        }
    }

    /// The target of the export engine and the encode settings of the job. `settings` comes
    /// from the config (`ExportSettings::from(&config.clip_encode())`). The targets `Original`,
    /// `Fit 20 MB` and `Fit 50 MB` use it as it is. The `Custom`, `Bitrate` and `Quality`
    /// targets set its resolution (`max_height`, `None` is `Auto`) and, with `max_fps`, its
    /// frame rate, so the field `Resolution` has the meaning of the setting: a fixed size at
    /// the highest frame rate, never larger than the source.
    pub fn to_export(
        self,
        settings: &ExportSettings,
    ) -> (fn8_export::ExportTarget, ExportSettings) {
        let fit = |limit_bytes, max_height, max_fps| fn8_export::ExportTarget::Fit {
            limit_bytes,
            max_height,
            max_fps,
        };
        let (target, fields) = match self {
            ExportTarget::Original => (fn8_export::ExportTarget::Original, None),
            ExportTarget::Fit20Mb => (fit(DISCORD_FREE_LIMIT_BYTES, None, None), None),
            ExportTarget::Fit50Mb => (fit(DISCORD_NITRO_BASIC_LIMIT_BYTES, None, None), None),
            ExportTarget::Custom {
                limit_bytes,
                max_height,
                max_fps,
            } => (
                fit(limit_bytes, max_height, max_fps),
                Some((max_height, max_fps)),
            ),
            ExportTarget::Bitrate {
                video_bitrate,
                max_height,
                max_fps,
            } => (
                fn8_export::ExportTarget::Bitrate { video_bitrate },
                Some((max_height, max_fps)),
            ),
            ExportTarget::Quality {
                quality,
                max_height,
                max_fps,
            } => (
                fn8_export::ExportTarget::Quality { quality },
                Some((max_height, max_fps)),
            ),
        };
        let mut settings = settings.clone();
        if let Some((height, fps)) = fields {
            settings.rule.resolution = fixed_resolution(height);
            if let Some(fps) = fps {
                settings.rule.max_fps = fps.clamp(1, MAX_FPS);
            }
        }
        (target, settings)
    }
}

/// The [`Resolution`] of the field `Resolution`: `None` and a height that is not one of the 4
/// fixed heights are `Auto` (a `Custom` target still caps the source at that height).
fn fixed_resolution(height: Option<u32>) -> Resolution {
    match height {
        Some(720) => Resolution::P720,
        Some(1080) => Resolution::P1080,
        Some(1440) => Resolution::P1440,
        Some(2160) => Resolution::P2160,
        _ => Resolution::Auto,
    }
}

/// Parameters required to predict output format and file size before exporting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportPredictionRequest {
    /// Source clip width in pixels.
    pub source_width: u32,
    /// Source clip height in pixels.
    pub source_height: u32,
    /// Source clip frame rate in frames per second.
    pub source_fps: u32,
    /// Source clip total file size in bytes.
    pub source_bytes: u64,
    /// Source clip total duration in milliseconds.
    pub source_duration_ms: u32,
    /// The edits of the editor, in clip times. The whole clip: `ClipEdits::new`.
    pub edits: ClipEdits,
    /// Desired export size target.
    pub target: ExportTarget,
    /// Audio track bitrate in bits per second.
    pub audio_bitrate: u32,
    /// True for "Save copy": a keyframe copy (`fn8_export::ExportMode::KeyframeCopy`), which
    /// needs `ClipEdits::is_cuts_only` edits. False: a re-encode.
    pub keyframe_copy: bool,
}

/// Predicted export size, output video format, length and time: the plan of
/// `fn8_export::plan_source`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportPrediction {
    /// The export target that was evaluated.
    pub target: ExportTarget,
    /// Length of the export in milliseconds, after the cuts and the speed of each part.
    pub output_ms: u32,
    /// Active size limit in bytes, or `None` for a target without one (Original, Bitrate,
    /// Quality).
    pub limit_bytes: Option<u64>,
    /// Predicted output file size in bytes.
    pub predicted_bytes: u64,
    /// Target video bitrate in bits per second, or `None` if nothing remains for video.
    pub video_bitrate: Option<u32>,
    /// Audio bitrate in bits per second.
    pub audio_bitrate: u32,
    /// Selected output resolution (after the crop), frame rate, and quality floor flag.
    pub output: OutputFormat,
    /// Whether `predicted_bytes` is at or below `limit_bytes` (always true without a limit).
    pub fits_limit: bool,
    /// Estimated time of the export in milliseconds on an RTX 4070 class GPU. Smooth adds
    /// the RIFE time.
    pub estimated_ms: u32,
}

/// Request to export a clip with its edits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportRequest {
    /// Path to the source clip.
    pub clip_path: PathBuf,
    /// The edits of the editor. The export applies each of them.
    pub edits: ClipEdits,
    /// Desired size target.
    pub target: ExportTarget,
    /// Whether to copy the exported file to the clipboard after export finishes.
    pub copy_to_clipboard: bool,
    /// Whether to perform an instant keyframe copy (no re-encode).
    pub keyframe_copy: bool,
    /// `Save` (the edited version of the clip) or `Save as new` (a new clip). A request
    /// without the field is `Save as new`.
    #[serde(default)]
    pub output: ExportOutput,
}

/// The state of a job of the export queue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExportState {
    /// The job waits for the jobs before it.
    Queued,
    /// The job exports now.
    Running {
        /// Encoded length of the export in milliseconds. For a subtitles job: the part of the
        /// whole job that is done, in clip time (both parts together, section 22.11 rule 8).
        done_ms: u32,
        /// Length of the export in milliseconds, after the cuts and the speed. For a
        /// subtitles job: the clip length.
        total_ms: u32,
        /// The part of a subtitles job that runs now (`TRANSCRIBING` or `SPLITTING VOICES`,
        /// `24.1/30.0 s · Discord`). `None` for an export.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<SubtitlesStep>,
    },
    /// The export is in the library.
    Done {
        /// The card that shows the result: for `Save` the source clip with its new edited
        /// version (the facts of the card are the facts of the render), for `Save as new` the
        /// new clip. Boxed: the card is much larger than the other states.
        clip: Box<LibraryClip>,
        /// True when fn8 put the new clip on the clipboard: the request asked for it and no
        /// later job with a copy ran or waited at the end of this job (the copy rule), or the
        /// clipboard swap of a `Save` replaced the original of the clip there.
        copied: bool,
    },
    /// The export failed. The source clip did not change.
    Failed {
        /// The error text, as the export command gave it before the queue.
        error: String,
    },
    /// The user cancelled the job, or the app exited. No file remains.
    Cancelled,
    /// A subtitles job is done (WP-SB2): the transcript is stored with the clip.
    Transcribed {
        /// The lines that the model found. 0: `No speech`.
        lines: u32,
        /// True when the job wrote the subtitles into the stored edits of the clip. False:
        /// no speech, or the clip had subtitles already (an automatic job, or `Start` that
        /// does not replace).
        written: bool,
        /// The voice split of the job (WP-SB4). `None`: no split ran (no voice model, or a
        /// clip with no `Discord`, `Mix` or `Mic` track to split).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        split: Option<SplitSummary>,
    },
}

/// The part of a subtitles job that runs (`design/v2/spec.md` section 22.11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitlesStep {
    /// `transcribing` or `splitting`.
    pub step: JobStep,
    /// The track that the part reads now.
    pub track: VoiceTrack,
    /// The clip time of that track that is done.
    pub done_ms: u32,
    /// The clip length.
    pub total_ms: u32,
}

/// What a voice split found (the end of a subtitles job or a `Split voices` job).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitSummary {
    /// The speakers of the clip after the split, the owner included.
    pub speakers: u32,
    /// The voices that the split found before the limit (`Speaker limit` above 6, 7 in
    /// `Mix`).
    pub voices_found: u32,
    /// The speakers that got the name of a stored voice (`Recognized`).
    pub recognized: u32,
}

impl ExportState {
    /// True when the job ended: done, failed or cancelled.
    pub const fn is_finished(&self) -> bool {
        matches!(
            self,
            ExportState::Done { .. }
                | ExportState::Failed { .. }
                | ExportState::Cancelled
                | ExportState::Transcribed { .. }
        )
    }
}

/// One job of the export queue: the command `export_jobs` and the event [`UiEvent::Exports`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueuedExport {
    /// The ID that `queue_export` returned. IDs start at 1 and grow.
    pub id: u64,
    /// The source clip.
    pub clip_path: PathBuf,
    /// The size target of the request.
    pub target: ExportTarget,
    /// True for "Save copy" (a keyframe copy).
    pub keyframe_copy: bool,
    /// `Save` or `Save as new`.
    pub output: ExportOutput,
    /// Where the job is now.
    pub state: ExportState,
    /// When the job joined the queue, in Unix milliseconds.
    pub added_unix_ms: i64,
    /// True after `Run now`: the job starts also while a game records with `Wait for game` on.
    pub run_now: bool,
    /// What the job does: an export, or a subtitles job from the editor or from `Auto
    /// subtitles`. For a subtitles job, `target`, `keyframe_copy` and `output` have no
    /// meaning (`fit_20mb`, false, `save`), and `Running` counts clip time of the sound.
    #[serde(default)]
    pub kind: JobKind,
}

/// What a job of the queue does (WP-SB2, `design/v2/spec.md` section 18.12).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    /// An export (`Save`, `Save as new`, a copy).
    #[default]
    Export,
    /// A subtitles job from the editor (`Start`, U). Target text
    /// `Subtitles`.
    Subtitles,
    /// A subtitles job of `Auto subtitles` after a save with F8. Target text `Auto
    /// subtitles`. It starts only while no game records and no other job runs or waits, `Run
    /// now` does not start it, and it does not keep the app open.
    AutoSubtitles,
    /// `Split voices` (WP-SB4, `design/v2/spec.md` section 22.11 rule 3): the voice split of
    /// a clip with subtitles again, on the lines of its edits. Target text `Split voices`.
    /// It waits for the game as a job from the editor.
    SplitVoices,
}

/// A subtitles job for the queue (the command `start_subtitles`, `Start` of the tab
/// `Subtitles`). The stored transcript gives the lines back without a model run, and a job
/// writes only into a clip without subtitles.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitlesRequest {
    /// The clip.
    pub clip_path: PathBuf,
}

/// The answer of `start_subtitles`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SubtitlesStart {
    /// The stored transcript gave the lines at once, with no model run (section 18.3 rule
    /// 4). `edits`: the stored edits of the clip with the subtitles.
    Transcript {
        /// The new stored edits.
        edits: Box<ClipEdits>,
    },
    /// A subtitles job is in the queue (a new one, or the one of this clip that waits or
    /// runs already).
    Queued {
        /// The job ID.
        id: u64,
    },
}

/// A change of the speakers in the editor (the command `edit_speakers`, `design/v2/spec.md`
/// sections 22.6 and 22.7). Each change is 1 step of `Undo`: the command returns the new
/// edits and stores nothing; the editor stores them with `set_clip_edits`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpeakerChange {
    /// The keys 1 to 7, a cell of the tools row, a drag to a lane: the lines go to the
    /// speaker `speaker`. The first free number makes a new speaker; the number of the own
    /// speaker makes the line sure.
    MoveLines {
        /// The indexes of the lines in `Subtitles::lines`.
        lines: Vec<usize>,
        /// 1 to 7.
        speaker: u8,
    },
    /// `New`: the lines go to a new speaker with the first free number.
    NewSpeaker {
        /// The indexes of the lines.
        lines: Vec<usize>,
    },
    /// `Merge into`: each line of `from` goes to `into`, and `from` goes away.
    Merge {
        /// The speaker that goes away.
        from: u8,
        /// The speaker that stays, with its name, color and hidden state.
        into: u8,
    },
    /// `Split` (Shift+Enter) at the word `word`: both lines keep the speaker, and the second
    /// line is the selected line.
    SplitLine {
        /// The index of the line.
        line: usize,
        /// The index of the first word of the second line (1 or more).
        word: usize,
    },
    /// A name that the user typed (empty: `Speaker` and the number again). For speaker 1 of
    /// a clip with a `Mic` track it changes `subtitles.own_name`. With `Remember voices` on,
    /// a speaker with a voice print gets the stored voice of that name (a new one when no
    /// voice has it).
    Rename {
        /// 1 to 7.
        speaker: u8,
        /// The name, at most 24 characters.
        name: String,
    },
    /// A stored voice from the list below the name (`This speaker is Lena`).
    TakeVoice {
        /// 1 to 7.
        speaker: u8,
        /// The ID of the voice (`VoiceInfo::id`).
        voice: String,
    },
    /// `Not Mira`: the name and the voice go away, and that voice does not name this speaker
    /// in this clip again.
    NotVoice {
        /// 1 to 7.
        speaker: u8,
    },
    /// `Hide` or `Show` (H).
    Hide {
        /// 1 to 7.
        speaker: u8,
        /// True: the lines do not show on the picture and in the export.
        hidden: bool,
    },
    /// `Show only` (Shift+H); a second press shows each speaker.
    ShowOnly {
        /// 1 to 7.
        speaker: u8,
    },
    /// The color of the speaker: a swatch, the hex field or the wheel.
    Color {
        /// 1 to 7.
        speaker: u8,
        /// `#RRGGBB`.
        color: String,
    },
}

/// The answer of `edit_speakers`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpeakerEdit {
    /// The edits after the change. Not stored yet.
    pub edits: ClipEdits,
    /// The line to select after the change (a moved line, the second line of a split), or
    /// `None`: the selection does not change.
    pub line: Option<usize>,
}

/// A graphics card of the PC for the row `GPU` of Settings > Clip (the command `list_gpus`).
/// fn8 opens no encoder for the list: the encoders come from the vendor and the name of the
/// card, and from the encoder line of the recorder for the card that records.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuInfo {
    /// The DXGI adapter description, the value of `advanced.gpu`, for example
    /// `AMD Radeon RX 7800 XT`.
    pub name: String,
    /// True when fn8 can record H.264 on the card (NVENC or AMF).
    pub h264: bool,
    /// True when fn8 can record AV1 on the card.
    pub av1: bool,
}

/// Result of deleting a clip through the recycler.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeletedClip {
    /// The deleted clip (its card).
    pub clip: LibraryClip,
    /// True when the backend supports undoing the deletion.
    pub can_undo: bool,
}

/// The key of a key test (the command `test_hotkey`): the save key, the long key or the
/// push-to-talk key (WP-MD5). JSON: `save`, `long`, `talk`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestKey {
    /// The save key (`hotkey.save_vk`).
    Save,
    /// The long key (`hotkey.long_vk`).
    Long,
    /// The push-to-talk key (`audio.push_to_talk_vk`): the test waits for its key-down.
    Talk,
}

/// Result of running a hotkey test press (used in first run and settings).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyTestResult {
    /// True when the configured key was detected.
    pub pressed: bool,
    /// Virtual-key code of the main key that was tested.
    pub vk: u16,
    /// Human-readable label for the key with its modifiers (for example `"F8"`, `"Ctrl+F9"`,
    /// `"Mouse 4"`).
    pub key_name: String,
}

impl HotkeyTestResult {
    /// The result of a test of `chord`.
    pub fn new(chord: KeyChord, pressed: bool) -> HotkeyTestResult {
        HotkeyTestResult {
            pressed,
            vk: chord.vk,
            key_name: chord.label(),
        }
    }
}

/// The decoded sound of one track of the tracks file, for the player of the editor
/// ([`crate::Backend::decode_track`]).
#[derive(Clone, Debug, PartialEq)]
pub struct TrackAudio {
    /// Samples per second.
    pub sample_rate: u32,
    /// The channels of the samples: 1 or 2.
    pub channels: u16,
    /// The clip time of the first sample in milliseconds (the time after the first video
    /// frame).
    pub start_ms: f64,
    /// The total gain of the track in dB in the saved mix: its gain of `Balance`
    /// (`fn8_gain_db_<track>`, 0 when the file has no such key) plus the gain of the mix
    /// (`fn8_gain_db`). The player applies it before the volume of the lane.
    pub gain_db: f64,
    /// Interleaved samples with [`TrackAudio::channels`] channels, full level 1.0.
    pub samples: Vec<f32>,
}

impl TrackAudio {
    /// The size of the header of [`TrackAudio::to_bytes`].
    pub const HEADER_BYTES: usize = 24;

    /// The binary answer of the command `decode_track`, little endian: the sample rate (u32),
    /// the channels (u32), the start in ms (f64), the gain in dB (f64), then the samples
    /// (f32). `ui/src/lib/audio.ts` reads it. JSON would be about 4 times larger.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(Self::HEADER_BYTES + self.samples.len() * 4);
        bytes.extend_from_slice(&self.sample_rate.to_le_bytes());
        bytes.extend_from_slice(&u32::from(self.channels).to_le_bytes());
        bytes.extend_from_slice(&self.start_ms.to_le_bytes());
        bytes.extend_from_slice(&self.gain_db.to_le_bytes());
        for sample in &self.samples {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        bytes
    }
}

/// Compute the predicted export of `req` with `encoding` (the codec and the format order of
/// the profile) and `settings` (`ExportSettings::from(&config.clip_encode())`: resolution,
/// frame rate, floor, audio bitrate, speed, GPU) by [`fn8_export::plan_source`], so the
/// prediction and the export use the same rules: the export length after the speed, the
/// picture after the crop, the profile floors and the export time. The source has one
/// keyframe each whole second (fn8 clips).
///
/// A size target never raises the bitrate above the source bitrate, so
/// "Fit 50 MB" on a 14 MB clip does not make a larger file.
pub fn predict_export_budget(
    req: &ExportPredictionRequest,
    encoding: Encoding,
    settings: &ExportSettings,
) -> Result<ExportPrediction, BackendError> {
    let source = SourceInfo {
        width: req.source_width,
        height: req.source_height,
        fps: req.source_fps,
        duration_ms: req.source_duration_ms,
        bytes: req.source_bytes,
        audio_bitrate: req.audio_bitrate,
        keyframes_ms: Vec::new(),
        // Unknown here: the prediction never assumes a copy of the source.
        codec: None,
    };
    let mode = if req.keyframe_copy {
        ExportMode::KeyframeCopy
    } else {
        ExportMode::Reencode
    };
    let (target, settings) = req.target.to_export(settings);
    let plan = plan_source(&source, &req.edits, target, mode, encoding, &settings)?;
    Ok(ExportPrediction {
        target: req.target,
        output_ms: plan.output_ms,
        limit_bytes: plan.limit_bytes,
        predicted_bytes: plan.predicted_bytes,
        video_bitrate: plan.video_bitrate,
        audio_bitrate: plan.audio_bitrate,
        output: OutputFormat {
            width: plan.width,
            height: plan.height,
            fps: plan.fps,
            below_quality_floor: plan.below_quality_floor,
        },
        fits_limit: plan.fits_limit,
        estimated_ms: plan.estimated_ms,
    })
}

/// The encoding of `profile` for the recorder that sent `status`: H.264 when its encoder line
/// has [`NO_AV1_MARK`] (the GPU has no AV1 encoder), else the codec of the profile.
pub fn profile_encoding(profile: EncodeProfile, status: Option<&Status>) -> Encoding {
    let av1 = !status.is_some_and(|s| s.encoder.contains(NO_AV1_MARK));
    profile.encoding(av1)
}

#[cfg(test)]
mod tests {
    use fn8_types::budget::{DEFAULT_AUDIO_BITRATE, OutputOrder};
    use fn8_types::edit::Speed;
    use fn8_types::media::VideoCodec;

    use super::*;

    /// [`predict_export_budget`] with the `Classic` profile (H.264).
    fn predict(req: &ExportPredictionRequest) -> Result<ExportPrediction, BackendError> {
        predict_export_budget(
            req,
            EncodeProfile::Classic.encoding(true),
            &ExportSettings::default(),
        )
    }

    fn request(target: ExportTarget, source_bytes: u64, end_ms: u32) -> ExportPredictionRequest {
        let mut edits = ClipEdits::new(60_000);
        edits.end_ms = end_ms;
        ExportPredictionRequest {
            source_width: 1920,
            source_height: 1080,
            source_fps: 60,
            source_bytes,
            source_duration_ms: 60_000,
            edits,
            target,
            audio_bitrate: DEFAULT_AUDIO_BITRATE,
            keyframe_copy: false,
        }
    }

    #[test]
    fn fit_targets_never_exceed_their_limit() {
        let targets = [
            ExportTarget::Fit20Mb,
            ExportTarget::Fit50Mb,
            ExportTarget::Custom {
                limit_bytes: 8_000_000,
                max_height: None,
                max_fps: None,
            },
        ];
        for target in targets {
            for end_ms in [1_500, 5_000, 15_000, 30_000, 45_500, 60_000] {
                let p = predict(&request(target, 400_000_000, end_ms)).unwrap();
                let limit = target.limit_bytes().unwrap();
                assert!(
                    p.predicted_bytes <= limit,
                    "{target:?} {end_ms} ms: {} B",
                    p.predicted_bytes
                );
                assert!(p.fits_limit);
            }
        }
    }

    #[test]
    fn fit_uses_the_plan_output_formats() {
        let p = predict(&request(ExportTarget::Fit20Mb, 400_000_000, 30_000)).unwrap();
        assert_eq!(
            (p.output.width, p.output.height, p.output.fps),
            (1600, 900, 60)
        );
        let p = predict(&request(ExportTarget::Fit50Mb, 400_000_000, 30_000)).unwrap();
        assert_eq!(
            (p.output.width, p.output.height, p.output.fps),
            (1920, 1080, 60)
        );
    }

    /// The editor prediction follows the resolution of the config, as the export does.
    #[test]
    fn prediction_follows_the_resolution_of_the_config() {
        let mut req = request(ExportTarget::Fit50Mb, 400_000_000, 30_000);
        (req.source_width, req.source_height) = (2560, 1440);
        let mut config = fn8_types::config::Config::default();
        config.clip.resolution = fn8_types::budget::Resolution::P1080;
        let settings = ExportSettings::from(&config.clip_encode());
        let fluid = EncodeProfile::Fluid.encoding(true);
        let fixed = predict_export_budget(&req, fluid, &settings).unwrap();
        assert_eq!((fixed.output.width, fixed.output.height), (1920, 1080));
        let auto = predict_export_budget(&req, fluid, &ExportSettings::default()).unwrap();
        assert_eq!((auto.output.width, auto.output.height), (2560, 1440));
    }

    #[test]
    fn fit_follows_the_profile_and_the_reported_encoder() {
        let req = request(ExportTarget::Fit20Mb, 400_000_000, 30_000);
        let format = |encoding| {
            let p = predict_export_budget(&req, encoding, &ExportSettings::default()).unwrap();
            (p.output.width, p.output.height, p.output.fps)
        };
        assert_eq!(
            format(EncodeProfile::Fluid.encoding(true)),
            (1920, 1080, 60)
        );
        assert_eq!(
            format(EncodeProfile::Classic.encoding(true)),
            (1600, 900, 60)
        );

        let status = |encoder: &str| Status {
            encoder: encoder.into(),
            ..Status::default()
        };
        let av1 = status("av1_nvenc 1920x1080 60 fps 4.94 Mbps");
        let no_av1 = status("h264_nvenc (no AV1) 1600x900 60 fps 4.94 Mbps");
        assert_eq!(
            profile_encoding(EncodeProfile::Sharp, Some(&av1)),
            Encoding {
                codec: VideoCodec::Av1,
                order: OutputOrder::SizeFirst
            }
        );
        assert_eq!(
            profile_encoding(EncodeProfile::Sharp, Some(&no_av1)),
            Encoding {
                codec: VideoCodec::H264,
                order: OutputOrder::SizeFirst
            }
        );
        assert_eq!(
            profile_encoding(EncodeProfile::Fluid, None).codec,
            VideoCodec::Av1
        );
    }

    #[test]
    fn fit_never_makes_a_larger_file_than_the_source_part() {
        // 14 MB for 60 s: Fit 50 MB of 30 s must stay near 7 MB, at source size.
        let p = predict(&request(ExportTarget::Fit50Mb, 14_000_000, 30_000)).unwrap();
        assert!(p.predicted_bytes <= 7_100_000, "{} B", p.predicted_bytes);
        assert_eq!((p.output.width, p.output.height), (1920, 1080));
    }

    #[test]
    fn custom_caps_height_and_frame_rate() {
        let target = ExportTarget::Custom {
            limit_bytes: 50_000_000,
            max_height: Some(720),
            max_fps: Some(30),
        };
        let p = predict(&request(target, 400_000_000, 30_000)).unwrap();
        assert_eq!(
            (p.output.width, p.output.height, p.output.fps),
            (1280, 720, 30)
        );
        assert!(p.predicted_bytes <= 50_000_000);
    }

    #[test]
    fn a_keyframe_copy_scales_with_the_snapped_trim() {
        let mut r = request(ExportTarget::Original, 40_000_000, 14_600);
        r.keyframe_copy = true;
        let p = predict(&r).unwrap();
        // 14.6 s moves up to the next whole second: 15 s of 60 s.
        assert_eq!(p.output_ms, 15_000);
        assert_eq!(p.predicted_bytes, 10_000_000);
        assert_eq!((p.output.width, p.output.height), (1920, 1080));
        assert!(p.fits_limit);
    }

    #[test]
    fn a_keyframe_copy_of_edits_that_need_a_reencode_is_an_error() {
        let mut r = request(ExportTarget::Original, 40_000_000, 60_000);
        r.keyframe_copy = true;
        r.edits.smooth = true;
        assert!(matches!(predict(&r), Err(BackendError::CopyNeedsReencode)));
        r.keyframe_copy = false;
        assert!(predict(&r).is_ok());
    }

    #[test]
    fn too_small_limit_reports_no_video() {
        let p = predict(&request(
            ExportTarget::Custom {
                limit_bytes: 100_000,
                max_height: None,
                max_fps: None,
            },
            40_000_000,
            60_000,
        ))
        .unwrap();
        assert_eq!(p.video_bitrate, None);
        assert!(!p.fits_limit);
    }

    #[test]
    fn invalid_trims_are_errors() {
        let mut r = request(ExportTarget::Original, 1, 10_000);
        r.edits.start_ms = 10_000;
        assert!(matches!(predict(&r), Err(BackendError::InvalidInput(_))));
        r.edits.start_ms = 0;
        r.edits.end_ms = 60_001;
        assert!(matches!(predict(&r), Err(BackendError::InvalidInput(_))));
        let zero = request(
            ExportTarget::Custom {
                limit_bytes: 0,
                max_height: None,
                max_fps: None,
            },
            1,
            10_000,
        );
        assert!(predict(&zero).is_err());
    }

    #[test]
    fn cuts_predict_only_the_kept_parts() {
        let r = ExportPredictionRequest {
            edits: edited(&[
                (10, false, Speed::Normal),
                (40, true, Speed::Normal),
                (60, false, Speed::Normal),
            ]),
            ..request(ExportTarget::Fit20Mb, 400_000_000, 60_000)
        };
        let cuts = predict(&r).unwrap();
        let trim = predict(&request(ExportTarget::Fit20Mb, 400_000_000, 30_000)).unwrap();
        assert_eq!(cuts.output_ms, 30_000);
        assert_eq!(cuts.predicted_bytes, trim.predicted_bytes);
        assert_eq!(cuts.output, trim.output);
    }

    /// Edits of a 60 s clip: `parts` as (end in s, removed, speed), from 0.
    fn edited(parts: &[(u32, bool, Speed)]) -> ClipEdits {
        let mut edits = ClipEdits::new(60_000);
        let mut start_ms = 0;
        edits.parts = parts
            .iter()
            .map(|&(end_s, removed, speed)| {
                let part = fn8_types::edit::Part {
                    start_ms,
                    end_ms: end_s * 1000,
                    removed,
                    speed,
                };
                start_ms = part.end_ms;
                part
            })
            .collect();
        edits
    }

    #[test]
    fn speed_changes_the_predicted_length_and_size() {
        let with = |edits: ClipEdits, target| {
            predict(&ExportPredictionRequest {
                edits,
                ..request(target, 60_000_000, 60_000)
            })
            .unwrap()
        };
        // 8 Mbit/s of streams plus 1 KB/s of MP4 overhead.
        let original_bytes = |seconds: u64| seconds * 1_001_000;
        // 20 s at 1x + 20 s at 0.5x + 20 s removed: 20 + 40 s.
        let slow = edited(&[
            (20, false, Speed::Normal),
            (40, false, Speed::Half),
            (60, true, Speed::Normal),
        ]);
        let p = with(slow, ExportTarget::Original);
        assert_eq!(p.output_ms, 60_000);
        assert_eq!(p.predicted_bytes, original_bytes(60));
        let fast = edited(&[(40, false, Speed::Double), (60, true, Speed::Normal)]);
        let p = with(fast, ExportTarget::Original);
        assert_eq!(p.output_ms, 20_000);
        assert_eq!(p.predicted_bytes, original_bytes(20));
        // Longer than the clip: 30 s at 0.5x + 30 s at 1x = 90 s, at the same bitrate.
        let longer = edited(&[(30, false, Speed::Half), (60, false, Speed::Normal)]);
        let p = with(longer.clone(), ExportTarget::Original);
        assert_eq!(p.output_ms, 90_000);
        assert_eq!(p.predicted_bytes, original_bytes(90));
        let fit = with(longer, ExportTarget::Fit20Mb);
        assert_eq!(fit.output_ms, 90_000);
        assert!(fit.predicted_bytes <= 20_000_000 && fit.fits_limit);
    }

    #[test]
    fn the_crop_predicts_the_crop_width_with_the_same_bits_per_pixel() {
        let mut edits = ClipEdits::new(60_000);
        edits.crop_9x16 = Some(0.5);
        let p = predict(&ExportPredictionRequest {
            edits,
            ..request(ExportTarget::Original, 48_000_000, 60_000)
        })
        .unwrap();
        assert_eq!((p.output.width, p.output.height), (608, 1080));
        // The video keeps 608/1920 of its bitrate, the audio all of it.
        let video = (6_400_000.0 - f64::from(DEFAULT_AUDIO_BITRATE)) * 608.0 / 1920.0;
        let expected = (video + f64::from(DEFAULT_AUDIO_BITRATE)) * 60.0 / 8.0 + 60_000.0;
        assert!(
            (p.predicted_bytes as f64 - expected).abs() < 1_000.0,
            "{} B, expected {expected}",
            p.predicted_bytes
        );
    }

    #[test]
    fn smooth_adds_the_rife_time_to_the_estimate() {
        let mut smooth = request(ExportTarget::Fit20Mb, 400_000_000, 30_000);
        let plain = predict(&smooth).unwrap();
        smooth.edits.smooth = true;
        let with_smooth = predict(&smooth).unwrap();
        assert_eq!(with_smooth.output, plain.output);
        // About 3 min for 30 s of 1080p60 (fn8-export measurement), against seconds without.
        assert!(plain.estimated_ms < 20_000, "{} ms", plain.estimated_ms);
        assert!(
            with_smooth.estimated_ms > 120_000,
            "{} ms",
            with_smooth.estimated_ms
        );
    }

    #[test]
    fn invalid_edits_are_invalid_input() {
        let req = ExportPredictionRequest {
            edits: edited(&[(60, true, Speed::Normal)]),
            ..request(ExportTarget::Fit20Mb, 1, 60_000)
        };
        assert!(matches!(predict(&req), Err(BackendError::InvalidInput(_))));
    }

    #[test]
    fn export_target_wire_names() {
        let names: Vec<String> = [
            ExportTarget::Original,
            ExportTarget::Fit20Mb,
            ExportTarget::Fit50Mb,
            ExportTarget::Bitrate {
                video_bitrate: 20_000_000,
                max_height: None,
                max_fps: None,
            },
            ExportTarget::Quality {
                quality: 80,
                max_height: Some(1080),
                max_fps: Some(60),
            },
        ]
        .iter()
        .map(|t| serde_json::to_string(t).unwrap())
        .collect();
        assert_eq!(
            names,
            [
                r#"{"kind":"original"}"#,
                r#"{"kind":"fit_20mb"}"#,
                r#"{"kind":"fit_50mb"}"#,
                r#"{"kind":"bitrate","video_bitrate":20000000,"max_height":null,"max_fps":null}"#,
                r#"{"kind":"quality","quality":80,"max_height":1080,"max_fps":60}"#,
            ]
        );
    }

    /// A 1440p60 source, 30 s of it.
    fn source_1440p(target: ExportTarget) -> ExportPredictionRequest {
        let mut req = request(target, 400_000_000, 30_000);
        (req.source_width, req.source_height) = (2560, 1440);
        req
    }

    #[test]
    fn the_resolution_field_of_custom_is_a_fixed_height_at_the_highest_frame_rate() {
        let fluid = EncodeProfile::Fluid.encoding(true);
        let custom = |max_height| ExportTarget::Custom {
            limit_bytes: 20_000_000,
            max_height,
            max_fps: None,
        };
        // 1080p in 20 MB for 30 s: 1920 x 1080 at 60 fps, never the 30 fps of `Auto`.
        let fixed = predict_export_budget(
            &source_1440p(custom(Some(1080))),
            fluid,
            &ExportSettings::default(),
        )
        .unwrap();
        assert_eq!(
            (fixed.output.width, fixed.output.height, fixed.output.fps),
            (1920, 1080, 60)
        );
        // `Auto` in the field is the ladder, also when the setting is a fixed height.
        let mut config = fn8_types::config::Config::default();
        config.clip.resolution = Resolution::P720;
        let settings = ExportSettings::from(&config.clip_encode());
        let auto = predict_export_budget(&source_1440p(custom(None)), fluid, &settings).unwrap();
        assert_eq!((auto.output.height, auto.output.fps), (1080, 60));
        // `Fit 20 MB` uses the setting.
        let fit =
            predict_export_budget(&source_1440p(ExportTarget::Fit20Mb), fluid, &settings).unwrap();
        assert_eq!((fit.output.width, fit.output.height), (1280, 720));
        // A fixed height above the source keeps the source.
        let small = request(custom(Some(2160)), 400_000_000, 30_000);
        let kept = predict_export_budget(&small, fluid, &ExportSettings::default()).unwrap();
        assert_eq!((kept.output.width, kept.output.height), (1920, 1080));
    }

    #[test]
    fn bitrate_and_quality_targets_have_no_limit() {
        let fluid = EncodeProfile::Fluid.encoding(true);
        let bitrate = ExportTarget::Bitrate {
            video_bitrate: 20_000_000,
            max_height: None,
            max_fps: None,
        };
        let p = predict_export_budget(&source_1440p(bitrate), fluid, &ExportSettings::default())
            .unwrap();
        assert_eq!(p.limit_bytes, None);
        assert_eq!(p.video_bitrate, Some(20_000_000));
        assert!(p.fits_limit);
        // 30 s of 20 Mbps video and the default audio bitrate, plus 1 KB/s.
        assert_eq!(
            p.predicted_bytes,
            (20_000_000 + u64::from(DEFAULT_AUDIO_BITRATE)) * 30 / 8 + 30_000
        );
        let quality = ExportTarget::Quality {
            quality: 80,
            max_height: Some(1080),
            max_fps: Some(30),
        };
        let q = predict_export_budget(&source_1440p(quality), fluid, &ExportSettings::default())
            .unwrap();
        assert_eq!(q.limit_bytes, None);
        assert_eq!(
            (q.output.width, q.output.height, q.output.fps),
            (1920, 1080, 30)
        );
        // The estimate of fn8_export: 0.1 bits per pixel at quality 80.
        assert_eq!(q.video_bitrate, Some(6_220_800));
        // The clip that each target makes: Original keeps the limit of its source.
        assert_eq!(quality.clip_limit(Some(20_000_000)), None);
        assert_eq!(bitrate.clip_limit(Some(20_000_000)), None);
        assert_eq!(
            ExportTarget::Original.clip_limit(Some(20_000_000)),
            Some(20_000_000)
        );
        assert_eq!(ExportTarget::Fit50Mb.clip_limit(None), Some(50_000_000));
    }
}

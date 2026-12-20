//! Backend trait and in-memory mock implementation for `fn8-ui`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use fn8_library::{EditedVersion, Render, edited_path, is_edited_path};
use fn8_subtitles::{
    Exclusion, JobProgress, JobStep, ModelState, RawSegment, SplitInput, VoiceCandidate, VoiceStore,
};
use fn8_types::budget::DISCORD_FREE_LIMIT_BYTES;
use fn8_types::clip::ClipMeta;
use fn8_types::config::{BufferMode, Config, KeyChord, SizeRule};
use fn8_types::edit::{ClipEdits, SubtitleLine, SubtitleWord, Transcript, VoiceSplit, VoiceTrack};
use fn8_types::events::RecorderState;
use fn8_types::ipc::Status;
use fn8_types::tracks::{LEVEL_FLOOR_DB, TrackId, TrackInfo};

use crate::clipboard::{FileClipboard, swap_original};
use crate::config_store::{parse_config, read_config_file, update_config_toml, write_config_file};
use crate::error::BackendError;
use crate::export_queue::{ExportTask, SubtitlesTask};
use crate::highlights::{ClipHighlight, HighlightGame, HighlightsUsage};
use crate::types::{
    ClipFilter, DeletedClip, ExportOutput, ExportPrediction, ExportPredictionRequest,
    ExportRequest, ExportTarget, GameProgram, GameScan, GpuInfo, HotkeyTestResult, InputDevice,
    LibraryClip, RunningProgram, StorageUsage, TestKey, TrackAudio, UiEvent, predict_export_budget,
    profile_encoding,
};

/// Abstraction for deleting a clip without permanent removal (Recycle Bin in production,
/// recording fake in tests and mock mode).
pub trait Recycler: Send + Sync {
    /// Send the file at `path` to the recycler.
    fn recycle(&self, path: &Path) -> std::io::Result<()>;

    /// Bring the file that [`Recycler::recycle`] took for `path` back to `path`.
    fn restore(&self, path: &Path) -> std::io::Result<()>;
}

/// Receives the [`UiEvent`]s of a backend. The app sends them to the window.
pub type EventSink = Arc<dyn Fn(UiEvent) + Send + Sync>;

/// Fake recycler that records deleted paths in memory without touching the OS Recycle Bin.
#[derive(Debug, Default)]
pub struct RecordingRecycler {
    recycled: Mutex<Vec<PathBuf>>,
    restored: Mutex<Vec<PathBuf>>,
}

impl RecordingRecycler {
    /// Create an empty recording recycler.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return all paths passed to [`Recycler::recycle`] so far.
    pub fn recycled_paths(&self) -> Vec<PathBuf> {
        self.recycled
            .lock()
            .expect("recording recycler mutex poisoned")
            .clone()
    }

    /// Return all paths passed to [`Recycler::restore`] so far.
    pub fn restored_paths(&self) -> Vec<PathBuf> {
        self.restored
            .lock()
            .expect("recording recycler mutex poisoned")
            .clone()
    }
}

impl Recycler for RecordingRecycler {
    fn recycle(&self, path: &Path) -> std::io::Result<()> {
        self.recycled
            .lock()
            .expect("recording recycler mutex poisoned")
            .push(path.to_path_buf());
        Ok(())
    }

    fn restore(&self, path: &Path) -> std::io::Result<()> {
        self.restored
            .lock()
            .expect("recording recycler mutex poisoned")
            .push(path.to_path_buf());
        Ok(())
    }
}

/// Operations required by the `fn8-ui` screens.
///
/// [`MockBackend`] has sample data. [`crate::RealBackend`] uses the clip
/// library, the config file, the clipboard, the Recycle Bin and the recorder pipe.
pub trait Backend: Send + Sync {
    /// Fetch the current recorder status. `None`: the recorder is not running.
    fn status(&self) -> Result<Option<Status>, BackendError>;

    /// Turn the recorder buffer on or off and return the updated status.
    fn set_buffer(&self, on: bool) -> Result<Status, BackendError>;

    /// Select the state of the buffer (`Off`, `Auto`, `On`) and return the updated status
    /// (`Request::SetBufferMode`; the 3 cells of `design/v2/spec.md` section 21.8).
    fn set_buffer_mode(&self, mode: BufferMode) -> Result<Status, BackendError>;

    /// Ask the recorder to save the current ring buffer immediately.
    fn save_now(&self) -> Result<(), BackendError>;

    /// Run a key test for `key`: the save key, the long key, the push-to-talk key or the mark
    /// key. The recorder takes the next press of that key as the test press (for the
    /// push-to-talk key: its next key-down).
    fn test_hotkey(&self, key: TestKey) -> Result<HotkeyTestResult, BackendError>;

    /// Return whether the first-run wizard should be shown.
    fn is_first_run(&self) -> Result<bool, BackendError>;

    /// Finish the first-run wizard by persisting the chosen Discord upload size limit.
    fn complete_first_run(&self, limit_bytes: u64) -> Result<Config, BackendError>;

    /// List clips matching `filter`, in the order of `filter.sort`: one card for each clip
    /// ([`LibraryClip`]).
    fn list_clips(&self, filter: &ClipFilter) -> Result<Vec<LibraryClip>, BackendError>;

    /// The card of the clip at `path`: its original with its edited version and the target
    /// of its last export.
    fn clip(&self, path: &Path) -> Result<LibraryClip, BackendError>;

    /// Return clip folder usage and configured storage cap.
    fn storage_usage(&self) -> Result<StorageUsage, BackendError>;

    /// Root folder where clips are stored (for the asset protocol scope), without scanning
    /// the folder or querying SQLite.
    fn clip_folder(&self) -> PathBuf {
        self.storage_usage()
            .map(|usage| usage.clip_folder)
            .unwrap_or_default()
    }

    /// Start the session's folder scan on a low-priority background thread after the window
    /// opens, emitting [`UiEvent::LibraryChanged`] only when clips were added or removed.
    fn scan_library_in_background(&self) {}

    /// Toggle or set the favorite flag on the clip at `path`.
    fn set_favorite(&self, path: &Path, favorite: bool) -> Result<LibraryClip, BackendError>;

    /// Set or clear the user-facing display title on the clip at `path`.
    fn set_title(&self, path: &Path, title: Option<String>) -> Result<LibraryClip, BackendError>;

    /// Rename the clip file stem (without extension) and return the updated card. Its tracks
    /// file and its edited version get the same name.
    fn rename_clip(&self, path: &Path, new_stem: &str) -> Result<LibraryClip, BackendError>;

    /// Remove a clip (its original, its tracks file and its edited version) by sending it
    /// through the configured [`Recycler`].
    fn delete_clip(&self, path: &Path) -> Result<DeletedClip, BackendError>;

    /// Bring back a clip that [`Backend::delete_clip`] removed in this session, with its
    /// edited version.
    fn undo_delete(&self, path: &Path) -> Result<LibraryClip, BackendError>;

    /// Put the clips at `paths` onto the clipboard in one `CF_HDROP`, so one Ctrl+V in Discord
    /// attaches all of them. Each clip goes as its current version
    /// ([`LibraryClip::current_file`]).
    fn copy_to_clipboard(&self, paths: &[PathBuf]) -> Result<(), BackendError>;

    /// Check that each path is a library clip and return the files to drag out: the current
    /// version of each clip. The Tauri command runs the OS drag (copy effect only) with these
    /// files.
    fn start_drag(&self, paths: &[PathBuf]) -> Result<Vec<PathBuf>, BackendError>;

    /// Show `path` in File Explorer: a folder opens, a file opens its folder
    /// with the file selected.
    fn open_folder(&self, path: &Path) -> Result<(), BackendError>;

    /// The cap meter and `Expires next` of the list `Highlights` (`design/v2/spec.md` section
    /// 20.5).
    fn highlights_usage(&self) -> Result<HighlightsUsage, BackendError>;

    /// `Keep` (K): the clip of the list `Highlights` at `path` moves to the list `Clips`
    /// (`fn8_library::Library::keep`). Returns the card at its new path. Works while the
    /// editor or a job holds the file ([`crate::highlights::ClipHolds`]).
    fn keep_clip(&self, path: &Path) -> Result<LibraryClip, BackendError>;

    /// `Undo` of `Keep`: the kept clip at `path` goes back into the list `Highlights`
    /// (`fn8_library::Library::unkeep`). Returns the card at its new path.
    fn unkeep_clip(&self, path: &Path) -> Result<LibraryClip, BackendError>;

    /// The user selected the clip at `path` (spec section 20.3, rule 7): no newer clip
    /// replaces it from now on. [`BackendError::NotFound`]: the clip is gone (the recorder
    /// replaced or expired it), so its card goes away.
    fn touch_clip(&self, path: &Path) -> Result<(), BackendError>;

    /// The editor opens the clip at `path`: touch it, then hold its file so that the cap and
    /// the replace cannot move it while the editor shows it. Before the editor reads the file.
    fn hold_clip(&self, path: &Path) -> Result<(), BackendError>;

    /// The editor closed the clip at `path`: end its hold.
    fn release_clip(&self, path: &Path);

    /// The games with a detector and their kinds: the rows of Settings > Highlights follow
    /// them.
    fn highlight_games(&self) -> Vec<HighlightGame>;

    /// Read the user configuration.
    fn read_config(&self) -> Result<Config, BackendError>;

    /// Write the user configuration with `toml_edit`, preserving comments and unknown keys.
    fn write_config(&self, config: &Config) -> Result<Config, BackendError>;

    /// Calculate the predicted size, output format, length and export time of a clip with its
    /// edits ([`predict_export_budget`]), with the profile of the config and the AV1 support
    /// that the recorder reported.
    fn predict_export(
        &self,
        request: &ExportPredictionRequest,
    ) -> Result<ExportPrediction, BackendError> {
        let config = self.read_config()?;
        let status = self.status()?;
        predict_export_budget(
            request,
            profile_encoding(config.clip.profile, status.as_ref()),
            &fn8_export::ExportSettings::from(&config.clip_encode()),
        )
    }

    /// Check an export request before it joins the export queue: the clip is in the library,
    /// the edits fit its length, and "Save copy" (a keyframe copy) has only cuts
    /// ([`BackendError::CopyNeedsReencode`]). Writes nothing.
    fn check_export(&self, request: &ExportRequest) -> Result<(), BackendError>;

    /// Run one job of the export queue ([`crate::ExportQueue`]) on its worker thread: export
    /// the clip with its edits (or an instant keyframe copy) with the config of the task, and
    /// store the result: `Save` replaces the edited version of the clip
    /// (`fn8_library::Library::save_edited`), `Save as new` adds a new clip. Both store the
    /// target as the last export target of the source clip. Returns the card of the result
    /// ([`crate::ExportState::Done`]). The queue puts it on the clipboard (the copy rule).
    /// `progress` gets 0.0 to 1.0. When `cancel` becomes true, the export stops within 1 s,
    /// leaves no file and returns [`BackendError::Cancelled`].
    fn run_export(
        &self,
        task: &ExportTask,
        progress: &dyn Fn(f32),
        cancel: &AtomicBool,
    ) -> Result<LibraryClip, BackendError>;

    /// `Original`: the edited version of the clip at `path` goes to the [`Recycler`] and the
    /// card shows the original again. The stored edits stay, so the user can save again. When
    /// the clipboard holds exactly that edited version, the original takes its place; any
    /// other content stays. The queue cancels the `Save` jobs of the clip first
    /// ([`crate::ExportQueue::revert_to_original`]).
    fn revert_to_original(&self, path: &Path) -> Result<LibraryClip, BackendError>;

    /// The clipboard swap (WP-L2): when the clipboard holds exactly the original file of the
    /// clip at `clip` (the copy of F8), put the current version of the clip there. Any other
    /// content stays. True when it wrote.
    fn swap_clipboard(&self, clip: &Path) -> Result<bool, BackendError>;

    /// True when the Smooth export can run: its helper files are present
    /// (`fn8_export::smooth_available`). False: the editor disables the Smooth switch.
    fn smooth_available(&self) -> bool;

    /// The edits of the clip at `path` (`design/v2/spec.md` section 6.8 rule 1), or `None`
    /// when it has none.
    fn clip_edits(&self, path: &Path) -> Result<Option<ClipEdits>, BackendError>;

    /// Store the edits of the clip at `path`; `None` removes them. Edits that break a rule of
    /// [`ClipEdits::validate`] for the clip length are [`BackendError::InvalidInput`].
    fn set_clip_edits(&self, path: &Path, edits: Option<&ClipEdits>) -> Result<(), BackendError>;

    /// The waveform of track `track` of the clip at `path` (spec section 6.13): `columns`
    /// equal parts of the clip, each `(peak_db, rms_db)` with the total gain of the track in
    /// the saved mix applied (its gain of `Balance` plus the gain of the mix,
    /// `fn8_media::TrackGains::total_db`). Computed once for each clip, track and column count.
    fn track_levels(
        &self,
        path: &Path,
        track: TrackId,
        columns: usize,
    ) -> Result<Vec<(f32, f32)>, BackendError>;

    /// The waveform of the mixed audio inside the clip file `path` itself (for older clips
    /// without a tracks file): `columns` equal parts of the clip, each `(peak_db, rms_db)`.
    fn mix_levels(&self, path: &Path, columns: usize) -> Result<Vec<(f32, f32)>, BackendError> {
        let _ = (path, columns);
        Err(BackendError::InvalidInput(
            "mix_levels is not supported by this backend".into(),
        ))
    }

    /// The decoded sound of track `track` of the clip at `path`, for the player (spec section
    /// 13.4 rule 10).
    fn decode_track(&self, path: &Path, track: TrackId) -> Result<TrackAudio, BackendError>;

    /// The decoded mixed sound of the clip file `path` itself, for the player of a clip with
    /// no tracks file: its default audio stream, in the form of [`Backend::decode_track`]
    /// (`gain_db` 0: the file holds the saved mix). A clip with no audio stream is an error.
    fn decode_mix(&self, path: &Path) -> Result<TrackAudio, BackendError> {
        let _ = path;
        Err(BackendError::InvalidInput(
            "decode_mix is not supported by this backend".into(),
        ))
    }

    /// The config file, if the backend has one.
    fn config_path(&self) -> Option<PathBuf>;

    /// The active microphones (capture endpoints) with their full Windows names. Opens no
    /// microphone.
    fn list_input_devices(&self) -> Result<Vec<InputDevice>, BackendError>;

    /// The graphics cards of the PC for the row `GPU` of Settings > Clip, in high-performance
    /// order, with their encoders ([`crate::gpus`]). Opens no encoder.
    fn list_gpus(&self) -> Result<Vec<GpuInfo>, BackendError>;

    /// The transcript of the clip at `path` (WP-SB2), or `None` when no subtitles job ended
    /// for it. It is kept outside the edits.
    fn transcript(&self, path: &Path) -> Result<Option<Transcript>, BackendError>;

    /// Store the transcript of the clip at `path`; `None` removes it. Nothing else changes.
    fn set_transcript(
        &self,
        path: &Path,
        transcript: Option<&Transcript>,
    ) -> Result<(), BackendError>;

    /// Mark the clip at `path` for an automatic subtitles job: F8 saved it while `Auto
    /// subtitles` was on.
    fn mark_auto_subtitles(&self, path: &Path) -> Result<(), BackendError>;

    /// The marked clips without a transcript, oldest first: the automatic jobs of a closed
    /// app (section 18.12 rule 9).
    fn pending_auto_subtitles(&self) -> Result<Vec<PathBuf>, BackendError>;

    /// The state of the speech model ([`ModelState`]).
    fn subtitle_model(&self) -> ModelState;

    /// `Download` or `Retry` of the speech model: the download starts on its own thread
    /// (unless it runs or the model is ready). Each change sends [`UiEvent::SubtitleModel`].
    fn download_subtitle_model(&self) -> ModelState;

    /// `Cancel` of the download: it stops and its `.part` files are deleted.
    fn cancel_subtitle_model_download(&self);

    /// `Remove` of the model: it goes away at once, and its files after 8 s unless
    /// [`Backend::undo_remove_subtitle_model`] comes first.
    fn remove_subtitle_model(&self) -> Result<ModelState, BackendError>;

    /// `Undo` of `Remove` within 8 s.
    fn undo_remove_subtitle_model(&self) -> Result<ModelState, BackendError>;

    /// Run the speech part of one subtitles job of the queue on its worker thread: the voice
    /// tracks of the clip through the speech model (CPU, 4 threads, below-normal priority).
    /// The lines have the speaker of their track. `progress` gets the step `transcribing`.
    /// When `cancel` becomes true it stops within 1 s with [`BackendError::Cancelled`].
    /// Stores nothing: the queue stores the result.
    fn run_subtitles(
        &self,
        task: &SubtitlesTask,
        progress: &dyn Fn(JobProgress),
        cancel: &AtomicBool,
    ) -> Result<Transcript, BackendError>;

    /// The state of the voice model (WP-SB4, [`ModelState`]).
    fn voice_model(&self) -> ModelState;

    /// `Download` or `Retry` of the voice model. Each change sends [`UiEvent::VoiceModel`].
    fn download_voice_model(&self) -> ModelState;

    /// `Cancel` of the voice model download: its `.part` files are deleted.
    fn cancel_voice_model_download(&self);

    /// `Remove` of the voice model: it goes away at once, its files after 8 s unless
    /// [`Backend::undo_remove_voice_model`] comes first.
    fn remove_voice_model(&self) -> Result<ModelState, BackendError>;

    /// `Undo` of `Remove` of the voice model within 8 s.
    fn undo_remove_voice_model(&self) -> Result<ModelState, BackendError>;

    /// The voice split of the clip of `task` (WP-SB4) on `lines` (the lines of the
    /// transcript, or of the edits for `Split voices`): the speaker of each `Discord` or `Mix`
    /// line, and the print of the owner. `known`: the stored voices that can name a speaker
    /// (empty with `Remember voices` off); `exclusions`: the pairs that the user refused in
    /// this clip. `progress` gets the step `splitting`; `cancel` stops it. Stores nothing.
    fn run_split(
        &self,
        task: &SubtitlesTask,
        lines: &mut [SubtitleLine],
        known: &[VoiceCandidate],
        exclusions: &[Exclusion],
        progress: &dyn Fn(JobProgress),
        cancel: &AtomicBool,
    ) -> Result<VoiceSplit, BackendError>;

    /// The voices that fn8 remembers (`voices.json` next to the library database; in memory
    /// for the mock).
    fn voices(&self) -> &VoiceStore;

    /// Free the RAM of the speech model and the voice model: the queue has no subtitles job
    /// that runs or waits.
    fn release_subtitle_model(&self) {}

    /// The app exits: the model downloads stop (their `.part` files stay) and a pending
    /// `Remove` deletes its files.
    fn shutdown_subtitle_model(&self) {}

    /// Send each later [`UiEvent`] to `sink`. A backend without events ignores it.
    fn subscribe(&self, sink: EventSink) {
        drop(sink);
    }

    /// The folder of the cached pictures of the clip cards (WP-U14,
    /// [`crate::LibraryClip::thumb`]), which the window may read. `None`: the backend makes no
    /// pictures (the mock).
    fn thumb_folder(&self) -> Option<PathBuf> {
        None
    }
}

/// The key that a key test checks. An error when the long key, the push-to-talk key or the
/// mark key is tested while it is not set.
pub(crate) fn key_to_test(config: &Config, key: TestKey) -> Result<KeyChord, BackendError> {
    match key {
        TestKey::Save => Ok(config.hotkey.save_chord()),
        TestKey::Long => config
            .hotkey
            .long_chord()
            .ok_or_else(|| BackendError::InvalidInput("no long key is set".into())),
        TestKey::Talk => config
            .audio
            .talk_chord()
            .ok_or_else(|| BackendError::InvalidInput("no push-to-talk key is set".into())),
        TestKey::Bookmark => config
            .hotkey
            .bookmark_chord()
            .ok_or_else(|| BackendError::InvalidInput("no mark key is set".into())),
    }
}

/// Snapshot of side-effect calls recorded by [`MockBackend`] for automated tests.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MockAuditLog {
    /// Files written to the clipboard (by a copy or the clipboard swap), in order.
    pub copied_paths: Vec<PathBuf>,
    /// Paths passed to drag-out.
    pub dragged_paths: Vec<PathBuf>,
    /// Paths passed to open folder.
    pub opened_folders: Vec<PathBuf>,
    /// Number of times `save_now` was invoked.
    pub save_now_count: usize,
    /// Paths passed to `touch_clip` and `hold_clip`, in order.
    pub touched_paths: Vec<PathBuf>,
    /// The paths that the editor holds now (`hold_clip` without its `release_clip`).
    pub held_paths: Vec<PathBuf>,
}

#[derive(Debug)]
struct MockState {
    status: Status,
    /// The originals of the clips.
    clips: Vec<ClipMeta>,
    deleted: HashMap<PathBuf, ClipMeta>,
    edits: HashMap<PathBuf, ClipEdits>,
    /// The edited version of each clip that has one.
    edited: HashMap<PathBuf, EditedVersion>,
    /// The target of the last export of each clip.
    targets: HashMap<PathBuf, ExportTarget>,
    /// The file list of the fake clipboard; `None`: no file list (text, an image, nothing).
    clipboard: Option<Vec<PathBuf>>,
    config_toml: String,
    config_path: Option<PathBuf>,
    clip_folder: PathBuf,
    first_run: bool,
    audit: MockAuditLog,
    /// The transcript of each clip that has one.
    transcripts: HashMap<PathBuf, Transcript>,
    /// The highlight data of each clip that has it ([`MockBackend::add_listed_clip`]).
    highlights: HashMap<PathBuf, ClipHighlight>,
    /// The clips that F8 saved while `Auto subtitles` was on.
    auto_subtitles: Vec<PathBuf>,
    /// The state of the mock speech model.
    model: ModelState,
    /// The state of the mock voice model.
    voice_model: ModelState,
    /// The answer of the next key tests ([`MockBackend::set_key_test`]).
    key_test: MockKeyTest,
}

/// The answer of a key test of the mock ([`MockBackend::set_key_test`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MockKeyTest {
    /// The recorder heard the key (the default).
    #[default]
    Pressed,
    /// The test ended with no press of the key (`No key`, `Missed`).
    NotPressed,
    /// The test failed: another program holds the key (an error of the test).
    Held,
    /// The test failed: the recorder does not run (`Not running`).
    NotRunning,
}

/// In-memory [`Backend`] with sample clips for Wave 1 development and tests.
pub struct MockBackend {
    state: Mutex<MockState>,
    recycler: Arc<dyn Recycler>,
    voices: VoiceStore,
}

impl MockBackend {
    /// Create a [`MockBackend`] populated with sample clips and a [`RecordingRecycler`].
    pub fn new() -> Self {
        Self::with_recycler(Arc::new(RecordingRecycler::new()))
    }

    /// Create a [`MockBackend`] using the supplied [`Recycler`].
    pub fn with_recycler(recycler: Arc<dyn Recycler>) -> Self {
        let clip_folder = default_mock_clip_folder();
        let initial_toml = default_mock_config_toml(&clip_folder);
        let state = MockState {
            status: sample_status(),
            clips: sample_clips(&clip_folder),
            deleted: HashMap::new(),
            edits: HashMap::new(),
            edited: HashMap::new(),
            targets: HashMap::new(),
            clipboard: None,
            config_toml: initial_toml,
            config_path: None,
            clip_folder,
            first_run: false,
            audit: MockAuditLog::default(),
            transcripts: HashMap::new(),
            highlights: HashMap::new(),
            auto_subtitles: Vec::new(),
            model: MOCK_MODEL_READY,
            voice_model: MOCK_VOICE_MODEL_READY,
            key_test: MockKeyTest::Pressed,
        };
        Self {
            state: Mutex::new(state),
            recycler,
            voices: VoiceStore::memory(),
        }
    }

    /// Set the state of the mock speech model (tests of the states without a model).
    pub fn set_subtitle_model(&self, model: ModelState) {
        self.state
            .lock()
            .expect("mock backend mutex poisoned")
            .model = model;
    }

    /// Set the state of the mock voice model (tests of the states without a voice model).
    pub fn set_voice_model(&self, model: ModelState) {
        self.state
            .lock()
            .expect("mock backend mutex poisoned")
            .voice_model = model;
    }

    /// Set the answer of the next key tests ([`Backend::test_hotkey`]): the key was heard,
    /// not heard, or the test failed. A test that must stay open (`Waiting`) holds the key
    /// tests of its quiet model (`AppModel::hold_key_tests` of `fn8-app`): a mock call that
    /// waits would block the 1 thread of the test platform of GPUI.
    pub fn set_key_test(&self, answer: MockKeyTest) {
        self.state
            .lock()
            .expect("mock backend mutex poisoned")
            .key_test = answer;
    }

    /// Add `count` clips of the list `Highlights` of `bytes` each (Overwatch 2, a day apart,
    /// the oldest first), so the list can be over its cap (`Clips expire`, spec 20.4 rule 5).
    /// Returns their paths, the oldest first.
    pub fn add_listed_clips(&self, count: usize, bytes: u64) -> Vec<PathBuf> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let folder = state.clip_folder.join(fn8_library::HIGHLIGHTS_FOLDER);
        let mut paths = Vec::with_capacity(count);
        for n in 0..count {
            let day = n % 28 + 1;
            let path = folder.join(format!(
                "Overwatch 2 2026-11-{day:02} 21-00-{:02}.mp4",
                n / 28
            ));
            if state.clips.iter().all(|clip| clip.path != path) {
                state.clips.push(ClipMeta {
                    path: path.clone(),
                    game: "Overwatch 2".into(),
                    created_unix_ms: 1_793_826_000_000 + n as i64 * 86_400_000,
                    duration_ms: 30_000,
                    bytes,
                    limit_bytes: Some(DISCORD_FREE_LIMIT_BYTES),
                    width: 1600,
                    height: 900,
                    fps: 60,
                    favorite: false,
                    title: None,
                    tracks: Vec::new(),
                    bookmarks: Vec::new(),
                });
                state.highlights.insert(
                    path.clone(),
                    ClipHighlight {
                        label: Some(fn8_types::highlight::HighlightLabel::Kills { count: 2 }),
                        marks: Vec::new(),
                        listed: true,
                        kept: false,
                    },
                );
            }
            paths.push(path);
        }
        paths
    }

    /// Give the voices of the mock the sample voices of the demo ([`add_sample_voices`]).
    pub fn add_sample_voices(&self) -> std::io::Result<()> {
        add_sample_voices(&self.voices)
    }

    /// Create a [`MockBackend`] backed by a real config file on disk (typically in a temp dir).
    pub fn with_config_path(config_path: PathBuf, recycler: Arc<dyn Recycler>) -> Self {
        let backend = Self::with_recycler(recycler);
        {
            let mut state = backend.state.lock().expect("mock backend mutex poisoned");
            state.first_run = !config_path.exists();
            state.config_path = Some(config_path);
        }
        backend
    }

    /// Return the current in-memory TOML document text (useful for verifying comment preservation).
    pub fn current_config_toml(&self) -> String {
        self.state
            .lock()
            .expect("mock backend mutex poisoned")
            .config_toml
            .clone()
    }

    /// Return recorded side-effect calls made against this mock backend.
    pub fn audit_log(&self) -> MockAuditLog {
        self.state
            .lock()
            .expect("mock backend mutex poisoned")
            .audit
            .clone()
    }

    /// The file list of the fake clipboard; `None`: no file list.
    pub fn clipboard(&self) -> Option<Vec<PathBuf>> {
        self.state
            .lock()
            .expect("mock backend mutex poisoned")
            .clipboard
            .clone()
    }

    /// Put `files` on the fake clipboard as another program (or the F8 copy of the recorder)
    /// does. Not a write of fn8: [`MockAuditLog::copied_paths`] does not change.
    pub fn set_clipboard(&self, files: Option<Vec<PathBuf>>) {
        self.state
            .lock()
            .expect("mock backend mutex poisoned")
            .clipboard = files;
    }

    /// Add 1 clip of the list `Highlights` that [`Backend::keep_clip`] can keep: Valorant,
    /// 30 s, in the folder `Highlights` of the clip folder, with the label `3 KILLS`. Returns
    /// its path. The sample clips stay as they are, so the contract fixtures do not change.
    pub fn add_listed_clip(&self) -> PathBuf {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let path = state
            .clip_folder
            .join(fn8_library::HIGHLIGHTS_FOLDER)
            .join("Valorant 2026-12-04 22-05-12.mp4");
        if state.clips.iter().all(|clip| clip.path != path) {
            state.clips.push(ClipMeta {
                path: path.clone(),
                game: "Valorant".into(),
                created_unix_ms: 1_796_418_312_000,
                duration_ms: 30_000,
                bytes: 18_102_000,
                limit_bytes: Some(DISCORD_FREE_LIMIT_BYTES),
                width: 1600,
                height: 900,
                fps: 60,
                favorite: false,
                title: None,
                tracks: Vec::new(),
                bookmarks: Vec::new(),
            });
            state.highlights.insert(
                path.clone(),
                ClipHighlight {
                    label: Some(fn8_types::highlight::HighlightLabel::Kills { count: 3 }),
                    marks: Vec::new(),
                    listed: true,
                    kept: false,
                },
            );
        }
        path
    }
}

impl Default for MockBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend for MockBackend {
    fn status(&self) -> Result<Option<Status>, BackendError> {
        let state = self.state.lock().expect("mock backend mutex poisoned");
        Ok(Some(state.status.clone()))
    }

    /// The switch of an older app, as the recorder answers it: `on` is the mode `On`, else
    /// the mode `Off` ([`Backend::set_buffer_mode`]).
    fn set_buffer(&self, on: bool) -> Result<Status, BackendError> {
        self.set_buffer_mode(if on { BufferMode::On } else { BufferMode::Off })
    }

    fn set_buffer_mode(&self, mode: BufferMode) -> Result<Status, BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let status = &mut state.status;
        status.buffer_mode = mode;
        status.error = None;
        if mode == BufferMode::On {
            status.state = RecorderState::Buffering;
            status.watching = false;
        } else {
            status.state = RecorderState::Off;
            status.game = None;
            status.game_path = None;
            status.watching = mode == BufferMode::Auto;
        }
        Ok(status.clone())
    }

    fn save_now(&self) -> Result<(), BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.audit.save_now_count += 1;
        Ok(())
    }

    /// The answer of [`MockBackend::set_key_test`]: the key was heard by default.
    fn test_hotkey(&self, key: TestKey) -> Result<HotkeyTestResult, BackendError> {
        let chord = key_to_test(&self.read_config()?, key)?;
        let answer = self
            .state
            .lock()
            .expect("mock backend mutex poisoned")
            .key_test;
        match answer {
            MockKeyTest::Pressed => Ok(HotkeyTestResult::new(chord, true)),
            MockKeyTest::NotPressed => Ok(HotkeyTestResult::new(chord, false)),
            MockKeyTest::Held => Err(BackendError::Io(std::io::Error::other(
                "another program holds the key",
            ))),
            MockKeyTest::NotRunning => Err(BackendError::RecorderNotRunning),
        }
    }

    fn is_first_run(&self) -> Result<bool, BackendError> {
        let state = self.state.lock().expect("mock backend mutex poisoned");
        Ok(state.first_run)
    }

    fn complete_first_run(&self, limit_bytes: u64) -> Result<Config, BackendError> {
        if limit_bytes == 0 {
            return Err(BackendError::InvalidInput(
                "limit_bytes must be greater than zero".into(),
            ));
        }
        let mut config = self.read_config()?;
        config.clip.limit_bytes = limit_bytes;
        let updated = self.write_config(&config)?;
        {
            let mut state = self.state.lock().expect("mock backend mutex poisoned");
            state.first_run = false;
            state.status.limit_bytes = limit_bytes;
        }
        Ok(updated)
    }

    fn list_clips(&self, filter: &ClipFilter) -> Result<Vec<LibraryClip>, BackendError> {
        let state = self.state.lock().expect("mock backend mutex poisoned");
        Ok(filter.apply(state.clips.iter().map(|c| state.card(c)).collect()))
    }

    fn clip(&self, path: &Path) -> Result<LibraryClip, BackendError> {
        let state = self.state.lock().expect("mock backend mutex poisoned");
        state.card_at(path)
    }

    fn storage_usage(&self) -> Result<StorageUsage, BackendError> {
        let config = self.read_config()?;
        let state = self.state.lock().expect("mock backend mutex poisoned");
        // Both files of each clip: the original and its edited version.
        let used_bytes = state
            .clips
            .iter()
            .map(|c| c.bytes + state.edited.get(&c.path).map_or(0, |v| v.bytes))
            .sum();
        let clip_folder = config
            .storage
            .folder
            .unwrap_or_else(|| state.clip_folder.clone());
        Ok(StorageUsage {
            used_bytes,
            cap_bytes: config.storage.cap_bytes,
            clip_count: state.clips.len(),
            clip_folder,
        })
    }

    fn clip_folder(&self) -> PathBuf {
        let configured = self.read_config().ok().and_then(|c| c.storage.folder);
        configured.unwrap_or_else(|| {
            self.state
                .lock()
                .expect("mock backend mutex poisoned")
                .clip_folder
                .clone()
        })
    }

    fn set_favorite(&self, path: &Path, favorite: bool) -> Result<LibraryClip, BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.clip_mut(path)?.favorite = favorite;
        state.card_at(path)
    }

    fn set_title(&self, path: &Path, title: Option<String>) -> Result<LibraryClip, BackendError> {
        let normalized = title.and_then(|t| {
            let trimmed = t.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        });
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.clip_mut(path)?.title = normalized;
        state.card_at(path)
    }

    fn rename_clip(&self, path: &Path, new_stem: &str) -> Result<LibraryClip, BackendError> {
        let stem = sanitize_stem(new_stem)?;
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let index = state
            .clips
            .iter()
            .position(|c| c.path == path)
            .ok_or_else(|| BackendError::NotFound(path.display().to_string()))?;

        let ext = state.clips[index]
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("mp4");
        let mut new_path = state.clips[index]
            .path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| state.clip_folder.clone());
        new_path.push(format!("{stem}.{ext}"));

        if new_path != state.clips[index].path && state.clips.iter().any(|c| c.path == new_path) {
            return Err(BackendError::InvalidInput(format!(
                "a clip already exists at {}",
                new_path.display()
            )));
        }

        let old_path = state.clips[index].path.clone();
        state.move_clip(&old_path, &new_path);
        state.card_at(&new_path)
    }

    fn delete_clip(&self, path: &Path) -> Result<DeletedClip, BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let index = state
            .clips
            .iter()
            .position(|c| c.path == path)
            .ok_or_else(|| BackendError::NotFound(path.display().to_string()))?;

        let card = state.card(&state.clips[index]);
        if let Some(version) = &card.edited {
            self.recycler
                .recycle(&version.path)
                .map_err(|err| BackendError::Recycle(err.to_string()))?;
        }
        self.recycler
            .recycle(path)
            .map_err(|err| BackendError::Recycle(err.to_string()))?;

        // The edits, the edited version and the target stay for Undo.
        let clip = state.clips.remove(index);
        state.deleted.insert(clip.path.clone(), clip);
        Ok(DeletedClip {
            clip: card,
            can_undo: true,
        })
    }

    fn undo_delete(&self, path: &Path) -> Result<LibraryClip, BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let clip = state
            .deleted
            .remove(path)
            .ok_or_else(|| BackendError::NotFound(path.display().to_string()))?;
        if let Err(err) = self.recycler.restore(path) {
            state.deleted.insert(clip.path.clone(), clip);
            return Err(BackendError::Recycle(err.to_string()));
        }
        if let Some(version) = state.edited.get(path)
            && let Err(err) = self.recycler.restore(&version.path)
        {
            tracing::warn!(
                "the edited version of {} did not come back: {err}",
                path.display()
            );
            state.edited.remove(path);
        }
        state.clips.push(clip);
        state.card_at(path)
    }

    fn copy_to_clipboard(&self, paths: &[PathBuf]) -> Result<(), BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let files = state.current_files(paths)?;
        state.write_clipboard(&files);
        Ok(())
    }

    fn start_drag(&self, paths: &[PathBuf]) -> Result<Vec<PathBuf>, BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let files = state.current_files(paths)?;
        state.audit.dragged_paths.extend_from_slice(&files);
        Ok(files)
    }

    fn open_folder(&self, path: &Path) -> Result<(), BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.audit.opened_folders.push(path.to_path_buf());
        Ok(())
    }

    /// The clips of the list `Highlights` ([`MockBackend::add_listed_clip`],
    /// [`MockBackend::add_listed_clips`]); none by default. The clips over the cap and the
    /// clips of `Expires next` follow the rule of the library (`expiring_highlights`): the
    /// oldest first, until the list has the room.
    fn highlights_usage(&self) -> Result<HighlightsUsage, BackendError> {
        let config = self.read_config()?;
        let state = self.state.lock().expect("mock backend mutex poisoned");
        let root = config
            .storage
            .folder
            .clone()
            .unwrap_or_else(|| state.clip_folder.clone());
        let mut listed: Vec<&ClipMeta> = state
            .clips
            .iter()
            .filter(|clip| state.highlights.get(&clip.path).is_some_and(|h| h.listed))
            .collect();
        listed.sort_by_key(|clip| clip.created_unix_ms);
        let used_bytes: u64 = listed.iter().map(|clip| clip.bytes).sum();
        let cap_bytes = config.highlights.cap();
        // The clips that the cap takes when `room` more arrive, the oldest first.
        let taken = |room: u64| -> Vec<&ClipMeta> {
            let need = used_bytes.saturating_add(room).saturating_sub(cap_bytes);
            let mut freed = 0u64;
            listed
                .iter()
                .take_while(|clip| {
                    let more = freed < need;
                    freed = freed.saturating_add(clip.bytes);
                    more
                })
                .copied()
                .collect()
        };
        let newest_bytes = listed.last().map_or(0, |clip| clip.bytes);
        let over = taken(0);
        Ok(HighlightsUsage {
            used_bytes,
            cap_bytes,
            clip_count: listed.len(),
            expiring: taken(crate::highlights::expires_room(&config, newest_bytes))
                .iter()
                .map(|clip| clip.path.clone())
                .collect(),
            over_count: over.len(),
            over_bytes: over.iter().map(|clip| clip.bytes).sum(),
            folder: root.join(fn8_library::HIGHLIGHTS_FOLDER),
        })
    }

    /// A clip of the list `Highlights` moves to the folder of its game in the clip folder, as
    /// `fn8_library::Library::keep` does: the card at the new path, with its edits, its edited
    /// version, its transcript and its hold. Any other clip: `NotListed`, as the library
    /// answers.
    fn keep_clip(&self, path: &Path) -> Result<LibraryClip, BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let game = state.clip(path)?.game.clone();
        if !state.highlights.get(path).is_some_and(|h| h.listed) {
            return Err(fn8_library::LibraryError::NotListed(path.to_path_buf()).into());
        }
        let file = path.file_name().map(PathBuf::from).unwrap_or_default();
        let folder = state.clip_folder.join(&game);
        let mut target = folder.join(&file);
        let mut counter = 2u32;
        while state.clips.iter().any(|c| c.path == target) {
            let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("clip");
            target = folder.join(format!("{stem} ({counter}).mp4"));
            counter += 1;
        }
        state.move_clip(path, &target);
        if let Some(highlight) = state.highlights.get_mut(&target) {
            highlight.listed = false;
            highlight.kept = true;
        }
        state.card_at(&target)
    }

    /// No sample clip was kept: `NotKept`, as the library answers.
    fn unkeep_clip(&self, path: &Path) -> Result<LibraryClip, BackendError> {
        let state = self.state.lock().expect("mock backend mutex poisoned");
        state.clip(path)?;
        Err(fn8_library::LibraryError::NotKept(path.to_path_buf()).into())
    }

    fn touch_clip(&self, path: &Path) -> Result<(), BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.clip(path)?;
        state.audit.touched_paths.push(path.to_path_buf());
        Ok(())
    }

    fn hold_clip(&self, path: &Path) -> Result<(), BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.clip(path)?;
        state.audit.touched_paths.push(path.to_path_buf());
        state.audit.held_paths.push(path.to_path_buf());
        Ok(())
    }

    fn release_clip(&self, path: &Path) {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        if let Some(at) = state.audit.held_paths.iter().position(|p| p == path) {
            state.audit.held_paths.remove(at);
        }
    }

    fn highlight_games(&self) -> Vec<HighlightGame> {
        mock_highlight_games()
    }

    fn read_config(&self) -> Result<Config, BackendError> {
        let state = self.state.lock().expect("mock backend mutex poisoned");
        if let Some(ref config_path) = state.config_path {
            return read_config_file(config_path);
        }
        parse_config(&state.config_toml)
    }

    fn write_config(&self, config: &Config) -> Result<Config, BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        if let Some(ref config_path) = state.config_path {
            let updated = write_config_file(config_path, config)?;
            state.config_toml = updated;
        } else {
            state.config_toml = update_config_toml(&state.config_toml, config)?;
        }
        state.status.clip_seconds = config.clip.seconds;
        // The recorder gives 0 for a size rule with no limit (`Status.limit_bytes`).
        state.status.limit_bytes = match config.clip_encode().size {
            SizeRule::Limit(bytes) => bytes,
            SizeRule::Bitrate(_) | SizeRule::Quality(_) => 0,
        };
        Ok(config.clone())
    }

    fn check_export(&self, request: &ExportRequest) -> Result<(), BackendError> {
        let config = self.read_config()?;
        let state = self.state.lock().expect("mock backend mutex poisoned");
        state.export_plan(request, &config).map(|_| ())
    }

    fn run_export(
        &self,
        task: &ExportTask,
        progress: &dyn Fn(f32),
        cancel: &AtomicBool,
    ) -> Result<LibraryClip, BackendError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(BackendError::Cancelled);
        }
        let request = &task.request;
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        // The config of the moment the job joined the queue.
        let (source, prediction) = state.export_plan(request, &task.settings)?;
        // The mock "encodes" at once: the start and the end.
        progress(0.0);
        let made = match request.output {
            ExportOutput::Save => {
                let render = Render {
                    duration_ms: prediction.output_ms,
                    width: prediction.output.width,
                    height: prediction.output.height,
                    fps: prediction.output.fps,
                    limit_bytes: request.target.clip_limit(source.limit_bytes),
                    edits: request.edits.clone(),
                    target: serde_json::to_string(&request.target).ok(),
                };
                let version = EditedVersion {
                    path: edited_path(&source.path),
                    bytes: prediction.predicted_bytes,
                    render,
                };
                state.edited.insert(source.path.clone(), version);
                source.path.clone()
            }
            ExportOutput::SaveAsNew => {
                let exported = state.new_clip(&source, request, &prediction);
                let path = exported.path.clone();
                state.clips.push(exported);
                path
            }
        };
        state.targets.insert(source.path.clone(), request.target);
        progress(1.0);
        state.card_at(&made)
    }

    fn revert_to_original(&self, path: &Path) -> Result<LibraryClip, BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.clip(path)?;
        if let Some(version) = state.edited.get(path) {
            let file = version.path.clone();
            self.recycler
                .recycle(&file)
                .map_err(|err| BackendError::Recycle(err.to_string()))?;
            state.edited.remove(path);
            // The clipboard follows its clip: the edited version becomes the original.
            swap_original(&mut MockClipboard(&mut state), &file, path)?;
        }
        state.card_at(path)
    }

    fn swap_clipboard(&self, clip: &Path) -> Result<bool, BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let card = state.card_at(clip)?;
        let Some(version) = card.edited else {
            return Ok(false);
        };
        swap_original(&mut MockClipboard(&mut state), clip, &version.path)
    }

    fn smooth_available(&self) -> bool {
        // The mock has no helper files, but it shows the switch as in the release build.
        true
    }

    fn clip_edits(&self, path: &Path) -> Result<Option<ClipEdits>, BackendError> {
        let state = self.state.lock().expect("mock backend mutex poisoned");
        state.clip(path)?;
        Ok(state.edits.get(path).cloned())
    }

    fn set_clip_edits(&self, path: &Path, edits: Option<&ClipEdits>) -> Result<(), BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let duration_ms = state.clip(path)?.duration_ms;
        match edits {
            Some(edits) => {
                edits
                    .validate(duration_ms)
                    .map_err(|err| BackendError::InvalidInput(err.to_string()))?;
                state.edits.insert(path.to_path_buf(), edits.clone());
            }
            None => {
                state.edits.remove(path);
            }
        }
        Ok(())
    }

    fn track_levels(
        &self,
        path: &Path,
        track: TrackId,
        columns: usize,
    ) -> Result<Vec<(f32, f32)>, BackendError> {
        let state = self.state.lock().expect("mock backend mutex poisoned");
        state.track(path, track)?;
        Ok(sample_levels(track, columns))
    }

    fn mix_levels(&self, path: &Path, columns: usize) -> Result<Vec<(f32, f32)>, BackendError> {
        let state = self.state.lock().expect("mock backend mutex poisoned");
        state.clip(path)?;
        Ok(sample_levels(TrackId::Game, columns))
    }

    fn decode_track(&self, path: &Path, track: TrackId) -> Result<TrackAudio, BackendError> {
        let state = self.state.lock().expect("mock backend mutex poisoned");
        let clip = state.track(path, track)?;
        Ok(sample_track_audio(track, clip.duration_ms))
    }

    fn decode_mix(&self, path: &Path) -> Result<TrackAudio, BackendError> {
        let state = self.state.lock().expect("mock backend mutex poisoned");
        let clip = state.clip(path)?;
        Ok(sample_track_audio(TrackId::Game, clip.duration_ms))
    }

    fn config_path(&self) -> Option<PathBuf> {
        self.state
            .lock()
            .expect("mock backend mutex poisoned")
            .config_path
            .clone()
    }

    fn list_input_devices(&self) -> Result<Vec<InputDevice>, BackendError> {
        Ok(sample_input_devices())
    }

    fn list_gpus(&self) -> Result<Vec<GpuInfo>, BackendError> {
        Ok(crate::gpus::sample_gpus())
    }

    fn transcript(&self, path: &Path) -> Result<Option<Transcript>, BackendError> {
        let state = self.state.lock().expect("mock backend mutex poisoned");
        state.clip(path)?;
        Ok(state.transcripts.get(path).cloned())
    }

    fn set_transcript(
        &self,
        path: &Path,
        transcript: Option<&Transcript>,
    ) -> Result<(), BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.clip(path)?;
        match transcript {
            Some(t) => state.transcripts.insert(path.to_path_buf(), t.clone()),
            None => state.transcripts.remove(path),
        };
        Ok(())
    }

    fn mark_auto_subtitles(&self, path: &Path) -> Result<(), BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.clip(path)?;
        if !state.auto_subtitles.iter().any(|p| p == path) {
            state.auto_subtitles.push(path.to_path_buf());
        }
        Ok(())
    }

    fn pending_auto_subtitles(&self) -> Result<Vec<PathBuf>, BackendError> {
        let state = self.state.lock().expect("mock backend mutex poisoned");
        Ok(state
            .auto_subtitles
            .iter()
            .filter(|p| !state.transcripts.contains_key(*p))
            .cloned()
            .collect())
    }

    fn subtitle_model(&self) -> ModelState {
        self.state
            .lock()
            .expect("mock backend mutex poisoned")
            .model
    }

    /// The mock model is ready at once.
    fn download_subtitle_model(&self) -> ModelState {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.model = MOCK_MODEL_READY;
        state.model
    }

    fn cancel_subtitle_model_download(&self) {}

    fn remove_subtitle_model(&self) -> Result<ModelState, BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.model = ModelState::None {
            download_bytes: 487_855_297,
            disk_bytes: 671_220_638,
        };
        Ok(state.model)
    }

    fn undo_remove_subtitle_model(&self) -> Result<ModelState, BackendError> {
        Ok(self.download_subtitle_model())
    }

    /// A sample transcript of the voice tracks of the clip: 1 line for each 3 s of the clip,
    /// on `Mic` and `Discord` in turn (or on `Mix`).
    fn run_subtitles(
        &self,
        task: &SubtitlesTask,
        progress: &dyn Fn(JobProgress),
        cancel: &AtomicBool,
    ) -> Result<Transcript, BackendError> {
        let meta = {
            let state = self.state.lock().expect("mock backend mutex poisoned");
            if !matches!(state.model, ModelState::Ready { .. }) {
                return Err(BackendError::NoModel);
            }
            state.clip(&task.clip_path)?.clone()
        };
        let tracks: Vec<TrackId> = meta.tracks.iter().map(|t| t.id).collect();
        let voices: Vec<VoiceTrack> = fn8_subtitles::voice_sources(&meta.path, &tracks)?
            .into_iter()
            .map(|v| v.track)
            .collect();
        let duration = meta.duration_ms;
        let report = |done_ms: u32, track: VoiceTrack| {
            progress(JobProgress {
                step: JobStep::Transcribing,
                track,
                done_ms,
                total_ms: duration,
                part: f64::from(done_ms) / f64::from(duration.max(1)),
            });
        };
        let mut words_of: Vec<(VoiceTrack, Vec<SubtitleWord>)> =
            voices.iter().map(|&v| (v, Vec::new())).collect();
        let said = ["nice", "shot", "he", "is", "low", "push", "now."];
        for (n, start) in (1_000..duration.saturating_sub(1_000))
            .step_by(3_000)
            .enumerate()
        {
            if cancel.load(Ordering::Relaxed) {
                return Err(BackendError::Cancelled);
            }
            let (track, words) = &mut words_of[n % voices.len()];
            report(start, *track);
            for (i, text) in said.iter().take(2 + n % 4).enumerate() {
                let at = start + 300 * i as u32;
                words.push(SubtitleWord {
                    text: (*text).into(),
                    start_ms: at,
                    end_ms: at + 250,
                });
            }
        }
        report(duration, voices[voices.len() - 1]);
        Ok(Transcript {
            lines: fn8_subtitles::make_lines(&words_of, duration, &Default::default()),
            tracks: voices,
            split: None,
        })
    }

    fn voice_model(&self) -> ModelState {
        self.state
            .lock()
            .expect("mock backend mutex poisoned")
            .voice_model
    }

    /// The mock voice model is ready at once.
    fn download_voice_model(&self) -> ModelState {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.voice_model = MOCK_VOICE_MODEL_READY;
        state.voice_model
    }

    fn cancel_voice_model_download(&self) {}

    fn remove_voice_model(&self) -> Result<ModelState, BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.voice_model = ModelState::None {
            download_bytes: 36_555_423,
            disk_bytes: 35_589_892,
        };
        Ok(state.voice_model)
    }

    fn undo_remove_voice_model(&self) -> Result<ModelState, BackendError> {
        Ok(self.download_voice_model())
    }

    /// A sample split with the real rules (`fn8_subtitles::split_lines`): the lines of the
    /// `Discord` (or `Mix`) track take 3 voices in turn, and each fourth line has its second
    /// half in the next voice (a line that is not sure). The prints are invented unit vectors.
    fn run_split(
        &self,
        task: &SubtitlesTask,
        lines: &mut [SubtitleLine],
        known: &[VoiceCandidate],
        exclusions: &[Exclusion],
        progress: &dyn Fn(JobProgress),
        cancel: &AtomicBool,
    ) -> Result<VoiceSplit, BackendError> {
        let meta = {
            let state = self.state.lock().expect("mock backend mutex poisoned");
            if !matches!(state.voice_model, ModelState::Ready { .. }) {
                return Err(BackendError::NoVoiceModel);
            }
            state.clip(&task.clip_path)?.clone()
        };
        let ids: Vec<TrackId> = meta.tracks.iter().map(|t| t.id).collect();
        let tracks: Vec<VoiceTrack> = fn8_subtitles::voice_sources(&meta.path, &ids)?
            .into_iter()
            .map(|v| v.track)
            .collect();
        let target = fn8_subtitles::split_track(&tracks);
        let duration = meta.duration_ms;
        let mut segments = Vec::new();
        for (i, line) in lines.iter().filter(|l| Some(l.track) == target).enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err(BackendError::Cancelled);
            }
            progress(JobProgress {
                step: JobStep::Splitting,
                track: line.track,
                done_ms: line.start_ms,
                total_ms: duration,
                part: f64::from(line.start_ms) / f64::from(duration.max(1)),
            });
            let cluster = i % 3;
            let half = if i % 4 == 3 && line.words.len() > 1 {
                line.words[line.words.len() / 2].start_ms
            } else {
                line.end_ms
            };
            segments.push(RawSegment {
                start_ms: line.start_ms,
                end_ms: half,
                cluster,
            });
            if half < line.end_ms {
                segments.push(RawSegment {
                    start_ms: half,
                    end_ms: line.end_ms,
                    cluster: (cluster + 1) % 3,
                });
            }
        }
        let prints: Vec<Option<Vec<f32>>> = (0..3).map(|c| Some(mock_print(c))).collect();
        let owner = mock_print(7);
        let split = fn8_subtitles::split_lines(
            lines,
            &SplitInput {
                track: target.unwrap_or(VoiceTrack::Discord),
                segments: &segments,
                prints: &prints,
                mic: tracks.contains(&VoiceTrack::Mic),
                owner_print: Some(&owner),
                voices: known,
                exclusions,
            },
        );
        progress(JobProgress {
            step: JobStep::Splitting,
            track: target.unwrap_or(VoiceTrack::Mic),
            done_ms: duration,
            total_ms: duration,
            part: 1.0,
        });
        Ok(split)
    }

    fn voices(&self) -> &VoiceStore {
        &self.voices
    }
}

/// An invented voice print of the mock: a unit vector of 16 values along `axis`. No voice of
/// a person.
fn mock_print(axis: usize) -> Vec<f32> {
    let mut print = vec![0.0f32; 16];
    print[axis % 16] = 1.0;
    print
}

/// The voice model of [`MockBackend`]: ready, with the size of the real model.
const MOCK_VOICE_MODEL_READY: ModelState = ModelState::Ready {
    disk_bytes: 35_589_892,
};

/// The model of [`MockBackend`]: ready, with the size of the real model.
const MOCK_MODEL_READY: ModelState = ModelState::Ready {
    disk_bytes: 671_220_638,
};

/// The mock waveform of `track` in `columns` parts: the game is loud in waves, music is
/// steady, Discord and the microphone speak at times and are silent between.
fn sample_levels(track: TrackId, columns: usize) -> Vec<(f32, f32)> {
    (0..columns)
        .map(|column| {
            let at = (column as f32 + 0.5) / columns.max(1) as f32;
            let rms = match track {
                TrackId::Game => -28.0 + 10.0 * (at * 19.0).sin(),
                TrackId::Music => -32.0 + 2.0 * (at * 41.0).sin(),
                TrackId::Discord if (at * 7.0).fract() < 0.4 => -22.0,
                TrackId::Mic if (at * 5.0).fract() < 0.2 => -18.0,
                TrackId::Discord | TrackId::Mic => LEVEL_FLOOR_DB,
            };
            let peak = if rms > LEVEL_FLOOR_DB { rms + 6.0 } else { rms };
            (peak, rms)
        })
        .collect()
}

/// The mock sound of `track` for `duration_ms`: a tone (Game 220 Hz, Discord 440 Hz, Music
/// 880 Hz, Mic 1760 Hz) at a quarter of full level, 8,000 samples per second.
fn sample_track_audio(track: TrackId, duration_ms: u32) -> TrackAudio {
    const RATE: u32 = 8_000;
    let hz = 220.0 * f64::from(1u32 << track.index());
    let channels = track.channels();
    let frames = (u64::from(duration_ms) * u64::from(RATE) / 1000) as usize;
    let mut samples = Vec::with_capacity(frames * usize::from(channels));
    for frame in 0..frames {
        let phase = std::f64::consts::TAU * hz * frame as f64 / f64::from(RATE);
        let value = (0.25 * phase.sin()) as f32;
        samples.extend(std::iter::repeat_n(value, usize::from(channels)));
    }
    TrackAudio {
        sample_rate: RATE,
        channels,
        start_ms: 0.0,
        gain_db: 0.0,
        samples,
    }
}

impl MockState {
    /// The sample clip at `path`.
    fn clip(&self, path: &Path) -> Result<&ClipMeta, BackendError> {
        self.clips
            .iter()
            .find(|c| c.path == path)
            .ok_or_else(|| BackendError::NotFound(path.display().to_string()))
    }

    /// The sample clip at `path`, to change.
    fn clip_mut(&mut self, path: &Path) -> Result<&mut ClipMeta, BackendError> {
        self.clips
            .iter_mut()
            .find(|c| c.path == path)
            .ok_or_else(|| BackendError::NotFound(path.display().to_string()))
    }

    /// The card of the original `meta`, with its highlight data.
    fn card(&self, meta: &ClipMeta) -> LibraryClip {
        let mut card = LibraryClip::new(
            meta.clone(),
            self.edits.get(&meta.path),
            self.edited.get(&meta.path),
            self.targets.get(&meta.path).copied(),
        );
        card.highlight = self.highlights.get(&meta.path).cloned();
        card
    }

    /// The clip at `from` moves to `to` with each thing that the mock keeps for it (its
    /// edits, its edited version, its target, its transcript, its highlight data) and the hold
    /// of the editor, as `fn8_ui::highlights::ClipHolds::resume` holds the new path.
    fn move_clip(&mut self, from: &Path, to: &Path) {
        if let Some(edits) = self.edits.remove(from) {
            self.edits.insert(to.to_path_buf(), edits);
        }
        if let Some(transcript) = self.transcripts.remove(from) {
            self.transcripts.insert(to.to_path_buf(), transcript);
        }
        if let Some(mut version) = self.edited.remove(from) {
            version.path = edited_path(to);
            self.edited.insert(to.to_path_buf(), version);
        }
        if let Some(target) = self.targets.remove(from) {
            self.targets.insert(to.to_path_buf(), target);
        }
        if let Some(highlight) = self.highlights.remove(from) {
            self.highlights.insert(to.to_path_buf(), highlight);
        }
        for held in &mut self.audit.held_paths {
            if held == from {
                *held = to.to_path_buf();
            }
        }
        if let Some(clip) = self.clips.iter_mut().find(|c| c.path == from) {
            clip.path = to.to_path_buf();
        }
    }

    /// The card of the clip at `path`.
    fn card_at(&self, path: &Path) -> Result<LibraryClip, BackendError> {
        self.clip(path).map(|meta| self.card(meta))
    }

    /// Write `files` to the fake clipboard.
    fn write_clipboard(&mut self, files: &[PathBuf]) {
        self.clipboard = Some(files.to_vec());
        self.audit.copied_paths.extend_from_slice(files);
    }

    /// The Save as new of `source`: a new clip next to it, `<stem> (export).mp4`, or
    /// `<stem> (copy).mp4` for a keyframe copy, with a number when the name is taken.
    fn new_clip(
        &self,
        source: &ClipMeta,
        request: &ExportRequest,
        prediction: &ExportPrediction,
    ) -> ClipMeta {
        let stem = source
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("clip");
        let suffix = if request.keyframe_copy {
            "copy"
        } else {
            "export"
        };
        let parent = source
            .path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.clip_folder.clone());

        let mut candidate = parent.join(format!("{stem} ({suffix}).mp4"));
        let mut counter = 2u32;
        while self.clips.iter().any(|c| c.path == candidate) {
            candidate = parent.join(format!("{stem} ({suffix} {counter}).mp4"));
            counter += 1;
        }

        ClipMeta {
            path: candidate,
            game: source.game.clone(),
            created_unix_ms: source.created_unix_ms + 1_000,
            duration_ms: prediction.output_ms,
            bytes: prediction.predicted_bytes,
            limit_bytes: request.target.clip_limit(source.limit_bytes),
            width: prediction.output.width,
            height: prediction.output.height,
            fps: prediction.output.fps,
            favorite: false,
            title: source
                .title
                .as_ref()
                .map(|t| format!("{t} ({suffix})"))
                .or_else(|| Some(format!("{stem} ({suffix})"))),
            // An export has one mixed track and no tracks file (spec section 6.14).
            tracks: Vec::new(),
            // The marks of the source count from its start, not from the start of the export.
            bookmarks: Vec::new(),
        }
    }

    /// The sample clip at `path` if it has the track `track`.
    fn track(&self, path: &Path, track: TrackId) -> Result<&ClipMeta, BackendError> {
        let clip = self.clip(path)?;
        if !clip.tracks.iter().any(|t| t.id == track) {
            return Err(BackendError::NotFound(format!(
                "{} has no {} track",
                path.display(),
                track.title()
            )));
        }
        Ok(clip)
    }

    /// The current version file of each clip of `paths`: `NotFound` for the first path that is
    /// not a sample clip, `InvalidInput` for no path.
    fn current_files(&self, paths: &[PathBuf]) -> Result<Vec<PathBuf>, BackendError> {
        if paths.is_empty() {
            return Err(BackendError::InvalidInput("no clip given".into()));
        }
        paths
            .iter()
            .map(|path| Ok(self.card_at(path)?.current_file().to_path_buf()))
            .collect()
    }

    /// The source clip of `request` and the prediction of its export with `config`: the mock
    /// export result. Errors as the real export check: an unknown clip, edits that break a
    /// rule, a keyframe copy with another target than Original or with more than cuts.
    fn export_plan(
        &self,
        request: &ExportRequest,
        config: &Config,
    ) -> Result<(ClipMeta, ExportPrediction), BackendError> {
        if request.keyframe_copy && request.target != ExportTarget::Original {
            return Err(BackendError::InvalidInput(
                "a keyframe copy keeps the original quality; use the Original target".into(),
            ));
        }
        let source = self.clip(&request.clip_path)?.clone();
        let prediction = predict_export_budget(
            &ExportPredictionRequest {
                source_width: source.width,
                source_height: source.height,
                source_fps: source.fps,
                source_bytes: source.bytes,
                source_duration_ms: source.duration_ms,
                edits: request.edits.clone(),
                target: request.target,
                audio_bitrate: config.audio.bitrate,
                keyframe_copy: request.keyframe_copy,
            },
            profile_encoding(config.clip.profile, Some(&self.status)),
            &fn8_export::ExportSettings::from(&config.clip_encode()),
        )?;
        Ok((source, prediction))
    }
}

/// The fake clipboard of [`MockBackend`] for the clipboard swap.
struct MockClipboard<'a>(&'a mut MockState);

impl FileClipboard for MockClipboard<'_> {
    fn files(&mut self) -> Option<Vec<PathBuf>> {
        self.0.clipboard.clone()
    }

    fn set_files(&mut self, paths: &[PathBuf]) -> Result<(), BackendError> {
        self.0.write_clipboard(paths);
        Ok(())
    }
}

fn sanitize_stem(raw: &str) -> Result<String, BackendError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(BackendError::InvalidInput(
            "clip name cannot be empty".into(),
        ));
    }
    let forbidden = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    if trimmed
        .chars()
        .any(|c| forbidden.contains(&c) || c.is_control())
    {
        return Err(BackendError::InvalidInput(
            "clip name contains characters forbidden in Windows file names".into(),
        ));
    }
    if is_edited_path(Path::new(&format!("{trimmed}.mp4"))) {
        return Err(BackendError::InvalidInput(
            "clip name ends with .edit, the name of an edited version".into(),
        ));
    }
    Ok(trimmed.to_string())
}

/// Clip folder of the sample data. It does not exist on disk.
pub fn default_mock_clip_folder() -> PathBuf {
    PathBuf::from(r"C:\Users\Sam\Videos\fn8")
}

/// The scan of the index of Settings > Games for the demo and the tests (the mockup
/// `settings-games.html`): 8 games from 3 launchers and 2 games of the folder `D:\Games`,
/// sorted by name. `AppState::scan_games` reads the real PC, so the app of the demo shows
/// this instead.
pub fn sample_game_scan() -> GameScan {
    use fn8_games::{Game, Source};
    let game = |id: &str, name: &str, source: Source| {
        let root = match source {
            Source::Steam => r"D:\SteamLibrary\steamapps\common",
            Source::Epic => r"C:\Program Files\Epic Games",
            Source::Riot => r"C:\Riot Games",
            _ => r"D:\Games",
        };
        Game {
            id: id.into(),
            name: name.into(),
            source,
            folder: PathBuf::from(format!(r"{root}\{name}")),
        }
    };
    let mut games = vec![
        game("steam:730", "Counter-Strike 2", Source::Steam),
        game("steam:1245620", "Elden Ring", Source::Steam),
        game("steam:1145350", "Hades II", Source::Steam),
        game("steam:553850", "Helldivers 2", Source::Steam),
        game("epic:fortnite", "Fortnite", Source::Epic),
        game("epic:sugar", "Rocket League", Source::Epic),
        game(
            "riot:league_of_legends.live",
            "League of Legends",
            Source::Riot,
        ),
        game("riot:valorant.live", "Valorant", Source::Riot),
        game(r"folder:d:\games\celeste", "Celeste", Source::Folder),
        game(
            r"folder:d:\games\hollow knight",
            "Hollow Knight",
            Source::Folder,
        ),
    ];
    games.sort_by_key(|game| game.name.to_lowercase());
    GameScan {
        games,
        missing_folders: Vec::new(),
    }
}

/// The programs of the menu `Add game` for the demo and the tests (the mockup
/// `settings-games-add.html`). `AppState::game_programs` reads the real PC.
pub fn sample_game_programs() -> Vec<GameProgram> {
    [
        r"C:\Program Files\Blender Foundation\Blender 4.2\blender.exe",
        r"C:\Program Files\Microsoft VS Code\Code.exe",
        r"C:\Program Files (x86)\Grinding Gear Games\Path of Exile\PathOfExile.exe",
    ]
    .iter()
    .map(|path| {
        let path = PathBuf::from(path);
        GameProgram {
            exe: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            path,
        }
    })
    .collect()
}

/// The programs that run, for the demo and the tests (the warning `F8 clash` needs
/// `medal.exe`, so it does not show). `AppState::running_programs` reads the real PC.
pub fn sample_running_programs() -> Vec<RunningProgram> {
    ["Discord.exe", "steam.exe"]
        .into_iter()
        .map(|exe| RunningProgram {
            exe: exe.into(),
            window: true,
        })
        .collect()
}

/// The log folder of the demo and the tests: the folder of the user `Sam`.
/// `AppState::log_folder` gives the real one.
pub fn sample_log_folder() -> PathBuf {
    PathBuf::from(r"C:\Users\Sam\AppData\Local\fn8\logs")
}

/// Give `store` the sample voices of the demo (WP-GP11 request 5): the voice of the owner
/// (`You`) and `Mira` in 3 clips, `Alex` in 1, each with a print of today, so Settings >
/// Subtitles shows the clips and a day. A store with a voice keeps its voices.
pub fn add_sample_voices(store: &VoiceStore) -> std::io::Result<()> {
    use fn8_types::edit::{FoundSpeaker, Speaker, SubtitleStyle, Subtitles};
    if !store.list().is_empty() {
        return Ok(());
    }
    let mira = store.voice_for_name("Mira", "#C8C8C8")?;
    let alex = store.voice_for_name("Alex", "#A0A0A0")?;
    let clips = [
        (
            r"C:\Users\Sam\Videos\fn8\Valorant 2026-12-04 21-14-03.mp4",
            vec![&mira],
        ),
        (
            r"C:\Users\Sam\Videos\fn8\Valorant 2026-12-05 20-41-37.mp4",
            vec![&mira],
        ),
        (
            r"C:\Users\Sam\Videos\fn8\Overwatch 2 2026-12-06 22-02-15.mp4",
            vec![&mira, &alex],
        ),
    ];
    for (clip, friends) in clips {
        let mut speakers = vec![Speaker {
            found: vec![1],
            ..Speaker::new(1, VoiceTrack::Mic)
        }];
        let mut found = vec![FoundSpeaker {
            number: 1,
            track: VoiceTrack::Mic,
            speech_ms: 4_000,
            print: vec![1.0, 0.0, 0.0],
            voice: None,
        }];
        for (n, voice) in (2u8..).zip(friends) {
            speakers.push(Speaker {
                voice: Some(voice.clone()),
                found: vec![n],
                ..Speaker::new(n, VoiceTrack::Discord)
            });
            found.push(FoundSpeaker {
                number: n,
                track: VoiceTrack::Discord,
                speech_ms: 4_000,
                print: vec![0.0, 1.0, f32::from(n)],
                voice: None,
            });
        }
        let subtitles = Subtitles {
            style: SubtitleStyle::default(),
            lines: Vec::new(),
            speakers,
        };
        let transcript = Transcript {
            lines: Vec::new(),
            tracks: vec![VoiceTrack::Mic, VoiceTrack::Discord],
            split: Some(VoiceSplit {
                voices_found: found.len() as u32 - 1,
                speakers: found,
                segments: Vec::new(),
            }),
        };
        store.sync_clip(clip, Some(&subtitles), Some(&transcript), "You")?;
    }
    Ok(())
}

/// The games with a detector of the mock and of the mockups of `design/v2/spec.md` section
/// 20: Valorant and Overwatch 2, each with each kind. The real list of this build is
/// [`crate::highlights::detector_games`] (step 1: Valorant with kills and deaths).
pub fn mock_highlight_games() -> Vec<HighlightGame> {
    use fn8_types::highlight::HighlightKind;
    let kinds = vec![
        HighlightKind::Kill,
        HighlightKind::Ace,
        HighlightKind::Clutch,
        HighlightKind::Death,
    ];
    ["Valorant", "Overwatch 2"]
        .into_iter()
        .map(|game| HighlightGame {
            game: game.into(),
            kinds: kinds.clone(),
        })
        .collect()
}

/// Canonical sample recorder [`Status`] used by [`MockBackend`] and contract fixtures.
pub fn sample_status() -> Status {
    Status {
        state: RecorderState::Buffering,
        game: Some("Valorant".into()),
        game_path: Some(
            r"C:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe"
                .into(),
        ),
        watching: false,
        clip_seconds: 30,
        limit_bytes: DISCORD_FREE_LIMIT_BYTES,
        encoder: "h264_nvenc 1600x900 60 fps 4.94 Mbps".into(),
        error: None,
        // 2026-12-07 21:30:05 in the Netherlands (20:30:05 UTC): an F8 press that saved.
        last_press: Some(fn8_types::ipc::KeyPress {
            key: "F8".into(),
            at_ms: 1_796_675_405_000,
            buffer_on: true,
            result: fn8_types::ipc::PressResult::Saved {
                path: r"C:\Users\Sam\Videos\fn8\Valorant\Valorant 2026-12-07 21-30-05.mp4".into(),
                bytes: 18_420_000,
            },
        }),
        health: fn8_types::ipc::BufferHealth::Ok,
        buffer_restarts: 0,
        buffer_mode: BufferMode::Auto,
        version: "0.1.240".into(),
        highlights: fn8_types::highlight::HighlightsStatus::default(),
        disk: fn8_types::ipc::DiskStatus {
            state: fn8_types::ipc::DiskState::Ok,
            free_bytes: 412_300_000_000,
        },
        mic_held: false,
    }
}

/// Sample microphones used by [`MockBackend`] and the contract fixtures: the default device,
/// a SteelSeries Sonar virtual device with a long name, and a headset.
pub fn sample_input_devices() -> Vec<InputDevice> {
    let device = |guid: &str, name: &str, is_default| InputDevice {
        id: format!("{{0.0.1.00000000}}.{{{guid}}}"),
        name: name.into(),
        is_default,
    };
    vec![
        device(
            "5f0c2a1e-7b3d-4c8e-9a61-2d4b8e0f13a7",
            "Microphone (Fifine AM8)",
            true,
        ),
        device(
            "a93e6d42-1c57-4f0b-8e2d-6b7a9c3f5e01",
            "Sonar - Microphone (SteelSeries Sonar Virtual Audio Device)",
            false,
        ),
        device(
            "c1d47b88-3e2a-4b6f-a0c9-8f5e2d1b7a64",
            "Headset Microphone (Arctis Nova 7)",
            false,
        ),
    ]
}

/// Canonical sample clips used by [`MockBackend`] and contract fixtures: the
/// clips of the design v2 mockups. The times are Central European Time on
/// 1 to 4 December 2026. The 3 newest clips have separate tracks (WP-A4): all 3,
/// game and microphone, game only. The Elden Ring clip of the editor mockups has all 3.
/// The other clips have none.
pub fn sample_clips(root: &Path) -> Vec<ClipMeta> {
    let limit = |mb: u64| Some(mb * 1_000_000);
    #[allow(clippy::too_many_arguments)]
    let sample = |game: &str,
                  file: &str,
                  created_unix_ms: i64,
                  duration_ms: u32,
                  bytes: u64,
                  limit_mb: u64,
                  favorite: bool,
                  title: Option<&str>| ClipMeta {
        path: root.join(game).join(file),
        game: game.into(),
        created_unix_ms,
        duration_ms,
        bytes,
        limit_bytes: limit(limit_mb),
        width: 1600,
        height: 900,
        fps: 60,
        favorite,
        title: title.map(str::to_string),
        tracks: Vec::new(),
        bookmarks: Vec::new(),
    };
    let mut clips = vec![
        sample(
            "Valorant",
            "Valorant 2026-12-04 21-30-33.mp4",
            1_796_416_233_000,
            30_000,
            18_352_000,
            20,
            true,
            Some("Clutch 1v3 on Ascent"),
        ),
        sample(
            "Valorant",
            "Valorant 2026-12-04 21-12-33.mp4",
            1_796_415_153_000,
            30_000,
            18_852_000,
            20,
            false,
            None,
        ),
        sample(
            "Counter-Strike 2",
            "Counter-Strike 2 2026-12-04 20-47-33.mp4",
            1_796_413_653_000,
            30_000,
            21_252_000,
            20,
            false,
            Some("Ace on Mirage"),
        ),
        sample(
            "Rocket League",
            "Rocket League 2026-12-04 19-58-33.mp4",
            1_796_410_713_000,
            30_000,
            17_552_000,
            20,
            false,
            Some("Ceiling shot"),
        ),
        sample(
            "Elden Ring",
            "Elden Ring 2026-12-03 23-05-41.mp4",
            1_796_335_541_000,
            60_000,
            47_052_000,
            50,
            true,
            Some("Malenia, finally"),
        ),
        sample(
            "Counter-Strike 2",
            "Counter-Strike 2 2026-12-03 22-41-33.mp4",
            1_796_334_093_000,
            30_000,
            18_652_000,
            20,
            false,
            None,
        ),
        sample(
            "Helldivers 2",
            "Helldivers 2 2026-12-03 21-15-33.mp4",
            1_796_328_933_000,
            30_000,
            19_152_000,
            20,
            false,
            None,
        ),
        sample(
            "Rocket League",
            "Rocket League 2026-12-03 20-02-33.mp4",
            1_796_324_553_000,
            15_000,
            9_552_000,
            20,
            false,
            Some("Double save"),
        ),
        sample(
            "Rocket League",
            "Rocket League 2026-12-03 18-26-33.mp4",
            1_796_318_793_000,
            30_000,
            17_852_000,
            20,
            true,
            Some("Flip reset shot"),
        ),
        sample(
            "Overwatch 2",
            "Overwatch 2 2026-12-02 22-10-33.mp4",
            1_796_245_833_000,
            30_000,
            18_752_000,
            20,
            false,
            Some("Widow 4k"),
        ),
        sample(
            "Apex Legends",
            "Apex Legends 2026-12-02 21-44-33.mp4",
            1_796_244_273_000,
            30_000,
            19_352_000,
            20,
            false,
            None,
        ),
        sample(
            "Valorant",
            "Valorant 2026-12-02 20-31-33.mp4",
            1_796_239_893_000,
            30_000,
            18_152_000,
            20,
            false,
            Some("Flick"),
        ),
        sample(
            "Valorant",
            "Valorant 2026-12-02 20-05-33.mp4",
            1_796_238_333_000,
            30_000,
            18_452_000,
            20,
            false,
            None,
        ),
        sample(
            "Rocket League",
            "Rocket League 2026-12-01 22-14-33.mp4",
            1_796_159_673_000,
            15_000,
            9_052_000,
            20,
            false,
            Some("Pinch shot from midfield"),
        ),
        sample(
            "Counter-Strike 2",
            "Counter-Strike 2 2026-12-01 20-40-33.mp4",
            1_796_154_033_000,
            30_000,
            18_252_000,
            20,
            false,
            Some("No-scope shot"),
        ),
    ];
    let track = |id: TrackId| TrackInfo::new(id, id.channels());
    clips[0].tracks = TrackId::ALL.into_iter().map(track).collect();
    clips[1].tracks = vec![track(TrackId::Game), track(TrackId::Mic)];
    clips[2].tracks = vec![track(TrackId::Game)];
    clips[4].tracks = TrackId::ALL.into_iter().map(track).collect();
    clips
}

fn default_mock_config_toml(clip_folder: &Path) -> String {
    let folder = clip_folder.display();
    format!(
        "# fn8 user settings\n\
         start_with_windows = false\n\
         \n\
         [clip]\n\
         seconds = 30 # default replay length\n\
         limit_bytes = 20000000\n\
         profile = \"fluid\"\n\
         copy_to_clipboard = true\n\
         \n\
         [capture]\n\
         mode = \"window\"\n\
         max_fps = 60\n\
         cursor = true\n\
         \n\
         [audio]\n\
         source = \"game_only\"\n\
         microphone = true\n\
         discord_voice = true\n\
         bitrate = 128000\n\
         normalize = true\n\
         \n\
         [hotkey]\n\
         save_vk = 119\n\
         \n\
         [confirm]\n\
         sound = true\n\
         volume = 60\n\
         \n\
         [storage]\n\
         folder = '{folder}'\n\
         cap_bytes = 50000000000\n\
         \n\
         [games]\n\
         auto_arm = true\n\
         allow = [\"osu!.exe\"]\n\
         deny = []\n\
         folders = ['D:\\Games']\n\
         overrides = {{ 'D:\\Games\\Hollow Knight' = {{ clip_seconds = 60, microphone = false }} }}\n"
    )
}

#[cfg(test)]
mod tests {
    use std::io;

    use fn8_types::budget::DISCORD_NITRO_BASIC_LIMIT_BYTES;

    use super::*;

    struct FailingRecycler;

    impl Recycler for FailingRecycler {
        fn recycle(&self, _path: &Path) -> io::Result<()> {
            Err(io::Error::other("recycle bin is full"))
        }

        fn restore(&self, _path: &Path) -> io::Result<()> {
            Err(io::Error::other("nothing to restore"))
        }
    }

    fn first_path(backend: &MockBackend) -> PathBuf {
        backend.list_clips(&ClipFilter::default()).unwrap()[0]
            .path
            .clone()
    }

    #[test]
    fn list_is_newest_first_and_filters() {
        let backend = MockBackend::new();
        let all = backend.list_clips(&ClipFilter::default()).unwrap();
        assert_eq!(all.len(), 15);
        assert!(
            all.windows(2)
                .all(|w| w[0].created_unix_ms >= w[1].created_unix_ms)
        );

        let by_game = ClipFilter {
            game: Some("valorant".into()),
            ..ClipFilter::default()
        };
        let largest = ClipFilter {
            sort: crate::types::ClipSort::Largest,
            ..ClipFilter::default()
        };
        let sizes: Vec<u64> = backend
            .list_clips(&largest)
            .unwrap()
            .iter()
            .map(|c| c.bytes)
            .collect();
        assert!(sizes.windows(2).all(|w| w[0] >= w[1]), "{sizes:?}");
        assert_eq!(backend.list_clips(&by_game).unwrap().len(), 4);
        let favorites = ClipFilter {
            favorites_only: true,
            ..ClipFilter::default()
        };
        assert!(
            backend
                .list_clips(&favorites)
                .unwrap()
                .iter()
                .all(|c| c.favorite)
        );
        let query = ClipFilter {
            query: Some("MIRAGE".into()),
            ..ClipFilter::default()
        };
        assert_eq!(
            backend.list_clips(&query).unwrap()[0].game,
            "Counter-Strike 2"
        );
    }

    #[test]
    fn delete_goes_through_the_recycler_and_undo_restores() {
        let recycler = Arc::new(RecordingRecycler::new());
        let backend = MockBackend::with_recycler(recycler.clone());
        let path = first_path(&backend);

        let deleted = backend.delete_clip(&path).unwrap();
        assert!(deleted.can_undo);
        assert_eq!(recycler.recycled_paths(), vec![path.clone()]);
        assert_eq!(
            backend.list_clips(&ClipFilter::default()).unwrap().len(),
            14
        );

        backend.undo_delete(&path).unwrap();
        assert_eq!(recycler.restored_paths(), vec![path.clone()]);
        assert_eq!(first_path(&backend), path);
        assert!(matches!(
            backend.undo_delete(&path),
            Err(BackendError::NotFound(_))
        ));
    }

    #[test]
    fn failed_recycle_keeps_the_clip() {
        let backend = MockBackend::with_recycler(Arc::new(FailingRecycler));
        let path = first_path(&backend);
        assert!(matches!(
            backend.delete_clip(&path),
            Err(BackendError::Recycle(_))
        ));
        assert_eq!(first_path(&backend), path);
    }

    #[test]
    fn rename_keeps_folder_and_extension_and_rejects_bad_names() {
        let backend = MockBackend::new();
        let path = first_path(&backend);
        let renamed = backend.rename_clip(&path, "  best round ").unwrap();
        assert_eq!(renamed.path, path.with_file_name("best round.mp4"));
        assert!(matches!(
            backend.rename_clip(&renamed.path, "a/b"),
            Err(BackendError::InvalidInput(_))
        ));
        assert!(matches!(
            backend.rename_clip(&renamed.path, "  "),
            Err(BackendError::InvalidInput(_))
        ));
        let other = backend.list_clips(&ClipFilter::default()).unwrap()[3]
            .path
            .clone();
        let taken = other.file_stem().unwrap().to_str().unwrap().to_owned();
        let same_folder = backend.rename_clip(&renamed.path, &taken);
        assert_eq!(
            same_folder.is_err(),
            other.parent() == renamed.path.parent()
        );
    }

    #[test]
    fn favorite_and_title() {
        let backend = MockBackend::new();
        let path = first_path(&backend);
        assert!(!backend.set_favorite(&path, false).unwrap().favorite);
        assert_eq!(
            backend
                .set_title(&path, Some("  ace  ".into()))
                .unwrap()
                .title
                .as_deref(),
            Some("ace")
        );
        assert_eq!(
            backend.set_title(&path, Some(" ".into())).unwrap().title,
            None
        );
    }

    #[test]
    fn copy_drag_and_unknown_paths() {
        let backend = MockBackend::new();
        let path = first_path(&backend);
        let one = [path.clone()];
        backend.copy_to_clipboard(&one).unwrap();
        assert_eq!(backend.start_drag(&one).unwrap(), one);
        let log = backend.audit_log();
        assert_eq!(log.copied_paths, vec![path.clone()]);
        assert_eq!(log.dragged_paths, vec![path.clone()]);
        let unknown = [path, PathBuf::from(r"C:\nowhere.mp4")];
        assert!(matches!(
            backend.copy_to_clipboard(&unknown),
            Err(BackendError::NotFound(_))
        ));
        assert!(matches!(
            backend.start_drag(&unknown),
            Err(BackendError::NotFound(_))
        ));
        assert!(backend.copy_to_clipboard(&[]).is_err());
    }

    #[test]
    fn write_config_to_file_keeps_comments_and_updates_status() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs_write(
            &path,
            "# mine\n[clip]\nseconds = 20 # short\n[extra]\nkeep = true\n",
        );
        let backend =
            MockBackend::with_config_path(path.clone(), Arc::new(RecordingRecycler::new()));
        assert!(!backend.is_first_run().unwrap());

        let mut config = backend.read_config().unwrap();
        assert_eq!(config.clip.seconds, 20);
        config.clip.limit_bytes = DISCORD_NITRO_BASIC_LIMIT_BYTES;
        backend.write_config(&config).unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("# mine")
                && text.contains("seconds = 20 # short")
                && text.contains("keep = true")
        );
        assert_eq!(backend.read_config().unwrap(), config);
        assert_eq!(
            backend.status().unwrap().unwrap().limit_bytes,
            DISCORD_NITRO_BASIC_LIMIT_BYTES
        );
        assert_eq!(backend.config_path(), Some(path));
    }

    #[test]
    fn first_run_stores_the_discord_tier() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let backend =
            MockBackend::with_config_path(path.clone(), Arc::new(RecordingRecycler::new()));
        assert!(backend.is_first_run().unwrap());
        assert!(backend.complete_first_run(0).is_err());
        backend
            .complete_first_run(DISCORD_NITRO_BASIC_LIMIT_BYTES)
            .unwrap();
        assert!(!backend.is_first_run().unwrap());
        assert_eq!(
            read_config_file(&path).unwrap().clip.limit_bytes,
            DISCORD_NITRO_BASIC_LIMIT_BYTES
        );
    }

    #[test]
    fn export_fits_the_target_and_copy_snaps_to_seconds() {
        let backend = MockBackend::new();
        let parts = Mutex::new(Vec::new());
        let export = |request: ExportRequest| {
            backend.check_export(&request)?;
            let task = ExportTask {
                request,
                settings: backend.read_config()?,
            };
            backend.run_export(
                &task,
                &|part| parts.lock().unwrap().push(part),
                &AtomicBool::new(false),
            )
        };
        let source = backend.list_clips(&ClipFilter::default()).unwrap()[1].clone();
        let mut edits = ClipEdits::new(source.duration_ms);
        edits.start_ms = 1_400;
        edits.end_ms = 9_200;
        let request = |target, keyframe_copy| ExportRequest {
            clip_path: source.path.clone(),
            edits: edits.clone(),
            target,
            copy_to_clipboard: true,
            keyframe_copy,
            output: ExportOutput::SaveAsNew,
        };

        let fit = export(request(
            ExportTarget::Custom {
                limit_bytes: 2_000_000,
                max_height: None,
                max_fps: None,
            },
            false,
        ))
        .unwrap();
        assert!(fit.bytes <= 2_000_000, "{} B", fit.bytes);
        assert_eq!(fit.duration_ms, 7_800);
        assert_eq!(*parts.lock().unwrap(), vec![0.0, 1.0]);

        let copy = export(request(ExportTarget::Original, true)).unwrap();
        assert_eq!(copy.duration_ms, 9_000);
        assert_eq!((copy.width, copy.height), (source.width, source.height));
        assert_ne!(copy.path, fit.path);
        // The export copies nothing: the queue copies with the copy rule.
        assert!(backend.audit_log().copied_paths.is_empty());

        assert!(
            backend
                .check_export(&request(ExportTarget::Fit20Mb, true))
                .is_err()
        );
        // Save copy does not encode: speed needs Export.
        let mut slow = edits.clone();
        slow.parts[0].speed = fn8_types::edit::Speed::Half;
        let slow_copy = ExportRequest {
            edits: slow,
            ..request(ExportTarget::Original, true)
        };
        assert!(matches!(
            backend.check_export(&slow_copy),
            Err(BackendError::CopyNeedsReencode)
        ));
        // A cancel before the start makes nothing.
        let task = ExportTask {
            request: request(ExportTarget::Fit20Mb, false),
            settings: backend.read_config().unwrap(),
        };
        assert!(matches!(
            backend.run_export(&task, &|_| {}, &AtomicBool::new(true)),
            Err(BackendError::Cancelled)
        ));
    }

    /// The clip versions of the mock: Save keeps one card with the facts of the render,
    /// Original brings the original back and keeps the edits, copy and drag-out take the
    /// current version, and delete, undo and rename take both files.
    #[test]
    fn mock_save_original_delete_and_rename_keep_one_card() {
        let recycler = Arc::new(RecordingRecycler::new());
        let backend = MockBackend::with_recycler(recycler.clone());
        let save = |path: &Path, edits: &ClipEdits| {
            let task = ExportTask {
                request: ExportRequest {
                    clip_path: path.to_path_buf(),
                    edits: edits.clone(),
                    target: ExportTarget::Fit20Mb,
                    copy_to_clipboard: false,
                    keyframe_copy: false,
                    output: ExportOutput::Save,
                },
                settings: backend.read_config().unwrap(),
            };
            backend.run_export(&task, &|_| {}, &AtomicBool::new(false))
        };
        let before = backend.list_clips(&ClipFilter::default()).unwrap();
        let source = before[4].clone();
        assert_eq!(source.title.as_deref(), Some("Malenia, finally"));
        let mut edits = ClipEdits::new(source.duration_ms);
        edits.end_ms = 40_000;
        backend.set_clip_edits(&source.path, Some(&edits)).unwrap();

        let card = save(&source.path, &edits).unwrap();
        let edited = edited_path(&source.path);
        assert_eq!(card.path, source.path, "the card keeps the clip");
        assert_eq!(card.duration_ms, 40_000);
        assert!(card.bytes <= 20_000_000 && card.limit_bytes == Some(20_000_000));
        let version = card.edited.clone().unwrap();
        assert_eq!(version.path, edited);
        assert!(version.up_to_date);
        assert_eq!(version.original, crate::types::FileFacts::of(&source));
        assert_eq!(card.original().duration_ms, source.duration_ms);
        assert_eq!(card.last_target, Some(ExportTarget::Fit20Mb));
        assert_eq!(version.target, Some(ExportTarget::Fit20Mb));
        let after = backend.list_clips(&ClipFilter::default()).unwrap();
        assert_eq!(after.len(), before.len(), "one card for the clip");
        let usage = backend.storage_usage().unwrap();
        assert_eq!(
            usage.used_bytes,
            before.iter().map(|c| c.bytes).sum::<u64>() + card.bytes,
            "the storage counts both files"
        );

        // A Save as new with another target changes the last target, never the target of
        // the edited version.
        let task = ExportTask {
            request: ExportRequest {
                clip_path: source.path.clone(),
                edits: edits.clone(),
                target: ExportTarget::Fit50Mb,
                copy_to_clipboard: false,
                keyframe_copy: false,
                output: ExportOutput::SaveAsNew,
            },
            settings: backend.read_config().unwrap(),
        };
        backend
            .run_export(&task, &|_| {}, &AtomicBool::new(false))
            .unwrap();
        let card = backend.clip(&source.path).unwrap();
        assert_eq!(card.last_target, Some(ExportTarget::Fit50Mb));
        assert_eq!(card.edited.unwrap().target, Some(ExportTarget::Fit20Mb));

        // New edits: the render is out of date.
        edits.end_ms = 30_000;
        backend.set_clip_edits(&source.path, Some(&edits)).unwrap();
        assert!(
            !backend
                .clip(&source.path)
                .unwrap()
                .edited
                .unwrap()
                .up_to_date
        );

        // Copy and drag-out take the current version.
        backend
            .copy_to_clipboard(std::slice::from_ref(&source.path))
            .unwrap();
        assert_eq!(backend.clipboard(), Some(vec![edited.clone()]));
        assert_eq!(
            backend
                .start_drag(std::slice::from_ref(&source.path))
                .unwrap(),
            vec![edited.clone()]
        );

        // Rename: the edited version follows.
        let renamed = backend.rename_clip(&source.path, "Malenia").unwrap();
        let renamed_edited = edited_path(&renamed.path);
        assert_eq!(renamed.edited.as_ref().unwrap().path, renamed_edited);
        assert!(matches!(
            backend.rename_clip(&renamed.path, "Malenia.edit"),
            Err(BackendError::InvalidInput(_))
        ));

        // Original: the edited version goes to the recycler, the edits stay, and the
        // clipboard follows the clip.
        backend.set_clipboard(Some(vec![renamed_edited.clone()]));
        let original = backend.revert_to_original(&renamed.path).unwrap();
        assert_eq!(backend.clipboard(), Some(vec![renamed.path.clone()]));
        assert_eq!(original.edited, None);
        assert_eq!(original.bytes, source.bytes);
        assert_eq!(
            backend.clip_edits(&renamed.path).unwrap(),
            Some(edits.clone())
        );
        assert_eq!(recycler.recycled_paths(), vec![renamed_edited.clone()]);

        // Delete takes both files; undo brings both back.
        save(&renamed.path, &edits).unwrap();
        backend.delete_clip(&renamed.path).unwrap();
        assert_eq!(
            recycler.recycled_paths()[1..],
            [renamed_edited.clone(), renamed.path.clone()]
        );
        let back = backend.undo_delete(&renamed.path).unwrap();
        assert!(back.edited.is_some());
        assert_eq!(
            recycler.restored_paths(),
            vec![renamed.path.clone(), renamed_edited]
        );
    }

    /// `Original` with the fake clipboard: only the edited version of the same clip alone on
    /// the clipboard becomes the original. Anything else stays, and nothing is written.
    #[test]
    fn original_swaps_only_the_edited_version_of_its_clip() {
        let backend = MockBackend::new();
        let clips = backend.list_clips(&ClipFilter::default()).unwrap();
        let (clip, other) = (clips[0].path.clone(), clips[1].path.clone());
        let edited = edited_path(&clip);
        let save = || {
            let mut edits = ClipEdits::new(clips[0].duration_ms);
            edits.end_ms = 20_000;
            let task = ExportTask {
                request: ExportRequest {
                    clip_path: clip.clone(),
                    edits,
                    target: ExportTarget::Fit20Mb,
                    copy_to_clipboard: false,
                    keyframe_copy: false,
                    output: ExportOutput::Save,
                },
                settings: backend.read_config().unwrap(),
            };
            backend
                .run_export(&task, &|_| {}, &AtomicBool::new(false))
                .unwrap();
        };
        for content in [
            Some(vec![edited.clone(), other.clone()]),
            Some(vec![other.clone()]),
            Some(vec![clip.clone()]),
            None,
        ] {
            save();
            backend.set_clipboard(content.clone());
            backend.revert_to_original(&clip).unwrap();
            assert_eq!(backend.clipboard(), content);
        }
        assert!(backend.audit_log().copied_paths.is_empty(), "no write");
        save();
        backend.set_clipboard(Some(vec![edited]));
        backend.revert_to_original(&clip).unwrap();
        assert_eq!(backend.clipboard(), Some(vec![clip.clone()]));
        assert_eq!(backend.audit_log().copied_paths, vec![clip]);
    }

    #[test]
    fn edits_are_stored_checked_and_follow_a_rename() {
        let backend = MockBackend::new();
        let clip = backend.list_clips(&ClipFilter::default()).unwrap()[0].clone();
        assert_eq!(backend.clip_edits(&clip.path).unwrap(), None);
        let mut edits = ClipEdits::new(clip.duration_ms);
        edits.crop_9x16 = Some(0.5);
        backend.set_clip_edits(&clip.path, Some(&edits)).unwrap();
        let renamed = backend.rename_clip(&clip.path, "Ace").unwrap();
        assert_eq!(
            backend.clip_edits(&renamed.path).unwrap(),
            Some(edits.clone())
        );
        let mut bad = edits;
        bad.end_ms = clip.duration_ms + 1;
        assert!(matches!(
            backend.set_clip_edits(&renamed.path, Some(&bad)),
            Err(BackendError::InvalidInput(_))
        ));
        backend.set_clip_edits(&renamed.path, None).unwrap();
        assert_eq!(backend.clip_edits(&renamed.path).unwrap(), None);
        assert!(backend.clip_edits(Path::new(r"C:\nowhere.mp4")).is_err());
    }

    #[test]
    fn keep_moves_a_listed_clip_with_its_edits_and_its_hold() {
        let backend = MockBackend::new();
        let listed = backend.add_listed_clip();
        let card = backend.clip(&listed).unwrap();
        assert_eq!(card.list(), crate::highlights::ClipList::Highlights);
        assert_eq!(backend.highlights_usage().unwrap().clip_count, 1);
        let mut edits = ClipEdits::new(card.duration_ms);
        edits.start_ms = 1000;
        backend.set_clip_edits(&listed, Some(&edits)).unwrap();
        backend.hold_clip(&listed).unwrap();
        let kept = backend.keep_clip(&listed).unwrap();
        assert_ne!(kept.path, listed);
        assert_eq!(kept.list(), crate::highlights::ClipList::Clips);
        assert!(kept.highlight.as_ref().is_some_and(|h| h.kept && !h.listed));
        assert_eq!(backend.clip_edits(&kept.path).unwrap(), Some(edits));
        assert_eq!(backend.audit_log().held_paths, vec![kept.path.clone()]);
        assert!(backend.clip(&listed).is_err(), "the old path is gone");
        assert_eq!(backend.highlights_usage().unwrap().clip_count, 0);
        // A clip of the list Clips cannot be kept.
        assert!(backend.keep_clip(&kept.path).is_err());
    }

    #[test]
    fn the_key_test_of_the_mock_gives_the_answer_that_a_test_set() {
        let backend = MockBackend::new();
        assert!(backend.test_hotkey(TestKey::Save).unwrap().pressed);
        backend.set_key_test(MockKeyTest::NotPressed);
        let missed = backend.test_hotkey(TestKey::Save).unwrap();
        assert!(!missed.pressed);
        assert_eq!(missed.key_name, "F8");
        backend.set_key_test(MockKeyTest::Held);
        let held = backend.test_hotkey(TestKey::Save).unwrap_err();
        assert!(held.to_string().contains("another program"), "{held}");
        backend.set_key_test(MockKeyTest::NotRunning);
        assert!(matches!(
            backend.test_hotkey(TestKey::Save),
            Err(BackendError::RecorderNotRunning)
        ));
    }

    #[test]
    fn a_list_over_its_cap_has_its_oldest_clips_over_the_cap() {
        let backend = MockBackend::new();
        let mut config = backend.read_config().unwrap();
        config.highlights.cap_bytes = 1_000_000_000;
        backend.write_config(&config).unwrap();
        let paths = backend.add_listed_clips(3, 400_000_000);
        let usage = backend.highlights_usage().unwrap();
        assert_eq!(usage.clip_count, 3);
        assert_eq!(usage.used_bytes, 1_200_000_000);
        // 200 MB over the cap: the oldest clip goes.
        assert_eq!((usage.over_count, usage.over_bytes), (1, 400_000_000));
        // `Expires next`: 5 clips of the limit more need room too, the oldest first.
        assert_eq!(usage.expiring.first(), Some(&paths[0]));
        // Under the cap: nothing over it.
        config.highlights.cap_bytes = 2_000_000_000;
        backend.write_config(&config).unwrap();
        assert_eq!(backend.highlights_usage().unwrap().over_count, 0);
    }

    #[test]
    fn the_sample_voices_have_clips_and_a_day() {
        let backend = MockBackend::new();
        assert!(
            backend.voices().list().is_empty(),
            "a new mock has no voice"
        );
        backend.add_sample_voices().unwrap();
        let voices: Vec<(String, u32, bool)> = backend
            .voices()
            .list()
            .iter()
            .map(|v| (v.name.clone(), v.clips, v.last_unix_ms > 0))
            .collect();
        assert_eq!(
            voices,
            vec![
                ("You".to_owned(), 3, true),
                ("Alex".to_owned(), 1, true),
                ("Mira".to_owned(), 3, true),
            ]
        );
        // A store with voices keeps them.
        backend.add_sample_voices().unwrap();
        assert_eq!(backend.voices().list().len(), 3);
    }

    fn fs_write(path: &Path, text: &str) {
        std::fs::write(path, text).unwrap();
    }
}

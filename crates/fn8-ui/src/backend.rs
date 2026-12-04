//! Backend trait and in-memory mock implementation for `fn8-ui`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use fn8_types::budget::{DISCORD_FREE_LIMIT_BYTES, DISCORD_NITRO_BASIC_LIMIT_BYTES};
use fn8_types::clip::ClipMeta;
use fn8_types::config::Config;
use fn8_types::events::RecorderState;
use fn8_types::ipc::Status;

use crate::config_store::{parse_config, read_config_file, update_config_toml, write_config_file};
use crate::error::BackendError;
use crate::types::{
    ClipFilter, DeletedClip, ExportPrediction, ExportPredictionRequest, ExportRequest,
    HotkeyTestResult, StorageUsage, predict_export_budget, vk_to_label,
};

/// Abstraction for deleting a clip without permanent removal (Recycle Bin in production,
/// recording fake in tests and mock mode).
pub trait Recycler: Send + Sync {
    /// Send the file at `path` to the recycler.
    fn recycle(&self, path: &Path) -> std::io::Result<()>;
}

/// Fake recycler that records deleted paths in memory without touching the OS Recycle Bin.
#[derive(Debug, Default)]
pub struct RecordingRecycler {
    recycled: Mutex<Vec<PathBuf>>,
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
}

impl Recycler for RecordingRecycler {
    fn recycle(&self, path: &Path) -> std::io::Result<()> {
        self.recycled
            .lock()
            .expect("recording recycler mutex poisoned")
            .push(path.to_path_buf());
        Ok(())
    }
}

/// Operations required by the `fn8-ui` screens.
///
/// Wave 1 ships [`MockBackend`]. Wave 2 wires the real IPC, library, and clipboard backend
/// behind this trait without changing the Tauri commands or Svelte frontend.
pub trait Backend: Send + Sync {
    /// Fetch the current recorder status.
    fn status(&self) -> Result<Status, BackendError>;

    /// Turn the recorder buffer on or off and return the updated status.
    fn set_buffer(&self, on: bool) -> Result<Status, BackendError>;

    /// Ask the recorder to save the current ring buffer immediately.
    fn save_now(&self) -> Result<(), BackendError>;

    /// Run a hotkey test press check for the configured save key.
    fn test_hotkey(&self) -> Result<HotkeyTestResult, BackendError>;

    /// Return whether the first-run wizard should be shown.
    fn is_first_run(&self) -> Result<bool, BackendError>;

    /// Finish the first-run wizard by persisting the chosen Discord upload size limit.
    fn complete_first_run(&self, limit_bytes: u64) -> Result<Config, BackendError>;

    /// List clips matching `filter`, ordered newest first.
    fn list_clips(&self, filter: &ClipFilter) -> Result<Vec<ClipMeta>, BackendError>;

    /// Return clip folder usage and configured storage cap.
    fn storage_usage(&self) -> Result<StorageUsage, BackendError>;

    /// Toggle or set the favorite flag on the clip at `path`.
    fn set_favorite(&self, path: &Path, favorite: bool) -> Result<ClipMeta, BackendError>;

    /// Set or clear the user-facing display title on the clip at `path`.
    fn set_title(&self, path: &Path, title: Option<String>) -> Result<ClipMeta, BackendError>;

    /// Rename the clip file stem (without extension) and return the updated metadata.
    fn rename_clip(&self, path: &Path, new_stem: &str) -> Result<ClipMeta, BackendError>;

    /// Remove a clip by sending it through the configured [`Recycler`].
    fn delete_clip(&self, path: &Path) -> Result<DeletedClip, BackendError>;

    /// Restore a recently deleted clip when undo is available.
    fn undo_delete(&self, path: &Path) -> Result<ClipMeta, BackendError>;

    /// Put the clip file onto the clipboard (`CF_HDROP` in production).
    fn copy_to_clipboard(&self, path: &Path) -> Result<(), BackendError>;

    /// Initiate an OS drag-out of the clip file.
    fn start_drag(&self, path: &Path) -> Result<(), BackendError>;

    /// Open the folder containing `path` in the OS file explorer.
    fn open_folder(&self, path: &Path) -> Result<(), BackendError>;

    /// Read the user configuration.
    fn read_config(&self) -> Result<Config, BackendError>;

    /// Write the user configuration with `toml_edit`, preserving comments and unknown keys.
    fn write_config(&self, config: &Config) -> Result<Config, BackendError>;

    /// Calculate predicted file size and output format for a trim/export configuration.
    fn predict_export(
        &self,
        request: &ExportPredictionRequest,
    ) -> Result<ExportPrediction, BackendError> {
        predict_export_budget(request)
    }

    /// Export a trimmed clip (or instant keyframe copy) and return metadata for the output clip.
    fn export_clip(&self, request: &ExportRequest) -> Result<ClipMeta, BackendError>;
}

/// Snapshot of side-effect calls recorded by [`MockBackend`] for automated tests.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MockAuditLog {
    /// Paths copied to clipboard.
    pub copied_paths: Vec<PathBuf>,
    /// Paths passed to drag-out.
    pub dragged_paths: Vec<PathBuf>,
    /// Paths passed to open folder.
    pub opened_folders: Vec<PathBuf>,
    /// Number of times `save_now` was invoked.
    pub save_now_count: usize,
}

#[derive(Debug)]
struct MockState {
    status: Status,
    clips: Vec<ClipMeta>,
    deleted: HashMap<PathBuf, ClipMeta>,
    config_toml: String,
    config_path: Option<PathBuf>,
    clip_folder: PathBuf,
    first_run: bool,
    audit: MockAuditLog,
}

/// In-memory [`Backend`] with sample clips for Wave 1 development and tests.
pub struct MockBackend {
    state: Mutex<MockState>,
    recycler: Arc<dyn Recycler>,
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
            config_toml: initial_toml,
            config_path: None,
            clip_folder,
            first_run: false,
            audit: MockAuditLog::default(),
        };
        Self {
            state: Mutex::new(state),
            recycler,
        }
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
}

impl Default for MockBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend for MockBackend {
    fn status(&self) -> Result<Status, BackendError> {
        let state = self.state.lock().expect("mock backend mutex poisoned");
        Ok(state.status.clone())
    }

    fn set_buffer(&self, on: bool) -> Result<Status, BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.status.state = if on {
            RecorderState::Buffering
        } else {
            RecorderState::Off
        };
        state.status.error = None;
        Ok(state.status.clone())
    }

    fn save_now(&self) -> Result<(), BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.audit.save_now_count += 1;
        Ok(())
    }

    fn test_hotkey(&self) -> Result<HotkeyTestResult, BackendError> {
        let config = self.read_config()?;
        let vk = config.hotkey.save_vk;
        Ok(HotkeyTestResult {
            pressed: true,
            vk,
            key_name: vk_to_label(vk),
        })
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

    fn list_clips(&self, filter: &ClipFilter) -> Result<Vec<ClipMeta>, BackendError> {
        let state = self.state.lock().expect("mock backend mutex poisoned");
        let game_filter = filter
            .game
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase);
        let query_filter = filter
            .query
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase);

        let mut clips: Vec<ClipMeta> = state
            .clips
            .iter()
            .filter(|clip| {
                if filter.favorites_only && !clip.favorite {
                    return false;
                }
                if let Some(ref game) = game_filter
                    && clip.game.to_lowercase() != *game
                {
                    return false;
                }
                if let Some(ref query) = query_filter {
                    let in_game = clip.game.to_lowercase().contains(query);
                    let in_title = clip
                        .title
                        .as_deref()
                        .is_some_and(|t| t.to_lowercase().contains(query));
                    let in_file = clip
                        .path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.to_lowercase().contains(query));
                    if !(in_game || in_title || in_file) {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect();

        clips.sort_by(|a, b| b.created_unix_ms.cmp(&a.created_unix_ms));
        Ok(clips)
    }

    fn storage_usage(&self) -> Result<StorageUsage, BackendError> {
        let config = self.read_config()?;
        let state = self.state.lock().expect("mock backend mutex poisoned");
        let used_bytes = state.clips.iter().map(|c| c.bytes).sum();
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

    fn set_favorite(&self, path: &Path, favorite: bool) -> Result<ClipMeta, BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let clip = state
            .clips
            .iter_mut()
            .find(|c| c.path == path)
            .ok_or_else(|| BackendError::NotFound(path.display().to_string()))?;
        clip.favorite = favorite;
        Ok(clip.clone())
    }

    fn set_title(&self, path: &Path, title: Option<String>) -> Result<ClipMeta, BackendError> {
        let normalized = title.and_then(|t| {
            let trimmed = t.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        });
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let clip = state
            .clips
            .iter_mut()
            .find(|c| c.path == path)
            .ok_or_else(|| BackendError::NotFound(path.display().to_string()))?;
        clip.title = normalized;
        Ok(clip.clone())
    }

    fn rename_clip(&self, path: &Path, new_stem: &str) -> Result<ClipMeta, BackendError> {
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

        state.clips[index].path = new_path;
        Ok(state.clips[index].clone())
    }

    fn delete_clip(&self, path: &Path) -> Result<DeletedClip, BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let index = state
            .clips
            .iter()
            .position(|c| c.path == path)
            .ok_or_else(|| BackendError::NotFound(path.display().to_string()))?;

        self.recycler
            .recycle(path)
            .map_err(|err| BackendError::Recycle(err.to_string()))?;

        let clip = state.clips.remove(index);
        state.deleted.insert(clip.path.clone(), clip.clone());
        Ok(DeletedClip {
            clip,
            can_undo: true,
        })
    }

    fn undo_delete(&self, path: &Path) -> Result<ClipMeta, BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let clip = state
            .deleted
            .remove(path)
            .ok_or_else(|| BackendError::NotFound(path.display().to_string()))?;
        state.clips.push(clip.clone());
        Ok(clip)
    }

    fn copy_to_clipboard(&self, path: &Path) -> Result<(), BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        if !state.clips.iter().any(|c| c.path == path) {
            return Err(BackendError::NotFound(path.display().to_string()));
        }
        state.audit.copied_paths.push(path.to_path_buf());
        Ok(())
    }

    fn start_drag(&self, path: &Path) -> Result<(), BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        if !state.clips.iter().any(|c| c.path == path) {
            return Err(BackendError::NotFound(path.display().to_string()));
        }
        state.audit.dragged_paths.push(path.to_path_buf());
        Ok(())
    }

    fn open_folder(&self, path: &Path) -> Result<(), BackendError> {
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        state.audit.opened_folders.push(path.to_path_buf());
        Ok(())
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
        state.status.limit_bytes = config.clip.limit_bytes;
        Ok(config.clone())
    }

    fn export_clip(&self, request: &ExportRequest) -> Result<ClipMeta, BackendError> {
        let config = self.read_config()?;
        let mut state = self.state.lock().expect("mock backend mutex poisoned");
        let source = state
            .clips
            .iter()
            .find(|c| c.path == request.clip_path)
            .cloned()
            .ok_or_else(|| BackendError::NotFound(request.clip_path.display().to_string()))?;

        let prediction = predict_export_budget(&ExportPredictionRequest {
            source_width: source.width,
            source_height: source.height,
            source_fps: source.fps,
            source_bytes: source.bytes,
            source_duration_ms: source.duration_ms,
            start_ms: request.start_ms,
            end_ms: request.end_ms,
            target: request.target,
            audio_bitrate: config.audio.bitrate,
        })?;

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
            .unwrap_or_else(|| state.clip_folder.clone());

        let mut candidate = parent.join(format!("{stem} ({suffix}).mp4"));
        let mut counter = 2u32;
        while state.clips.iter().any(|c| c.path == candidate) {
            candidate = parent.join(format!("{stem} ({suffix} {counter}).mp4"));
            counter += 1;
        }

        let exported = ClipMeta {
            path: candidate,
            game: source.game,
            created_unix_ms: source.created_unix_ms + 1_000,
            duration_ms: prediction.duration_ms,
            bytes: prediction.predicted_bytes,
            limit_bytes: prediction.limit_bytes,
            width: prediction.output.width,
            height: prediction.output.height,
            fps: prediction.output.fps,
            favorite: false,
            title: source
                .title
                .map(|t| format!("{t} ({suffix})"))
                .or_else(|| Some(format!("{stem} ({suffix})"))),
        };

        if request.copy_to_clipboard {
            state.audit.copied_paths.push(exported.path.clone());
        }
        state.clips.push(exported.clone());
        Ok(exported)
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
    if trimmed.chars().any(|c| forbidden.contains(&c) || c.is_control()) {
        return Err(BackendError::InvalidInput(
            "clip name contains characters forbidden in Windows file names".into(),
        ));
    }
    Ok(trimmed.to_string())
}

/// Default clip folder path used when `Config.storage.folder` is `None`.
pub fn default_mock_clip_folder() -> PathBuf {
    PathBuf::from("C:/Users/Player/Videos/fn8")
}

/// Canonical sample recorder [`Status`] used by [`MockBackend`] and contract fixtures.
pub fn sample_status() -> Status {
    Status {
        state: RecorderState::Buffering,
        game: Some("Valorant".into()),
        clip_seconds: 30,
        limit_bytes: DISCORD_FREE_LIMIT_BYTES,
        encoder: "h264_nvenc 1600x900 60 fps 4.94 Mbps".into(),
        error: None,
    }
}

/// Canonical sample clips used by [`MockBackend`] and contract fixtures.
pub fn sample_clips(root: &Path) -> Vec<ClipMeta> {
    vec![
        ClipMeta {
            path: root.join("Valorant").join("Valorant 2026-12-04 21-30-05.mp4"),
            game: "Valorant".into(),
            created_unix_ms: 1_796_419_805_000,
            duration_ms: 30_000,
            bytes: 18_400_000,
            limit_bytes: Some(DISCORD_FREE_LIMIT_BYTES),
            width: 1600,
            height: 900,
            fps: 60,
            favorite: true,
            title: Some("Ascent 1v4 clutch".into()),
        },
        ClipMeta {
            path: root
                .join("Counter-Strike 2")
                .join("Counter-Strike 2 2026-12-04 19-12-40.mp4"),
            game: "Counter-Strike 2".into(),
            created_unix_ms: 1_796_411_560_000,
            duration_ms: 30_000,
            bytes: 21_600_000,
            limit_bytes: Some(DISCORD_FREE_LIMIT_BYTES),
            width: 1920,
            height: 1080,
            fps: 60,
            favorite: false,
            title: Some("Mirage AWP collateral".into()),
        },
        ClipMeta {
            path: root.join("Elden Ring").join("Elden Ring 2026-12-03 23-04-12.mp4"),
            game: "Elden Ring".into(),
            created_unix_ms: 1_796_339_052_000,
            duration_ms: 45_000,
            bytes: 46_200_000,
            limit_bytes: Some(DISCORD_NITRO_BASIC_LIMIT_BYTES),
            width: 2560,
            height: 1440,
            fps: 60,
            favorite: true,
            title: None,
        },
        ClipMeta {
            path: root.join("Valorant").join("Valorant 2026-12-03 18-45-00.mp4"),
            game: "Valorant".into(),
            created_unix_ms: 1_796_323_500_000,
            duration_ms: 15_000,
            bytes: 14_100_000,
            limit_bytes: Some(DISCORD_FREE_LIMIT_BYTES),
            width: 1920,
            height: 1080,
            fps: 60,
            favorite: false,
            title: Some("Pistol ace".into()),
        },
    ]
}

fn default_mock_config_toml(clip_folder: &Path) -> String {
    let folder = clip_folder.to_string_lossy().replace('\\', "/");
    format!(
        "# fn8 user settings\n\
         start_with_windows = false\n\
         \n\
         [clip]\n\
         seconds = 30 # default replay length\n\
         limit_bytes = 20000000\n\
         codec = \"h264\"\n\
         copy_to_clipboard = true\n\
         \n\
         [capture]\n\
         mode = \"monitor\"\n\
         max_fps = 60\n\
         cursor = true\n\
         \n\
         [audio]\n\
         source = \"game_only\"\n\
         microphone = false\n\
         bitrate = 128000\n\
         \n\
         [hotkey]\n\
         save_vk = 119\n\
         \n\
         [confirm]\n\
         sound = true\n\
         volume = 60\n\
         \n\
         [storage]\n\
         folder = \"{folder}\"\n\
         cap_bytes = 50000000000\n\
         \n\
         [games]\n\
         auto_arm = true\n\
         allow = [\"valorant.exe\", \"cs2.exe\"]\n\
         deny = [\"explorer.exe\"]\n"
    )
}

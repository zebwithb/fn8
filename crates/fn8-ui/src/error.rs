//! Error types for the `fn8-ui` backend and Tauri commands.

use thiserror::Error;

/// Error returned by [`crate::Backend`] operations.
#[derive(Debug, Error)]
pub enum BackendError {
    /// Requested clip was not found in the library.
    #[error("clip not found: {0}")]
    NotFound(String),
    /// Caller supplied an invalid argument.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// Failed to parse or update the TOML config.
    #[error("config error: {0}")]
    Config(String),
    /// Filesystem or operating system I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Failed to send a clip to the recycler, or to bring it back.
    #[error("recycle error: {0}")]
    Recycle(String),
    /// Failed to start a drag operation.
    #[error("drag error: {0}")]
    Drag(String),
    /// The clip library index failed.
    #[error("library error: {0}")]
    Library(#[from] fn8_library::LibraryError),
    /// Failed to put files on the clipboard.
    #[error("clipboard error: {0}")]
    Clipboard(String),
    /// The recorder (`fn8.exe`) does not run, so it cannot take the request.
    #[error("the recorder is not running")]
    RecorderNotRunning,
    /// The pipe to the recorder failed.
    #[error("recorder connection error: {0}")]
    Ipc(#[from] fn8_ipc::IpcError),
    /// The export engine failed. The source clip did not change.
    #[error("export error: {0}")]
    Export(String),
    /// The export would not fit on the drive of the clip (WP-MD2, the rule of
    /// `fn8_types::ipc::DiskState::of`): it did not start, and the job can retry. The UI
    /// shows `Disk full`.
    #[error(
        "disk full: {:.2} GB free, the export needs {:.2} GB and 0.5 GB to spare",
        *.free_bytes as f64 / 1e9,
        *.needed_bytes as f64 / 1e9
    )]
    DiskFull {
        /// The free bytes of the drive.
        free_bytes: u64,
        /// The expected size of the export.
        needed_bytes: u64,
    },
    /// "Save copy" (a keyframe copy) got edits that need a re-encode
    /// (`fn8_export::ExportError::CopyNeedsReencode`). The UI shows `Needs Export`.
    #[error("Save copy keeps only cuts; speed, crop, text, volume, mute and Smooth need Export")]
    CopyNeedsReencode,
    /// The Smooth helper files are missing (`fn8_export::ExportError::SmoothUnavailable`).
    /// The UI shows `Smooth missing`.
    #[error("Smooth is not available: {0}")]
    SmoothUnavailable(String),
    /// The Smooth helper failed (`fn8_export::ExportError::Smooth`). The UI shows
    /// `Smooth failed`.
    #[error("Smooth failed: {0}")]
    Smooth(String),
    /// A text item cannot be drawn (`fn8_export::ExportError::Text`). The UI shows
    /// `Text failed`.
    #[error("text item cannot be drawn: {0}")]
    Text(String),
    /// The user stopped the export. The UI shows no error for it.
    #[error("cancelled")]
    Cancelled,
    /// The update check, download or install failed. The text is the reason of
    /// `fn8-update.exe`, for example `no internet connection (…)`.
    #[error("{0}")]
    Update(String),
    /// A Windows call failed.
    #[error("Windows error: {0}")]
    Windows(#[from] windows::core::Error),
    /// Listing the audio devices failed.
    #[error("audio device error: {0}")]
    Audio(#[from] fn8_audio::AudioError),
    /// Reading the tracks file of a clip failed.
    #[error("tracks file error: {0}")]
    Media(#[from] fn8_media::MediaError),
    /// The clip has separate tracks and none is `Mic` or `Discord`. The UI shows `No voice
    /// track`.
    #[error("the clip has no Mic track and no Discord track")]
    NoVoiceTrack,
    /// The speech model is not on the disk. The UI shows the state `No model`.
    #[error("the speech model is not on the disk")]
    NoModel,
    /// The speech model stopped with an error (`Subtitles failed`). The clip did not change.
    #[error("subtitles failed: {0}")]
    Subtitles(String),
    /// The voice model is not on the disk (WP-SB4). The UI shows the info bar `Voice model`.
    #[error("the voice model is not on the disk")]
    NoVoiceModel,
    /// The voice split stopped with an error. The lines stay with the speaker of their
    /// track, and the UI shows the info bar `Not split`.
    #[error("the voice split failed: {0}")]
    Split(String),
    /// A change of the speakers cannot be made (`fn8_subtitles::SpeakerError`).
    #[error("speakers: {0}")]
    Speaker(#[from] fn8_subtitles::SpeakerError),
}

impl From<fn8_subtitles::SubtitleError> for BackendError {
    fn from(err: fn8_subtitles::SubtitleError) -> Self {
        match err {
            fn8_subtitles::SubtitleError::Cancelled => BackendError::Cancelled,
            fn8_subtitles::SubtitleError::NoVoiceTrack => BackendError::NoVoiceTrack,
            fn8_subtitles::SubtitleError::NoModel => BackendError::NoModel,
            fn8_subtitles::SubtitleError::NoVoiceModel => BackendError::NoVoiceModel,
            other => BackendError::Subtitles(other.to_string()),
        }
    }
}

impl From<fn8_export::ExportError> for BackendError {
    fn from(err: fn8_export::ExportError) -> Self {
        match err {
            fn8_export::ExportError::Cancelled => BackendError::Cancelled,
            fn8_export::ExportError::InvalidJob(text) => BackendError::InvalidInput(text),
            fn8_export::ExportError::CopyNeedsReencode => BackendError::CopyNeedsReencode,
            fn8_export::ExportError::SmoothUnavailable(text) => {
                BackendError::SmoothUnavailable(text)
            }
            fn8_export::ExportError::Smooth(text) => BackendError::Smooth(text),
            fn8_export::ExportError::Text(text) => BackendError::Text(text),
            other => BackendError::Export(other.to_string()),
        }
    }
}

//! The errors of the subtitles engine.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Why a download of the speech model stopped: the 3 reasons of `design/v2/spec.md` section
/// 18.14, plus a cancel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum DownloadFailure {
    /// No connection, a server error or a broken transfer. `Retry` continues from the
    /// `.part` file.
    #[error("fn8 cannot get the speech model, so check the network and try again")]
    Network,
    /// A file did not pass its SHA-256 check. fn8 deleted it.
    #[error("the file did not pass its check, so fn8 deleted it")]
    Check,
    /// The disk has not enough free space for the download and the unpacked model.
    #[error("the disk has not enough free space for the speech model")]
    DiskFull,
}

/// An error of a model download.
#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    /// The download failed for one of the reasons the screens show.
    #[error("{failure}: {detail}")]
    Failed {
        /// The reason that the screens show.
        failure: DownloadFailure,
        /// The technical detail for the log.
        detail: String,
    },
    /// The user cancelled the download. The `.part` files are deleted.
    #[error("the download was cancelled")]
    Cancelled,
}

impl DownloadError {
    pub(crate) fn network(detail: impl ToString) -> Self {
        DownloadError::Failed {
            failure: DownloadFailure::Network,
            detail: detail.to_string(),
        }
    }

    pub(crate) fn check(detail: impl ToString) -> Self {
        DownloadError::Failed {
            failure: DownloadFailure::Check,
            detail: detail.to_string(),
        }
    }

    /// A file error: a full disk is [`DownloadFailure::DiskFull`], any other error counts as
    /// [`DownloadFailure::Network`] (the transfer can go on with `Retry`).
    pub(crate) fn io(err: &std::io::Error, path: &std::path::Path) -> Self {
        // ERROR_DISK_FULL (112) and ERROR_HANDLE_DISK_FULL (39).
        let failure = match err.raw_os_error() {
            Some(112 | 39) => DownloadFailure::DiskFull,
            _ if err.kind() == std::io::ErrorKind::StorageFull => DownloadFailure::DiskFull,
            _ => DownloadFailure::Network,
        };
        DownloadError::Failed {
            failure,
            detail: format!("{}: {err}", path.display()),
        }
    }
}

/// An error of a subtitles job.
#[derive(Debug, thiserror::Error)]
pub enum SubtitleError {
    /// The speech model is not on the disk, or a file of it is missing.
    #[error("the speech model is not on the disk")]
    NoModel,
    /// The clip has separate tracks and none of them is `Mic` or `Discord` (`No voice track`).
    #[error("the clip has no Mic track and no Discord track")]
    NoVoiceTrack,
    /// The sound of the clip does not decode.
    #[error("the sound of {path} does not decode: {reason}")]
    Audio {
        /// The file.
        path: PathBuf,
        /// The FFmpeg error.
        reason: String,
    },
    /// The speech model, the voice model or their runtime did not load or stopped with an
    /// error.
    #[error("the model stopped with an error: {0}")]
    Model(String),
    /// The voice model is not on the disk (`Split voices` needs it).
    #[error("the voice model is not on the disk")]
    NoVoiceModel,
    /// The user cancelled the job. The clip did not change.
    #[error("the subtitles job was cancelled")]
    Cancelled,
}

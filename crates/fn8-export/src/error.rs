//! Error type of `fn8-export`.

use std::path::PathBuf;

use fn8_media::MediaError;

/// Errors of [`crate::plan`], [`crate::plan_source`] and [`crate::export`].
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    /// The job is not valid: no segments, segments out of order, an empty range, an output
    /// path equal to the source, or a size limit of 0.
    #[error("{0}")]
    InvalidJob(String),

    /// The source cannot be exported: no video track, or a format that fn8 does not read.
    #[error("unsupported source {path}: {reason}")]
    UnsupportedSource {
        /// The source file.
        path: PathBuf,
        /// What is missing or wrong.
        reason: String,
    },

    /// The size limit leaves no bits for video after the audio.
    #[error("the size limit leaves no room for video")]
    NoVideoBudget,

    /// A keyframe copy is larger than the target limit. A re-encode can fit it.
    #[error("a keyframe copy of {predicted_bytes} bytes does not fit {limit_bytes} bytes")]
    CopyDoesNotFit {
        /// Size of the copy in bytes (predicted, or measured after the mux).
        predicted_bytes: u64,
        /// The limit of the target.
        limit_bytes: u64,
    },

    /// The file was still over the limit after the last size retry. No file remains.
    #[error(
        "the export is {bytes} bytes after {retries} retries, over the limit of {limit_bytes} bytes"
    )]
    OverLimit {
        /// Size of the last attempt in bytes.
        bytes: u64,
        /// The limit of the target.
        limit_bytes: u64,
        /// Retries made.
        retries: u32,
    },

    /// The cancel flag was set. No file remains.
    #[error("cancelled")]
    Cancelled,

    /// An FFmpeg call returned an error.
    #[error("FFmpeg {op} failed ({code}): {message}")]
    Ffmpeg {
        /// The FFmpeg call.
        op: &'static str,
        /// The negative `AVERROR` value.
        code: i32,
        /// The text of `av_strerror`.
        message: String,
    },

    /// `av1_nvenc` does not open: the GPU has no AV1 encoder. [`crate::export`] then encodes
    /// with H.264.
    #[error("no AV1 encoder: {0}")]
    NoAv1Encoder(String),

    /// The FFmpeg build has no component that the export needs.
    #[error("FFmpeg component not found: {0}")]
    ComponentNotFound(&'static str),

    /// The encoder did not accept some options.
    #[error("the encoder did not accept these options: {0}")]
    OptionsNotAccepted(String),

    /// The MP4 mux or the AAC encoder failed.
    #[error(transparent)]
    Media(#[from] MediaError),

    /// A file operation failed.
    #[error("I/O error on {path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The OS error.
        #[source]
        source: std::io::Error,
    },
}

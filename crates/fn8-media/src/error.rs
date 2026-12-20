//! Error types for `fn8-media`.

use std::ffi::CStr;
use std::path::PathBuf;

use fn8_types::tracks::TrackId;
use rsmpeg::ffi;

/// Errors returned by the MP4 muxer, size-fit loop, and AAC encoder.
#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    /// `ClipPackets::video` had no packets.
    #[error("clip contains no video packets")]
    EmptyClip,

    /// `ClipPackets::video[0]` was not marked as a keyframe.
    #[error("first video packet in clip must be a keyframe")]
    MissingLeadingKeyframe,

    /// Audio packets were supplied without `StreamInfo::audio`.
    #[error("clip has audio packets but StreamInfo::audio is None")]
    MissingAudioInfo,

    /// Invalid stream, encoder, or chunk configuration.
    #[error("invalid media configuration: {0}")]
    InvalidConfig(String),

    /// Output file path has no file name or is not valid UTF-8.
    #[error("invalid output path: {0}")]
    InvalidOutputPath(PathBuf),

    /// Required FFmpeg encoder or muxer was not found in the linked build.
    #[error("FFmpeg component not found: {0}")]
    ComponentNotFound(&'static str),

    /// An FFmpeg C API call returned a negative `AVERROR` code.
    #[error("FFmpeg {op} failed ({code}): {message}")]
    Ffmpeg {
        /// Name of the FFmpeg operation that failed.
        op: &'static str,
        /// Raw negative `AVERROR` value.
        code: i32,
        /// Human-readable message from `av_strerror`.
        message: String,
    },

    /// Filesystem I/O error while writing, measuring, or renaming output files.
    #[error("I/O error on {path}: {source}")]
    Io {
        /// Path associated with the failed filesystem operation.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },

    /// A tracks file has no track with this id.
    #[error("{} has no {track:?} track", path.display())]
    TrackNotFound {
        /// The tracks file.
        path: PathBuf,
        /// The track that was asked for.
        track: TrackId,
    },

    /// A clip file has no audio stream.
    #[error("{} has no audio stream", path.display())]
    NoAudio {
        /// The clip file.
        path: PathBuf,
    },
}

/// Converts a negative FFmpeg `AVERROR` return code into a [`MediaError::Ffmpeg`].
pub(crate) fn ffmpeg_err(op: &'static str, code: i32) -> MediaError {
    let mut buf = [0u8; 256];
    // SAFETY: `buf` is a valid stack buffer of `buf.len()` bytes; `av_strerror`
    // writes a NUL-terminated string into `buf` for any integer error code.
    unsafe {
        ffi::av_strerror(code, buf.as_mut_ptr().cast(), buf.len());
    }
    let message = CStr::from_bytes_until_nul(&buf)
        .map(|c| c.to_string_lossy().into_owned())
        .unwrap_or_else(|_| format!("unknown error {code}"));
    MediaError::Ffmpeg { op, code, message }
}

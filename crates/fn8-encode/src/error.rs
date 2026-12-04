use fn8_capture::CaptureError;
use thiserror::Error;

/// Errors of the encoder and the video pipeline.
#[derive(Debug, Error)]
pub enum EncodeError {
    /// The GPU device, capture or conversion failed.
    #[error(transparent)]
    Capture(#[from] CaptureError),
    /// An FFmpeg call returned an error code.
    #[error("FFmpeg {call} failed: {message} ({code})")]
    Ffmpeg {
        /// The FFmpeg function.
        call: &'static str,
        /// The `AVERROR` code.
        code: i32,
        /// The text of `av_strerror`.
        message: String,
    },
    /// The FFmpeg build has no encoder with this name.
    #[error("encoder {0} is not in the FFmpeg build")]
    EncoderNotFound(&'static str),
    /// The encoder did not accept these options. FFmpeg ignores them silently, so fn8 fails.
    #[error("encoder ignored the options: {0}")]
    OptionsNotAccepted(String),
    /// The settings cannot work, for example an odd width.
    #[error("invalid encoder settings: {0}")]
    InvalidSettings(String),
    /// The capture target went away (closed window or unplugged monitor).
    #[error("the capture target was closed")]
    CaptureClosed,
    /// The pipeline thread panicked.
    #[error("the video pipeline thread panicked")]
    ThreadPanicked,
}

//! The errors of the player.

/// Why the player cannot open or play a clip.
#[derive(Debug, thiserror::Error)]
pub enum PlayerError {
    /// An FFmpeg call failed.
    #[error("{what}: {detail}")]
    Ffmpeg {
        /// The step that failed.
        what: &'static str,
        /// The message of FFmpeg.
        detail: String,
    },
    /// The clip has no video stream.
    #[error("the clip has no video stream")]
    NoVideo,
    /// FFmpeg has no software decoder for the video of the clip.
    #[error("no software decoder for the {0} video of the clip")]
    NoDecoder(String),
    /// The sound output failed.
    #[error("sound output: {0}")]
    Sound(String),
}

impl PlayerError {
    /// An FFmpeg error of the step `what`.
    pub(crate) fn ffmpeg(what: &'static str) -> impl FnOnce(rsmpeg::error::RsmpegError) -> Self {
        move |e| Self::Ffmpeg {
            what,
            detail: e.to_string(),
        }
    }
}

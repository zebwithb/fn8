//! The size budget of the editor and of Settings: the Rust form of `ui/src/lib/budget.ts`.
//!
//! `budget.ts` is a TypeScript copy of Rust rules, so this module ports only what Rust lacks.
//! Use these instead of a port:
//!
//! - The prediction of an export: `fn8_ui::types::predict_export_budget` (or
//!   `Backend::predict_export`, with the profile of the config and the AV1 support of the
//!   recorder).
//! - The settings in effect: `fn8_types::config::Config::clip_encode` and
//!   `fn8_export::ExportSettings::from`.
//! - The encoding of a profile: `fn8_types::config::EncodeProfile::encoding` and
//!   `fn8_ui::types::profile_encoding`.
//! - The limits and floors: `fn8_types::budget` (`DISCORD_FREE_LIMIT_BYTES`,
//!   `DEFAULT_AUDIO_BITRATE`, `MAX_BITS_PER_PIXEL`, `min_bits_per_pixel`, `NO_AV1_MARK`,
//!   `video_bitrate`, `pick_output`, `capped_bitrate`) and `fn8_types::config`
//!   (`NORMAL_MAX_LIMIT_BYTES`, `NORMAL_MAX_FPS`, `MAX_FPS`).
//! - The limit of a target: `fn8_ui::types::ExportTarget::limit_bytes`.
//! - The cut points of `Save copy` and of `Quick cut`: [`snap_segments`] (empty keyframes: the
//!   1 s GOP of fn8 clips) and [`kept_ms`], the rules of `fn8_export` given on here: the GPUI
//!   app does not depend on `fn8-export`.

use fn8_types::config::EncodeProfile;
use fn8_types::ipc::Status;
use fn8_types::media::VideoCodec;

pub use fn8_export::{kept_ms, snap_segments};

/// The text of `fn8_ui::BackendError::CopyNeedsReencode`: the error of `Save copy` for edits
/// that need a re-encode. A test keeps it equal to the text of the error.
pub const COPY_NEEDS_REENCODE: &str =
    "Save copy keeps only cuts; speed, crop, text, volume, mute and Smooth need Export";

/// False when the recorder reports that the GPU has no AV1 encoder (`NO_AV1_MARK` in
/// `Status::encoder`). The rule of `fn8_ui::types::profile_encoding`: an AV1 profile stays AV1.
pub fn has_av1(status: Option<&Status>) -> bool {
    fn8_ui::types::profile_encoding(EncodeProfile::Fluid, status).codec == VideoCodec::Av1
}

#[cfg(test)]
mod tests {
    use fn8_ui::error::BackendError;

    use super::*;

    #[test]
    fn the_copy_text_is_the_text_of_the_backend_error() {
        assert_eq!(
            BackendError::CopyNeedsReencode.to_string(),
            COPY_NEEDS_REENCODE
        );
    }

    #[test]
    fn a_gpu_without_av1_shows_in_the_encoder_line() {
        assert!(has_av1(None));
        let mut status = Status {
            encoder: "av1_nvenc 1600x900 60 fps 4.94 Mbps".into(),
            ..Status::default()
        };
        assert!(has_av1(Some(&status)));
        status.encoder = "h264_nvenc (no AV1) 1600x900 60 fps 4.94 Mbps".into();
        assert!(!has_av1(Some(&status)));
    }
}

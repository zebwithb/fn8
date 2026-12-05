//! Spike WP-N1: fn8's library and player as a native window rendered on the CPU with CPUI.
//!
//! Work package WP-N1 (`docs/workplan/WP-N1.md`). The result is measured and written up in
//! `docs/research/cpui-spike.md`. Windows only.
//!
//! # API
//!
//! - [`theme`]: the design v2 tokens ([`theme::DARK`], [`theme::LIGHT`]),
//!   [`theme::Tokens::theme`] (a CPUI theme with radius 0 and motion 0) and
//!   [`theme::fonts`] (Cascadia Mono, then Consolas).
//! - [`data`]: [`data::load_library`] reads the owner's library without a write (it opens a
//!   copy of `library.db`), [`data::LibraryData`], and the design v2 text formats.
//! - [`media`]: CPU decode with FFmpeg: [`media::thumbnail`], [`media::run_decoder`],
//!   [`media::decode_audio`], [`media::encode_png`].
//! - [`player`]: [`player::Player`], the play clock, seek, frame selection with dropped-frame
//!   counts, the waveform, and WASAPI output only when `FN8_ALLOW_AUDIO_RENDER=1`.
//! - [`status`]: the recorder state over the pipe; the only request is `GetStatus`.
//! - [`thumbs`]: thumbnails in memory.
//! - [`ui`]: [`ui::Fn8App`], the CPUI app (library screen and player).
//! - [`render`]: offscreen frames, PNG files, and the pixel checks (gray chrome, square
//!   corners).
//! - [`win`]: the window: square corners and the dark title bar through DWM.
//!
//! # Rules
//!
//! - Never writes the owner's config, library database or clips.
//! - No sound unless `FN8_ALLOW_AUDIO_RENDER=1`. No clipboard write except the `Copy`
//!   button that the owner clicks.

pub mod data;
pub mod media;
pub mod player;
pub mod render;
pub mod status;
pub mod theme;
pub mod thumbs;
pub mod ui;
pub mod win;

//! The clip player of the fn8 app. Work package WP-GP1 (`docs/workplan/WP-GP1.md`).
//!
//! The Svelte app plays a clip with the `<video>` element of the web view. GPUI has no video
//! element, so this crate decodes the clip with FFmpeg and draws each frame in a GPUI element.
//!
//! # API to deliver
//!
//! - A player for one clip file: open it for a picture area of a given size, play, pause, seek
//!   to a time (exact to the frame, for the editor), a play rate, the current time, the length,
//!   and a count of the frames that it dropped.
//! - A GPUI element that draws the current frame in its box, with the aspect ratio of the clip,
//!   and asks for a new frame only while the player plays or a new frame waits.
//! - The sound: the player takes samples from a source that the app gives it (the mix of the
//!   tracks of the clip with the edits), and the picture follows the clock of the sound. The
//!   output stream opens only when the app asks for sound.
//!
//! The names:
//!
//! - [`Player`] (a GPUI entity): `Player::open(path, area, window, cx) -> Result<Entity<Player>>`,
//!   `Player::with_playback(playback, window, cx)` (a [`Playback`] that the background
//!   executor opened), `play`, `pause`, `toggle`, `seek(seconds)`, `set_rate(rate)`,
//!   `set_looping(on)`, `position`, `duration`, `is_playing`, `rate`, `image_time`, `info`,
//!   `stats` (with `PlayStats::dropped`), `set_sound(source, output)`, `clear_sound`, and
//!   `release_pictures(window, cx)`, which frees the pictures of a player that stays alive
//!   (WP-GP16; a dropped player needs no call).
//! - [`video`]`(&player)`: the element ([`Video`], `Styled`). It fills its parent by default;
//!   `.cover()` fills its box with the picture and cuts it there. It keeps the view that drew
//!   it: a change of the play and the frame of a paused seek draw that view again, also a
//!   cached view that observes nothing (WP-GP18).
//! - The editor skips a removed part and sets the speed of each part with `seek` and
//!   `set_rate`, as `ui/src/lib/player.ts` does; the player itself knows no edits.
//! - [`Playback`]: the same player with no window, for logic and tests; [`Player`] owns one.
//!   `Playback::release` gives back the pictures that `release_pictures` drops.
//! - [`SoundSource`] (the app implements it), [`SoundOutput`] and [`SoundStream`] (a device),
//!   [`WasapiOutput`] (the default device of Windows), [`SoundFormat`].
//! - [`probe`], [`ClipInfo`], [`VideoCodec`], [`fit`] (the size of the decoded picture).
//!
//! # Rules
//!
//! - Decode on the CPU, on a thread of the player, never on the thread of the window. No
//!   Direct3D video code (`docs/workplan/COMMON.md` section 2.10).
//! - A frame that the window no longer shows leaves the memory of the GPU at once.
//! - No handle of the player blocks a rename or a delete of the clip file: the player reads
//!   the clip with read, write and delete sharing (WP-GP16).
//! - A paused or hidden player uses no CPU time and draws no frame.
//! - No sound in a test: an output stream opens in a test only when `FN8_ALLOW_AUDIO_RENDER`
//!   is `1`.

#![warn(missing_docs)]

mod clock;
mod decoder;
mod error;
mod media;
mod picture;
mod playback;
mod signal;
mod sound;
mod view;

#[cfg(test)]
mod testclip;
#[cfg(test)]
mod tests;

pub use error::PlayerError;
pub use media::{ClipInfo, VideoCodec, fit, probe};
pub use playback::{PlayStats, Playback};
pub use sound::{SoundFormat, SoundOutput, SoundSource, SoundStream, WasapiOutput};
pub use view::{Player, Video, video};

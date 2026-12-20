//! The hover preview of a card (`card_preview.ts`, `Thumb.svelte`, WP-MD3): while the pointer
//! rests on a card for [`fn8_view::card_preview::PREVIEW_DELAY_MS`], its picture plays the clip
//! muted from the start, in a loop. Only 1 card plays at a time
//! ([`fn8_view::card_preview::CardPreview`]). And the frame at 1 s of a card with no thumbnail,
//! or whose thumbnail does not load (`Thumb.svelte` line 52): [`still_frame`].
//!
//! The preview is a [`Player`] of `fn8-player` with a loop (`Player::set_looping`), drawn with
//! `video(&player).cover()` in the card. The clip opens on the background executor
//! ([`Playback::open`] waits for FFmpeg), so the window never waits for it. The player opens
//! no sound output: the preview is muted.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use fn8_player::{Playback, Player};
use gpui::{Entity, RenderImage};

/// The player of the card that plays its preview.
pub(super) struct Preview {
    /// The clip of the card (the original: the key of the preview).
    pub(super) path: PathBuf,
    /// The file that plays and its size (`file|bytes`): a new file plays again.
    pub(super) version: String,
    /// The player.
    pub(super) player: Entity<Player>,
}

/// The size of the decoded picture of a preview before its card draws it (the card sets the
/// size of its box at its first draw).
pub(super) const PREVIEW_AREA: (u32, u32) = (640, 360);

/// The frames at 1 s that load at the same time.
pub(super) const STILL_LOADS: usize = 2;
/// The frames at 1 s that the screen keeps on the GPU; above it the frames out of view go.
pub(super) const STILL_KEEP: usize = 96;
/// The time of the frame of a card with no thumbnail (`#t=1` of `Thumb.svelte`).
const STILL_AT: f64 = 1.0;
/// The size of the decoded frame (the size of the preview).
const STILL_AREA: (u32, u32) = (640, 360);
/// The longest wait for the frame.
const STILL_WAIT: Duration = Duration::from_secs(3);

/// The frame at 1 s of a card with no thumbnail.
pub(super) enum Still {
    /// It loads.
    Loading,
    /// The frame (in the atlas of the GPU while a card draws it).
    Ready(Arc<RenderImage>),
    /// The file did not give its frame. The next open of the screen tries again.
    Failed,
}

/// Why a frame at 1 s did not load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StillError {
    /// The file is not there.
    Missing,
    /// The file is there and does not play (`Broken`).
    Broken,
    /// The file opened and gave no frame in [`STILL_WAIT`] (a busy PC): no `Broken` mark.
    Slow,
    /// The screen was left: the load stopped.
    Stopped,
}

/// The frame at 1 s of the clip file `file` (`<video src="..#t=1">` of `Thumb.svelte`). It
/// blocks for the decode: run it on the background executor. A file that is not there opens
/// no decoder. `stop`: the screen was left, the wait ends.
pub(super) fn still_frame(file: &Path, stop: &AtomicBool) -> Result<Arc<RenderImage>, StillError> {
    if !file.exists() {
        return Err(StillError::Missing);
    }
    let mut playback = Playback::open(file, STILL_AREA).map_err(|_| {
        if file.exists() {
            StillError::Broken
        } else {
            StillError::Missing
        }
    })?;
    playback.seek(STILL_AT);
    let end = Instant::now() + STILL_WAIT;
    loop {
        playback.advance();
        if let Some(image) = playback.image() {
            return Ok(image);
        }
        if stop.load(Ordering::Relaxed) {
            return Err(StillError::Stopped);
        }
        if Instant::now() >= end {
            return Err(StillError::Slow);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

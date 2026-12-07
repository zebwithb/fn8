//! The switch between two sources of the buffer: the desktop and a game, or two games
//! (`docs/games.md`, section "Seamless switch").
//!
//! fn8 starts the recorder of the new source first and stops the old recorder after it, so
//! the new source records at once and no time is lost between the two. The ring of the old
//! recorder stays for the saves ([`Previous`]) until the new ring holds [`KEEP_OLD_RING`] of
//! video, or its whole clip length if that is shorter. Thus the save key right after a
//! switch saves the clip of the old source, which ends at the switch, and never finds "no
//! buffer". The cost: the memory of one more ring for at most [`KEEP_OLD_RING`].

use std::sync::Arc;
use std::time::Duration;

use fn8_capture::qpc_now;
use fn8_encode::PipelineStats;
use fn8_media::TrackRing;
use fn8_ring::PacketRing;
use fn8_types::Ticks;

use crate::recorder::Recorder;
use crate::settings::size_limit;

/// Saves after a switch use the old ring until the new ring holds this much video (or the
/// whole clip length, if that is shorter).
pub const KEEP_OLD_RING: Duration = Duration::from_secs(10);

/// The rings of the source before a switch, kept for saves.
pub struct Previous {
    ring: Arc<PacketRing>,
    tracks: Arc<TrackRing>,
    name: String,
    seconds: u32,
    limit_bytes: Option<u64>,
    /// The time when its recorder stopped: the ring gets no packet after it.
    ended: Ticks,
}

impl Previous {
    /// Stops `recorder` (its encoders flush into its ring) and keeps its rings. `name` is its
    /// clip folder name. The result of the stop comes with it.
    pub fn retire(recorder: Recorder, name: String) -> (Previous, anyhow::Result<PipelineStats>) {
        let ring = Arc::clone(recorder.ring());
        let tracks = Arc::clone(recorder.tracks());
        let seconds = recorder.config().seconds;
        let limit_bytes = size_limit(&recorder.config().encode);
        let stats = recorder.stop();
        let previous = Previous {
            ring,
            tracks,
            name,
            seconds,
            limit_bytes,
            ended: qpc_now(),
        };
        (previous, stats)
    }

    /// The ring of the old source.
    pub fn ring(&self) -> &Arc<PacketRing> {
        &self.ring
    }

    /// The separate tracks of the old source.
    pub fn tracks(&self) -> &Arc<TrackRing> {
        &self.tracks
    }

    /// The clip folder name of the old source.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The size limit of the old source, or `None`.
    pub fn limit_bytes(&self) -> Option<u64> {
        self.limit_bytes
    }

    /// The time when the old recorder stopped: its ring gets no packet after it.
    pub fn ended(&self) -> Ticks {
        self.ended
    }

    /// True when the ring of `live`, the recorder of the new source, holds enough video:
    /// saves no longer need the old ring.
    pub fn done(&self, live: &Recorder) -> bool {
        live.ring().stats().video_span >= keep_span(live.config().seconds)
    }
}

/// The video that a new ring must hold before the old ring goes: [`KEEP_OLD_RING`], or the
/// clip length if that is shorter.
fn keep_span(seconds: u32) -> Ticks {
    let keep = KEEP_OLD_RING.as_secs().min(u64::from(seconds));
    Ticks::from_secs(keep as i64)
}

/// Where one save takes its packets.
pub struct SaveSource {
    /// The video and the mixed audio.
    pub ring: Arc<PacketRing>,
    /// The separate tracks.
    pub tracks: Arc<TrackRing>,
    /// The clip folder name: the game, or `Desktop`.
    pub name: String,
    /// The clip length of that ring.
    pub seconds: u32,
    /// The size limit of that ring, or `None`.
    pub limit_bytes: Option<u64>,
    /// The end of the clip: the key press, or the end of the old ring.
    pub press: Ticks,
    /// The ring of a running recorder: the save waits for a video packet after `press`.
    pub wait: bool,
}

/// The source of a save at `press`. While the ring of `live` (the running recorder and its
/// clip folder name) holds less video than the keep span of [`KEEP_OLD_RING`] and less than
/// the old ring, the old ring: its clip ends at the switch. Else the ring of `live`. `None`
/// when no recorder runs.
pub fn save_source(
    live: Option<(&Recorder, &str)>,
    previous: Option<&Previous>,
    press: Ticks,
) -> Option<SaveSource> {
    let (recorder, name) = live?;
    if let Some(old) = previous {
        let new_span = recorder.ring().stats().video_span;
        if new_span < keep_span(recorder.config().seconds) && old.ring.stats().video_span > new_span
        {
            return Some(SaveSource {
                ring: Arc::clone(&old.ring),
                tracks: Arc::clone(&old.tracks),
                name: old.name.clone(),
                seconds: old.seconds,
                limit_bytes: old.limit_bytes,
                press: press.min(old.ended),
                wait: false,
            });
        }
    }
    Some(SaveSource {
        ring: Arc::clone(recorder.ring()),
        tracks: Arc::clone(recorder.tracks()),
        name: name.to_owned(),
        seconds: recorder.config().seconds,
        limit_bytes: size_limit(&recorder.config().encode),
        press,
        wait: true,
    })
}

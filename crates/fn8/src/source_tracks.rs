//! The separate tracks during the recording (WP-A4): each source goes as 16-bit PCM into the
//! [`TrackRing`] next to the packet ring of the clip. The recording does no extra encoding;
//! the tracks file is encoded after the save line (`SavedClip::write_tracks`).

use std::sync::Arc;

use fn8_audio::TrackSink;
use fn8_media::TrackRing;
use fn8_types::Ticks;
use fn8_types::media::AudioChunk;
use fn8_types::tracks::TrackId;

/// The track ring keeps the clip length plus this margin: the save can wait up to 1 s for a
/// video packet after the key press, and the first keyframe of a clip can be one GOP (1 s)
/// older than the clip length.
pub const TRACK_RING_MARGIN: Ticks = Ticks::from_secs(5);

/// The [`TrackSink`] of the capture: puts each track into the [`TrackRing`].
pub struct RingTracks {
    ring: Arc<TrackRing>,
}

impl RingTracks {
    /// The sink that fills `ring`.
    pub fn new(ring: Arc<TrackRing>) -> RingTracks {
        RingTracks { ring }
    }
}

impl TrackSink for RingTracks {
    fn push(&self, track: TrackId, chunk: AudioChunk) {
        self.ring.push(track, &chunk);
    }
}

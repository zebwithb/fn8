//! RAM ring buffer of encoded packets.
//!
//! Work package WP-R1 (`docs/workplan/WP-R1.md`). Platform-neutral.
//!
//! # API to deliver
//!
//! - `PacketRing::new(clip_length: Ticks) -> PacketRing`. `Send + Sync`.
//! - `impl fn8_types::media::PacketSink for PacketRing`: wraps each packet in `Arc`.
//!   Video and audio arrive from two threads.
//! - `PacketRing::set_stream_info(&self, info: StreamInfo)`. A new video format clears the ring.
//! - `PacketRing::clip(&self, press: Ticks, length: Ticks) -> Result<ClipPackets, RingError>`:
//!   video from the first keyframe with `time >= press - length` to the last packet with
//!   `time <= press`. Audio from the same start time to `press`. Holds the lock only
//!   while it clones `Arc`s.
//! - `PacketRing::wait_for(&self, time: Ticks, timeout: Duration) -> bool`: blocks until a
//!   video packet with `time >= time` is in the ring.
//! - `PacketRing::stats(&self) -> RingStats` (packets, bytes, video span, keyframes) and `clear(&self)`.
//! - `PacketRing::set_clip_length(&self, clip_length: Ticks)`: a longer length applies as new
//!   video arrives (nothing is lost at the change), a shorter length removes the oldest GOPs
//!   at once.
//!
//! # Rules
//!
//! - Eviction removes whole GOPs from the front while the video span is longer than
//!   `clip_length` plus one GOP. It never leaves fewer than 2 video keyframes.
//! - The front video packet is always a keyframe. Audio older than it is removed.
//! - `clip` never returns a `ClipPackets` that breaks the rules in `fn8_types::media::ClipPackets`.

#![warn(missing_docs)]

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use fn8_types::Ticks;
use fn8_types::media::{ClipPackets, Packet, PacketSink, StreamInfo, StreamKind};

/// Errors returned by [`PacketRing::clip`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RingError {
    /// No [`StreamInfo`] has been set on the ring yet.
    #[error("stream info has not been set")]
    NoStreamInfo,
    /// The ring currently holds no video packets.
    #[error("ring buffer is empty")]
    Empty,
    /// No video keyframe falls within `[press - length, press]`.
    #[error("no video keyframe in requested clip window")]
    NoKeyframeInWindow,
}

/// Snapshot of the current contents of a [`PacketRing`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RingStats {
    /// Total number of packets (video and audio) currently in the ring.
    pub packets: usize,
    /// Total payload size in bytes across all buffered packets.
    pub bytes: usize,
    /// Elapsed QPC ticks from the first buffered video packet to the last.
    pub video_span: Ticks,
    /// Number of buffered video keyframes.
    pub keyframes: usize,
}

/// Maximum audio span kept before the first video keyframe arrives.
const MAX_AUDIO_WITHOUT_KEYFRAME: Ticks = Ticks::from_secs(2);

#[derive(Debug)]
struct RingState {
    clip_length: Ticks,
    video: VecDeque<Arc<Packet>>,
    audio: VecDeque<Arc<Packet>>,
    keyframe_times: VecDeque<Ticks>,
    stream_info: Option<StreamInfo>,
    bytes: usize,
    last_video_time: Option<Ticks>,
    last_audio_time: Option<Ticks>,
    audio_out_of_order: bool,
}

impl RingState {
    fn new(clip_length: Ticks) -> Self {
        Self {
            clip_length: clip_length.max(Ticks::ZERO),
            video: VecDeque::new(),
            audio: VecDeque::new(),
            keyframe_times: VecDeque::new(),
            stream_info: None,
            bytes: 0,
            last_video_time: None,
            last_audio_time: None,
            audio_out_of_order: false,
        }
    }

    fn clear_packets(&mut self) {
        self.video.clear();
        self.audio.clear();
        self.keyframe_times.clear();
        self.bytes = 0;
        self.last_video_time = None;
        self.last_audio_time = None;
        self.audio_out_of_order = false;
    }

    fn video_span(&self) -> Ticks {
        match (self.keyframe_times.front().copied(), self.last_video_time) {
            (Some(first), Some(last)) if last.0 >= first.0 => Ticks(last.0.saturating_sub(first.0)),
            _ => Ticks::ZERO,
        }
    }

    fn has_video_at_or_after(&self, target: Ticks) -> bool {
        self.last_video_time.is_some_and(|last| last >= target)
    }

    fn push_video(&mut self, packet: Packet) -> bool {
        if self.keyframe_times.is_empty() && !packet.keyframe {
            // The front video packet must always be a keyframe.
            return false;
        }

        let pkt_time = packet.time;
        let is_keyframe = packet.keyframe;
        let payload_len = packet.data.len();

        let was_first_keyframe = self.keyframe_times.is_empty();
        if is_keyframe {
            self.keyframe_times.push_back(pkt_time);
        }

        self.video.push_back(Arc::new(packet));
        self.bytes += payload_len;
        self.last_video_time = Some(
            self.last_video_time
                .map_or(pkt_time, |last| last.max(pkt_time)),
        );

        if was_first_keyframe {
            self.remove_audio_before(pkt_time);
        }

        self.evict_excess_gops();
        true
    }

    fn push_audio(&mut self, packet: Packet) {
        if let Some(&front_video_time) = self.keyframe_times.front()
            && packet.time < front_video_time
        {
            return;
        }

        let pkt_time = packet.time;
        if self.last_audio_time.is_some_and(|last| pkt_time < last) {
            self.audio_out_of_order = true;
        }
        let newest_audio = self
            .last_audio_time
            .map_or(pkt_time, |last| last.max(pkt_time));
        self.last_audio_time = Some(newest_audio);

        let payload_len = packet.data.len();
        self.audio.push_back(Arc::new(packet));
        self.bytes += payload_len;

        if self.keyframe_times.is_empty() {
            let cutoff = Ticks(newest_audio.0.saturating_sub(MAX_AUDIO_WITHOUT_KEYFRAME.0));
            self.remove_audio_before(cutoff);
        }
    }

    fn evict_excess_gops(&mut self) {
        let mut evicted_any = false;
        while self.keyframe_times.len() > 2 {
            let second_kf = self.keyframe_times[1];
            let Some(last_video) = self.last_video_time else {
                break;
            };
            // Equivalent to: (last_video - first_kf) > clip_length + (second_kf - first_kf).
            let span_after_evict = i128::from(last_video.0) - i128::from(second_kf.0);
            if span_after_evict > i128::from(self.clip_length.0) {
                self.evict_front_gop();
                evicted_any = true;
            } else {
                break;
            }
        }
        if evicted_any && let Some(&front_time) = self.keyframe_times.front() {
            self.remove_audio_before(front_time);
        }
    }

    fn evict_front_gop(&mut self) {
        self.keyframe_times.pop_front();

        let mut removed_first_kf = false;
        let mut recompute_last_video = false;

        while let Some(front) = self.video.front() {
            if front.keyframe {
                if removed_first_kf {
                    break;
                }
                removed_first_kf = true;
            }

            let pkt = self.video.pop_front().expect("front was checked");
            self.bytes -= pkt.data.len();
            if Some(pkt.time) == self.last_video_time {
                recompute_last_video = true;
            }
        }

        if recompute_last_video {
            self.last_video_time = self.video.iter().map(|p| p.time).max();
        }
    }

    fn remove_audio_before(&mut self, cutoff: Ticks) {
        if self.audio.is_empty() {
            return;
        }
        if !self.audio_out_of_order {
            while let Some(front) = self.audio.front() {
                if front.time < cutoff {
                    let pkt = self.audio.pop_front().expect("front was checked");
                    self.bytes -= pkt.data.len();
                } else {
                    break;
                }
            }
            if self.audio.is_empty() {
                self.last_audio_time = None;
            }
            return;
        }

        let mut removed_bytes = 0usize;
        self.audio.retain(|pkt| {
            if pkt.time < cutoff {
                removed_bytes += pkt.data.len();
                false
            } else {
                true
            }
        });
        self.bytes -= removed_bytes;

        let mut prev: Option<Ticks> = None;
        let mut sorted = true;
        for pkt in &self.audio {
            if prev.is_some_and(|p| pkt.time < p) {
                sorted = false;
                break;
            }
            prev = Some(pkt.time);
        }
        if sorted {
            self.audio_out_of_order = false;
            self.last_audio_time = prev;
        }
    }
}

/// Thread-safe RAM ring buffer of encoded video and audio packets.
///
/// Uses a single mutex around separate video and audio `VecDeque<Arc<Packet>>` queues.
/// Eviction purges whole GOPs from the front while preserving at least two video keyframes
/// and keeping the front video packet on a keyframe.
#[derive(Debug)]
pub struct PacketRing {
    inner: Mutex<RingState>,
    video_arrived: Condvar,
}

impl PacketRing {
    /// Creates an empty packet ring sized to hold at least `clip_length` of video
    /// plus one GOP of headroom.
    pub fn new(clip_length: Ticks) -> Self {
        Self {
            inner: Mutex::new(RingState::new(clip_length)),
            video_arrived: Condvar::new(),
        }
    }

    /// Sets the active stream metadata. If the video format differs from the
    /// previously configured video format, all buffered packets are cleared.
    pub fn set_stream_info(&self, info: StreamInfo) {
        let mut state = self.lock();
        let video_changed = state
            .stream_info
            .as_ref()
            .is_some_and(|prev| prev.video != info.video);
        if video_changed {
            state.clear_packets();
        }
        state.stream_info = Some(info);
    }

    /// Extracts a clip snapshot for a save key press at `press` covering up to `length`.
    ///
    /// Video starts at the first keyframe with `time >= press - length` and runs up to
    /// the last video packet with `time <= press`. Audio runs from that keyframe's
    /// timestamp through `press`. Holds the internal lock only while cloning `Arc`s.
    pub fn clip(&self, press: Ticks, length: Ticks) -> Result<ClipPackets, RingError> {
        let window_start = if length.0 >= 0 {
            Ticks(press.0.saturating_sub(length.0))
        } else {
            return Err(RingError::NoKeyframeInWindow);
        };

        let state = self.lock();
        let info = state.stream_info.clone().ok_or(RingError::NoStreamInfo)?;

        if state.video.is_empty() {
            return Err(RingError::Empty);
        }

        let (kf_idx, start_time) = state
            .video
            .iter()
            .enumerate()
            .find_map(|(idx, pkt)| {
                if pkt.keyframe && pkt.time >= window_start && pkt.time <= press {
                    Some((idx, pkt.time))
                } else {
                    None
                }
            })
            .ok_or(RingError::NoKeyframeInWindow)?;

        let remaining = state.video.len() - kf_idx;
        let mut video = Vec::with_capacity(remaining);
        for pkt in state.video.iter().skip(kf_idx) {
            if pkt.time <= press {
                video.push(Arc::clone(pkt));
            } else {
                break;
            }
        }

        let audio = state
            .audio
            .iter()
            .filter(|pkt| pkt.time >= start_time && pkt.time <= press)
            .map(Arc::clone)
            .collect();

        Ok(ClipPackets { info, video, audio })
    }

    /// Blocks until a video packet with `packet.time >= time` is in the ring,
    /// or until `timeout` elapses. Returns `true` if such a packet is present.
    pub fn wait_for(&self, time: Ticks, timeout: Duration) -> bool {
        let mut guard = self.lock();
        if guard.has_video_at_or_after(time) {
            return true;
        }
        if timeout.is_zero() {
            return false;
        }

        match Instant::now().checked_add(timeout) {
            Some(deadline) => loop {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return guard.has_video_at_or_after(time);
                }
                let (next_guard, wait_result) = self
                    .video_arrived
                    .wait_timeout(guard, remaining)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                guard = next_guard;
                if guard.has_video_at_or_after(time) {
                    return true;
                }
                if wait_result.timed_out() {
                    return false;
                }
            },
            None => loop {
                guard = self
                    .video_arrived
                    .wait(guard)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if guard.has_video_at_or_after(time) {
                    return true;
                }
            },
        }
    }

    /// Returns a snapshot of the ring's current packet count, byte size, video span,
    /// and keyframe count.
    pub fn stats(&self) -> RingStats {
        let state = self.lock();
        RingStats {
            packets: state.video.len() + state.audio.len(),
            bytes: state.bytes,
            video_span: state.video_span(),
            keyframes: state.keyframe_times.len(),
        }
    }

    /// Removes all buffered packets while keeping the configured [`StreamInfo`].
    pub fn clear(&self) {
        let mut state = self.lock();
        state.clear_packets();
    }

    /// Changes the clip length that the ring keeps. With a longer length the ring keeps its
    /// packets until its video span reaches the new length plus one GOP. With a shorter
    /// length it removes the oldest GOPs at once, by the eviction rule.
    pub fn set_clip_length(&self, clip_length: Ticks) {
        let mut state = self.lock();
        state.clip_length = clip_length.max(Ticks::ZERO);
        state.evict_excess_gops();
    }

    fn lock(&self) -> MutexGuard<'_, RingState> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl PacketSink for PacketRing {
    fn push(&self, packet: Packet) {
        let notify = {
            let mut state = self.lock();
            match packet.stream {
                StreamKind::Video => state.push_video(packet),
                StreamKind::Audio => {
                    state.push_audio(packet);
                    false
                }
            }
        };

        if notify {
            self.video_arrived.notify_all();
        }
    }
}

#[cfg(test)]
mod tests;

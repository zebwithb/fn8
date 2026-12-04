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
//!
//! # Rules
//!
//! - Eviction removes whole GOPs from the front while the video span is longer than
//!   `clip_length` plus one GOP. It never leaves fewer than 2 video keyframes.
//! - The front video packet is always a keyframe. Audio older than it is removed.
//! - `clip` never returns a `ClipPackets` that breaks the rules in `fn8_types::media::ClipPackets`.

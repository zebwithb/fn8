//! Encoded media that moves between the encoders, the ring buffer and the muxer.

use std::sync::Arc;

use bytes::Bytes;
use serde::{Deserialize, Serialize};

use crate::time::Ticks;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StreamKind {
    Video,
    Audio,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VideoCodec {
    #[default]
    H264,
    Av1,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AudioCodec {
    #[default]
    AacLc,
}

/// A fraction, for frame rates and time bases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rational {
    pub num: i32,
    pub den: i32,
}

impl Rational {
    pub const fn new(num: i32, den: i32) -> Self {
        Rational { num, den }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoStreamInfo {
    pub codec: VideoCodec,
    pub width: u32,
    pub height: u32,
    pub fps: Rational,
    /// Time base of `Packet::pts` and `Packet::dts` for this stream (1/fps for fn8).
    pub time_base: Rational,
    /// Codec global header as FFmpeg returns it (`AVCodecContext::extradata`).
    pub extradata: Bytes,
    /// Target video bitrate in bits per second.
    pub bitrate: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioStreamInfo {
    pub codec: AudioCodec,
    pub sample_rate: u32,
    pub channels: u16,
    /// Time base of `Packet::pts` and `Packet::dts` for this stream (1/sample_rate for fn8).
    pub time_base: Rational,
    /// Codec global header as FFmpeg returns it (AudioSpecificConfig for AAC).
    pub extradata: Bytes,
    pub bitrate: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamInfo {
    pub video: VideoStreamInfo,
    /// `None` when audio capture is off or failed.
    pub audio: Option<AudioStreamInfo>,
}

/// One encoded packet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub stream: StreamKind,
    /// Payload exactly as FFmpeg returns it (`AVPacket::data`).
    pub data: Bytes,
    /// Presentation time in the stream time base.
    pub pts: i64,
    /// Decode time in the stream time base. Equals `pts` when the encoder makes no B-frames.
    pub dts: i64,
    /// Duration in the stream time base.
    pub duration: i64,
    /// True for a video IDR frame. Always true for AAC packets.
    pub keyframe: bool,
    /// QPC time of the first frame or sample in this packet.
    pub time: Ticks,
}

/// Receives packets from an encoder. The ring buffer implements it.
pub trait PacketSink: Send + Sync {
    fn push(&self, packet: Packet);
}

/// The packets of one clip, made by the ring buffer and consumed by the muxer.
///
/// Rules:
/// - `video` is not empty, is in decode order, and `video[0].keyframe` is true.
/// - `audio` is in decode order and may be empty.
/// - Timestamps are as the encoders made them. The muxer uses the `time` of
///   `video[0]` as time zero for both streams, so audio and video stay in sync.
#[derive(Clone, Debug)]
pub struct ClipPackets {
    pub info: StreamInfo,
    pub video: Vec<Arc<Packet>>,
    pub audio: Vec<Arc<Packet>>,
}

/// Uncompressed audio from capture, before the AAC encoder.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioChunk {
    /// QPC time of the first sample.
    pub time: Ticks,
    pub sample_rate: u32,
    pub channels: u16,
    /// Interleaved 32-bit float samples.
    pub samples: Vec<f32>,
}

impl AudioChunk {
    pub fn frames(&self) -> usize {
        if self.channels == 0 {
            0
        } else {
            self.samples.len() / self.channels as usize
        }
    }
}

/// Receives audio from capture. The AAC encoder side implements it.
pub trait AudioSink: Send + Sync {
    fn push(&self, chunk: AudioChunk);
}

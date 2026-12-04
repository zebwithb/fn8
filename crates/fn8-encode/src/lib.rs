//! NVENC encoder through FFmpeg, and the video pipeline thread.
//!
//! Work package WP-V1 (`docs/workplan/WP-V1.md`), together with `fn8-capture`. Windows only.
//!
//! # API
//!
//! - `EncoderSettings { codec, output: OutputFormat, bitrate, gop_frames, b_frames, preset }`.
//!   Start values are in `docs/PLAN.md` section 5.4 (`EncoderSettings::new`).
//! - `NvencEncoder::open(device: &GpuDevice, settings) -> Result<NvencEncoder, EncodeError>`:
//!   `h264_nvenc` (or `av1_nvenc`) with a `d3d11va` hardware device made from the `GpuDevice`,
//!   an NV12 hardware frame pool (`initial_pool_size = 0`) and the global-header flag.
//!   Open it once at start. The first open took 356 ms on the owner PC (Backsight reported 6 to 10 s on other PCs).
//! - `NvencEncoder::stream_info(&self) -> VideoStreamInfo`.
//! - Encoding takes a pool frame (`NvencEncoder::get_frame`) whose texture `Nv12Converter` wrote, and pushes each
//!   encoded `Packet` (with the QPC `time` of its frame) into a `PacketSink` (`NvencEncoder::encode`).
//!   Every `avcodec_send_frame` and `avcodec_receive_packet` call runs inside
//!   `ID3D11Multithread::Enter` and `Leave`.
//! - Bitrate cap: NVENC VBR cannot keep the target for content at the highest quantizer
//!   (full-frame noise: 5.94 Mbps for a 4.94 Mbps target, measured). A token bucket of 0.75 s
//!   then makes the encoder repeat the last frame instead of a new one
//!   (`NvencEncoder::frames_held`), so every clip window stays inside bitrate x (seconds + 1 s).
//! - `VideoPipeline::start(device, target, cursor, settings, sink: Arc<dyn PacketSink>) -> Result<VideoPipeline, EncodeError>`:
//!   capture, pacer, converter and encoder on one thread. `stop()`, `stats()` (frames captured,
//!   encoded, repeated, dropped, held for the bitrate cap, frame pool recreations, encode time per frame).
//! - `VideoPipeline::start_synthetic(device, width, height, mode, settings, sink)`: the same thread
//!   with a `SyntheticSource` that draws a new frame on every tick, for tests without the screen.
//! - Example `spike`: `cargo run -p fn8-encode --example spike -- --seconds 10 --out scratch/spike.mp4 [--synthetic]`.
//!   It muxes with libavformat directly, so it does not depend on `fn8-media`.

#![cfg(windows)]

mod budget;
mod error;
mod nvenc;
mod pipeline;
mod settings;

pub use error::EncodeError;
pub use nvenc::{HwFrame, NvencEncoder};
pub use pipeline::{PipelineStats, VideoPipeline};
pub use settings::{EncoderSettings, NvencPreset};

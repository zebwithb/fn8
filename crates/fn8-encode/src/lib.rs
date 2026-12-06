//! Hardware video encoder through FFmpeg (NVENC on NVIDIA, AMF on AMD), and the video
//! pipeline thread.
//!
//! Work packages WP-V1 (`docs/workplan/WP-V1.md`, together with `fn8-capture`) and WP-H1
//! (AMD and the advanced settings, `docs/workplan/WP-H1.md`). Windows only.
//!
//! # API
//!
//! - `EncoderFamily::{Nvenc, Amf}`: `EncoderFamily::for_vendor(pci_vendor_id)` is the vendor
//!   table (0x10DE NVENC, 0x1002 AMF, other vendors `None`), `encoder_name(codec)`.
//! - `EncoderSettings { family, codec, output: OutputFormat, rate: RateControl, gop_frames, b_frames, speed: EncoderSpeed }`.
//!   `RateControl::Bitrate(bps)` (VBR, `maxrate` = bitrate, bitrate guard) or
//!   `RateControl::Quality(1..=100)` (constant quality through `QualityScale`, no target, a
//!   ceiling of 2 x `MAX_BITS_PER_PIXEL` that the guard holds). `EncoderSettings::options()` is the pure
//!   option list of one open (`EncoderOptions`). Start values are in `docs/PLAN.md`
//!   section 5.4 (`EncoderSettings::new`).
//! - `VideoEncoder::open(device: &GpuDevice, settings) -> Result<VideoEncoder, EncodeError>`:
//!   the FFmpeg encoder of the family and codec with a `d3d11va` hardware device made from the
//!   `GpuDevice`, an NV12 hardware frame pool (`initial_pool_size = 0`) and the global-header
//!   flag. NVENC and AMF take frames of the same pool. Open it once at start. The first NVENC
//!   open took 356 ms on the owner PC (Backsight reported 6 to 10 s on other PCs).
//! - `VideoEncoder::stream_info(&self) -> VideoStreamInfo`.
//! - Encoding takes a pool frame (`VideoEncoder::get_frame`) whose texture `Nv12Converter` wrote, and pushes each
//!   encoded `Packet` (with the QPC `time` of its frame) into a `PacketSink` (`VideoEncoder::encode`).
//!   Every `avcodec_send_frame` and `avcodec_receive_packet` call runs inside
//!   `ID3D11Multithread::Enter` and `Leave`.
//! - Bitrate cap: VBR cannot keep the target for content at the highest quantizer
//!   (full-frame noise: 5.94 Mbps for a 4.94 Mbps target on NVENC, measured). A token bucket
//!   of 0.75 s then makes the encoder repeat the last frame instead of a new one
//!   (`VideoEncoder::frames_held`), so every clip window stays inside bitrate x (seconds + 1 s).
//!   Constant quality has the bucket at its ceiling: NVENC CQ does not keep `maxrate`.
//! - `VideoPipeline::start(device, target, cursor, settings, sink: Arc<dyn PacketSink>) -> Result<VideoPipeline, EncodeError>`:
//!   capture, pacer, converter and encoder on one thread. `stop()`, `stats()` (frames captured,
//!   encoded, repeated, dropped, held for the bitrate cap, frame pool recreations, encode time per frame).
//! - `VideoPipeline::start_synthetic(device, width, height, mode, settings, sink)`: the same thread
//!   with a `SyntheticSource` that draws a new frame on every tick, for tests without the screen.
//! - Example `spike`: `cargo run -p fn8-encode --example spike -- --seconds 10 --out scratch/spike.mp4 [--synthetic]`.
//!   It muxes with libavformat directly, so it does not depend on `fn8-media`.

#![cfg(windows)]

mod budget;
mod encoder;
mod error;
mod pipeline;
mod settings;

pub use encoder::{HwFrame, VideoEncoder};
pub use error::EncodeError;
pub use pipeline::{PipelineStats, VideoPipeline};
pub use settings::{
    EncoderFamily, EncoderOptions, EncoderSettings, QualityScale, RateControl, VENDOR_AMD,
    VENDOR_NVIDIA, quality_ceiling,
};

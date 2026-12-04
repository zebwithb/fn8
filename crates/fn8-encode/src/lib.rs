//! NVENC encoder through FFmpeg, and the video pipeline thread.
//!
//! Work package WP-V1 (`docs/workplan/WP-V1.md`), together with `fn8-capture`. Windows only.
//!
//! # API to deliver
//!
//! - `EncoderSettings { codec, output: OutputFormat, bitrate, gop_frames, b_frames, preset }`.
//!   Start values are in `docs/PLAN.md` section 5.4.
//! - `NvencEncoder::open(device: &GpuDevice, settings) -> Result<NvencEncoder, EncodeError>`:
//!   `h264_nvenc` (or `av1_nvenc`) with a `d3d11va` hardware device made from the `GpuDevice`,
//!   an NV12 hardware frame pool (`initial_pool_size = 0`) and the global-header flag.
//!   Open it once at start. The first open took 356 ms on the owner PC (Backsight reported 6 to 10 s on other PCs).
//! - `NvencEncoder::stream_info(&self) -> VideoStreamInfo`.
//! - Encoding takes a pool frame whose texture `Nv12Converter` wrote, and pushes each
//!   encoded `Packet` (with the QPC `time` of its frame) into an `Arc<dyn PacketSink>`.
//!   Every `avcodec_send_frame` and `avcodec_receive_packet` call runs inside
//!   `ID3D11Multithread::Enter` and `Leave`.
//! - `VideoPipeline::start(device, target, settings, sink: Arc<dyn PacketSink>) -> Result<VideoPipeline, EncodeError>`:
//!   capture, pacer, converter and encoder on one thread. `stop()`, `stats()` (frames captured,
//!   encoded, repeated, dropped, encode time per frame).
//! - Example `spike`: `cargo run -p fn8-encode --example spike -- --seconds 10 --out scratch/spike.mp4 [--synthetic]`.
//!   It muxes with libavformat directly, so it does not depend on `fn8-media`.

#![cfg(windows)]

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
//! - Region tap (WP-AC9, `docs/workplan/WP-AC9.md`; WP-AC19, `docs/workplan/WP-AC19.md`):
//!   pictures of 1 to `MAX_RECTS` (4) rectangles of one captured frame, from the video thread
//!   to another thread (the parts of the picture of the game that records, for Highlights).
//!   The GPU work is the plain copy of `fn8_capture::RegionReader`, one reader for each
//!   rectangle: no video processor, shader or scale.
//!   - `RegionTap::new(interval: Ticks, region: impl Fn(u32, u32) -> Option<Rect> + Send + Sync + 'static) -> (RegionTap, TapReceiver)`:
//!     a tap of 1 rectangle. `region` maps the content size of the frames to the rectangle
//!     (`fn8_capture::Rect`), or `None` for a size that the caller does not read; the video
//!     thread calls it when the content size changes. The tap starts off. One tap lives longer
//!     than a pipeline; a clone is a handle of the same tap.
//!   - `RegionTap::with_rects(interval, regions: impl Fn(u32, u32) -> Option<TapRects> + Send + Sync + 'static) -> (RegionTap, TapReceiver)`:
//!     the same with 1 to 4 rectangles. `TapRects::one(Rect)`, `TapRects::new(&[Rect]) ->
//!     Option<TapRects>` (`None` for 0 or more than 4), `rects.as_slice() -> &[Rect]`.
//!   - `tap.set_rects(interval, regions)`: a new interval and new rectangles while the tap
//!     lives (the game that records changed). The running pipeline applies them at its next
//!     tick, with no new pipeline: it drops the copies that wait and a sample that it did not
//!     hand over, reads the rectangles for the content size again (a `NoRegion` sample for no
//!     rectangles), and the next sample is due at once. No `Repeat` before the first picture of
//!     the new rectangles.
//!   - `tap.set_on(bool)`, `tap.is_on()`: no new pipeline. Off: 1 atomic load for each tick,
//!     no GPU call. `tap.stats() -> TapStats { copies, pictures, repeats, no_regions,
//!     replaced, errors, copy_time_max, first_copy_time_max, read_time_max }` over all
//!     pipelines of the tap. `copies`, `errors` and the 3 times count each rectangle;
//!     `pictures` counts the samples with pictures. `first_copy_time_max` is the first copy of
//!     a rectangle size in a pipeline (the reader makes its staging texture); `copy_time_max` is
//!     each later copy.
//!   - `VideoPipeline::start_with_tap(device, target, cursor, settings, sink, &RegionTap)` and
//!     `VideoPipeline::start_synthetic_with_tap(device, width, height, mode, settings, sink, &RegionTap)`.
//!     One pipeline at a time for one tap.
//!   - While the tap is on, the video thread queues the copy of each rectangle of a new frame
//!     1 time in each interval, on the first tick with a new frame at or after the due time,
//!     before the frame goes back to the capture pool. Two samples are at least `interval`
//!     apart. It asks the readers at each later tick with no wait; the sample goes to the
//!     receiver when each rectangle is read.
//!   - `TapReceiver::recv_timeout(Duration) -> Option<TapSample>`, `try_recv()`. The receiver
//!     keeps only the newest sample: a sample that it did not take is replaced and counted
//!     (`replaced`). The video thread never blocks and allocates nothing in the steady state.
//!   - `TapSample::Picture(TapPicture)`: `TapPicture::pictures() -> &[fn8_capture::RegionPicture]`,
//!     one `RegionPicture { bgra, width, height, stride, time }` for each rectangle in the
//!     order of `TapRects`, of one frame; `time` is the `tick.time` (the `Packet::time`) of the
//!     packet that shows the frame, the same for each picture. `TapPicture` dereferences to the
//!     picture of the first rectangle. The buffers go back to the tap when the `TapPicture`
//!     drops.
//!   - `TapSample::Repeat { time }`: a sample was due on a tick with no new frame since the last
//!     picture (a still screen): the same pictures again at `time`. Also after a full interval
//!     with no new frame when a frame came after the last picture. Never before the first
//!     picture after on, a new pipeline or new rectangles.
//!   - `TapSample::NoRegion { width, height, time }`: the region function gave no rectangles
//!     (or one that is not inside the frame, counted in `errors`) for this content size; no
//!     copy. 1 time for each change of the size, and again after on, a new pipeline or a new
//!     region function.
//!   - A failed copy or read of a rectangle skips the whole sample, counts in `errors` and
//!     writes at most 1 log line in 10 s. The next interval tries again.
//! - Example `spike`: `cargo run -p fn8-encode --example spike -- --seconds 10 --out scratch/spike.mp4 [--synthetic]`.
//!   It muxes with libavformat directly, so it does not depend on `fn8-media`.

#![cfg(windows)]

mod budget;
mod encoder;
mod error;
mod pipeline;
mod settings;
mod tap;

pub use encoder::{HwFrame, VideoEncoder};
pub use error::EncodeError;
pub use pipeline::{PipelineStats, VideoPipeline};
pub use settings::{
    EncoderFamily, EncoderOptions, EncoderSettings, NvencPreset, QualityScale, RateControl,
    VENDOR_AMD, VENDOR_NVIDIA, quality_ceiling,
};
pub use tap::{MAX_RECTS, RegionTap, TapPicture, TapReceiver, TapRects, TapSample, TapStats};

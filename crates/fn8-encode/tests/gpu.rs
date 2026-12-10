//! GPU tests for the hardware encoder. They use the real GPU (NVENC or AMF and the video
//! processor) but no window and no screen capture. Run them with
//! `cargo test -p fn8-encode -- --ignored --test-threads=1`.
#![cfg(windows)]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fn8_capture::{GpuDevice, Nv12Converter, SyntheticMode, SyntheticSource};
use fn8_encode::{
    EncoderFamily, EncoderSettings, NvencPreset, RateControl, VideoEncoder, VideoPipeline,
};
use fn8_types::Ticks;
use fn8_types::budget::{
    DEFAULT_AUDIO_BITRATE, DISCORD_FREE_LIMIT_BYTES, OutputFormat, OutputRule, pick_output,
    video_bitrate,
};
use fn8_types::config::{EncodeProfile, EncoderSpeed};
use fn8_types::media::{Packet, PacketSink, VideoCodec, VideoStreamInfo};

#[derive(Default)]
struct VecSink(Mutex<Vec<Packet>>);

impl PacketSink for VecSink {
    fn push(&self, packet: Packet) {
        self.0.lock().unwrap().push(packet);
    }
}

struct Run {
    packets: Vec<Packet>,
    info: VideoStreamInfo,
    open_time: Duration,
    encode_times: Vec<Duration>,
    frames_held: u64,
}

fn tick_time(index: u64, fps: u32) -> Ticks {
    Ticks((i128::from(index) * 10_000_000 / i128::from(fps)) as i64)
}

/// Synthetic source -> converter -> NVENC, one new frame per output frame.
fn encode_synthetic(
    mode: SyntheticMode,
    source: (u32, u32),
    settings: EncoderSettings,
    frames: u64,
) -> Run {
    let device = GpuDevice::new_high_performance().unwrap();
    let out = settings.output;
    let mut synthetic = SyntheticSource::new(&device, source.0, source.1, mode).unwrap();
    let mut converter = Nv12Converter::new(&device, out.width, out.height).unwrap();
    let mut encoder = VideoEncoder::open(&device, &settings).unwrap();
    let sink = VecSink::default();
    let mut encode_times = Vec::with_capacity(frames as usize);
    for i in 0..frames {
        let input = synthetic.next_frame().clone();
        let mut frame = encoder.get_frame().unwrap();
        converter
            .blit(&input, source.0, source.1, frame.texture(), frame.index())
            .unwrap();
        let started = Instant::now();
        encoder
            .encode(&mut frame, i as i64, tick_time(i, out.fps), &sink)
            .unwrap();
        encode_times.push(started.elapsed());
    }
    encoder.flush(&sink).unwrap();
    Run {
        packets: sink.0.into_inner().unwrap(),
        info: encoder.stream_info(),
        open_time: encoder.open_time(),
        frames_held: encoder.frames_held(),
        encode_times,
    }
}

fn output(width: u32, height: u32, fps: u32) -> OutputFormat {
    OutputFormat {
        width,
        height,
        fps,
        below_quality_floor: false,
    }
}

/// The encoder family of the GPU that the tests use.
fn family() -> EncoderFamily {
    let device = GpuDevice::new_high_performance().unwrap();
    EncoderFamily::for_vendor(device.vendor_id()).expect("an NVIDIA or AMD GPU")
}

/// Settings with a bitrate on the GPU of the tests.
fn bitrate_settings(output: OutputFormat, bitrate: u32) -> EncoderSettings {
    EncoderSettings::new(family(), output, RateControl::Bitrate(bitrate))
}

fn print_timing(name: &str, run: &Run) {
    let mut ms: Vec<f64> = run
        .encode_times
        .iter()
        .map(|d| d.as_secs_f64() * 1000.0)
        .collect();
    ms.sort_by(f64::total_cmp);
    let mean = ms.iter().sum::<f64>() / ms.len() as f64;
    let p95 = ms[ms.len() * 95 / 100];
    println!(
        "{name}: NVENC open {:.0} ms, encode call per frame mean {mean:.3} ms, p95 {p95:.3} ms ({} frames)",
        run.open_time.as_secs_f64() * 1000.0,
        ms.len()
    );
}

/// Checks the stream rules that the ring buffer relies on.
fn assert_stream(packets: &[Packet], frames: u64, gop: u64, fps: u32) {
    assert_eq!(packets.len() as u64, frames, "one packet per frame");
    assert!(packets[0].keyframe, "first packet is a keyframe");
    for (i, p) in packets.iter().enumerate() {
        let i = i as u64;
        assert_eq!(p.pts, i as i64, "pts increases by 1");
        assert_eq!(p.dts, p.pts, "no B-frames: dts == pts");
        assert_eq!(
            p.keyframe,
            i.is_multiple_of(gop),
            "keyframe flag at frame {i}"
        );
        assert_eq!(p.time, tick_time(i, fps), "packet time of frame {i}");
        assert!(!p.data.is_empty(), "packet {i} has data");
    }
}

#[test]
#[ignore = "GPU"]
fn gpu_synthetic_encode() {
    let settings = bitrate_settings(output(1600, 900, 60), 4_938_666);
    let run = encode_synthetic(SyntheticMode::Pattern, (1920, 1080), settings, 600);
    print_timing("pattern 1080p -> 900p60", &run);
    assert_stream(&run.packets, 600, 60, 60);
    assert!(!run.info.extradata.is_empty(), "stream_info().extradata");
    assert_eq!(
        run.frames_held, 0,
        "the budget guard must not touch content inside the budget"
    );
    // H.264 global header in avcC form starts with version 1, or Annex B with a start code.
    let header = &run.info.extradata[..4];
    assert!(
        header[0] == 1 || header == [0, 0, 0, 1],
        "extradata header {header:?}"
    );
    assert_eq!(
        (
            run.info.width,
            run.info.height,
            run.info.fps.num,
            run.info.time_base.den
        ),
        (1600, 900, 60, 60)
    );
}

/// 30 s of noise must not exceed the budget: bitrate x 30 s / 8 plus 1 s of buffer.
#[test]
#[ignore = "GPU"]
fn gpu_noise_budget() {
    let mut over = Vec::new();
    for bitrate in [4_938_666u32, 12_538_666] {
        let settings = bitrate_settings(output(1600, 900, 60), bitrate);
        let run = encode_synthetic(SyntheticMode::Noise, (1600, 900), settings, 1800);
        print_timing(&format!("noise 900p60 at {bitrate} bps"), &run);
        assert_stream(&run.packets, 1800, 60, 60);
        let bytes: u64 = run.packets.iter().map(|p| p.data.len() as u64).sum();
        let limit = u64::from(bitrate) * 30 / 8 + u64::from(bitrate) / 8;
        let per_second: Vec<u64> = run
            .packets
            .chunks(60)
            .map(|s| s.iter().map(|p| p.data.len() as u64).sum::<u64>() * 8 / 1000)
            .collect();
        println!(
            "noise at {bitrate} bps: {bytes} bytes, limit {limit} ({:.1} %), held frames {}, kbit per second {per_second:?}",
            bytes as f64 * 100.0 / limit as f64,
            run.frames_held
        );
        if bytes > limit {
            over.push(format!("{bitrate} bps: {bytes} bytes > limit {limit}"));
        }
    }
    assert!(over.is_empty(), "{over:?}");
}

/// The pipeline repeats the last frame when no new frame arrived. The repeat must encode,
/// keep the timestamps and the GOP, and cost few bytes.
#[test]
#[ignore = "GPU"]
fn gpu_repeated_frames_encode() {
    let device = GpuDevice::new_high_performance().unwrap();
    let settings = bitrate_settings(output(1280, 720, 60), 12_538_666);
    let mut synthetic = SyntheticSource::new(&device, 1280, 720, SyntheticMode::Noise).unwrap();
    let mut converter = Nv12Converter::new(&device, 1280, 720).unwrap();
    let mut encoder = VideoEncoder::open(&device, &settings).unwrap();
    let sink = VecSink::default();
    let mut last = None;
    for i in 0..180u64 {
        if i.is_multiple_of(4) {
            let input = synthetic.next_frame().clone();
            let mut frame = encoder.get_frame().unwrap();
            converter
                .blit(&input, 1280, 720, frame.texture(), frame.index())
                .unwrap();
            encoder
                .encode(&mut frame, i as i64, tick_time(i, 60), &sink)
                .unwrap();
            last = Some(frame);
        } else {
            let frame = last.as_mut().unwrap();
            encoder
                .encode(frame, i as i64, tick_time(i, 60), &sink)
                .unwrap();
        }
    }
    encoder.flush(&sink).unwrap();
    let packets = sink.0.into_inner().unwrap();
    assert_stream(&packets, 180, 60, 60);
    // Mean size of the non-key packets of new frames (noise) and of repeats.
    let mean = |new: bool| -> usize {
        let sizes: Vec<usize> = packets
            .iter()
            .enumerate()
            .filter(|(i, p)| i.is_multiple_of(4) == new && !p.keyframe)
            .map(|(_, p)| p.data.len())
            .collect();
        sizes.iter().sum::<usize>() / sizes.len()
    };
    let (new_mean, repeat_mean) = (mean(true), mean(false));
    println!("mean bytes: new noise P-frame {new_mean}, repeat {repeat_mean}");
    // A repeat of a noise frame codes only the refinement of the last picture.
    assert!(
        repeat_mean * 4 < new_mean,
        "repeat {repeat_mean} bytes is not much smaller than new {new_mean} bytes"
    );
}

#[test]
#[ignore = "GPU"]
fn gpu_av1_encode() {
    let mut settings = bitrate_settings(output(1600, 900, 60), 4_938_666);
    settings.codec = VideoCodec::Av1;
    let run = encode_synthetic(SyntheticMode::Pattern, (1920, 1080), settings, 120);
    print_timing("AV1 pattern 1080p -> 900p60", &run);
    assert_stream(&run.packets, 120, 60, 60);
    assert_eq!(run.info.codec, VideoCodec::Av1);
    assert!(
        !run.info.extradata.is_empty(),
        "AV1 stream_info().extradata"
    );
}

/// The encode call time per frame of each speed, for the table in `docs/PLAN.md` section 5.4:
/// 600 frames of the test pattern, 1080p60 at 12.5 Mbps (the 50 MB / 30 s budget), as fast as
/// the encoder takes them. Each speed must give a valid stream.
#[test]
#[ignore = "GPU"]
fn gpu_encoder_speeds_measure_the_encode_time() {
    let family = family();
    let mut rows = Vec::new();
    for codec in [VideoCodec::H264, VideoCodec::Av1] {
        for speed in [
            EncoderSpeed::Fast,
            EncoderSpeed::Balanced,
            EncoderSpeed::Slow,
        ] {
            let settings = EncoderSettings {
                codec,
                speed,
                ..EncoderSettings::new(
                    family,
                    output(1920, 1080, 60),
                    RateControl::Bitrate(12_538_666),
                )
            };
            let run = encode_synthetic(SyntheticMode::Pattern, (1920, 1080), settings, 600);
            assert_stream(&run.packets, 600, 60, 60);
            print_timing(&format!("{} {speed:?}", settings.encoder_name()), &run);
            let bytes: usize = run.packets.iter().map(|p| p.data.len()).sum();
            let mut ms: Vec<f64> = run
                .encode_times
                .iter()
                .map(|d| d.as_secs_f64() * 1000.0)
                .collect();
            ms.sort_by(f64::total_cmp);
            rows.push(format!(
                "| `{}` | {speed:?} | {:.3} | {:.3} | {:.2} |",
                settings.encoder_name(),
                ms.iter().sum::<f64>() / ms.len() as f64,
                ms[ms.len() * 95 / 100],
                bytes as f64 * 8.0 / 10.0 / 1e6
            ));
        }
    }
    println!("| Encoder | Speed | Mean ms per frame | p95 ms | Mbps |");
    println!("|---|---|---|---|---|");
    for row in rows {
        println!("{row}");
    }
}

/// WP-PF1 finding 9: `VideoPipeline` skips `get_frame` and `VideoProcessorBlt` when
/// `VideoEncoder::will_hold()` is true on noise over the 20 MB / 30 s budget, while keeping
/// `PipelineStats` counts consistent and the stream inside the byte limit.
#[test]
#[ignore = "GPU"]
fn gpu_pipeline_noise_budget_holds_and_keeps_stats() {
    let device = GpuDevice::new_high_performance().unwrap();
    let family = EncoderFamily::for_vendor(device.vendor_id()).expect("an NVIDIA or AMD GPU");
    let bitrate = video_bitrate(DISCORD_FREE_LIMIT_BYTES, 30, DEFAULT_AUDIO_BITRATE).unwrap();
    let settings =
        EncoderSettings::new(family, output(1600, 900, 60), RateControl::Bitrate(bitrate));
    let sink = Arc::new(VecSink::default());
    let pipeline = VideoPipeline::start_synthetic(
        &device,
        1600,
        900,
        SyntheticMode::Noise,
        &settings,
        sink.clone(),
    )
    .unwrap();
    std::thread::sleep(Duration::from_secs(4));
    let stats = pipeline.stop().unwrap();
    let packets = sink.0.lock().unwrap();
    println!("pipeline noise stats: {stats:?}, packets {}", packets.len());
    assert!(
        stats.frames_held > 0,
        "noise at 20 MB / 30 s budget should trigger budget guard holds"
    );
    assert_eq!(
        packets.len() as u64,
        stats.frames_encoded + stats.frames_repeated,
        "every encoded or repeated tick produces one packet"
    );
    assert_eq!(
        stats.ticks_missed, 0,
        "high-res waitable timer should not miss 60 fps ticks"
    );
    assert!(packets[0].keyframe);
    let bytes: u64 = packets.iter().map(|p| p.data.len() as u64).sum();
    let seconds = packets.len() as f64 / 60.0;
    let limit = ((f64::from(bitrate) * (seconds + 1.0)) / 8.0) as u64;
    assert!(
        bytes <= limit,
        "noise stream {bytes} bytes exceeded budget limit {limit} over {seconds:.2} s"
    );
}

/// WP-PF1 finding 2: measure encode call time (mean and p95) of NVENC `p3`, `p4`, and `p5`
/// at the 20 MB / 30 s budget for both `h264_nvenc` and `av1_nvenc`.
#[test]
#[ignore = "GPU"]
fn gpu_nvenc_presets_p3_p4_p5_at_20mb_30s() {
    let family = family();
    assert_eq!(family, EncoderFamily::Nvenc, "preset test is for NVENC");
    let bitrate = video_bitrate(DISCORD_FREE_LIMIT_BYTES, 30, DEFAULT_AUDIO_BITRATE).unwrap();
    let mut rows = Vec::new();
    for (codec, profile) in [
        (VideoCodec::H264, EncodeProfile::Classic),
        (VideoCodec::Av1, EncodeProfile::Fluid),
    ] {
        let out = pick_output(
            1920,
            1080,
            bitrate,
            OutputRule::auto(60),
            profile.encoding(true),
        );
        for preset in [NvencPreset::P3, NvencPreset::P4, NvencPreset::P5] {
            let settings = EncoderSettings {
                codec,
                nvenc_preset: Some(preset),
                ..EncoderSettings::new(family, out, RateControl::Bitrate(bitrate))
            };
            let run = encode_synthetic(SyntheticMode::Detail, (1920, 1080), settings, 600);
            assert_stream(&run.packets, 600, 60, 60);
            let bytes: usize = run.packets.iter().map(|p| p.data.len()).sum();
            let mut ms: Vec<f64> = run
                .encode_times
                .iter()
                .map(|d| d.as_secs_f64() * 1000.0)
                .collect();
            ms.sort_by(f64::total_cmp);
            let mean = ms.iter().sum::<f64>() / ms.len() as f64;
            let p95 = ms[ms.len() * 95 / 100];
            rows.push(format!(
                "| `{}` | `{}` | {}x{}@{} | {:.3} | {:.3} | {:.2} | {} |",
                settings.encoder_name(),
                preset.as_str(),
                out.width,
                out.height,
                out.fps,
                mean,
                p95,
                bytes as f64 * 8.0 / 10.0 / 1e6,
                run.frames_held
            ));
        }
    }
    println!("| Encoder | Preset | Output | Mean ms | p95 ms | Mbps | Held |");
    println!("|---|---|---|---|---|---|---|");
    for row in rows {
        println!("{row}");
    }
}

//! Milestone M0 spike: capture (or a synthetic source), NV12 conversion and the hardware
//! encoder (NVENC or AMF, by the GPU vendor) into an MP4 file.
//!
//! ```text
//! cargo run -p fn8-encode --example spike -- --seconds 10 --out scratch/spike.mp4 [--synthetic] [--noise]
//!     [--speed fast|balanced|slow] [--preset p1..p7] [--codec h264|av1]
//!     [--min-update-ratio <num/den>] [--gpu-priority <-7..7>]
//!     [--bitrate <bits per second>] [--stats-json <file.json>]
//! ```
//!
//! Without `--synthetic`, the spike captures the primary monitor. That needs the environment
//! variable `FN8_ALLOW_LIVE_CAPTURE=1`. The default bitrate is the 20 MB / 30 s budget.
//! The spike muxes with libavformat directly, so it does not depend on `fn8-media`.
//!
//! `--stats-json` writes the printed numbers as one JSON object after the MP4: the pipeline
//! counters (`null` where the synthetic mode has none), packets, keyframes, bytes, the MP4
//! size and the frame pool recreations. `scripts/auto-fps-ab.ps1` reads it.

#[cfg(not(windows))]
fn main() {
    eprintln!("spike: fn8 runs on Windows only");
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    match spike::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(spike::Failure::Usage(message)) => {
            eprintln!("spike: {message}");
            std::process::ExitCode::from(2)
        }
        Err(spike::Failure::Run(message)) => {
            eprintln!("spike: {message}");
            std::process::ExitCode::from(1)
        }
    }
}

#[cfg(windows)]
mod spike {
    use std::ffi::CString;
    use std::path::{Path, PathBuf};
    use std::ptr;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use fn8_capture::{
        CaptureTarget, GPU_THREAD_PRIORITY_MAX, GPU_THREAD_PRIORITY_MIN, GpuDevice, Nv12Converter,
        SyntheticMode, SyntheticSource, UpdateIntervalRatio,
    };
    use fn8_encode::{
        EncoderFamily, EncoderSettings, NvencPreset, RateControl, VideoEncoder, VideoPipeline,
    };
    use fn8_types::Ticks;
    use fn8_types::budget::{
        DEFAULT_AUDIO_BITRATE, DISCORD_FREE_LIMIT_BYTES, OutputRule, pick_output, video_bitrate,
    };
    use fn8_types::config::{EncodeProfile, EncoderSpeed};
    use fn8_types::media::{Packet, PacketSink, VideoCodec, VideoStreamInfo};
    use rsmpeg::ffi;

    /// Source size of the synthetic mode.
    const SYNTHETIC_SIZE: (u32, u32) = (1920, 1080);
    const MAX_FPS: u32 = 60;

    pub enum Failure {
        Usage(String),
        Run(String),
    }

    fn run_error(e: impl std::fmt::Display) -> Failure {
        Failure::Run(e.to_string())
    }

    struct Args {
        seconds: u32,
        out: PathBuf,
        synthetic: bool,
        noise: bool,
        speed: EncoderSpeed,
        preset: Option<NvencPreset>,
        codec: Option<VideoCodec>,
        min_update_ratio: UpdateIntervalRatio,
        gpu_priority: i32,
        bitrate: u32,
        stats_json: Option<PathBuf>,
    }

    fn parse_ratio(text: &str) -> Result<UpdateIntervalRatio, Failure> {
        if let Some((n, d)) = text.split_once('/') {
            let num: u32 = n
                .trim()
                .parse()
                .map_err(|_| Failure::Usage(format!("invalid ratio numerator in {text}")))?;
            let den: u32 = d
                .trim()
                .parse()
                .map_err(|_| Failure::Usage(format!("invalid ratio denominator in {text}")))?;
            UpdateIntervalRatio::new(num, den)
                .ok_or_else(|| Failure::Usage(format!("ratio must be positive: {text}")))
        } else {
            let f: f64 = text
                .trim()
                .parse()
                .map_err(|_| Failure::Usage(format!("invalid --min-update-ratio {text}")))?;
            if !(f.is_finite() && f > 0.0 && f <= 2.0) {
                return Err(Failure::Usage(format!(
                    "--min-update-ratio must be in (0, 2]: {text}"
                )));
            }
            let num = (f * 1000.0).round() as u32;
            UpdateIntervalRatio::new(num, 1000)
                .ok_or_else(|| Failure::Usage(format!("ratio must be positive: {text}")))
        }
    }

    fn parse_args() -> Result<Args, Failure> {
        let default_bitrate = video_bitrate(DISCORD_FREE_LIMIT_BYTES, 30, DEFAULT_AUDIO_BITRATE)
            .expect("budget has room");
        let mut args = Args {
            seconds: 10,
            out: PathBuf::new(),
            synthetic: false,
            noise: false,
            speed: EncoderSpeed::Balanced,
            preset: None,
            codec: None,
            min_update_ratio: UpdateIntervalRatio::DEFAULT,
            gpu_priority: 0,
            bitrate: default_bitrate,
            stats_json: None,
        };
        let mut it = std::env::args().skip(1);
        while let Some(arg) = it.next() {
            let mut value = |name: &str| {
                it.next()
                    .ok_or_else(|| Failure::Usage(format!("{name} needs a value")))
            };
            match arg.as_str() {
                "--seconds" => {
                    args.seconds = value("--seconds")?
                        .parse()
                        .map_err(|_| Failure::Usage("--seconds needs a number".into()))?
                }
                "--out" => args.out = PathBuf::from(value("--out")?),
                "--synthetic" => args.synthetic = true,
                "--noise" => args.noise = true,
                "--speed" => {
                    args.speed = match value("--speed")?.to_ascii_lowercase().as_str() {
                        "fast" => EncoderSpeed::Fast,
                        "balanced" => EncoderSpeed::Balanced,
                        "slow" => EncoderSpeed::Slow,
                        other => return Err(Failure::Usage(format!("unknown speed {other}"))),
                    };
                }
                "--preset" => {
                    let raw = value("--preset")?;
                    args.preset = Some(
                        NvencPreset::parse(&raw)
                            .ok_or_else(|| Failure::Usage(format!("unknown preset {raw}")))?,
                    );
                }
                "--codec" => {
                    args.codec = Some(match value("--codec")?.to_ascii_lowercase().as_str() {
                        "h264" => VideoCodec::H264,
                        "av1" => VideoCodec::Av1,
                        other => return Err(Failure::Usage(format!("unknown codec {other}"))),
                    });
                }
                "--min-update-ratio" => {
                    args.min_update_ratio = parse_ratio(&value("--min-update-ratio")?)?;
                }
                "--gpu-priority" => {
                    let p: i32 = value("--gpu-priority")?
                        .parse()
                        .map_err(|_| Failure::Usage("--gpu-priority needs an integer".into()))?;
                    if !(GPU_THREAD_PRIORITY_MIN..=GPU_THREAD_PRIORITY_MAX).contains(&p) {
                        return Err(Failure::Usage(format!(
                            "--gpu-priority must be {GPU_THREAD_PRIORITY_MIN} to {GPU_THREAD_PRIORITY_MAX}"
                        )));
                    }
                    args.gpu_priority = p;
                }
                "--bitrate" => {
                    args.bitrate = value("--bitrate")?
                        .parse()
                        .map_err(|_| Failure::Usage("--bitrate needs a number".into()))?
                }
                "--stats-json" => args.stats_json = Some(PathBuf::from(value("--stats-json")?)),
                other => return Err(Failure::Usage(format!("unknown argument {other}"))),
            }
        }
        if args.out.as_os_str().is_empty() {
            return Err(Failure::Usage("--out <file.mp4> is required".into()));
        }
        if args.seconds == 0 || args.seconds > 600 {
            return Err(Failure::Usage("--seconds must be 1 to 600".into()));
        }
        if args.noise && !args.synthetic {
            return Err(Failure::Usage("--noise needs --synthetic".into()));
        }
        Ok(args)
    }

    #[derive(Default)]
    struct VecSink(Mutex<Vec<Packet>>);

    impl PacketSink for VecSink {
        fn push(&self, packet: Packet) {
            self.0
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(packet);
        }
    }

    /// The numbers that the spike prints, for `--stats-json`.
    #[derive(Default)]
    struct Stats {
        mode: &'static str,
        nvenc_open_ms: f64,
        frames_captured: Option<u64>,
        frames_encoded: u64,
        frames_repeated: Option<u64>,
        frames_dropped: Option<u64>,
        frames_held: u64,
        ticks_missed: Option<u64>,
        encode_ms_mean: f64,
        encode_ms_p95: Option<f64>,
        encode_ms_max: f64,
        frame_pool_recreations: Option<u64>,
        packets: usize,
        keyframes: usize,
        bytes: usize,
        video_kbps: f64,
        output_bytes: u64,
    }

    fn json_opt<T: std::fmt::Display>(value: Option<T>) -> String {
        value.map_or_else(|| "null".to_string(), |v| v.to_string())
    }

    fn json_string(text: &str) -> String {
        let mut out = String::with_capacity(text.len() + 2);
        out.push('"');
        for c in text.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
                c => out.push(c),
            }
        }
        out.push('"');
        out
    }

    impl Stats {
        fn to_json(&self, out: &Path) -> String {
            format!(
                "{{\n  \"mode\": {},\n  \"out\": {},\n  \"nvenc_open_ms\": {},\n  \"frames_captured\": {},\n  \"frames_encoded\": {},\n  \"frames_repeated\": {},\n  \"frames_dropped\": {},\n  \"frames_held\": {},\n  \"ticks_missed\": {},\n  \"encode_ms_mean\": {},\n  \"encode_ms_p95\": {},\n  \"encode_ms_max\": {},\n  \"frame_pool_recreations\": {},\n  \"packets\": {},\n  \"keyframes\": {},\n  \"bytes\": {},\n  \"video_kbps\": {},\n  \"output_bytes\": {}\n}}\n",
                json_string(self.mode),
                json_string(&out.to_string_lossy()),
                self.nvenc_open_ms,
                json_opt(self.frames_captured),
                self.frames_encoded,
                json_opt(self.frames_repeated),
                json_opt(self.frames_dropped),
                self.frames_held,
                json_opt(self.ticks_missed),
                self.encode_ms_mean,
                json_opt(self.encode_ms_p95),
                self.encode_ms_max,
                json_opt(self.frame_pool_recreations),
                self.packets,
                self.keyframes,
                self.bytes,
                self.video_kbps,
                self.output_bytes,
            )
        }
    }

    /// Counts the "capture size changed" events of `fn8-capture`: each one is a frame pool
    /// `Recreate`. `PipelineStats` has no such counter. It ignores every other event.
    struct RecreateCounter(Arc<AtomicU64>);

    struct IsRecreate(bool);

    impl tracing::field::Visit for IsRecreate {
        fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
            if field.name() == "message" && format!("{value:?}") == "capture size changed" {
                self.0 = true;
            }
        }
    }

    impl tracing::Subscriber for RecreateCounter {
        fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
            metadata.is_event() && metadata.target().starts_with("fn8_capture")
        }
        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }
        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
        fn event(&self, event: &tracing::Event<'_>) {
            let mut visit = IsRecreate(false);
            event.record(&mut visit);
            if visit.0 {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
        }
        fn enter(&self, _: &tracing::span::Id) {}
        fn exit(&self, _: &tracing::span::Id) {}
    }

    pub fn run() -> Result<(), Failure> {
        let args = parse_args()?;
        if !args.synthetic && std::env::var("FN8_ALLOW_LIVE_CAPTURE").as_deref() != Ok("1") {
            return Err(Failure::Usage(
                "live capture records the screen. Set FN8_ALLOW_LIVE_CAPTURE=1 to allow it, or use --synthetic".into(),
            ));
        }
        let device = if args.gpu_priority == 0 {
            GpuDevice::new_high_performance().map_err(run_error)?
        } else {
            GpuDevice::new_high_performance_with_priority(args.gpu_priority).map_err(run_error)?
        };
        let family = EncoderFamily::for_vendor(device.vendor_id()).ok_or_else(|| {
            Failure::Run(format!(
                "no video encoder on this GPU ({})",
                device.adapter_name()
            ))
        })?;
        println!("adapter: {} ({})", device.adapter_name(), family.label());
        let sink = Arc::new(VecSink::default());
        let (info, mut stats) = if args.synthetic {
            run_synthetic(&device, family, &args, &sink)?
        } else {
            run_live(&device, family, &args, &sink)?
        };
        let packets = std::mem::take(&mut *sink.0.lock().unwrap_or_else(|p| p.into_inner()));
        if packets.is_empty() {
            return Err(Failure::Run("the encoder made no packets".into()));
        }
        stats.packets = packets.len();
        stats.keyframes = packets.iter().filter(|p| p.keyframe).count();
        stats.bytes = packets.iter().map(|p| p.data.len()).sum();
        let seconds = packets.len() as f64 / f64::from(info.fps.num);
        stats.video_kbps = stats.bytes as f64 * 8.0 / seconds / 1000.0;
        println!(
            "packets: {}, keyframes: {}, bytes: {}, video bitrate: {:.0} kbps (target {} kbps)",
            stats.packets,
            stats.keyframes,
            stats.bytes,
            stats.video_kbps,
            info.bitrate / 1000
        );
        if let Some(dir) = args.out.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(run_error)?;
        }
        write_mp4(&args.out, &info, &packets).map_err(Failure::Run)?;
        stats.output_bytes = std::fs::metadata(&args.out).map_err(run_error)?.len();
        println!(
            "wrote {} ({} bytes)",
            args.out.display(),
            stats.output_bytes
        );
        if let Some(path) = &args.stats_json {
            if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                std::fs::create_dir_all(dir).map_err(run_error)?;
            }
            std::fs::write(path, stats.to_json(&args.out)).map_err(run_error)?;
            println!("stats: {}", path.display());
        }
        Ok(())
    }

    fn settings_for(family: EncoderFamily, args: &Args, source: (u32, u32)) -> EncoderSettings {
        let encoding = match args.codec {
            Some(VideoCodec::Av1) => EncodeProfile::Fluid.encoding(true),
            Some(VideoCodec::H264) | None => EncodeProfile::Classic.encoding(true),
        };
        let output = pick_output(
            source.0,
            source.1,
            args.bitrate,
            OutputRule::auto(MAX_FPS),
            encoding,
        );
        let settings = EncoderSettings {
            codec: encoding.codec,
            speed: args.speed,
            nvenc_preset: args.preset,
            ..EncoderSettings::new(family, output, RateControl::Bitrate(args.bitrate))
        };
        println!(
            "source {}x{}, output {}x{} at {} fps, {} bps, {} {:?}{}",
            source.0,
            source.1,
            output.width,
            output.height,
            output.fps,
            args.bitrate,
            settings.encoder_name(),
            args.speed,
            args.preset
                .map_or(String::new(), |p| format!(" (preset {})", p.as_str()))
        );
        settings
    }

    /// The synthetic pattern (or noise) through converter and encoder, paced in real time.
    fn run_synthetic(
        device: &GpuDevice,
        family: EncoderFamily,
        args: &Args,
        sink: &Arc<VecSink>,
    ) -> Result<(VideoStreamInfo, Stats), Failure> {
        let settings = settings_for(family, args, SYNTHETIC_SIZE);
        let out = settings.output;
        let mode = if args.noise {
            SyntheticMode::Noise
        } else {
            SyntheticMode::Pattern
        };
        let mut source = SyntheticSource::new(device, SYNTHETIC_SIZE.0, SYNTHETIC_SIZE.1, mode)
            .map_err(run_error)?;
        let mut converter = Nv12Converter::new(device, out.width, out.height).map_err(run_error)?;
        let mut encoder = VideoEncoder::open(device, &settings).map_err(run_error)?;
        let nvenc_open_ms = encoder.open_time().as_secs_f64() * 1000.0;
        println!("encoder open: {nvenc_open_ms:.0} ms");

        let frames = u64::from(args.seconds) * u64::from(out.fps);
        let interval = Duration::from_secs(1) / out.fps;
        let mut encode_ms = Vec::with_capacity(frames as usize);
        let start = Instant::now();
        for i in 0..frames {
            let due = start + interval * i as u32;
            if let Some(wait) = due.checked_duration_since(Instant::now()) {
                std::thread::sleep(wait);
            }
            let input = source.next_frame().clone();
            let mut frame = encoder.get_frame().map_err(run_error)?;
            converter
                .blit(
                    &input,
                    SYNTHETIC_SIZE.0,
                    SYNTHETIC_SIZE.1,
                    frame.texture(),
                    frame.index(),
                )
                .map_err(run_error)?;
            let time =
                Ticks((i128::from(i) * i128::from(Ticks::PER_SECOND) / i128::from(out.fps)) as i64);
            let started = Instant::now();
            encoder
                .encode(&mut frame, i as i64, time, sink.as_ref())
                .map_err(run_error)?;
            encode_ms.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        encoder.flush(sink.as_ref()).map_err(run_error)?;
        encode_ms.sort_by(f64::total_cmp);
        let stats = Stats {
            mode: "synthetic",
            nvenc_open_ms,
            frames_encoded: frames,
            frames_held: encoder.frames_held(),
            encode_ms_mean: encode_ms.iter().sum::<f64>() / encode_ms.len() as f64,
            encode_ms_p95: Some(encode_ms[encode_ms.len() * 95 / 100]),
            encode_ms_max: encode_ms[encode_ms.len() - 1],
            ..Stats::default()
        };
        println!(
            "encode call per frame: mean {:.3} ms, p95 {:.3} ms, max {:.3} ms ({frames} frames, {} held for bitrate)",
            stats.encode_ms_mean,
            encode_ms[encode_ms.len() * 95 / 100],
            stats.encode_ms_max,
            stats.frames_held
        );
        Ok((encoder.stream_info(), stats))
    }

    /// The primary monitor through the full video pipeline.
    fn run_live(
        device: &GpuDevice,
        family: EncoderFamily,
        args: &Args,
        sink: &Arc<VecSink>,
    ) -> Result<(VideoStreamInfo, Stats), Failure> {
        let recreations = Arc::new(AtomicU64::new(0));
        tracing::subscriber::set_global_default(RecreateCounter(Arc::clone(&recreations)))
            .map_err(run_error)?;
        let target = CaptureTarget::primary_monitor();
        let settings = settings_for(family, args, target.source_size().map_err(run_error)?);
        let pipeline_sink: Arc<dyn PacketSink> = sink.clone();
        let pipeline = VideoPipeline::start_with_update_ratio(
            device,
            target,
            true,
            args.min_update_ratio,
            &settings,
            pipeline_sink,
        )
        .map_err(run_error)?;
        let nvenc_open_ms = pipeline.encoder_open_time().as_secs_f64() * 1000.0;
        println!("encoder open: {nvenc_open_ms:.0} ms");
        let info = pipeline.stream_info().clone();
        let end = Instant::now() + Duration::from_secs(u64::from(args.seconds));
        while Instant::now() < end && pipeline.is_running() {
            std::thread::sleep(Duration::from_millis(100));
        }
        let p = pipeline.stop().map_err(run_error)?;
        let stats = Stats {
            mode: "live",
            nvenc_open_ms,
            frames_captured: Some(p.frames_captured),
            frames_encoded: p.frames_encoded,
            frames_repeated: Some(p.frames_repeated),
            frames_dropped: Some(p.frames_dropped),
            frames_held: p.frames_held,
            ticks_missed: Some(p.ticks_missed),
            encode_ms_mean: p.encode_time_mean.as_secs_f64() * 1000.0,
            encode_ms_p95: None,
            encode_ms_max: p.encode_time_max.as_secs_f64() * 1000.0,
            frame_pool_recreations: Some(recreations.load(Ordering::Relaxed)),
            ..Stats::default()
        };
        println!(
            "captured {}, encoded {}, repeated {}, dropped {}, held for bitrate {}, ticks missed {}, encode call mean {:.3} ms, max {:.3} ms, frame pool recreations {}",
            p.frames_captured,
            p.frames_encoded,
            p.frames_repeated,
            p.frames_dropped,
            p.frames_held,
            p.ticks_missed,
            stats.encode_ms_mean,
            stats.encode_ms_max,
            recreations.load(Ordering::Relaxed)
        );
        Ok((info, stats))
    }

    fn check(call: &str, code: i32) -> Result<(), String> {
        if code < 0 {
            Err(format!("{call} failed ({code})"))
        } else {
            Ok(())
        }
    }

    /// Writes the packets into an MP4 file with the index at the start (faststart).
    fn write_mp4(path: &Path, info: &VideoStreamInfo, packets: &[Packet]) -> Result<(), String> {
        let c_path = CString::new(path.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        let codec_time_base = ffi::AVRational {
            num: info.time_base.num,
            den: info.time_base.den,
        };
        let first_pts = packets[0].pts;
        // SAFETY: every FFmpeg object below is created, used and freed in this block, and every
        // pointer is checked before use.
        unsafe {
            let mut oc: *mut ffi::AVFormatContext = ptr::null_mut();
            let mp4 = CString::new("mp4").expect("no NUL");
            check(
                "avformat_alloc_output_context2",
                ffi::avformat_alloc_output_context2(
                    &mut oc,
                    ptr::null(),
                    mp4.as_ptr(),
                    c_path.as_ptr(),
                ),
            )?;
            let result = (|| {
                let st = ffi::avformat_new_stream(oc, ptr::null());
                if st.is_null() {
                    return Err("avformat_new_stream failed".to_string());
                }
                let par = (*st).codecpar;
                (*par).codec_type = ffi::AVMEDIA_TYPE_VIDEO;
                (*par).codec_id = match info.codec {
                    VideoCodec::H264 => ffi::AV_CODEC_ID_H264,
                    VideoCodec::Av1 => ffi::AV_CODEC_ID_AV1,
                };
                (*par).width = info.width as i32;
                (*par).height = info.height as i32;
                (*par).format = ffi::AV_PIX_FMT_NV12;
                (*par).bit_rate = i64::from(info.bitrate);
                (*par).color_range = ffi::AVCOL_RANGE_MPEG;
                (*par).color_primaries = ffi::AVCOL_PRI_BT709;
                (*par).color_trc = ffi::AVCOL_TRC_BT709;
                (*par).color_space = ffi::AVCOL_SPC_BT709;
                let extra = ffi::av_mallocz(
                    info.extradata.len() + ffi::AV_INPUT_BUFFER_PADDING_SIZE as usize,
                ) as *mut u8;
                if extra.is_null() {
                    return Err("av_mallocz failed".to_string());
                }
                ptr::copy_nonoverlapping(info.extradata.as_ptr(), extra, info.extradata.len());
                (*par).extradata = extra;
                (*par).extradata_size = info.extradata.len() as i32;
                (*st).time_base = codec_time_base;
                (*st).avg_frame_rate = ffi::AVRational {
                    num: info.fps.num,
                    den: info.fps.den,
                };
                (*st).r_frame_rate = (*st).avg_frame_rate;

                check(
                    "avio_open",
                    ffi::avio_open(&mut (*oc).pb, c_path.as_ptr(), ffi::AVIO_FLAG_WRITE as i32),
                )?;
                let mut options: *mut ffi::AVDictionary = ptr::null_mut();
                let (key, value) = (
                    CString::new("movflags").expect("no NUL"),
                    CString::new("+faststart").expect("no NUL"),
                );
                ffi::av_dict_set(&mut options, key.as_ptr(), value.as_ptr(), 0);
                let ret = ffi::avformat_write_header(oc, &mut options);
                ffi::av_dict_free(&mut options);
                check("avformat_write_header", ret)?;

                let mut pkt = ffi::av_packet_alloc();
                let written: Result<(), String> = (|| {
                    for p in packets {
                        check(
                            "av_new_packet",
                            ffi::av_new_packet(pkt, p.data.len() as i32),
                        )?;
                        ptr::copy_nonoverlapping(p.data.as_ptr(), (*pkt).data, p.data.len());
                        (*pkt).pts = p.pts - first_pts;
                        (*pkt).dts = p.dts - first_pts;
                        (*pkt).duration = p.duration;
                        (*pkt).flags = if p.keyframe {
                            ffi::AV_PKT_FLAG_KEY as i32
                        } else {
                            0
                        };
                        (*pkt).stream_index = 0;
                        ffi::av_packet_rescale_ts(pkt, codec_time_base, (*st).time_base);
                        check(
                            "av_interleaved_write_frame",
                            ffi::av_interleaved_write_frame(oc, pkt),
                        )?;
                    }
                    Ok(())
                })();
                ffi::av_packet_free(&mut pkt);
                written?;
                check("av_write_trailer", ffi::av_write_trailer(oc))
            })();
            if !(*oc).pb.is_null() {
                ffi::avio_closep(&mut (*oc).pb);
            }
            ffi::avformat_free_context(oc);
            result
        }
    }
}

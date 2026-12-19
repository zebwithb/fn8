//! WP-A4 and WP-A6: the separate tracks of a clip, end to end through the recorder.
//!
//! The recorder records the test pattern and test tones (game 440 Hz, Discord 1000 Hz, music
//! 1600 Hz, microphone 2500 Hz, each about -12 dBFS): nothing from the screen or the audio
//! devices, no microphone. The `gpu_` tests use NVENC for less than 60 s each; run them with
//! `cargo test -p fn8 --test tracks -- --ignored --test-threads=1`. The tests without a GPU
//! take their video from the Media Foundation software H.264 encoder. The `measure_` tests
//! need no GPU; run them in a release build for the CPU numbers of the product.
#![cfg(windows)]

use std::ffi::CString;
use std::path::Path;
use std::ptr;
use std::sync::Arc;
use std::time::Duration;

use fn8::recorder::{AudioInput, Health, Recorder, RecorderConfig, VideoInput};
use fn8::save::{SaveTarget, SavedClip, save_clip};
use fn8::source_tracks::{RingTracks, TRACK_RING_MARGIN};
use fn8::synthetic_audio::{DISCORD_HZ, GAME_HZ, MIC_HZ, MUSIC_HZ, SyntheticSources, ToneMixer};
use fn8::win::cpu_time;
use fn8_audio::{MultiStreamMixer, TrackSink};
use fn8_capture::{SyntheticMode, qpc_now};
use fn8_library::Library;
use fn8_media::{
    AacEncoder, AacSink, TrackGains, TrackRing, decode_track, read_tracks, write_tracks,
};
use fn8_ring::PacketRing;
use fn8_types::Ticks;
use fn8_types::config::{Config, EncodeProfile};
use fn8_types::media::{
    AudioSink, Packet, PacketSink, Rational, StreamInfo, StreamKind, VideoCodec, VideoStreamInfo,
};
use fn8_types::tracks::{TrackId, TrackInfo, tracks_path};
use rsmpeg::ffi;

const LIMIT: u64 = 20_000_000;
/// One AAC frame at 48 kHz.
const AUDIO_FRAME: Duration = Duration::from_micros(21_333);

fn start(sources: SyntheticSources, seconds: u32) -> Recorder {
    let mut config = Config::default();
    config.clip.limit_bytes = LIMIT;
    Recorder::start(RecorderConfig {
        video: VideoInput::synthetic(SyntheticMode::Pattern),
        audio: AudioInput::SyntheticSources(sources),
        seconds,
        encode: config.clip_encode(),
        profile: EncodeProfile::Classic,
        fault_no_av1: false,
        fault_hooks: false,
        fault_vendor: None,
    })
    .unwrap()
}

fn target(dir: &Path, seconds: u32) -> SaveTarget {
    SaveTarget {
        out_dir: dir.to_path_buf(),
        game_name: "Tones".into(),
        seconds,
        limit_bytes: Some(LIMIT),
        normalize: true,
        balance: false,
        long: false,
    }
}

/// The audio of an MP4: the number of audio streams, the start of the first one after time
/// zero, its channels and its samples (interleaved).
struct Mp4Audio {
    streams: usize,
    start: Duration,
    channels: usize,
    samples: Vec<f32>,
}

fn decode_mp4_audio(path: &Path) -> Mp4Audio {
    let url = CString::new(path.to_str().unwrap()).unwrap();
    let mut fmt: *mut ffi::AVFormatContext = ptr::null_mut();
    // SAFETY: test-only FFmpeg demux and decode with owned contexts, freed at the end.
    unsafe {
        assert!(
            ffi::avformat_open_input(&raw mut fmt, url.as_ptr(), ptr::null(), ptr::null_mut()) >= 0
        );
        assert!(ffi::avformat_find_stream_info(fmt, ptr::null_mut()) >= 0);
        let streams = std::slice::from_raw_parts((*fmt).streams, (*fmt).nb_streams as usize);
        let audio: Vec<usize> = streams
            .iter()
            .enumerate()
            .filter(|(_, s)| (*(***s).codecpar).codec_type == ffi::AVMEDIA_TYPE_AUDIO)
            .map(|(i, _)| i)
            .collect();
        let index = audio[0];
        let st = streams[index];
        let par = (*st).codecpar;
        let tb = (*st).time_base;
        let codec = ffi::avcodec_find_decoder((*par).codec_id);
        let mut ctx = ffi::avcodec_alloc_context3(codec);
        assert!(ffi::avcodec_parameters_to_context(ctx, par) >= 0);
        assert!(ffi::avcodec_open2(ctx, codec, ptr::null_mut()) >= 0);
        let channels = (*par).ch_layout.nb_channels as usize;
        let mut pkt = ffi::av_packet_alloc();
        let mut frame = ffi::av_frame_alloc();
        let mut samples = Vec::new();
        let mut first_pts = None;
        let drain = |ctx: *mut ffi::AVCodecContext, samples: &mut Vec<f32>| {
            while ffi::avcodec_receive_frame(ctx, frame) == 0 {
                let n = (*frame).nb_samples as usize;
                let planes = std::slice::from_raw_parts((*frame).extended_data, channels);
                for i in 0..n {
                    for plane in planes {
                        samples.push(*plane.cast::<f32>().add(i));
                    }
                }
                ffi::av_frame_unref(frame);
            }
        };
        while ffi::av_read_frame(fmt, pkt) >= 0 {
            if (*pkt).stream_index as usize == index {
                first_pts.get_or_insert((*pkt).pts);
                assert!(ffi::avcodec_send_packet(ctx, pkt) >= 0);
                drain(ctx, &mut samples);
            }
            ffi::av_packet_unref(pkt);
        }
        ffi::avcodec_send_packet(ctx, ptr::null());
        drain(ctx, &mut samples);
        let start = first_pts.unwrap() as f64 * f64::from(tb.num) / f64::from(tb.den);
        ffi::av_frame_free(&raw mut frame);
        ffi::av_packet_free(&raw mut pkt);
        ffi::avcodec_free_context(&raw mut ctx);
        ffi::avformat_close_input(&raw mut fmt);
        Mp4Audio {
            streams: audio.len(),
            start: Duration::from_secs_f64(start.max(0.0)),
            channels,
            samples,
        }
    }
}

/// The power of `hz` in `mono` (Goertzel).
fn power(mono: &[f32], hz: f64) -> f64 {
    let k = 2.0 * (std::f64::consts::TAU * hz / 48_000.0).cos();
    let (mut s1, mut s2) = (0.0f64, 0.0f64);
    for &x in mono {
        let s0 = f64::from(x) + k * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    s1 * s1 + s2 * s2 - k * s1 * s2
}

/// Channel 0 of interleaved `samples`.
fn left(samples: &[f32], channels: usize) -> Vec<f32> {
    samples.iter().step_by(channels).copied().collect()
}

fn rms_db(x: &[f32]) -> f64 {
    let sum: f64 = x.iter().map(|&v| f64::from(v) * f64::from(v)).sum();
    10.0 * (sum / x.len() as f64).log10()
}

/// Saves a clip with its tracks file. Returns the clip and the tracks file facts.
fn save_with_tracks(rec: &Recorder, library: &Library, target: &SaveTarget) -> SavedClip {
    let clip = save_clip(rec.ring(), rec.tracks(), library, target, qpc_now()).unwrap();
    clip.write_tracks(library).unwrap();
    clip
}

/// Each source and the frequency of its test tone.
const TONES: [(TrackId, f64); 4] = [
    (TrackId::Game, GAME_HZ),
    (TrackId::Discord, DISCORD_HZ),
    (TrackId::Music, MUSIC_HZ),
    (TrackId::Mic, MIC_HZ),
];

/// The checks of WP-A4 acceptance 1 and 3 and WP-A6 acceptance 1 and 2 on a clip saved with
/// (`with`) and without (`without`) separate tracks at the same key press:
///
/// - the MP4 has one audio track, at the size of the MP4 without tracks within 1 %;
/// - the tracks file has the tracks of `expected` in this order, each with its own tone as
///   the strongest, each starting within 21 ms of the MP4 video and within one AAC frame of
///   the mix;
/// - the tones of the sources that are off are in no track and not in the mix;
/// - the gain in the file is the mix gain, and the summed tracks with that gain give the mix
///   level within 1 dB, with no time shift.
fn check_tracks(with: &SavedClip, without: &SavedClip, library: &Library, expected: &[TrackId]) {
    let mix = decode_mp4_audio(&with.path);
    assert_eq!(mix.streams, 1);
    let size_diff = (with.bytes as f64 - without.bytes as f64).abs() / without.bytes as f64;
    println!(
        "MP4 {} bytes with tracks, {} bytes without ({:.3} %)",
        with.bytes,
        without.bytes,
        size_diff * 100.0
    );
    assert!(size_diff <= 0.01);

    let out = tracks_path(&with.path);
    let file = read_tracks(&out).unwrap();
    let infos: Vec<TrackInfo> = expected
        .iter()
        .map(|&id| TrackInfo::new(id, id.channels()))
        .collect();
    assert_eq!(file.tracks, infos);
    assert_eq!(
        library.get(&with.path).unwrap().unwrap().tracks,
        file.tracks
    );
    println!(
        "tracks file {} bytes, {:.2} s",
        std::fs::metadata(&out).unwrap().len(),
        file.duration.as_secs_f64()
    );

    let hz_of = |id: TrackId| TONES.iter().find(|(t, _)| *t == id).unwrap().1;
    let all_hz = TONES.map(|(_, hz)| hz);
    let off: Vec<f64> = TONES
        .iter()
        .filter(|(id, _)| !expected.contains(id))
        .map(|&(_, hz)| hz)
        .collect();
    let mut sum = vec![0f32; mix.samples.len() / mix.channels];
    let mix_start = mix.start.as_secs_f64();
    for &id in expected {
        let hz = hz_of(id);
        let track = decode_track(&out, id).unwrap();
        let mono = left(&track.samples, usize::from(track.info.channels));
        let window = &mono[48_000..96_000];
        let powers = all_hz.map(|f| power(window, f));
        let best = powers.iter().cloned().fold(f64::MIN, f64::max);
        println!("{id:?}: start {:?}, tone powers {powers:?}", track.start);
        assert_eq!(power(window, hz), best, "{id:?} is not the {hz} Hz tone");
        for &other in &off {
            assert!(
                power(window, other) < best * 1e-3,
                "{id:?} holds the {other} Hz tone"
            );
        }
        let offset = (track.start.as_secs_f64() - mix_start).abs();
        assert!(
            offset <= AUDIO_FRAME.as_secs_f64(),
            "{id:?} starts {offset} s from the mix"
        );
        assert!(track.start <= Ticks(213_334), "{:?}", track.start);
        let shift = ((track.start.as_secs_f64() - mix_start) * 48_000.0).round() as isize;
        for (i, &v) in mono.iter().enumerate() {
            let at = i as isize + shift;
            if at >= 0 && (at as usize) < sum.len() {
                sum[at as usize] += v;
            }
        }
    }

    let mix_left = left(&mix.samples, mix.channels);
    let mix_window = &mix_left[48_000..96_000];
    let weakest = expected
        .iter()
        .map(|&id| power(mix_window, hz_of(id)))
        .fold(f64::MAX, f64::min);
    for &other in &off {
        let p = power(mix_window, other);
        println!("mix: {other} Hz (off) power {p:.3e}, weakest source {weakest:.3e}");
        assert!(
            p < weakest * 1e-3,
            "the mix holds the {other} Hz tone of a source that is off"
        );
    }

    let report = with.loudness.expect("normalization ran");
    assert!(report.applied, "{report:?}");
    assert!(
        (file.gains.mix_db() - report.gain_db).abs() < 0.01,
        "{file:?} {report:?}"
    );
    assert!(
        TrackId::ALL
            .iter()
            .all(|&id| file.gains.track_db(id).is_none())
    );
    let gain = 10f32.powf(file.gains.mix_db() as f32 / 20.0);
    let mixed: Vec<f32> = sum.iter().map(|v| v * gain).collect();
    let (from, len) = (96_000usize, 9_600usize);
    let lag = (-1_100isize..=1_100)
        .min_by(|&a, &b| {
            let err = |lag: isize| -> f64 {
                (from..from + len)
                    .map(|i| {
                        let d = mix_left[i] - mixed[(i as isize + lag) as usize];
                        f64::from(d * d)
                    })
                    .sum()
            };
            err(a).total_cmp(&err(b))
        })
        .unwrap();
    let level = rms_db(&mixed[from..from + len]) - rms_db(&mix_left[from..from + len]);
    println!(
        "gain {:+.2} dB (mix {:+.2} dB), summed tracks vs mix: {level:+.3} dB, lag {lag} samples",
        file.gains.mix_db(),
        report.gain_db
    );
    assert!(level.abs() <= 1.0);
    assert!(
        lag.unsigned_abs() <= 1_008,
        "the tracks are {lag} samples off the mix"
    );
}

/// WP-A4 acceptance 1 and 3, WP-A6 acceptance 1, through the recorder.
#[test]
#[ignore = "GPU: NVENC for about 13 s"]
fn gpu_four_tones_give_four_aligned_tracks_with_the_mix_gain() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
    let sources = SyntheticSources {
        discord: true,
        music: true,
        microphone: true,
    };
    let mut rec = start(sources, 10);
    std::thread::sleep(Duration::from_secs(11));
    assert_eq!(rec.check_video(false), Health::Running);
    let target = target(dir.path(), 10);
    let press = qpc_now();
    let with = save_clip(rec.ring(), rec.tracks(), &library, &target, press).unwrap();
    // The same press without separate tracks: the MP4 of today.
    let empty = TrackRing::new(Ticks::from_secs(15));
    let without = save_clip(rec.ring(), &empty, &library, &target, press).unwrap();
    rec.stop().unwrap();
    with.write_tracks(&library).unwrap().unwrap();
    assert!(without.tracks.is_none());
    check_tracks(&with, &without, &library, &TrackId::ALL);
}

/// WP-A4 acceptance 2 and WP-A6 acceptance 2: a source that is off has no track.
#[test]
#[ignore = "GPU: NVENC for about 3 x 7 s"]
fn gpu_sources_that_are_off_have_no_track() {
    for (sources, expected) in [
        (
            SyntheticSources {
                discord: true,
                music: false,
                microphone: true,
            },
            vec![TrackId::Game, TrackId::Discord, TrackId::Mic],
        ),
        (
            SyntheticSources {
                discord: true,
                music: true,
                microphone: false,
            },
            vec![TrackId::Game, TrackId::Discord, TrackId::Music],
        ),
        (SyntheticSources::default(), vec![TrackId::Game]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
        let rec = start(sources, 5);
        std::thread::sleep(Duration::from_secs(6));
        let clip = save_with_tracks(&rec, &library, &target(dir.path(), 5));
        rec.stop().unwrap();
        let file = read_tracks(&tracks_path(&clip.path)).unwrap();
        let ids: Vec<TrackId> = file.tracks.iter().map(|t| t.id).collect();
        println!("{sources:?}: {ids:?}");
        assert_eq!(ids, expected);
    }
}

/// H.264 test video from the Media Foundation software encoder (no GPU): `seconds` at
/// 30 fps from `t0`, a keyframe each second.
fn mf_video(seconds: u32, t0: Ticks) -> (VideoStreamInfo, Vec<Packet>) {
    const FPS: i32 = 30;
    let (width, height) = (320usize, 240usize);
    let mut raw = Vec::new();
    // SAFETY: test-only FFmpeg encoder with owned contexts, freed at the end; the frame
    // planes are written within their line size and height.
    let extradata = unsafe {
        let codec = ffi::avcodec_find_encoder_by_name(c"h264_mf".as_ptr());
        assert!(!codec.is_null());
        let mut ctx = ffi::avcodec_alloc_context3(codec);
        let mut frame = ffi::av_frame_alloc();
        let mut pkt = ffi::av_packet_alloc();
        (*ctx).width = width as i32;
        (*ctx).height = height as i32;
        (*ctx).pix_fmt = ffi::AV_PIX_FMT_NV12;
        (*ctx).time_base = ffi::AVRational { num: 1, den: FPS };
        (*ctx).framerate = ffi::AVRational { num: FPS, den: 1 };
        (*ctx).bit_rate = 800_000;
        (*ctx).gop_size = FPS;
        (*ctx).max_b_frames = 0;
        (*ctx).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
        assert!(ffi::avcodec_open2(ctx, codec, ptr::null_mut()) >= 0);
        (*frame).format = ffi::AV_PIX_FMT_NV12;
        (*frame).width = width as i32;
        (*frame).height = height as i32;
        assert!(ffi::av_frame_get_buffer(frame, 32) >= 0);
        let receive = |ctx: *mut ffi::AVCodecContext, raw: &mut Vec<(Vec<u8>, bool)>| loop {
            let r = ffi::avcodec_receive_packet(ctx, pkt);
            if r == ffi::AVERROR(ffi::EAGAIN) || r == ffi::AVERROR_EOF {
                break;
            }
            assert!(r >= 0);
            let data = std::slice::from_raw_parts((*pkt).data, (*pkt).size as usize).to_vec();
            raw.push((data, ((*pkt).flags & ffi::AV_PKT_FLAG_KEY as i32) != 0));
            ffi::av_packet_unref(pkt);
        };
        for idx in 0..seconds as i64 * i64::from(FPS) {
            assert!(ffi::av_frame_make_writable(frame) >= 0);
            let y = std::slice::from_raw_parts_mut(
                (*frame).data[0],
                (*frame).linesize[0] as usize * height,
            );
            y.fill(32 + ((idx * 13) & 0x7F) as u8);
            let uv = std::slice::from_raw_parts_mut(
                (*frame).data[1],
                (*frame).linesize[1] as usize * height / 2,
            );
            uv.fill(128);
            (*frame).pts = idx;
            let key = idx % i64::from(FPS) == 0;
            (*frame).pict_type = if key {
                ffi::AV_PICTURE_TYPE_I
            } else {
                ffi::AV_PICTURE_TYPE_NONE
            };
            (*frame).flags = if key {
                ffi::AV_FRAME_FLAG_KEY as i32
            } else {
                0
            };
            assert!(ffi::avcodec_send_frame(ctx, frame) >= 0);
            receive(ctx, &mut raw);
        }
        assert!(ffi::avcodec_send_frame(ctx, ptr::null()) >= 0);
        receive(ctx, &mut raw);
        let extradata =
            std::slice::from_raw_parts((*ctx).extradata, (*ctx).extradata_size as usize).to_vec();
        ffi::av_packet_free(&raw mut pkt);
        ffi::av_frame_free(&raw mut frame);
        ffi::avcodec_free_context(&raw mut ctx);
        extradata
    };
    let info = VideoStreamInfo {
        codec: VideoCodec::H264,
        width: width as u32,
        height: height as u32,
        fps: Rational::new(FPS, 1),
        time_base: Rational::new(1, FPS),
        extradata: extradata.into(),
        bitrate: 800_000,
    };
    let packets = raw
        .into_iter()
        .enumerate()
        .map(|(i, (data, keyframe))| Packet {
            stream: StreamKind::Video,
            data: data.into(),
            pts: i as i64,
            dts: i as i64,
            duration: 1,
            keyframe,
            time: t0 + Ticks(i as i64 * Ticks::PER_SECOND / i64::from(FPS)),
        })
        .collect();
    (info, packets)
}

/// The recorder path without the GPU: `seconds` of software test video, and the test tones of
/// `sources` through the mixer of the live capture: the mix as AAC into the packet ring, each
/// source into the track ring. Returns the rings and the key press at the last video frame.
fn tone_clip(sources: SyntheticSources, seconds: u32) -> (Arc<PacketRing>, Arc<TrackRing>, Ticks) {
    let t0 = qpc_now() - Ticks::from_secs(i64::from(seconds) + 1);
    let (video_info, video) = mf_video(seconds, t0);
    let ring = Arc::new(PacketRing::new(Ticks::from_secs(i64::from(seconds) + 1)));
    let encoder = AacEncoder::new(48_000, 2, 128_000).unwrap();
    ring.set_stream_info(StreamInfo {
        video: video_info,
        audio: Some(encoder.info()),
    });
    let press = video.last().unwrap().time;
    for packet in video {
        ring.push(packet);
    }
    let aac = Arc::new(AacSink::new(
        encoder,
        Arc::clone(&ring) as Arc<dyn PacketSink>,
    ));
    let tracks = Arc::new(TrackRing::new(
        Ticks::from_secs(i64::from(seconds)) + TRACK_RING_MARGIN,
    ));
    let mut tones = ToneMixer::new(
        sources,
        t0,
        Arc::clone(&aac) as Arc<dyn AudioSink>,
        Some(Arc::new(RingTracks::new(Arc::clone(&tracks)))),
    );
    for _ in 0..seconds * 100 {
        tones.step();
    }
    aac.flush().unwrap();
    (ring, tracks, press)
}

/// WP-A6 acceptance 1 and 2 without the GPU: four tones give one mix track and four aligned
/// tracks; with music off, three tracks and no music tone in a track or the mix.
#[test]
fn software_video_four_tones_and_music_off() {
    for sources in [
        SyntheticSources {
            discord: true,
            music: true,
            microphone: true,
        },
        SyntheticSources {
            discord: true,
            music: false,
            microphone: true,
        },
    ] {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
        let (ring, tracks, press) = tone_clip(sources, 6);
        let target = target(dir.path(), 5);
        let with = save_clip(&ring, &tracks, &library, &target, press).unwrap();
        let empty = TrackRing::new(Ticks::from_secs(15));
        let without = save_clip(&ring, &empty, &library, &target, press).unwrap();
        with.write_tracks(&library).unwrap().unwrap();
        println!("{sources:?}");
        check_tracks(&with, &without, &library, &sources.tracks());
    }
}

/// Acceptance 5: the time from the key press to the save line grows by 20 ms or less. The
/// only work that the tracks add before the save line is the copy of the block references of
/// the track ring, so the test times that copy too. The saves alternate their order; the PC
/// is shared, so the check uses the median of 5 saves each way.
#[test]
#[ignore = "GPU: NVENC for about 20 s"]
fn gpu_tracks_do_not_delay_the_save_line() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
    let rec = start(
        SyntheticSources {
            discord: true,
            music: true,
            microphone: true,
        },
        10,
    );
    std::thread::sleep(Duration::from_secs(11));
    let target = target(dir.path(), 10);
    let empty = TrackRing::new(Ticks::from_secs(15));
    let mut with = Vec::new();
    let mut without = Vec::new();
    let save_with = |with: &mut Vec<Duration>| {
        let clip = save_with_tracks(&rec, &library, &target);
        assert!(tracks_path(&clip.path).is_file());
        with.push(clip.save_time);
    };
    let save_without = |without: &mut Vec<Duration>| {
        let clip = save_clip(rec.ring(), &empty, &library, &target, qpc_now()).unwrap();
        without.push(clip.save_time);
    };
    for i in 0..5 {
        if i % 2 == 0 {
            save_with(&mut with);
            save_without(&mut without);
        } else {
            save_without(&mut without);
            save_with(&mut with);
        }
    }
    let now = qpc_now();
    let started = std::time::Instant::now();
    let copied = rec.tracks().clip(now - Ticks::from_secs(10), now);
    let copy = started.elapsed();
    assert_eq!(copied.tracks.len(), 4);
    rec.stop().unwrap();
    let mean = |v: &[Duration]| v.iter().sum::<Duration>().as_secs_f64() * 1e3 / v.len() as f64;
    let median = |v: &mut Vec<Duration>| {
        v.sort();
        v[v.len() / 2].as_secs_f64() * 1e3
    };
    let ms = |v: &[Duration]| v.iter().map(|d| d.as_millis()).collect::<Vec<_>>();
    println!(
        "save line in ms: with tracks {:?} (mean {:.1}), without {:?} (mean {:.1})",
        ms(&with),
        mean(&with),
        ms(&without),
        mean(&without)
    );
    let mean_growth = mean(&with) - mean(&without);
    let median_growth = median(&mut with) - median(&mut without);
    println!(
        "growth: median {median_growth:+.1} ms, mean {mean_growth:+.1} ms; copy of the track \
         ring for a 10 s clip: {:.3} ms",
        copy.as_secs_f64() * 1e3
    );
    assert!(median_growth <= 20.0);
    assert!(copy <= Duration::from_millis(20));
}

struct NullSink;

impl PacketSink for NullSink {
    fn push(&self, _packet: Packet) {}
}

/// One source of the measurements: its track, channels and 10 s of interleaved samples.
type Source = (TrackId, u16, Vec<f32>);

/// 10 s of game-like sound for each source: the game is stereo music-like sound (3 tones
/// and white noise), the music track another chord with noise, Discord and the microphone
/// are voice-like (noise in 125 ms syllables), all near -20 dBFS. A pure sine is the slowest
/// case of the AAC encoder (its scale factor search), so it does not stand for game sound.
fn broadband_sources() -> [Source; 4] {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    };
    let frames = 10 * 48_000;
    let mut game = Vec::with_capacity(frames * 2);
    let mut discord = Vec::with_capacity(frames * 2);
    let mut music = Vec::with_capacity(frames * 2);
    let mut mic = Vec::with_capacity(frames);
    let chord = |hz: [f32; 3], t: f32| -> f32 {
        hz.iter()
            .map(|hz| (std::f32::consts::TAU * hz * t).sin())
            .sum()
    };
    for n in 0..frames {
        let t = n as f32 / 48_000.0;
        let game_chord = chord([220.0, 330.0, 554.0], t);
        game.push(0.03 * game_chord + 0.05 * noise());
        game.push(0.03 * game_chord + 0.05 * noise());
        let song = chord([262.0, 392.0, 659.0], t);
        music.push(0.03 * song + 0.04 * noise());
        music.push(0.03 * song + 0.04 * noise());
        let syllable = |offset: usize| {
            if ((n + offset) / 6_000).is_multiple_of(2) {
                0.12
            } else {
                0.01
            }
        };
        let voice = syllable(0) * noise();
        discord.extend([voice, voice]);
        mic.push(syllable(3_000) * noise());
    }
    [
        (TrackId::Game, 2, game),
        (TrackId::Discord, 2, discord),
        (TrackId::Music, 2, music),
        (TrackId::Mic, 1, mic),
    ]
}

/// Mixes and encodes 60 s of `sources` as fast as it can, as the live capture does: the
/// mixer with one group for each source, the mix encoder, and each source on its own into
/// the track ring when `tracks` is set. Returns the CPU time of the work.
fn audio_cpu_for_60_s(sources: &[&Source], tracks: Option<&RingTracks>) -> Duration {
    let mix = AacSink::new(
        AacEncoder::new(48_000, 2, 128_000).unwrap(),
        Arc::new(NullSink),
    );
    let t0 = MEASURE_T0;
    let group_channels: Vec<u16> = match tracks {
        Some(_) => sources.iter().map(|(id, _, _)| id.channels()).collect(),
        None => Vec::new(),
    };
    let mut mixer = MultiStreamMixer::with_groups(48_000, 2, t0, &group_channels);
    let streams: Vec<_> = (0..sources.len())
        .map(|group| match tracks {
            Some(_) => mixer.add_stream_to_group(group),
            None => mixer.add_stream(),
        })
        .collect();
    let mut out = Vec::new();
    let mut groups = vec![Vec::new(); group_channels.len()];
    let before = cpu_time();
    for step in 0..6_000usize {
        let time = t0 + Ticks(step as i64 * 100_000);
        let frame = (step * 480) % (10 * 48_000);
        for ((_, channels, samples), &stream) in sources.iter().zip(&streams) {
            let ch = usize::from(*channels);
            mixer.push_samples(
                stream,
                time,
                &samples[frame * ch..(frame + 480) * ch],
                *channels,
            );
        }
        mixer.emit_until_split(time + Ticks(100_000), &mut out, &mut groups);
        for chunk in out.drain(..) {
            mix.push(chunk);
        }
        if let Some(tracks) = tracks {
            for ((id, _, _), chunks) in sources.iter().zip(groups.iter_mut()) {
                for chunk in chunks.drain(..) {
                    tracks.push(*id, chunk);
                }
            }
        }
    }
    cpu_time() - before
}

/// The same for the test tones of `ToneMixer` (pure sines: the slowest case).
fn tone_cpu_for_60_s(sources: SyntheticSources, tracks: Option<Arc<RingTracks>>) -> Duration {
    let mix: Arc<dyn AudioSink> = Arc::new(AacSink::new(
        AacEncoder::new(48_000, 2, 128_000).unwrap(),
        Arc::new(NullSink),
    ));
    let track_sink = tracks.map(|t| t as Arc<dyn TrackSink>);
    let mut tones = ToneMixer::new(sources, Ticks::from_secs(1_000), mix, track_sink);
    let before = cpu_time();
    for _ in 0..6_000 {
        tones.step();
    }
    cpu_time() - before
}

fn median_ms(v: &mut [Duration]) -> f64 {
    v.sort();
    v[v.len() / 2].as_secs_f64() * 1e3
}

/// The time of the first sample of [`audio_cpu_for_60_s`].
const MEASURE_T0: Ticks = Ticks::from_secs(1_000);

fn new_tracks() -> (Arc<TrackRing>, Arc<RingTracks>) {
    let ring = Arc::new(TrackRing::new(Ticks::from_secs(60) + TRACK_RING_MARGIN));
    let sink = Arc::new(RingTracks::new(Arc::clone(&ring)));
    (ring, sink)
}

/// The sources of WP-A4: game, Discord, microphone.
fn three_sources(all: &[Source; 4]) -> Vec<&Source> {
    all.iter()
        .filter(|(id, _, _)| *id != TrackId::Music)
        .collect()
}

/// WP-A4 acceptance 4: the extra CPU of the separate tracks during the recording, and the
/// memory of their ring. Each run does the work of 60 s of recording on one thread, without
/// the waits of real time. The PC is shared, so each value is the median of 5 runs. Then the
/// save thread encodes the tracks file of the last 30 s: a CPU burst after the save line.
#[test]
#[ignore = "measurement: about 30 s of CPU work; run in a release build"]
fn measure_track_cpu_and_ring_memory() {
    let all = broadband_sources();
    let sources = three_sources(&all);
    // Warm up the code paths once.
    audio_cpu_for_60_s(&sources, Some(&new_tracks().1));
    let (mut without, mut with) = (Vec::new(), Vec::new());
    let mut last_ring = None;
    for _ in 0..5 {
        without.push(audio_cpu_for_60_s(&sources, None));
        let (ring, sink) = new_tracks();
        with.push(audio_cpu_for_60_s(&sources, Some(&sink)));
        last_ring = Some(ring);
    }
    let ring = last_ring.unwrap();
    let ring_bytes = ring.bytes();
    let (base, tracks) = (median_ms(&mut without), median_ms(&mut with));
    let extra = (tracks - base) / 60_000.0 * 100.0;
    println!(
        "game-like sound, CPU for 60 s of recording: mix only {base:.0} ms, mix and 3 tracks \
         {tracks:.0} ms; extra {extra:.2} % of one core"
    );

    let three_tones = SyntheticSources {
        discord: true,
        music: false,
        microphone: true,
    };
    let (mut tone_without, mut tone_with) = (Vec::new(), Vec::new());
    for _ in 0..3 {
        tone_without.push(tone_cpu_for_60_s(three_tones, None));
        tone_with.push(tone_cpu_for_60_s(three_tones, Some(new_tracks().1)));
    }
    let (tone_base, tone_tracks) = (median_ms(&mut tone_without), median_ms(&mut tone_with));
    println!(
        "pure test tones (slowest case), CPU for 60 s: mix only {tone_base:.0} ms, mix and 3 \
         tracks {tone_tracks:.0} ms; extra {:.2} % of one core",
        (tone_tracks - tone_base) / 60_000.0 * 100.0
    );
    println!(
        "track ring after 60 s: {ring_bytes} bytes ({:.1} kB/s): {:.2} MB for 30 s clips, \
         {:.2} MB for 60 s clips (the ring keeps the clip length plus {} s)",
        ring_bytes as f64 / 60.0 / 1e3,
        ring_bytes as f64 / 60.0 * 35.0 / 1e6,
        ring_bytes as f64 / 60.0 * 65.0 / 1e6,
        TRACK_RING_MARGIN.as_secs_f64()
    );

    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("burst.tracks.m4a");
    let from = MEASURE_T0 + Ticks::from_secs(30);
    let clip = ring.clip(from, MEASURE_T0 + Ticks::from_secs(60));
    let before = cpu_time();
    let written = write_tracks(&clip, from, TrackGains::default(), &out)
        .unwrap()
        .unwrap();
    let burst = cpu_time() - before;
    println!(
        "after the save line: encoding the tracks file of a 30 s clip takes {:.0} ms of CPU \
         ({} bytes, {} tracks)",
        burst.as_secs_f64() * 1e3,
        written.bytes,
        written.tracks.len()
    );
    assert!(
        extra <= 2.0,
        "the separate tracks cost {extra:.2} % of one core"
    );
}

/// WP-A6 acceptance 6: the extra CPU of the Music track during the recording (its stream in
/// the mix, its group sum and its PCM in the track ring) over the 3-track case, and the
/// growth of the track ring. The method of WP-A4: 6,000 steps of 10 ms on one thread, the
/// median of 5 runs each way, interleaved. Limit: 0.5 % of one core.
#[test]
#[ignore = "measurement: about 30 s of CPU work; run in a release build"]
fn measure_music_track_cpu_and_ring_memory() {
    let all = broadband_sources();
    let three = three_sources(&all);
    let four: Vec<&Source> = all.iter().collect();
    // Warm up the code paths once.
    audio_cpu_for_60_s(&four, Some(&new_tracks().1));
    let (mut three_cpu, mut four_cpu) = (Vec::new(), Vec::new());
    let (mut three_bytes, mut four_bytes) = (0, 0);
    for i in 0..5 {
        let run = |sources: &[&Source], cpu: &mut Vec<Duration>, bytes: &mut usize| {
            let (ring, sink) = new_tracks();
            cpu.push(audio_cpu_for_60_s(sources, Some(&sink)));
            *bytes = ring.bytes();
        };
        if i % 2 == 0 {
            run(&three, &mut three_cpu, &mut three_bytes);
            run(&four, &mut four_cpu, &mut four_bytes);
        } else {
            run(&four, &mut four_cpu, &mut four_bytes);
            run(&three, &mut three_cpu, &mut three_bytes);
        }
    }
    let ms = |v: &[Duration]| v.iter().map(|d| d.as_millis()).collect::<Vec<_>>();
    println!(
        "runs in ms: 3 tracks {:?}, 4 tracks {:?}",
        ms(&three_cpu),
        ms(&four_cpu)
    );
    let (base, music) = (median_ms(&mut three_cpu), median_ms(&mut four_cpu));
    let extra = (music - base) / 60_000.0 * 100.0;
    let growth = four_bytes.saturating_sub(three_bytes);
    println!(
        "game-like sound, CPU for 60 s of recording: 3 tracks {base:.0} ms, 4 tracks (Music) \
         {music:.0} ms; extra {extra:.2} % of one core"
    );
    println!(
        "track ring after 60 s: 3 tracks {three_bytes} bytes, 4 tracks {four_bytes} bytes; \
         Music adds {:.1} kB/s: {:.2} MB for 30 s clips, {:.2} MB for 60 s clips",
        growth as f64 / 60.0 / 1e3,
        growth as f64 / 60.0 * 35.0 / 1e6,
        growth as f64 / 60.0 * 65.0 / 1e6,
    );
    assert!(
        extra <= 0.5,
        "the Music track costs {extra:.2} % of one core"
    );
}

//! WP-A8: `Balance` at the save of a clip (tests 8 to 13), its cost (test 20) and the private
//! parity with the reference on the clips of the owner (test 22).
//!
//! The clips of tests 8 to 13 and 20 are made by code: test video from the Media Foundation
//! software H.264 encoder (no GPU), and tones in bursts for the 4 sources. No sound device,
//! no microphone. Test 22 reads private files only from the 2 folders of its environment
//! variables, and prints numbers and clip numbers only.
#![cfg(windows)]

use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::ptr;
use std::time::{Duration, Instant};

use fn8::save::{BalanceStep, SaveTarget, SavedClip, save_stopped_clip};
use fn8_capture::qpc_now;
use fn8_library::Library;
use fn8_media::{
    AacEncoder, BalanceOutcome, BalanceRule, LIMIT_CEILING, SourcePcm, TrackGains, TrackRing,
    balance, decode_track, limit, read_tracks, write_tracks,
};
use fn8_ring::PacketRing;
use fn8_types::Ticks;
use fn8_types::media::{
    AudioChunk, Packet, PacketSink, Rational, StreamInfo, StreamKind, VideoCodec, VideoStreamInfo,
};
use fn8_types::tracks::{TrackId, tracks_path};
use rsmpeg::ffi;

const SR: u32 = 48_000;

/// The frame at `seconds`.
fn at(seconds: f64) -> usize {
    (seconds * f64::from(SR)).round() as usize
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

/// The audio of an MP4: the start of its first packet after time zero, its interleaved
/// decoded samples (2 channels), and the bytes of each packet.
struct Mp4Audio {
    start: f64,
    samples: Vec<f32>,
    packets: Vec<Vec<u8>>,
}

fn mp4_audio(path: &Path) -> Mp4Audio {
    let url = CString::new(path.to_str().unwrap()).unwrap();
    let mut fmt: *mut ffi::AVFormatContext = ptr::null_mut();
    // SAFETY: test-only FFmpeg demux and decode with owned contexts, freed at the end.
    unsafe {
        assert!(
            ffi::avformat_open_input(&raw mut fmt, url.as_ptr(), ptr::null(), ptr::null_mut()) >= 0
        );
        assert!(ffi::avformat_find_stream_info(fmt, ptr::null_mut()) >= 0);
        let streams = std::slice::from_raw_parts((*fmt).streams, (*fmt).nb_streams as usize);
        let index = streams
            .iter()
            .position(|s| (*(**s).codecpar).codec_type == ffi::AVMEDIA_TYPE_AUDIO)
            .unwrap();
        let par = (*streams[index]).codecpar;
        let tb = (*streams[index]).time_base;
        let codec = ffi::avcodec_find_decoder((*par).codec_id);
        let mut ctx = ffi::avcodec_alloc_context3(codec);
        assert!(ffi::avcodec_parameters_to_context(ctx, par) >= 0);
        assert!(ffi::avcodec_open2(ctx, codec, ptr::null_mut()) >= 0);
        assert_eq!((*par).ch_layout.nb_channels, 2);
        let mut pkt = ffi::av_packet_alloc();
        let mut frame = ffi::av_frame_alloc();
        let mut samples = Vec::new();
        let mut packets = Vec::new();
        let mut first_pts = None;
        let drain = |ctx: *mut ffi::AVCodecContext, samples: &mut Vec<f32>| {
            while ffi::avcodec_receive_frame(ctx, frame) == 0 {
                let n = (*frame).nb_samples as usize;
                let planes = std::slice::from_raw_parts((*frame).extended_data, 2);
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
                packets
                    .push(std::slice::from_raw_parts((*pkt).data, (*pkt).size as usize).to_vec());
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
            start,
            samples,
            packets,
        }
    }
}

/// One source of a test clip: tones at `amp` in bursts of `on` seconds at the start of each
/// second (from `phase` seconds), digital silence between them.
fn source(id: TrackId, seconds: f64, hz: &[f64], amp: f64, on: f64, phase: f64) -> Vec<f32> {
    let channels = usize::from(id.channels());
    let mut out = Vec::with_capacity(at(seconds) * channels);
    for f in 0..at(seconds) {
        let t = f as f64 / f64::from(SR);
        let v = if (t + phase).rem_euclid(1.0) < on {
            hz.iter()
                .map(|h| (std::f64::consts::TAU * h * t).sin())
                .sum::<f64>()
                * amp
        } else {
            0.0
        };
        out.extend(std::iter::repeat_n(v as f32, channels));
    }
    out
}

/// The 4 sources of a game clip of `seconds` in tones: a quiet game (+30 dB), the voices of
/// friends, music, the microphone (mono). Tones keep the waveform SNR of AAC high, so a gain
/// wrong by 1 dB shows in test 8.
fn game_sources(seconds: f64) -> Vec<(TrackId, Vec<f32>)> {
    vec![
        (
            TrackId::Game,
            source(
                TrackId::Game,
                seconds,
                &[220.0, 330.0, 554.0],
                0.0015,
                0.5,
                0.0,
            ),
        ),
        (
            TrackId::Discord,
            source(
                TrackId::Discord,
                seconds,
                &[1_000.0, 1_500.0],
                0.06,
                0.6,
                0.3,
            ),
        ),
        (
            TrackId::Music,
            source(TrackId::Music, seconds, &[262.0, 392.0], 0.008, 0.8, 0.1),
        ),
        (
            TrackId::Mic,
            source(TrackId::Mic, seconds, &[2_500.0], 0.05, 0.7, 0.6),
        ),
    ]
}

/// One source of a cost clip: white noise at `amp` in bursts of `on` seconds at the start of
/// each second (from `phase` seconds). A pure tone is the slowest case of the AAC encoder (its
/// scale factor search), so the cost uses broadband sound, as game sound is.
fn noise_source(id: TrackId, seconds: f64, amp: f32, on: f64, phase: f64, seed: u64) -> Vec<f32> {
    let channels = usize::from(id.channels());
    let mut state = seed;
    let mut out = Vec::with_capacity(at(seconds) * channels);
    for f in 0..at(seconds) {
        let sound = (f as f64 / f64::from(SR) + phase).rem_euclid(1.0) < on;
        for _ in 0..channels {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let unit = (state >> 40) as f32 / (1u64 << 23) as f32 - 1.0;
            out.push(if sound { amp * unit } else { 0.0 });
        }
    }
    out
}

/// The 4 sources of a cost clip of `seconds`: a quiet game (+30 dB) with a click of 1 sample
/// at `click` at 0.25 s of each second (the rule then takes steps), the voices of friends,
/// music, the microphone (mono).
fn noise_sources(seconds: f64, click: f32) -> Vec<(TrackId, Vec<f32>)> {
    let mut game = noise_source(TrackId::Game, seconds, 0.002, 0.5, 0.0, 71);
    let mut f = at(0.25);
    while f < game.len() / 2 {
        game[f * 2..f * 2 + 2].fill(click);
        f += at(1.0);
    }
    vec![
        (TrackId::Game, game),
        (
            TrackId::Discord,
            noise_source(TrackId::Discord, seconds, 0.06, 0.6, 0.3, 72),
        ),
        (
            TrackId::Music,
            noise_source(TrackId::Music, seconds, 0.004, 0.8, 0.1, 73),
        ),
        (
            TrackId::Mic,
            noise_source(TrackId::Mic, seconds, 0.03, 0.7, 0.6, 74),
        ),
    ]
}

/// A clip in the rings, as the recorder leaves it: video, the live mix (the sum of the
/// sources at `live_amp`, AAC 256 kbps) and each source in the track ring, all from `t0`.
struct RingClip {
    ring: PacketRing,
    tracks: TrackRing,
    t0: Ticks,
    press: Ticks,
    sources: Vec<(TrackId, Vec<f32>)>,
}

fn ring_clip(seconds: u32, sources: Vec<(TrackId, Vec<f32>)>, live_amp: f32) -> RingClip {
    let t0 = qpc_now() - Ticks::from_secs(i64::from(seconds) + 1);
    let (video_info, video) = mf_video(seconds, t0);
    let ring = PacketRing::new(Ticks::from_secs(i64::from(seconds) + 1));
    let mut encoder = AacEncoder::new(SR, 2, 256_000).unwrap();
    ring.set_stream_info(StreamInfo {
        video: video_info,
        audio: Some(encoder.info()),
    });
    let press = video.last().unwrap().time;
    for packet in video {
        ring.push(packet);
    }
    let frames = at(f64::from(seconds));
    let mut live = vec![0f32; frames * 2];
    let tracks = TrackRing::new(Ticks::from_secs(i64::from(seconds) + 5));
    for (id, samples) in &sources {
        let channels = usize::from(id.channels());
        for (f, frame) in samples.chunks_exact(channels).enumerate() {
            live[f * 2] += live_amp * frame[0];
            live[f * 2 + 1] += live_amp * frame[channels - 1];
        }
        for (i, chunk) in samples.chunks(480 * channels).enumerate() {
            tracks.push(
                *id,
                &AudioChunk {
                    time: t0 + Ticks::from_millis(i as i64 * 10),
                    sample_rate: SR,
                    channels: id.channels(),
                    samples: chunk.to_vec(),
                },
            );
        }
    }
    let mut packets = encoder
        .encode(&AudioChunk {
            time: t0,
            sample_rate: SR,
            channels: 2,
            samples: live,
        })
        .unwrap();
    packets.extend(encoder.flush().unwrap());
    for packet in packets {
        ring.push(packet);
    }
    RingClip {
        ring,
        tracks,
        t0,
        press,
        sources,
    }
}

fn target(dir: &Path, seconds: u32, normalize: bool, balance: bool) -> SaveTarget {
    SaveTarget {
        out_dir: dir.to_path_buf(),
        game_name: "Tones".into(),
        seconds,
        limit_bytes: Some(20_000_000),
        normalize,
        balance,
        long: false,
    }
}

fn save(clip: &RingClip, library: &Library, target: &SaveTarget) -> SavedClip {
    save_stopped_clip(&clip.ring, &clip.tracks, library, target, clip.press).unwrap()
}

/// The outcome of the rule of a save that ran it.
fn outcome(saved: &SavedClip) -> &BalanceOutcome {
    match &saved.balance {
        Some(BalanceStep::Ran(outcome)) => outcome,
        other => panic!("the rule did not run: {other:?}"),
    }
}

/// The sum that the test computes from its own PCM for the decoded sound `mp4` of `saved`:
/// each source with `gains_db[i]` at the clip time of each decoded sample, the mix gain,
/// then the limiter of the export.
fn expected_sum(clip: &RingClip, saved: &SavedClip, mp4: &Mp4Audio, gains_db: &[f64]) -> Vec<f32> {
    let report = &outcome(saved).report;
    let mix = 10f64.powf(report.mix.gain_db / 20.0);
    let frames = mp4.samples.len() / 2;
    let mut out = vec![0f32; frames * 2];
    // Frame 0 of the decoded sound is at `saved.start + mp4.start`; the sources start at `t0`.
    let offset = (saved.start - clip.t0).as_secs_f64() + mp4.start;
    for ((id, samples), &db) in clip.sources.iter().zip(gains_db) {
        let channels = usize::from(id.channels());
        let gain = (10f64.powf(db / 20.0) * mix) as f32;
        let shift = (offset * f64::from(SR)).round() as usize;
        for f in 0..frames {
            let Some(frame) = samples.get((f + shift) * channels..(f + shift + 1) * channels)
            else {
                break;
            };
            out[f * 2] += gain * frame[0];
            out[f * 2 + 1] += gain * frame[channels - 1];
        }
    }
    limit(&mut out, 2, SR, LIMIT_CEILING);
    out
}

/// The waveform SNR in dB of `decoded` against `want`, both channels, without the first and
/// the last 0.5 s.
fn snr_db(want: &[f32], decoded: &[f32]) -> f64 {
    let n = want.len().min(decoded.len());
    let keep = at(0.5) * 2..n - at(0.5) * 2;
    let (mut signal, mut noise) = (0f64, 0f64);
    for i in keep {
        signal += f64::from(want[i]).powi(2);
        noise += f64::from(decoded[i] - want[i]).powi(2);
    }
    10.0 * (signal / noise).log10()
}

/// The lag in samples (within 1,100) at which `decoded` best fits `want` in the 0.2 s from
/// `from`, on the left channel.
fn best_lag(want: &[f32], decoded: &[f32], from: usize) -> isize {
    let len = at(0.2);
    (-1_100isize..=1_100)
        .min_by(|&a, &b| {
            let err = |lag: isize| -> f64 {
                (from..from + len)
                    .map(|i| {
                        let d = decoded[i * 2] - want[(i as isize + lag) as usize * 2];
                        f64::from(d * d)
                    })
                    .sum()
            };
            err(a).total_cmp(&err(b))
        })
        .unwrap()
}

/// The limit of test 8 in dB: the waveform SNR of the saved sound against the sum with the
/// gains of the report must reach it, and the sum with any 1 gain wrong by 1 dB must not.
/// Measured (debug build, WP-A8): 48.8 dB with the gains of the report, 27.6 dB at most with
/// 1 gain wrong by 1 dB.
const SUM_SNR_LIMIT_DB: f64 = 38.0;

/// `decoded` moved by `lag` samples (the result of [`best_lag`]), so that it lines up with
/// the sum.
fn aligned(decoded: &[f32], lag: isize) -> Vec<f32> {
    let shift = lag.unsigned_abs() * 2;
    if lag >= 0 {
        [vec![0.0; shift], decoded.to_vec()].concat()
    } else {
        decoded[shift..].to_vec()
    }
}

/// Checks of tests 8 and 9 on the saved clip. Test 9: the click at `click_at` (seconds after
/// `t0`) of the Discord track is at its time in the sound of the clip within 1 ms (48
/// samples): the lag of the best fit and the loudest sample near it. Test 8: with that lag,
/// the sound is the sum of the tracks with the gains of the report (the MP4 places its audio
/// to 1 ms: its edit list counts in ms, so the lag is up to 24 samples).
fn check_sum_and_time(clip: &RingClip, saved: &SavedClip, click_at: f64) {
    let mp4 = mp4_audio(&saved.path);
    let report = &outcome(saved).report;
    let gains: Vec<f64> = report.sources.iter().map(|s| s.gain_db).collect();
    let want = expected_sum(clip, saved, &mp4, &gains);

    let click = (saved.start - clip.t0).as_secs_f64() + mp4.start;
    let at_click = at(click_at - click);
    let lag = best_lag(&want, &mp4.samples, at_click - at(0.1));
    // The loudest sample of the click in the sound of the clip and in the sum at its time.
    let window = at_click - at(0.05)..at_click + at(0.05);
    let loudest = |x: &[f32]| {
        window
            .clone()
            .max_by(|&a, &b| x[a * 2].abs().total_cmp(&x[b * 2].abs()))
            .unwrap()
    };
    let shift = loudest(&mp4.samples) as isize - loudest(&want) as isize;
    println!("the click: lag {lag} samples, loudest sample {shift} samples from its time");
    assert!(lag.abs() <= 48, "lag {lag}");
    assert!(shift.abs() <= 48, "shift {shift}");

    let decoded = aligned(&mp4.samples, lag);
    let right = snr_db(&want, &decoded);
    let wrong = (0..gains.len())
        .map(|i| {
            let mut off = gains.clone();
            off[i] += 1.0;
            snr_db(&expected_sum(clip, saved, &mp4, &off), &decoded)
        })
        .fold(f64::MIN, f64::max);
    println!(
        "{report}\nSNR of the saved sound against the sum: {right:.1} dB with the gains of the \
         report, at most {wrong:.1} dB with 1 gain wrong by 1 dB"
    );
    assert!(right >= SUM_SNR_LIMIT_DB, "{right:.1} dB");
    assert!(wrong < SUM_SNR_LIMIT_DB, "{wrong:.1} dB");
}

/// Test 10: each track of the tracks file of `saved` decodes to the samples of a tracks file
/// that `write_tracks` makes from the same PCM without `Balance`, and the metadata holds the
/// gains of the report.
fn check_tracks_file(clip: &RingClip, saved: &SavedClip, library: &Library, dir: &Path) {
    saved.write_tracks(library).unwrap().unwrap();
    let path = tracks_path(&saved.path);
    let reference = dir.join("reference.tracks.m4a");
    write_tracks(
        &clip.tracks.clip(saved.start, clip.press),
        saved.start,
        TrackGains::default(),
        &reference,
    )
    .unwrap()
    .unwrap();
    let file = read_tracks(&path).unwrap();
    let report = &outcome(saved).report;
    assert!((file.gains.mix_db() - report.mix.gain_db).abs() <= 0.005);
    for s in &report.sources {
        let stored = file.gains.track_db(s.id).unwrap();
        assert!((stored - s.gain_db).abs() <= 0.005, "{:?} {stored}", s.id);
        let a = decode_track(&path, s.id).unwrap();
        let b = decode_track(&reference, s.id).unwrap();
        assert_eq!(a.start, b.start, "{:?}", s.id);
        assert!(a.samples == b.samples, "{:?}: the track changed", s.id);
    }
    let plain = read_tracks(&reference).unwrap();
    assert!(
        TrackId::ALL
            .iter()
            .all(|&id| plain.gains.track_db(id).is_none())
    );
}

/// The Discord track of `clip` gets a click of 2 ms at `seconds` after `t0` (a 3 kHz burst).
fn with_click(mut sources: Vec<(TrackId, Vec<f32>)>, seconds: f64) -> Vec<(TrackId, Vec<f32>)> {
    let discord = &mut sources[1].1;
    for f in at(seconds)..at(seconds + 0.002) {
        let t = (f - at(seconds)) as f64 / f64::from(SR);
        let v = (0.3 * (std::f64::consts::TAU * 3_000.0 * t).sin()) as f32;
        discord[f * 2..f * 2 + 2].fill(v);
    }
    sources
}

/// Tests 8, 9 and 10: a clip saved with `Balance`.
#[test]
fn a_save_with_balance_mixes_the_tracks_with_their_gains() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
    let clip = ring_clip(6, with_click(game_sources(6.0), 4.0), 0.5);
    let saved = save(&clip, &library, &target(dir.path(), 6, false, true));
    assert!(outcome(&saved).applied);
    assert!(saved.loudness.is_none());
    println!("{}\n{}", saved.summary(), saved.balance_line().unwrap());
    check_sum_and_time(&clip, &saved, 4.0);
    check_tracks_file(&clip, &saved, &library, dir.path());
}

/// Tests 11 and 12: with `Balance` and `Loudness` off the clip has the live packets and the
/// tracks file has no key of a track; with both on the rule runs, the loudness step does not,
/// and the sound is the one encode of the rule.
#[test]
fn the_switches_keep_or_replace_the_live_sound() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
    let clip = ring_clip(4, game_sources(4.0), 0.5);

    let off = save(
        &clip,
        &library,
        &target(&dir.path().join("off"), 4, false, false),
    );
    assert_eq!((off.balance.as_ref(), off.loudness), (None, None));
    let live: Vec<Vec<u8>> = clip
        .ring
        .clip(clip.press, Ticks::from_secs(4))
        .unwrap()
        .audio
        .iter()
        .filter(|p| p.time >= off.start)
        .map(|p| p.data.to_vec())
        .collect();
    assert_eq!(mp4_audio(&off.path).packets, live);
    off.write_tracks(&library).unwrap().unwrap();
    let gains = read_tracks(&tracks_path(&off.path)).unwrap().gains;
    assert!(TrackId::ALL.iter().all(|&id| gains.track_db(id).is_none()));

    let alone = save(
        &clip,
        &library,
        &target(&dir.path().join("b"), 4, false, true),
    );
    let both = save(
        &clip,
        &library,
        &target(&dir.path().join("nb"), 4, true, true),
    );
    assert!(outcome(&both).applied);
    assert!(both.loudness.is_none(), "the loudness step ran");
    let both_packets = mp4_audio(&both.path).packets;
    assert_ne!(both_packets, live);
    assert_eq!(both_packets, mp4_audio(&alone.path).packets);
}

/// A rule that fails must not cost the clip: the save gives the clip with its live sound and
/// says so, and no loudness step runs. Here a track has another sample rate than the clip
/// sound, which the rule refuses.
#[test]
fn a_failed_rule_keeps_the_clip_with_its_live_sound() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
    let clip = ring_clip(4, game_sources(4.0), 0.5);
    clip.tracks.push(
        TrackId::Music,
        &AudioChunk {
            time: clip.t0 + Ticks::from_secs(1),
            sample_rate: 44_100,
            channels: 2,
            samples: vec![0.1; 44_100 * 2],
        },
    );
    let saved = save(&clip, &library, &target(dir.path(), 4, true, true));
    let Some(BalanceStep::Failed(error)) = &saved.balance else {
        panic!("{:?}", saved.balance);
    };
    assert!(error.contains("44100 Hz"), "{error}");
    assert!(saved.loudness.is_none(), "the loudness step ran");
    assert!(
        saved.summary().contains(" | balance failed | "),
        "{}",
        saved.summary()
    );
    assert!(
        saved
            .balance_line()
            .unwrap()
            .contains("keeps its live sound")
    );
    let live: Vec<Vec<u8>> = clip
        .ring
        .clip(clip.press, Ticks::from_secs(4))
        .unwrap()
        .audio
        .iter()
        .filter(|p| p.time >= saved.start)
        .map(|p| p.data.to_vec())
        .collect();
    assert_eq!(mp4_audio(&saved.path).packets, live);
    let gains = saved.tracks.as_ref().expect("the clip has tracks").gains;
    assert_eq!(gains, TrackGains::mix_only(0.0));
}

/// Test 13: a clip over its size limit with `Balance`: the file fits the limit, and tests 9
/// and 10 hold for it.
#[test]
fn a_balanced_clip_over_its_limit_drops_gops_and_keeps_its_time() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
    let clip = ring_clip(6, with_click(game_sources(6.0), 4.5), 0.5);
    let full = save(
        &clip,
        &library,
        &target(&dir.path().join("full"), 6, false, true),
    );
    let limit_bytes = full.bytes * 70 / 100;
    let tight = SaveTarget {
        limit_bytes: Some(limit_bytes),
        ..target(&dir.path().join("tight"), 6, false, true)
    };
    let saved = save(&clip, &library, &tight);
    println!("{}", saved.summary());
    assert!(saved.gops_dropped >= 1);
    assert!(!saved.over_limit && saved.bytes <= limit_bytes);
    check_sum_and_time(&clip, &saved, 4.5);
    check_tracks_file(&clip, &saved, &library, dir.path());
}

/// The median of `times` in ms.
fn median_ms(times: &mut [Duration]) -> f64 {
    times.sort();
    times[times.len() / 2].as_secs_f64() * 1e3
}

/// Test 20: the save of a clip with 4 tracks and 256 kbps sound, the median of 5 saves each
/// way, interleaved: `Balance` against `Loudness` and against no audio step. The game has a
/// click each second, so the rule takes 5 steps or more (the clips of the owner take 1 to 8).
/// Limits for 30 s: `Balance` at most the time of `Loudness` plus 25 %, and at most 1000 ms
/// (`docs/PLAN.md`: the file on disk 1 s or less after the key). 60 s and 120 s: numbers only.
#[test]
#[ignore = "measurement: run in a release build"]
fn cost_balance_save_time() {
    for seconds in [30u32, 60, 120] {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
        let clip = ring_clip(seconds, noise_sources(f64::from(seconds), 0.05), 0.05);
        let targets = [
            target(&dir.path().join("off"), seconds, false, false),
            target(&dir.path().join("normalize"), seconds, true, false),
            target(&dir.path().join("balance"), seconds, false, true),
        ];
        // Warm up the code paths once.
        save(&clip, &library, &targets[2]);
        let mut times = [Vec::new(), Vec::new(), Vec::new()];
        let mut last = None;
        for run in 0..5 {
            for k in 0..3 {
                let k = (k + run) % 3;
                let started = Instant::now();
                let saved = save(&clip, &library, &targets[k]);
                times[k].push(started.elapsed());
                if k == 2 {
                    last = Some(saved);
                } else if k == 1 {
                    assert!(saved.loudness.unwrap().applied);
                }
            }
        }
        let saved = last.unwrap();
        let outcome = outcome(&saved);
        let [off, normalize, balanced] = times.each_mut().map(|t| median_ms(t));
        println!(
            "{seconds} s, 4 tracks, 256 kbps: save {off:.0} ms (off), {normalize:.0} ms \
             (Loudness), {balanced:.0} ms (Balance: rule {} ms, encode {} ms, {} steps)",
            outcome.rule_time.as_millis(),
            outcome.encode_time.as_millis(),
            outcome.report.mix.steps
        );
        assert!(outcome.report.mix.steps >= 5, "{}", outcome.report);
        if seconds == 30 {
            assert!(
                balanced <= normalize * 1.25,
                "Balance {balanced:.0} ms, Loudness {normalize:.0} ms"
            );
            assert!(balanced <= 1_000.0, "Balance {balanced:.0} ms");
        }
    }
}

/// A number of the private reference (`null` is a silent value).
fn number(value: &serde_json::Value) -> Option<f64> {
    value.as_f64()
}

/// Test 22: the Rust rule on the 14 clips of the owner gives the numbers of the private
/// reference (`s-eq.json` of the integrator): the same test for real sound for each source,
/// each gain within 0.05 dB, the same count of steps, the mix gain within 0.05 dB, the
/// loudness of the result within 0.1 LU, and the last share of the limiter within 0.002.
///
/// `FN8_A8_REFERENCE`: the folder of `s-eq.json` and `tables/clip-map.json`. `FN8_A8_CLIPS`:
/// the clip folder. Both are read only. The test prints numbers and clip numbers only: no
/// name, no path and no sound of a clip.
#[test]
#[ignore = "private: needs the clips of the owner and the reference of the integrator"]
fn private_owner_clips_match_the_reference() {
    let reference = PathBuf::from(std::env::var_os("FN8_A8_REFERENCE").expect("FN8_A8_REFERENCE"));
    let clips = PathBuf::from(std::env::var_os("FN8_A8_CLIPS").expect("FN8_A8_CLIPS"));
    let read = |path: PathBuf| -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    };
    let numbers = read(reference.join("s-eq.json"));
    let map = read(reference.join("tables").join("clip-map.json"));
    let map = map.as_object().unwrap();
    let (mut gain, mut source_lufs, mut mix_gain, mut lufs, mut share) =
        (0f64, 0f64, 0f64, 0f64, 0f64);
    let mut passed = 0;
    for (id, want) in numbers.as_object().unwrap() {
        let entry = map[id].as_array().unwrap();
        let (folder, name) = (entry[0].as_str().unwrap(), entry[1].as_str().unwrap());
        let path = tracks_path(&clips.join(folder).join(name));
        let file = read_tracks(&path).unwrap();
        let decoded: Vec<_> = file
            .tracks
            .iter()
            .map(|t| decode_track(&path, t.id).unwrap())
            .collect();
        let sources: Vec<SourcePcm<'_>> = decoded
            .iter()
            .map(|t| SourcePcm::from_decoded(t, Ticks::ZERO))
            .collect();
        let frames = decoded
            .iter()
            .map(|t| t.samples.len() / usize::from(t.info.channels))
            .max()
            .unwrap();
        assert!(
            decoded.iter().all(|t| t.start == Ticks::ZERO),
            "{id}: a track starts late"
        );
        let started = Instant::now();
        let report = balance(&sources, SR, frames, &BalanceRule::default())
            .unwrap()
            .report;
        let ms = started.elapsed().as_secs_f64() * 1e3;
        let mut ok = true;
        for s in &report.sources {
            let w = &want["sources"][s.id.title()];
            ok &= w["real"].as_bool() == Some(s.real);
            let d = (s.gain_db - number(&w["gain"]).unwrap()).abs();
            gain = gain.max(d);
            ok &= d <= 0.05;
            if let (Some(a), Some(b)) = (s.lufs, number(&w["lufs"])) {
                source_lufs = source_lufs.max((a - b).abs());
            }
            ok &= s.lufs.is_some() == number(&w["lufs"]).is_some();
        }
        let m = &want["mix"];
        ok &= m["steps"].as_u64() == Some(u64::from(report.mix.steps));
        let d = (report.mix.gain_db - number(&m["gain"]).unwrap()).abs();
        mix_gain = mix_gain.max(d);
        ok &= d <= 0.05;
        let d = (report.mix.lufs.unwrap() - number(&m["lufs"]).unwrap()).abs();
        lufs = lufs.max(d);
        ok &= d <= 0.1;
        let last = report.mix.shares.last().unwrap();
        let want_last = m["shares"]
            .as_array()
            .unwrap()
            .last()
            .and_then(number)
            .unwrap();
        let d = (last.share - want_last).abs();
        share = share.max(d);
        ok &= last.complete && d <= 0.002;
        passed += usize::from(ok);
        println!(
            "{id}: {} | {ms:.0} ms | reference: {} steps, mix {:+.2} dB, result {:.2} LUFS | {}",
            if ok { "pass" } else { "FAIL" },
            m["steps"],
            number(&m["gain"]).unwrap(),
            number(&m["lufs"]).unwrap(),
            report
        );
    }
    println!(
        "{passed} of {} clips pass. Largest difference: gain {gain:.2e} dB, source loudness \
         {source_lufs:.2e} LU, mix gain {mix_gain:.2e} dB, result loudness {lufs:.2e} LU, last \
         share {share:.2e}",
        numbers.as_object().unwrap().len()
    );
    assert_eq!(passed, numbers.as_object().unwrap().len());
}

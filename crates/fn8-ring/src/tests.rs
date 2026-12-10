use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use bytes::Bytes;
use fn8_types::Ticks;
use fn8_types::media::{
    AudioCodec, AudioStreamInfo, ClipPackets, Packet, PacketSink, Rational, StreamInfo, StreamKind,
    VideoCodec, VideoStreamInfo,
};
use proptest::prelude::*;

use crate::{PacketRing, RingError, RingStats};

const VIDEO_FPS: i64 = 60;
const GOP_FRAMES: i64 = 60;
const AUDIO_SAMPLE_RATE: i64 = 48_000;
const AUDIO_FRAME_SAMPLES: i64 = 1024;
const ONE_GOP: Ticks = Ticks::from_secs(1);
// Ceiling of 1/60 s in 100 ns ticks (166_666.66... -> 166_667).
const ONE_VIDEO_FRAME: Ticks = Ticks(Ticks::PER_SECOND / VIDEO_FPS + 1);

fn sample_video_info(width: u32, height: u32) -> VideoStreamInfo {
    VideoStreamInfo {
        codec: VideoCodec::H264,
        width,
        height,
        fps: Rational::new(60, 1),
        time_base: Rational::new(1, 60),
        extradata: Bytes::from_static(b"\x00\x00\x00\x01sps"),
        bitrate: 5_000_000,
    }
}

fn sample_audio_info() -> AudioStreamInfo {
    AudioStreamInfo {
        codec: AudioCodec::AacLc,
        sample_rate: 48_000,
        channels: 2,
        time_base: Rational::new(1, 48_000),
        extradata: Bytes::from_static(b"\x11\x90"),
        bitrate: 128_000,
    }
}

fn sample_stream_info() -> StreamInfo {
    StreamInfo {
        video: sample_video_info(1920, 1080),
        audio: Some(sample_audio_info()),
    }
}

fn video_time(frame_idx: i64) -> Ticks {
    Ticks(frame_idx * Ticks::PER_SECOND / VIDEO_FPS)
}

fn audio_time(packet_idx: i64) -> Ticks {
    Ticks(packet_idx * AUDIO_FRAME_SAMPLES * Ticks::PER_SECOND / AUDIO_SAMPLE_RATE)
}

fn make_video_packet(frame_idx: i64, keyframe: bool, payload_size: usize) -> Packet {
    Packet {
        stream: StreamKind::Video,
        data: Bytes::from(vec![0xAB; payload_size]),
        pts: frame_idx,
        dts: frame_idx,
        duration: 1,
        keyframe,
        time: video_time(frame_idx),
    }
}

fn make_audio_packet(packet_idx: i64, payload_size: usize) -> Packet {
    let sample_pos = packet_idx * AUDIO_FRAME_SAMPLES;
    Packet {
        stream: StreamKind::Audio,
        data: Bytes::from(vec![0xCD; payload_size]),
        pts: sample_pos,
        dts: sample_pos,
        duration: AUDIO_FRAME_SAMPLES,
        keyframe: true,
        time: audio_time(packet_idx),
    }
}

fn assert_ring_invariants(ring: &PacketRing, clip_length: Ticks, keyframes_pushed: usize) {
    let stats = ring.stats();
    let state = ring.lock();

    // 1. stats().packets and stats().bytes match actual deque contents.
    assert_eq!(stats.packets, state.video.len() + state.audio.len());
    let actual_bytes: usize = state
        .video
        .iter()
        .chain(state.audio.iter())
        .map(|p| p.data.len())
        .sum();
    assert_eq!(
        stats.bytes, actual_bytes,
        "stats().bytes must equal the exact sum of payload sizes"
    );

    // 2. Front video packet (if any) is always a keyframe.
    let front_video = state.video.front();
    if let Some(fv) = front_video {
        assert!(
            fv.keyframe,
            "front video packet must be a keyframe (got pts={})",
            fv.pts
        );

        // No audio packet may be older than the front video keyframe.
        for pkt in &state.audio {
            assert!(
                pkt.time >= fv.time,
                "audio packet at {:?} is older than front video keyframe at {:?}",
                pkt.time,
                fv.time
            );
        }
    } else if let (Some(first), Some(last)) = (state.audio.front(), state.audio.back()) {
        assert!(
            last.time - first.time <= crate::MAX_AUDIO_WITHOUT_KEYFRAME,
            "audio span without keyframe exceeded 2 s: {:?}..{:?}",
            first.time,
            last.time
        );
    }

    // 3. Keyframe count matches deque and keeps at least 2 keyframes once 2 were pushed.
    let actual_keyframes = state.video.iter().filter(|p| p.keyframe).count();
    assert_eq!(stats.keyframes, actual_keyframes);
    assert_eq!(state.keyframe_times.len(), actual_keyframes);
    if keyframes_pushed >= 2 {
        assert!(
            stats.keyframes >= 2,
            "at least 2 keyframes must remain once 2 were pushed (got {})",
            stats.keyframes
        );
    }

    // 4. Video span bound: at most clip_length + 1 GOP + 1 frame (when clip_length >= 1 GOP).
    let max_span = Ticks(clip_length.0 + ONE_GOP.0 + ONE_VIDEO_FRAME.0);
    if clip_length >= ONE_GOP {
        assert!(
            stats.video_span <= max_span,
            "video_span {:?} exceeded clip_length {:?} + 1 GOP + 1 frame ({:?})",
            stats.video_span,
            clip_length,
            max_span
        );
    }

    // 5. Video and audio streams remain in monotonic decode order.
    let mut prev_video_dts: Option<i64> = None;
    for pkt in &state.video {
        assert_eq!(pkt.stream, StreamKind::Video);
        if let Some(prev) = prev_video_dts {
            assert!(pkt.dts >= prev, "video decode order violated");
        }
        prev_video_dts = Some(pkt.dts);
    }
    let mut prev_audio_dts: Option<i64> = None;
    for pkt in &state.audio {
        assert_eq!(pkt.stream, StreamKind::Audio);
        if let Some(prev) = prev_audio_dts {
            assert!(pkt.dts >= prev, "audio decode order violated");
        }
        prev_audio_dts = Some(pkt.dts);
    }
}

fn assert_clip_valid(clip: &ClipPackets, press: Ticks, length: Ticks) {
    assert!(!clip.video.is_empty(), "clip video must not be empty");
    assert!(clip.video[0].keyframe, "clip video[0] must be a keyframe");

    let window_start = Ticks(press.0.saturating_sub(length.0));
    let start_time = clip.video[0].time;
    assert!(
        start_time >= window_start,
        "clip video[0].time {:?} < press - length {:?}",
        start_time,
        window_start
    );

    for (i, pkt) in clip.video.iter().enumerate() {
        assert_eq!(pkt.stream, StreamKind::Video);
        assert!(
            pkt.time <= press,
            "video packet {i} time {:?} > press {:?}",
            pkt.time,
            press
        );
        if i > 0 {
            assert!(
                pkt.dts >= clip.video[i - 1].dts,
                "video packets out of decode order at {i}"
            );
        }
    }

    for (i, pkt) in clip.audio.iter().enumerate() {
        assert_eq!(pkt.stream, StreamKind::Audio);
        assert!(
            pkt.time >= start_time,
            "audio packet {i} time {:?} < video[0].time {:?}",
            pkt.time,
            start_time
        );
        assert!(
            pkt.time <= press,
            "audio packet {i} time {:?} > press {:?}",
            pkt.time,
            press
        );
        if i > 0 {
            assert!(
                pkt.dts >= clip.audio[i - 1].dts,
                "audio packets out of decode order at {i}"
            );
        }
    }
}

#[derive(Clone, Debug)]
enum PushOp {
    Video(usize),
    Audio(usize),
}

fn push_op_strategy() -> impl Strategy<Value = PushOp> {
    prop_oneof![
        3 => (0usize..=2048).prop_map(PushOp::Video),
        2 => (0usize..=512).prop_map(PushOp::Audio),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn prop_push_invariants_after_every_push(
        clip_secs in 1i64..=4,
        leading_delta_frames in 0i64..10,
        ops in prop::collection::vec(push_op_strategy(), 250..=1000),
    ) {
        let clip_length = Ticks::from_secs(clip_secs);
        let ring = PacketRing::new(clip_length);

        let mut video_frame: i64 = 0;
        let mut audio_idx: i64 = 0;
        let mut keyframes_pushed: usize = 0;

        for op in ops {
            match op {
                PushOp::Video(size) => {
                    // Keyframe every 60 frames starting after `leading_delta_frames`.
                    let is_kf = video_frame >= leading_delta_frames
                        && (video_frame - leading_delta_frames) % GOP_FRAMES == 0;
                    if is_kf {
                        keyframes_pushed += 1;
                    }
                    ring.push(make_video_packet(video_frame, is_kf, size));
                    video_frame += 1;
                }
                PushOp::Audio(size) => {
                    ring.push(make_audio_packet(audio_idx, size));
                    audio_idx += 1;
                }
            }

            assert_ring_invariants(&ring, clip_length, keyframes_pushed);
        }
    }

    #[test]
    fn prop_clip_obeys_rules_and_bounds(
        clip_secs in 1i64..=5,
        ops in prop::collection::vec(push_op_strategy(), 1..=500),
        queries in prop::collection::vec((-500i64..=12_000, -100i64..=8_000), 1..=20),
    ) {
        let clip_length = Ticks::from_secs(clip_secs);
        let ring = PacketRing::new(clip_length);
        let info = sample_stream_info();
        ring.set_stream_info(info.clone());

        let mut video_frame: i64 = 0;
        let mut audio_idx: i64 = 0;

        for op in ops {
            match op {
                PushOp::Video(size) => {
                    let is_kf = video_frame % GOP_FRAMES == 0;
                    ring.push(make_video_packet(video_frame, is_kf, size));
                    video_frame += 1;
                }
                PushOp::Audio(size) => {
                    ring.push(make_audio_packet(audio_idx, size));
                    audio_idx += 1;
                }
            }
        }

        for (press_ms, length_ms) in queries {
            let press = Ticks::from_millis(press_ms);
            let length = Ticks::from_millis(length_ms);
            match ring.clip(press, length) {
                Ok(clip) => {
                    assert_eq!(clip.info, info);
                    assert_clip_valid(&clip, press, length);

                    // Verify we picked the earliest valid keyframe and didn't drop eligible audio.
                    let state = ring.lock();
                    let window_start = Ticks(press.0.saturating_sub(length.0));
                    let expected_first_kf = state
                        .video
                        .iter()
                        .find(|p| p.keyframe && p.time >= window_start && p.time <= press)
                        .expect("matching keyframe must exist");
                    assert_eq!(clip.video[0].time, expected_first_kf.time);
                    assert_eq!(clip.video[0].pts, expected_first_kf.pts);

                    let expected_audio_count = state
                        .audio
                        .iter()
                        .filter(|p| p.time >= expected_first_kf.time && p.time <= press)
                        .count();
                    assert_eq!(clip.audio.len(), expected_audio_count);
                }
                Err(RingError::Empty) => {
                    assert!(ring.lock().video.is_empty());
                }
                Err(RingError::NoKeyframeInWindow) => {
                    let state = ring.lock();
                    if length.0 >= 0 {
                        let window_start = Ticks(press.0.saturating_sub(length.0));
                        let any_kf = state
                            .video
                            .iter()
                            .any(|p| p.keyframe && p.time >= window_start && p.time <= press);
                        assert!(
                            !any_kf,
                            "returned NoKeyframeInWindow even though a matching keyframe exists"
                        );
                    }
                }
                Err(RingError::NoStreamInfo) => {
                    panic!("StreamInfo was set, must not return NoStreamInfo");
                }
            }
        }
    }
}

#[test]
fn send_and_sync_bounds() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<PacketRing>();
}

#[test]
fn error_no_stream_info() {
    let ring = PacketRing::new(Ticks::from_secs(5));
    // Empty without stream info.
    assert_eq!(
        ring.clip(Ticks::from_secs(5), Ticks::from_secs(5))
            .unwrap_err(),
        RingError::NoStreamInfo
    );

    // Populated without stream info.
    ring.push(make_video_packet(0, true, 128));
    assert_eq!(
        ring.clip(Ticks::from_secs(5), Ticks::from_secs(5))
            .unwrap_err(),
        RingError::NoStreamInfo
    );
}

#[test]
fn error_empty_ring() {
    let ring = PacketRing::new(Ticks::from_secs(5));
    ring.set_stream_info(sample_stream_info());

    assert_eq!(
        ring.clip(Ticks::from_secs(5), Ticks::from_secs(5))
            .unwrap_err(),
        RingError::Empty
    );

    // Audio packets alone without any video keyframe still count as empty for clipping.
    ring.push(make_audio_packet(0, 64));
    ring.push(make_audio_packet(1, 64));
    assert_eq!(
        ring.clip(Ticks::from_secs(5), Ticks::from_secs(5))
            .unwrap_err(),
        RingError::Empty
    );
}

#[test]
fn error_no_keyframe_in_window() {
    let ring = PacketRing::new(Ticks::from_secs(5));
    ring.set_stream_info(sample_stream_info());

    // Push 2 seconds of video: keyframes at 0.0s (frame 0) and 1.0s (frame 60).
    for frame in 0..120 {
        ring.push(make_video_packet(frame, frame % GOP_FRAMES == 0, 100));
    }

    // Window [0.2s, 0.9s] falls strictly between the two keyframes.
    assert_eq!(
        ring.clip(Ticks::from_millis(900), Ticks::from_millis(700))
            .unwrap_err(),
        RingError::NoKeyframeInWindow
    );

    // Window entirely before first keyframe.
    assert_eq!(
        ring.clip(Ticks::from_millis(-10), Ticks::from_secs(1))
            .unwrap_err(),
        RingError::NoKeyframeInWindow
    );

    // Window entirely after last keyframe (keyframes at 0s and 1s, window [1.5s, 2.0s]).
    assert_eq!(
        ring.clip(Ticks::from_secs(2), Ticks::from_millis(500))
            .unwrap_err(),
        RingError::NoKeyframeInWindow
    );

    // Negative length.
    assert_eq!(
        ring.clip(Ticks::from_secs(1), Ticks::from_millis(-100))
            .unwrap_err(),
        RingError::NoKeyframeInWindow
    );
}

#[test]
fn set_stream_info_clears_only_on_new_video_format() {
    let ring = PacketRing::new(Ticks::from_secs(5));
    let mut info = sample_stream_info();
    info.audio = None;
    ring.set_stream_info(info.clone());

    ring.push(make_video_packet(0, true, 500));
    ring.push(make_video_packet(1, false, 200));
    assert_eq!(ring.stats().packets, 2);

    // Updating audio while video format is unchanged keeps buffered packets.
    info.audio = Some(sample_audio_info());
    ring.set_stream_info(info.clone());
    assert_eq!(ring.stats().packets, 2);
    assert_eq!(ring.stats().bytes, 700);

    // Changing the video format clears the ring.
    info.video = sample_video_info(1600, 900);
    ring.set_stream_info(info);
    assert_eq!(
        ring.stats(),
        RingStats {
            packets: 0,
            bytes: 0,
            video_span: Ticks::ZERO,
            keyframes: 0,
        }
    );
}

#[test]
fn clear_empties_packets_and_keeps_stream_info() {
    let ring = PacketRing::new(Ticks::from_secs(5));
    ring.set_stream_info(sample_stream_info());
    ring.push(make_video_packet(0, true, 300));
    ring.push(make_audio_packet(0, 100));
    assert_eq!(ring.stats().packets, 2);
    assert_eq!(ring.stats().bytes, 400);

    ring.clear();
    assert_eq!(ring.stats(), RingStats::default());
    // StreamInfo is preserved, so clip returns Empty (not NoStreamInfo).
    assert_eq!(
        ring.clip(Ticks::from_secs(1), Ticks::from_secs(1))
            .unwrap_err(),
        RingError::Empty
    );
}

/// WP-AC7 review: the ring of a running buffer follows the switch `Save highlights`. A
/// longer clip length loses nothing at the change and applies as new video arrives; a
/// shorter one applies at once.
#[test]
fn set_clip_length_grows_with_new_video_and_shrinks_at_once() {
    let within = |span: Ticks, length: i64| {
        Ticks::from_secs(length) <= span && span <= Ticks::from_secs(length) + ONE_GOP
    };
    let push = |ring: &PacketRing, from: i64, to: i64| {
        for frame in from..to {
            ring.push(make_video_packet(frame, frame % GOP_FRAMES == 0, 100));
        }
    };
    let ring = PacketRing::new(Ticks::from_secs(2));
    ring.set_stream_info(sample_stream_info());
    push(&ring, 0, 10 * GOP_FRAMES);
    let short = ring.stats();
    assert!(within(short.video_span, 2), "{short:?}");

    ring.set_clip_length(Ticks::from_secs(5));
    assert_eq!(ring.stats(), short, "a longer length removes nothing");
    push(&ring, 10 * GOP_FRAMES, 20 * GOP_FRAMES);
    let long = ring.stats();
    assert!(within(long.video_span, 5), "{long:?}");

    ring.set_clip_length(Ticks::from_secs(2));
    let again = ring.stats();
    assert!(within(again.video_span, 2), "{again:?}");
    assert_eq!(again.keyframes, short.keyframes);
}

#[test]
fn audio_straddling_gop_boundary_early_and_late() {
    let ring = PacketRing::new(Ticks::from_secs(1));
    ring.set_stream_info(sample_stream_info());

    // Push GOP 0 (t = 0.0s .. 0.983s).
    for frame in 0..60 {
        ring.push(make_video_packet(frame, frame == 0, 100));
    }
    // Early audio from GOP 1 (t = 1.005s) arrives BEFORE video keyframe at 1.000s.
    let early_audio = Packet {
        stream: StreamKind::Audio,
        data: Bytes::from_static(b"early-gop1"),
        pts: 48_240,
        dts: 48_240,
        duration: 1024,
        keyframe: true,
        time: Ticks::from_millis(1005),
    };
    ring.push(early_audio);

    // Push GOP 1 (t = 1.0s .. 1.983s) with late audio from GOP 0 arriving AFTER keyframe 1.0s.
    ring.push(make_video_packet(60, true, 100));
    let late_audio = Packet {
        stream: StreamKind::Audio,
        data: Bytes::from_static(b"late-gop0"),
        pts: 47_040,
        dts: 47_040,
        duration: 1024,
        keyframe: true,
        time: Ticks::from_millis(980),
    };
    ring.push(late_audio);
    for frame in 61..120 {
        ring.push(make_video_packet(frame, false, 100));
    }

    // Push GOP 2 start (2.0s) and one more frame (2.017s) to trigger eviction of GOP 0.
    ring.push(make_video_packet(120, true, 100));
    ring.push(make_video_packet(121, false, 100));

    // After evicting GOP 0, front video keyframe is at 1.0s:
    // - late_audio (0.980s) must have been removed.
    // - early_audio (1.005s) must still be present and returned in clip!
    assert_ring_invariants(&ring, Ticks::from_secs(1), 3);

    let clip = ring
        .clip(Ticks::from_millis(2020), Ticks::from_millis(1020))
        .expect("clip should succeed");
    assert_eq!(clip.video[0].time, Ticks::from_secs(1));
    assert_eq!(clip.audio.len(), 1);
    assert_eq!(clip.audio[0].time, Ticks::from_millis(1005));
    assert_eq!(clip.audio[0].data, Bytes::from_static(b"early-gop1"));
    // Verify clip holds shared Arc references rather than copying packets.
    assert!(Arc::strong_count(&clip.video[0]) >= 2);
    assert!(Arc::strong_count(&clip.audio[0]) >= 2);
}

#[test]
fn leading_non_keyframes_dropped_and_old_audio_pruned_on_first_keyframe() {
    let ring = PacketRing::new(Ticks::from_secs(5));
    ring.set_stream_info(sample_stream_info());

    // Push audio before any video keyframe, and leading non-keyframe video frames.
    ring.push(make_audio_packet(0, 64)); // t = 0.000s
    ring.push(make_audio_packet(10, 64)); // t = ~0.213s
    ring.push(make_audio_packet(60, 64)); // t = ~1.280s
    ring.push(make_video_packet(1, false, 200));
    ring.push(make_video_packet(2, false, 200));

    // Leading non-keyframes were dropped; only the 3 audio packets are present.
    assert_eq!(ring.stats().keyframes, 0);
    assert_eq!(ring.stats().packets, 3);
    assert_eq!(ring.stats().bytes, 192);

    // First video keyframe arrives at t = 1.000s (frame 60).
    ring.push(make_video_packet(60, true, 500));

    // Audio packets older than 1.000s (indices 0 and 10) must be pruned; index 60 stays.
    assert_ring_invariants(&ring, Ticks::from_secs(5), 1);
    assert_eq!(ring.stats().keyframes, 1);
    assert_eq!(ring.stats().packets, 2);
    assert_eq!(ring.stats().bytes, 564);

    // Audio pushed later that is older than front video keyframe is dropped immediately.
    ring.push(make_audio_packet(20, 64));
    assert_eq!(ring.stats().packets, 2);
    assert_eq!(ring.stats().bytes, 564);
}

#[test]
fn clip_stops_before_video_packet_after_press_with_b_frames() {
    let ring = PacketRing::new(Ticks::from_secs(5));
    ring.set_stream_info(sample_stream_info());

    // Decode order: IDR(t=0ms), P(t=50ms), B(t=17ms), B(t=33ms).
    let frames = [
        (0, 0, true, 0),
        (3, 1, false, 50),
        (1, 2, false, 17),
        (2, 3, false, 33),
    ];
    for (pts, dts, keyframe, ms) in frames {
        ring.push(Packet {
            stream: StreamKind::Video,
            data: Bytes::from(vec![1u8; 64]),
            pts,
            dts,
            duration: 1,
            keyframe,
            time: Ticks::from_millis(ms),
        });
    }

    // Pressing at 33ms stops at the P-frame (50ms > 33ms) so no dangling B-frames are returned.
    let clip = ring
        .clip(Ticks::from_millis(33), Ticks::from_secs(1))
        .expect("clip should succeed");
    assert_eq!(clip.video.len(), 1);
    assert_eq!(clip.video[0].pts, 0);
}

#[test]
fn wait_for_returns_true_immediately_when_already_present() {
    let ring = PacketRing::new(Ticks::from_secs(5));
    ring.push(make_video_packet(0, true, 64));
    ring.push(make_video_packet(60, true, 64));

    assert!(ring.wait_for(Ticks::from_secs(1), Duration::ZERO));
    assert!(ring.wait_for(Ticks::from_millis(500), Duration::ZERO));
}

#[test]
fn wait_for_returns_true_when_later_packet_arrives() {
    let ring = Arc::new(PacketRing::new(Ticks::from_secs(5)));
    ring.push(make_video_packet(0, true, 64));

    let producer_ring = Arc::clone(&ring);
    let target = video_time(120); // 2.0s
    let producer = thread::spawn(move || {
        thread::sleep(Duration::from_millis(30));
        // Push an audio packet at target first: wait_for must wait for VIDEO, not audio.
        producer_ring.push(Packet {
            stream: StreamKind::Audio,
            data: Bytes::from_static(b"audio"),
            pts: 96_000,
            dts: 96_000,
            duration: 1024,
            keyframe: true,
            time: target,
        });
        thread::sleep(Duration::from_millis(20));
        producer_ring.push(make_video_packet(120, true, 128));
    });

    let start = Instant::now();
    let arrived = ring.wait_for(target, Duration::from_secs(2));
    let elapsed = start.elapsed();

    producer.join().expect("producer thread panicked");
    assert!(arrived, "wait_for must return true when video arrives");
    assert!(
        elapsed >= Duration::from_millis(40),
        "wait_for woke up before video packet arrived ({elapsed:?})"
    );
    assert!(
        elapsed < Duration::from_secs(1),
        "wait_for took too long after video packet arrived ({elapsed:?})"
    );
}

#[test]
fn wait_for_returns_false_after_timeout() {
    let ring = Arc::new(PacketRing::new(Ticks::from_secs(5)));
    ring.push(make_video_packet(0, true, 64));

    let target = Ticks::from_secs(10);
    let producer_ring = Arc::clone(&ring);
    let producer = thread::spawn(move || {
        // Push audio past target and video before target: neither should satisfy wait_for.
        thread::sleep(Duration::from_millis(15));
        producer_ring.push(Packet {
            stream: StreamKind::Audio,
            data: Bytes::from_static(b"audio"),
            pts: 480_000,
            dts: 480_000,
            duration: 1024,
            keyframe: true,
            time: Ticks::from_secs(11),
        });
        producer_ring.push(make_video_packet(1, false, 64));
    });

    let timeout = Duration::from_millis(75);
    let start = Instant::now();
    let arrived = ring.wait_for(target, timeout);
    let elapsed = start.elapsed();

    producer.join().expect("producer thread panicked");
    assert!(!arrived, "wait_for must return false after timeout");
    assert!(
        elapsed >= Duration::from_millis(60),
        "wait_for returned too early ({elapsed:?})"
    );
    assert!(
        elapsed < Duration::from_millis(500),
        "wait_for blocked much longer than timeout ({elapsed:?})"
    );
}

#[test]
fn concurrent_producers_and_clip_loop_no_deadlock_or_broken_rules() {
    let clip_length = Ticks::from_secs(3);
    let ring = Arc::new(PacketRing::new(clip_length));
    ring.set_stream_info(sample_stream_info());

    let stop = Arc::new(AtomicBool::new(false));
    let watchdog_state = Arc::new((Mutex::new(false), Condvar::new()));

    // Watchdog fails the test if any thread deadlocks past 10 s.
    let wd_state = Arc::clone(&watchdog_state);
    let watchdog = thread::spawn(move || {
        let (lock, cvar) = &*wd_state;
        let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let (finished, wait_res) = cvar
            .wait_timeout_while(guard, Duration::from_secs(10), |done| !*done)
            .unwrap_or_else(|e| e.into_inner());
        if !*finished && wait_res.timed_out() {
            eprintln!("DEADLOCK DETECTED: concurrency test exceeded 10 s watchdog timeout");
            std::process::abort();
        }
    });

    let start = Instant::now();
    let run_duration = Duration::from_secs(2);
    // Keep video and audio timelines loosely coupled within ~250 ms so both streams
    // constantly race around GOP boundaries under real multithreaded contention.
    let video_head_ticks = Arc::new(AtomicI64::new(0));
    let audio_head_ticks = Arc::new(AtomicI64::new(0));
    let max_skew = Ticks::from_millis(250).0;

    // Video producer thread (60 fps virtual timeline, fast bursts to force many evictions).
    let video_ring = Arc::clone(&ring);
    let video_stop = Arc::clone(&stop);
    let v_head = Arc::clone(&video_head_ticks);
    let a_head_for_v = Arc::clone(&audio_head_ticks);
    let video_thread = thread::spawn(move || {
        let mut frame: i64 = 0;
        while !video_stop.load(Ordering::Relaxed) {
            let t = video_time(frame).0;
            if t - a_head_for_v.load(Ordering::Relaxed) > max_skew {
                thread::yield_now();
                continue;
            }
            let is_kf = frame % GOP_FRAMES == 0;
            let size = if is_kf { 512 } else { 128 };
            video_ring.push(make_video_packet(frame, is_kf, size));
            v_head.store(t, Ordering::Relaxed);
            frame += 1;
        }
        frame
    });

    // Audio producer thread (48 kHz / 1024 samples virtual timeline).
    let audio_ring = Arc::clone(&ring);
    let audio_stop = Arc::clone(&stop);
    let a_head = Arc::clone(&audio_head_ticks);
    let v_head_for_a = Arc::clone(&video_head_ticks);
    let audio_thread = thread::spawn(move || {
        let mut idx: i64 = 0;
        while !audio_stop.load(Ordering::Relaxed) {
            let t = audio_time(idx).0;
            if t - v_head_for_a.load(Ordering::Relaxed) > max_skew {
                thread::yield_now();
                continue;
            }
            audio_ring.push(make_audio_packet(idx, 96));
            a_head.store(t, Ordering::Relaxed);
            idx += 1;
        }
        idx
    });

    // Reader thread calling clip() in a loop for 2 s and validating every ClipPackets rule.
    let clip_ring = Arc::clone(&ring);
    let clip_stop = Arc::clone(&stop);
    let clip_thread = thread::spawn(move || {
        let mut ok_clips: u64 = 0;
        let mut ok_clips_with_audio: u64 = 0;
        let mut total_calls: u64 = 0;
        let mut step: i64 = 0;

        while start.elapsed() < run_duration {
            let stats = clip_ring.stats();
            assert!(
                stats.packets >= stats.keyframes,
                "stats.packets ({}) < stats.keyframes ({})",
                stats.packets,
                stats.keyframes
            );

            // Query around the current head of the ring using the latest video timestamp.
            let latest_video = clip_ring.lock().last_video_time;
            if let Some(press) = latest_video {
                let req_len = Ticks::from_secs(1 + (step % 3));
                step += 1;
                total_calls += 1;
                match clip_ring.clip(press, req_len) {
                    Ok(clip) => {
                        assert_clip_valid(&clip, press, req_len);
                        ok_clips += 1;
                        if !clip.audio.is_empty() {
                            ok_clips_with_audio += 1;
                        }
                    }
                    Err(RingError::Empty | RingError::NoKeyframeInWindow) => {}
                    Err(RingError::NoStreamInfo) => {
                        panic!("unexpected NoStreamInfo during concurrent clip");
                    }
                }
            } else {
                thread::yield_now();
            }
        }
        clip_stop.store(true, Ordering::Relaxed);
        (ok_clips, ok_clips_with_audio, total_calls)
    });

    let (ok_clips, ok_clips_with_audio, total_calls) =
        clip_thread.join().expect("clip thread panicked");
    stop.store(true, Ordering::Relaxed);
    let video_frames = video_thread.join().expect("video thread panicked");
    let audio_packets = audio_thread.join().expect("audio thread panicked");

    // Disarm watchdog cleanly.
    {
        let (lock, cvar) = &*watchdog_state;
        let mut done = lock.lock().unwrap_or_else(|e| e.into_inner());
        *done = true;
        cvar.notify_all();
    }
    watchdog.join().expect("watchdog thread panicked");

    assert!(
        video_frames > 120,
        "expected many video frames, got {video_frames}"
    );
    assert!(
        audio_packets > 100,
        "expected many audio packets, got {audio_packets}"
    );
    assert!(
        ok_clips > 100,
        "expected many valid clips during 2 s loop, got {ok_clips}/{total_calls}"
    );
    assert!(
        ok_clips_with_audio > 100,
        "expected concurrent clips to include audio, got {ok_clips_with_audio}/{ok_clips}"
    );

    // Final invariant check after all threads stopped.
    let total_kfs = ((video_frames - 1) / GOP_FRAMES + 1) as usize;
    assert_ring_invariants(&ring, clip_length, total_kfs);
}

#[test]
fn audio_without_video_keyframe_is_bounded_and_keeps_recent_packets() {
    let ring = PacketRing::new(Ticks::from_secs(30));
    ring.set_stream_info(sample_stream_info());

    // Push 10 minutes of 256 kbps AAC audio (~683 bytes per 1024-sample frame at 48 kHz)
    // with no video keyframe arriving.
    let packets_for_10_min = (10 * 60 * AUDIO_SAMPLE_RATE / AUDIO_FRAME_SAMPLES) + 1;
    let payload_size = 683;
    for idx in 0..packets_for_10_min {
        ring.push(make_audio_packet(idx, payload_size));
    }

    let stats = ring.stats();
    assert_eq!(stats.keyframes, 0);
    assert!(
        stats.bytes <= 100_000,
        "10 minutes of audio with no video leaked {} bytes (limit 100000)",
        stats.bytes
    );
    assert!(
        stats.bytes >= 50_000,
        "expected roughly 2 s of recent audio to be kept, got {} bytes",
        stats.bytes
    );

    // When the first video keyframe arrives 500 ms before the newest audio packet,
    // all audio at or after that keyframe must remain available for clipping.
    let newest_audio_time = audio_time(packets_for_10_min - 1);
    let first_kf_time = newest_audio_time - Ticks::from_millis(500);
    let first_kf_frame = 600 * VIDEO_FPS;
    ring.push(Packet {
        stream: StreamKind::Video,
        data: Bytes::from(vec![0xAB; 512]),
        pts: first_kf_frame,
        dts: first_kf_frame,
        duration: 1,
        keyframe: true,
        time: first_kf_time,
    });
    assert_ring_invariants(&ring, Ticks::from_secs(30), 1);

    let clip = ring
        .clip(newest_audio_time, Ticks::from_secs(5))
        .expect("clip should succeed after first keyframe");
    assert_eq!(clip.video.len(), 1);
    assert!(
        clip.audio.len() >= 20,
        "expected ~0.5 s of audio (~23 packets) at or after the first keyframe, got {}",
        clip.audio.len()
    );
    assert!(
        clip.audio.iter().all(|p| p.time >= first_kf_time),
        "audio older than first keyframe must be pruned"
    );
    assert_eq!(
        clip.audio.last().expect("non-empty audio").time,
        newest_audio_time
    );
}

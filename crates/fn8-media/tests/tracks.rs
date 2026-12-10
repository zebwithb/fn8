//! WP-A4 and WP-A6: the separate tracks file. Synthetic tones only.

use std::f64::consts::TAU;

use fn8_media::{
    BalanceRule, TrackGains, TrackRing, balance, balance_audio, decode_track, read_tracks,
    track_levels, write_tracks,
};
use fn8_types::Ticks;
use fn8_types::media::{
    AudioChunk, AudioCodec, AudioStreamInfo, ClipPackets, Packet, Rational, StreamInfo, StreamKind,
    VideoCodec, VideoStreamInfo,
};
use fn8_types::tracks::{TrackId, TrackInfo, tracks_path};

const T0: Ticks = Ticks::from_secs(1_000);
/// -12 dBFS.
const AMPLITUDE: f64 = 0.251_188_643;

/// Pushes `seconds` of a sine at `hz` (all channels) that starts at `start` into `ring`, in
/// 10 ms chunks as the capture gives them.
fn push_tone(ring: &TrackRing, id: TrackId, hz: f64, start: Ticks, seconds: u32) {
    let channels = id.channels();
    let frames_per_chunk = 480usize;
    for chunk in 0..(seconds as usize * 100) {
        let mut samples = Vec::with_capacity(frames_per_chunk * usize::from(channels));
        for n in 0..frames_per_chunk {
            let i = chunk * frames_per_chunk + n;
            let v = (AMPLITUDE * (TAU * hz * i as f64 / 48_000.0).sin()) as f32;
            samples.extend(std::iter::repeat_n(v, usize::from(channels)));
        }
        ring.push(
            id,
            &AudioChunk {
                time: start + Ticks::from_millis(chunk as i64 * 10),
                sample_rate: 48_000,
                channels,
                samples,
            },
        );
    }
}

#[test]
fn tracks_file_has_titled_tracks_gain_offsets_and_levels() {
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("Overwatch 2026-12-05 21-30-33.mp4");
    let out = tracks_path(&clip);

    let ring = TrackRing::new(Ticks::from_secs(30));
    push_tone(&ring, TrackId::Game, 440.0, T0, 4);
    // Discord starts 50 ms after time zero.
    push_tone(
        &ring,
        TrackId::Discord,
        1_000.0,
        T0 + Ticks::from_millis(50),
        4,
    );
    push_tone(&ring, TrackId::Mic, 2_500.0, T0, 4);

    let tracks = ring.clip(T0, T0 + Ticks::from_secs(10));
    let gains = TrackGains::mix_only(3.5)
        .with_track(TrackId::Game, 28.4)
        .with_track(TrackId::Mic, -12.114);
    let written = write_tracks(&tracks, T0, gains, &out).unwrap().unwrap();
    assert!(out.is_file());
    assert!(!out.with_extension("m4a.part").exists());
    assert_eq!(written.bytes, std::fs::metadata(&out).unwrap().len());
    let expected = vec![
        TrackInfo::new(TrackId::Game, 2),
        TrackInfo::new(TrackId::Discord, 2),
        TrackInfo::new(TrackId::Mic, 1),
    ];
    assert_eq!(written.tracks, expected);
    // 4 s at 96 + 96 + 64 kbps is about 128 kB.
    assert!(written.bytes < 200_000, "{} bytes", written.bytes);

    let info = read_tracks(&out).unwrap();
    assert_eq!(info.tracks, expected);
    // The gains of WP-A8: the mix, each track with a key, the total of each track.
    assert!((info.gains.mix_db() - 3.5).abs() < 1e-9);
    assert_eq!(info.gains.track_db(TrackId::Game), Some(28.4));
    assert_eq!(info.gains.track_db(TrackId::Mic), Some(-12.11));
    assert_eq!(info.gains.track_db(TrackId::Discord), None);
    assert!((info.gains.total_db(TrackId::Game) - 31.9).abs() < 1e-9);
    assert!((info.gains.total_db(TrackId::Discord) - 3.5).abs() < 1e-9);
    let ms = info.duration.as_millis();
    assert!((4_000..=4_100).contains(&ms), "duration {ms} ms");

    let game = decode_track(&out, TrackId::Game).unwrap();
    assert_eq!(game.start, Ticks::ZERO);
    assert_eq!(game.info.channels, 2);
    let discord = decode_track(&out, TrackId::Discord).unwrap();
    let offset_ms = discord.start.as_secs_f64() * 1e3;
    assert!(
        (offset_ms - 50.0).abs() < 1.0,
        "Discord starts at {offset_ms} ms"
    );
    let mic = decode_track(&out, TrackId::Mic).unwrap();
    assert_eq!(mic.info.channels, 1);
    assert!(mic.samples.len() >= 4 * 48_000);

    // Acceptance 7: a tone at -12 dBFS reads as a peak of -12 dB within 0.5 dB.
    let columns = track_levels(&out, TrackId::Game, 40).unwrap();
    assert_eq!(columns.len(), 40);
    for (i, &(peak, rms)) in columns.iter().enumerate().skip(1).take(38) {
        assert!((peak + 12.0).abs() <= 0.5, "column {i}: peak {peak} dB");
        // A sine has an RMS 3.01 dB below its peak.
        assert!((rms + 15.01).abs() <= 0.5, "column {i}: rms {rms} dB");
    }
    let mic_columns = track_levels(&out, TrackId::Mic, 10).unwrap();
    for &(peak, _) in &mic_columns[1..9] {
        assert!((peak + 12.0).abs() <= 0.5, "mic peak {peak} dB");
    }
    assert!(track_levels(&out, TrackId::Game, 0).unwrap().is_empty());
}

#[test]
fn sound_before_time_zero_is_dropped_gaps_are_silence_and_no_sound_writes_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("a.tracks.m4a");
    let ring = TrackRing::new(Ticks::from_secs(30));
    push_tone(&ring, TrackId::Game, 440.0, T0, 2);
    let tracks = ring.clip(T0, T0 + Ticks::from_secs(10));

    // Time zero after all sound: nothing to write.
    assert_eq!(
        write_tracks(
            &tracks,
            T0 + Ticks::from_secs(5),
            TrackGains::default(),
            &out
        )
        .unwrap(),
        None
    );
    assert!(!out.exists());

    // Time zero 1 s in: the track starts at 0 and lasts about 1 s.
    let written = write_tracks(
        &tracks,
        T0 + Ticks::from_secs(1),
        TrackGains::default(),
        &out,
    )
    .unwrap()
    .unwrap();
    assert_eq!(written.tracks, vec![TrackInfo::new(TrackId::Game, 2)]);
    let game = decode_track(&out, TrackId::Game).unwrap();
    assert!(
        game.start < Ticks::from_millis(22),
        "start {:?}",
        game.start
    );
    let seconds = game.samples.len() as f64 / 2.0 / 48_000.0;
    assert!((0.95..1.1).contains(&seconds), "{seconds} s");
    assert!(read_tracks(&out).unwrap().gains.mix_db().abs() < 1e-9);
    assert!(matches!(
        decode_track(&out, TrackId::Mic),
        Err(fn8_media::MediaError::TrackNotFound { .. })
    ));

    // The sound stops for 1 s (an audio restart) and comes back: the gap is silence and the
    // sound after it stays in time. The clip ends at 3.5 s.
    push_tone(&ring, TrackId::Game, 440.0, T0 + Ticks::from_secs(3), 2);
    let tracks = ring.clip(T0, T0 + Ticks::from_millis(3_500));
    write_tracks(&tracks, T0, TrackGains::default(), &out)
        .unwrap()
        .unwrap();
    let game = decode_track(&out, TrackId::Game).unwrap();
    let left: Vec<f32> = game.samples.iter().step_by(2).copied().collect();
    let seconds = left.len() as f64 / 48_000.0;
    assert!((3.5..3.55).contains(&seconds), "{seconds} s");
    let peak = |from: f64, to: f64| {
        left[(from * 48_000.0) as usize..(to * 48_000.0) as usize]
            .iter()
            .fold(0f32, |m, v| m.max(v.abs()))
    };
    assert!(peak(2.1, 2.9) < 0.001, "the gap is not silent");
    assert!((peak(3.1, 3.4) - AMPLITUDE as f32).abs() < 0.02);
    assert!((peak(1.1, 1.9) - AMPLITUDE as f32).abs() < 0.02);
}

/// The power of `hz` in channel 0 of `samples` with `channels` channels (Goertzel).
fn power(samples: &[f32], channels: usize, hz: f64) -> f64 {
    let k = 2.0 * (TAU * hz / 48_000.0).cos();
    let (mut s1, mut s2) = (0.0f64, 0.0f64);
    for &x in samples.iter().step_by(channels) {
        let s0 = f64::from(x) + k * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    s1 * s1 + s2 * s2 - k * s1 * s2
}

/// WP-A6 acceptance 1 and 5 (file level): the Music track sits between Discord and the
/// microphone, and a file without it (written before WP-A6) still reads by title.
#[test]
fn music_is_the_third_track_and_old_files_read_by_title() {
    let dir = tempfile::tempdir().unwrap();
    let tones = [
        (TrackId::Mic, 2_500.0),
        (TrackId::Music, 1_600.0),
        (TrackId::Game, 440.0),
        (TrackId::Discord, 1_000.0),
    ];
    let ring = TrackRing::new(Ticks::from_secs(30));
    // Pushed in another order than the file order.
    for (id, hz) in tones {
        push_tone(&ring, id, hz, T0, 2);
    }
    let out = dir.path().join("Four.tracks.m4a");
    let written = write_tracks(
        &ring.clip(T0, T0 + Ticks::from_secs(2)),
        T0,
        TrackGains::default(),
        &out,
    )
    .unwrap()
    .unwrap();
    let four: Vec<TrackInfo> = TrackId::ALL
        .iter()
        .map(|&id| TrackInfo::new(id, id.channels()))
        .collect();
    assert_eq!(written.tracks, four);
    assert_eq!(read_tracks(&out).unwrap().tracks, four);
    for (id, hz) in tones {
        let track = decode_track(&out, id).unwrap();
        let channels = usize::from(track.info.channels);
        let window = &track.samples[24_000 * channels..72_000 * channels];
        let own = power(window, channels, hz);
        for (_, other) in tones.iter().filter(|(other, _)| *other != id) {
            assert!(
                power(window, channels, *other) < own * 1e-3,
                "{id:?} holds {other} Hz"
            );
        }
    }
    assert_eq!(track_levels(&out, TrackId::Music, 4).unwrap().len(), 4);

    // A file of WP-A4: Game, Discord, Mic. The microphone is the third track in it.
    let old_ring = TrackRing::new(Ticks::from_secs(30));
    for (id, hz) in tones.iter().filter(|(id, _)| *id != TrackId::Music) {
        push_tone(&old_ring, *id, *hz, T0, 2);
    }
    let old = dir.path().join("Three.tracks.m4a");
    write_tracks(
        &old_ring.clip(T0, T0 + Ticks::from_secs(2)),
        T0,
        TrackGains::mix_only(2.0),
        &old,
    )
    .unwrap()
    .unwrap();
    let file = read_tracks(&old).unwrap();
    assert_eq!(
        file.tracks,
        vec![
            TrackInfo::new(TrackId::Game, 2),
            TrackInfo::new(TrackId::Discord, 2),
            TrackInfo::new(TrackId::Mic, 1),
        ]
    );
    // WP-A8 test 18: a file without the key of a track (each file from before WP-A8) gives
    // each track the gain 0 and the total of the mix gain alone.
    for id in TrackId::ALL {
        assert_eq!(file.gains.track_db(id), None);
        assert_eq!(file.gains.total_db(id), 2.0);
    }
    let mic = decode_track(&old, TrackId::Mic).unwrap();
    assert_eq!(mic.info.channels, 1);
    let window = &mic.samples[24_000..72_000];
    assert!(power(window, 1, 2_500.0) > power(window, 1, 1_600.0) * 1e3);
    assert!(matches!(
        decode_track(&old, TrackId::Music),
        Err(fn8_media::MediaError::TrackNotFound { .. })
    ));
}

fn push_constant(ring: &TrackRing, id: TrackId, value: f32, start: Ticks, millis: usize) {
    let channels = id.channels();
    let frames_per_chunk = 480usize;
    let chunks = millis / 10;
    let samples = vec![value; frames_per_chunk * usize::from(channels)];
    for chunk in 0..chunks {
        ring.push(
            id,
            &AudioChunk {
                time: start + Ticks::from_millis(chunk as i64 * 10),
                sample_rate: 48_000,
                channels,
                samples: samples.clone(),
            },
        );
    }
}

fn push_tone_ms(ring: &TrackRing, id: TrackId, hz: f64, start: Ticks, millis: usize) {
    let channels = id.channels();
    let frames_per_chunk = 480usize;
    let chunks = millis / 10;
    for chunk in 0..chunks {
        let mut samples = Vec::with_capacity(frames_per_chunk * usize::from(channels));
        for n in 0..frames_per_chunk {
            let i = chunk * frames_per_chunk + n;
            let v = (AMPLITUDE * (TAU * hz * i as f64 / 48_000.0).sin()) as f32;
            samples.extend(std::iter::repeat_n(v, usize::from(channels)));
        }
        ring.push(
            id,
            &AudioChunk {
                time: start + Ticks::from_millis(chunk as i64 * 10),
                sample_rate: 48_000,
                channels,
                samples,
            },
        );
    }
}

/// WP-PF1 finding 7: silent blocks store a frame count instead of zero samples, while
/// `write_tracks`, `balance`, and `balance_audio` give the exact same bytes as PCM zero blocks.
#[test]
fn silent_blocks_use_zero_sample_bytes_and_match_pcm_zeros_byte_for_byte() {
    // 1. 35 s of silence across all 4 default tracks stores 0 sample bytes.
    let silent_ring = TrackRing::new(Ticks::from_secs(35));
    for id in TrackId::ALL {
        push_constant(&silent_ring, id, 0.0, T0, 35_000);
    }
    assert_eq!(silent_ring.bytes(), 0);
    let silent_clip = silent_ring.clip(T0, T0 + Ticks::from_secs(35));
    assert_eq!(silent_clip.tracks.len(), TrackId::ALL.len());

    // 2. Compare exact 0.0 (compacted into Silence blocks) against 1e-9 (rounds to 0i16 inside
    // Pcm blocks) across mixed silence/tone transitions, gaps, and an all-silent track.
    let fill = |ring: &TrackRing, zero_sample: f32| {
        // Game: tone -> silence -> gap (200 ms) -> tone.
        push_tone_ms(ring, TrackId::Game, 440.0, T0, 1_200);
        push_constant(
            ring,
            TrackId::Game,
            zero_sample,
            T0 + Ticks::from_millis(1_200),
            600,
        );
        push_tone_ms(
            ring,
            TrackId::Game,
            440.0,
            T0 + Ticks::from_millis(2_000),
            1_500,
        );

        // Discord: silence -> tone -> silence (crosses 1 s block boundaries).
        push_constant(ring, TrackId::Discord, zero_sample, T0, 500);
        push_tone_ms(
            ring,
            TrackId::Discord,
            1_000.0,
            T0 + Ticks::from_millis(500),
            1_500,
        );
        push_constant(
            ring,
            TrackId::Discord,
            zero_sample,
            T0 + Ticks::from_millis(2_000),
            1_500,
        );

        // Music: completely silent for the entire clip.
        push_constant(ring, TrackId::Music, zero_sample, T0, 3_500);

        // Mic (mono): tone then long silence.
        push_tone_ms(ring, TrackId::Mic, 2_500.0, T0, 500);
        push_constant(
            ring,
            TrackId::Mic,
            zero_sample,
            T0 + Ticks::from_millis(500),
            3_000,
        );
    };

    let compact = TrackRing::new(Ticks::from_secs(35));
    let pcm_zeros = TrackRing::new(Ticks::from_secs(35));
    fill(&compact, 0.0);
    fill(&pcm_zeros, 1e-9);

    assert!(
        compact.bytes() < pcm_zeros.bytes(),
        "compact ({}) should use fewer bytes than pcm_zeros ({})",
        compact.bytes(),
        pcm_zeros.bytes()
    );

    let origin = T0 + Ticks::from_millis(250);
    let end = T0 + Ticks::from_millis(3_250);
    let clip_compact = compact.clip(origin, end);
    let clip_pcm = pcm_zeros.clip(origin, end);

    let dir = tempfile::tempdir().unwrap();
    let out_compact = dir.path().join("compact.tracks.m4a");
    let out_pcm = dir.path().join("pcm.tracks.m4a");
    let gains = TrackGains::mix_only(1.5).with_track(TrackId::Game, 2.0);
    let written_compact = write_tracks(&clip_compact, origin, gains, &out_compact)
        .unwrap()
        .unwrap();
    let written_pcm = write_tracks(&clip_pcm, origin, gains, &out_pcm)
        .unwrap()
        .unwrap();
    assert_eq!(written_compact, written_pcm);
    assert_eq!(
        std::fs::read(&out_compact).unwrap(),
        std::fs::read(&out_pcm).unwrap(),
        ".tracks.m4a must be byte-for-byte identical"
    );

    let rule = BalanceRule::default();
    let frames = 3 * 48_000;
    let balanced_compact = balance(&clip_compact.sources(origin), 48_000, frames, &rule).unwrap();
    let balanced_pcm = balance(&clip_pcm.sources(origin), 48_000, frames, &rule).unwrap();
    assert_eq!(balanced_compact.report, balanced_pcm.report);
    assert_eq!(balanced_compact.mix, balanced_pcm.mix);

    let make_clip = || ClipPackets {
        info: StreamInfo {
            video: VideoStreamInfo {
                codec: VideoCodec::H264,
                width: 1920,
                height: 1080,
                fps: Rational::new(60, 1),
                time_base: Rational::new(1, 60),
                extradata: bytes::Bytes::from_static(&[1, 2, 3, 4]),
                bitrate: 5_000_000,
            },
            audio: Some(AudioStreamInfo {
                codec: AudioCodec::AacLc,
                sample_rate: 48_000,
                channels: 2,
                time_base: Rational::new(1, 48_000),
                extradata: bytes::Bytes::from_static(&[0x11, 0x90]),
                bitrate: 256_000,
            }),
        },
        video: vec![
            std::sync::Arc::new(Packet {
                stream: StreamKind::Video,
                data: bytes::Bytes::from_static(&[0; 16]),
                pts: 0,
                dts: 0,
                duration: 1,
                keyframe: true,
                time: origin,
            }),
            std::sync::Arc::new(Packet {
                stream: StreamKind::Video,
                data: bytes::Bytes::from_static(&[0; 16]),
                pts: 180,
                dts: 180,
                duration: 1,
                keyframe: false,
                time: end,
            }),
        ],
        audio: Vec::new(),
    };

    let mut pkt_compact = make_clip();
    let mut pkt_pcm = make_clip();
    let outcome_compact = balance_audio(&mut pkt_compact, &clip_compact, &rule).unwrap();
    let outcome_pcm = balance_audio(&mut pkt_pcm, &clip_pcm, &rule).unwrap();
    assert_eq!(outcome_compact, outcome_pcm);
    assert_eq!(pkt_compact.audio.len(), pkt_pcm.audio.len());
    for (a, b) in pkt_compact.audio.iter().zip(pkt_pcm.audio.iter()) {
        assert_eq!(a.pts, b.pts);
        assert_eq!(a.dts, b.dts);
        assert_eq!(a.duration, b.duration);
        assert_eq!(a.time, b.time);
        assert_eq!(a.data, b.data, "balanced clip AAC packet bytes must match");
    }
}

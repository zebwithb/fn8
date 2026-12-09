//! WP-A8: `Balance` on tracks files and on the track ring. Sound made by code only, with
//! fixed seeds: no sound device, no file of a user.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use fn8_media::{
    AacEncoder, BalanceRule, ClipTracks, SourcePcm, TrackGains, TrackRing, balance, balance_audio,
    decode_track, read_tracks, write_tracks,
};
use fn8_types::Ticks;
use fn8_types::media::{
    AudioChunk, ClipPackets, Rational, StreamInfo, VideoCodec, VideoStreamInfo,
};
use fn8_types::tracks::TrackId;

const SR: u32 = 48_000;
const T0: Ticks = Ticks::from_secs(1_000);

/// A fixed-seed noise source (xorshift64*), values in -1..1.
struct Noise(u64);

impl Noise {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let x = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (x >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    }
}

/// The frame at `seconds`.
fn at(seconds: f64) -> usize {
    (seconds * f64::from(SR)).round() as usize
}

/// One track of a test clip: its source, its start after time zero in seconds, and its
/// samples (interleaved, the channels of the source).
struct Track {
    id: TrackId,
    start: f64,
    samples: Vec<f32>,
}

/// `seconds` of noise at `amp` for `id` on each frame where `on(frame)` holds, digital
/// silence on the other frames.
fn noise(id: TrackId, seconds: f64, amp: f32, seed: u64, on: impl Fn(usize) -> bool) -> Track {
    let mut rng = Noise(seed);
    let channels = usize::from(id.channels());
    let mut samples = Vec::with_capacity(at(seconds) * channels);
    for f in 0..at(seconds) {
        for _ in 0..channels {
            samples.push(if on(f) { amp * rng.unit() } else { 0.0 });
        }
    }
    Track {
        id,
        start: 0.0,
        samples,
    }
}

/// Bursts: `on` seconds of sound at the start of each second, from `phase` seconds on.
fn bursts(on: f64, phase: f64) -> impl Fn(usize) -> bool {
    move |f| {
        let t = f as f64 / f64::from(SR) + phase;
        t.rem_euclid(1.0) < on
    }
}

/// Adds a click of 1 sample at `level` at 0.25 s of each second.
fn clicks(mut track: Track, level: f32) -> Track {
    let channels = usize::from(track.id.channels());
    let frames = track.samples.len() / channels;
    let mut f = at(0.25);
    while f < frames {
        track.samples[f * channels..(f + 1) * channels].fill(level);
        f += at(1.0);
    }
    track
}

/// The 6 reference clips of test 7, 10 s each.
fn vectors() -> Vec<(&'static str, Vec<Track>)> {
    let ten = 10.0;
    // A track that starts 3 s late, silent in its first and its last 0.5 s. The reference
    // starts each decoded track at 0; with silent ends the blocks of the meter at the start
    // of this track (Rust) and at its end (the reference) hold the same sound.
    let late = Track {
        start: 3.0,
        ..noise(TrackId::Discord, 7.0, 0.06, 61, |f| {
            (at(0.5)..at(6.5)).contains(&f) && bursts(0.6, 0.0)(f)
        })
    };
    vec![
        (
            "v1-quiet-game-loud-voices",
            vec![
                noise(TrackId::Game, ten, 0.002, 11, bursts(0.5, 0.0)),
                noise(TrackId::Discord, ten, 0.08, 12, bursts(0.6, 0.0)),
                noise(TrackId::Mic, ten, 0.03, 13, bursts(0.7, 0.5)),
            ],
        ),
        (
            "v2-game-alone",
            vec![noise(TrackId::Game, ten, 0.006, 21, bursts(0.7, 0.0))],
        ),
        (
            "v3-mic-alone",
            vec![noise(TrackId::Mic, ten, 0.02, 31, bursts(0.6, 0.2))],
        ),
        (
            "v4-no-real-sound",
            vec![
                noise(TrackId::Game, ten, 0.003, 41, bursts(0.5, 0.0)),
                noise(TrackId::Discord, ten, 0.06, 42, bursts(0.6, 0.3)),
                noise(TrackId::Music, ten, 0.01, 43, |_| true),
                noise(TrackId::Mic, ten, 0.03, 44, |f| {
                    (at(4.0)..at(4.2)).contains(&f)
                }),
            ],
        ),
        (
            "v5-steps",
            vec![
                clicks(noise(TrackId::Game, ten, 0.002, 51, bursts(0.5, 0.0)), 0.04),
                noise(TrackId::Discord, ten, 0.05, 52, bursts(0.6, 0.5)),
            ],
        ),
        (
            "v6-late-track",
            vec![
                noise(TrackId::Game, ten, 0.003, 62, bursts(0.5, 0.0)),
                late,
                noise(TrackId::Mic, ten, 0.02, 63, bursts(0.7, 0.5)),
            ],
        ),
    ]
}

/// Pushes the tracks into a track ring in chunks of 10 ms, as the capture does.
fn ring_of(tracks: &[Track]) -> TrackRing {
    let ring = TrackRing::new(Ticks::from_secs(200));
    for track in tracks {
        let channels = usize::from(track.id.channels());
        let start = T0 + Ticks::from_millis((track.start * 1000.0).round() as i64);
        for (i, chunk) in track.samples.chunks(480 * channels).enumerate() {
            ring.push(
                track.id,
                &AudioChunk {
                    time: start + Ticks::from_millis(i as i64 * 10),
                    sample_rate: SR,
                    channels: track.id.channels(),
                    samples: chunk.to_vec(),
                },
            );
        }
    }
    ring
}

/// Writes the tracks file of `tracks` (10 s from `T0`, no gain) to `out`.
fn write_vector(tracks: &[Track], out: &Path) {
    let ring = ring_of(tracks);
    write_tracks(
        &ring.clip(T0, T0 + Ticks::from_secs(10)),
        T0,
        TrackGains::default(),
        out,
    )
    .unwrap()
    .expect("the tracks have sound");
}

/// The Rust rule on the decoded tracks of the tracks file `path`, each track at its start.
/// The window ends at the end of the longest track.
fn balance_file(path: &Path) -> fn8_media::BalanceReport {
    let file = read_tracks(path).unwrap();
    let decoded: Vec<_> = file
        .tracks
        .iter()
        .map(|t| decode_track(path, t.id).unwrap())
        .collect();
    let sources: Vec<SourcePcm<'_>> = decoded
        .iter()
        .map(|t| SourcePcm::from_decoded(t, Ticks::ZERO))
        .collect();
    let frames = decoded
        .iter()
        .map(|t| {
            let start =
                (t.start.0 as i128 * i128::from(SR) / i128::from(Ticks::PER_SECOND)) as usize;
            start + t.samples.len() / usize::from(t.info.channels)
        })
        .max()
        .unwrap();
    balance(&sources, SR, frames, &BalanceRule::default())
        .unwrap()
        .report
}

/// The numbers of the reference for one clip: each source (real sound, gain in dB), the
/// steps and the loudness of the result.
struct Expected {
    name: &'static str,
    sources: &'static [(TrackId, bool, f64)],
    steps: u32,
    lufs: f64,
}

/// The numbers of the private reference (`reference.py` of the integrator, the rule that the
/// owner heard) on the tracks files of [`vectors`]. Made by:
///
/// ```text
/// cargo test -p fn8-media --test balance -- --ignored write_reference_vectors
/// python -B reference.py scratch/a8/vectors/v1-quiet-game-loud-voices.tracks.m4a ... v6-late-track.tracks.m4a
/// ```
///
/// The reference pads each decoded track at its end and starts each at 0; `v6` (a track that
/// starts 3 s late) is periodic with 1 s, so the place of its late track does not change the
/// numbers beyond the tolerances.
const EXPECTED: &[Expected] = &[
    Expected {
        name: "v1-quiet-game-loud-voices",
        sources: &[
            (TrackId::Game, true, 30.0000),
            (TrackId::Discord, true, 3.9905),
            (TrackId::Mic, true, 12.2823),
        ],
        steps: 0,
        lufs: -16.0000,
    },
    Expected {
        name: "v2-game-alone",
        sources: &[(TrackId::Game, true, 26.1156)],
        steps: 0,
        lufs: -16.0000,
    },
    Expected {
        name: "v3-mic-alone",
        sources: &[(TrackId::Mic, true, 15.8996)],
        steps: 0,
        lufs: -16.0000,
    },
    Expected {
        name: "v4-no-real-sound",
        sources: &[
            (TrackId::Game, true, 30.0000),
            (TrackId::Discord, true, 6.7175),
            (TrackId::Music, false, 0.0000),
            (TrackId::Mic, false, 0.0000),
        ],
        steps: 0,
        lufs: -16.0000,
    },
    Expected {
        name: "v5-steps",
        sources: &[
            (TrackId::Game, true, 30.0000),
            (TrackId::Discord, true, 8.2319),
        ],
        steps: 4,
        lufs: -20.0000,
    },
    Expected {
        name: "v6-late-track",
        sources: &[
            (TrackId::Game, true, 30.0000),
            (TrackId::Discord, true, 6.9411),
            (TrackId::Mic, true, 15.7401),
        ],
        steps: 0,
        lufs: -16.0000,
    },
];

/// Writes the tracks files of [`vectors`] into `scratch/a8/vectors` of the checkout (ignored
/// by git), for the reference.
#[test]
#[ignore = "makes the input files of the reference; run it only to make new numbers"]
fn write_reference_vectors() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/a8/vectors");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, tracks) in vectors() {
        write_vector(&tracks, &dir.join(format!("{name}.tracks.m4a")));
    }
}

/// Test 7: the Rust rule on the decoded tracks of the reference clips gives the numbers of
/// the reference: the same test for real sound for each source, each gain within 0.05 dB,
/// the same count of steps, the loudness of the result within 0.1 LU.
#[test]
fn the_rule_gives_the_numbers_of_the_reference() {
    let dir = tempfile::tempdir().unwrap();
    let all = vectors();
    assert_eq!(all.len(), EXPECTED.len());
    let (mut worst_gain, mut worst_lufs) = (0f64, 0f64);
    for ((name, tracks), want) in all.iter().zip(EXPECTED) {
        assert_eq!(*name, want.name);
        let path = dir.path().join(format!("{name}.tracks.m4a"));
        write_vector(tracks, &path);
        let r = balance_file(&path);
        println!("{name}: {r}");
        assert_eq!(r.sources.len(), want.sources.len(), "{name}");
        for (s, &(id, real, gain)) in r.sources.iter().zip(want.sources) {
            assert_eq!((s.id, s.real), (id, real), "{name}: {s:?}");
            assert!(
                (s.gain_db - gain).abs() <= 0.05,
                "{name}: {s:?}, want {gain}"
            );
            worst_gain = worst_gain.max((s.gain_db - gain).abs());
        }
        assert_eq!(r.mix.steps, want.steps, "{name}");
        let lufs = r.mix.lufs.unwrap();
        assert!(
            (lufs - want.lufs).abs() <= 0.1,
            "{name}: {lufs} want {}",
            want.lufs
        );
        worst_lufs = worst_lufs.max((lufs - want.lufs).abs());
    }
    println!("largest difference: gain {worst_gain:.4} dB, result loudness {worst_lufs:.4} LU");
}

/// A clip window with live sound: AAC packets at 256 kbps from `T0` for `seconds`.
fn live_clip(seconds: f64) -> ClipPackets {
    let mut encoder = AacEncoder::new(SR, 2, 256_000).unwrap();
    let mut rng = Noise(5);
    let samples: Vec<f32> = (0..at(seconds) * 2).map(|_| 0.01 * rng.unit()).collect();
    let mut packets = encoder
        .encode(&AudioChunk {
            time: T0,
            sample_rate: SR,
            channels: 2,
            samples,
        })
        .unwrap();
    packets.extend(encoder.flush().unwrap());
    ClipPackets {
        info: StreamInfo {
            video: VideoStreamInfo {
                codec: VideoCodec::H264,
                width: 320,
                height: 240,
                fps: Rational::new(30, 1),
                time_base: Rational::new(1, 30),
                extradata: Default::default(),
                bitrate: 800_000,
            },
            audio: Some(encoder.info()),
        },
        video: Vec::new(),
        audio: packets.into_iter().map(Arc::new).collect(),
    }
}

/// Test 4 at a save: with digital silence on each track the clip keeps its live packets.
/// With sound the clip gets new packets on the time of the live sound, and the tracks stay.
#[test]
fn a_save_keeps_the_live_sound_when_the_rule_changes_nothing() {
    let silent: Vec<Track> = TrackId::ALL
        .into_iter()
        .map(|id| noise(id, 3.0, 0.0, 1, |_| false))
        .collect();
    let ring = ring_of(&silent);
    let tracks = ring.clip(T0, T0 + Ticks::from_secs(3));
    let mut clip = live_clip(3.0);
    let before = clip.audio.clone();
    let outcome = balance_audio(&mut clip, &tracks, &BalanceRule::default())
        .unwrap()
        .unwrap();
    assert!(!outcome.applied && outcome.report.changes_nothing());
    assert!(
        clip.audio
            .iter()
            .zip(&before)
            .all(|(a, b)| Arc::ptr_eq(a, b))
    );
    assert_eq!(clip.audio.len(), before.len());
    // No track: the rule does not run.
    let mut clip = live_clip(3.0);
    assert_eq!(
        balance_audio(&mut clip, &ClipTracks::default(), &BalanceRule::default()).unwrap(),
        None
    );

    let loud = vec![noise(TrackId::Game, 3.0, 0.002, 2, bursts(0.5, 0.0))];
    let ring = ring_of(&loud);
    let tracks = ring.clip(T0, T0 + Ticks::from_secs(3));
    let mut clip = live_clip(3.0);
    let outcome = balance_audio(&mut clip, &tracks, &BalanceRule::default())
        .unwrap()
        .unwrap();
    assert!(outcome.applied);
    assert_eq!(outcome.report.gain_db(TrackId::Game), Some(30.0));
    assert_eq!(clip.audio.len(), before.len());
    for (new, old) in clip.audio.iter().zip(&before) {
        assert_eq!(new.time, old.time);
    }
    assert!(
        clip.audio
            .iter()
            .zip(&before)
            .any(|(a, b)| a.data != b.data)
    );
}

/// The ring starts a new block each second. A block that starts less than 1 frame from the
/// end of the block before it follows that block with no gap in the new mix: the mix of a
/// ring whose block times differ by a part of a frame is the mix of a ring with exact
/// times, sample for sample. With each block at its own nearest frame, the second block
/// here (0.45 and 0.55 of a frame after a whole frame) starts 1 frame late.
#[test]
fn a_block_that_follows_within_a_frame_leaves_no_hole_in_the_mix() {
    let game = noise(TrackId::Game, 2.0, 0.05, 81, |_| true);
    // The time of each of the 2 chunks of 1 s, in ticks of 100 ns after its whole second.
    let mix = |offsets: [i64; 2]| {
        let ring = TrackRing::new(Ticks::from_secs(200));
        for (i, (chunk, offset)) in game.samples.chunks(at(1.0) * 2).zip(offsets).enumerate() {
            ring.push(
                TrackId::Game,
                &AudioChunk {
                    time: T0 + Ticks::from_secs(i as i64) + Ticks(offset),
                    sample_rate: SR,
                    channels: 2,
                    samples: chunk.to_vec(),
                },
            );
        }
        let tracks = ring.clip(T0, T0 + Ticks::from_secs(3));
        let sources = tracks.sources(T0);
        assert_eq!(sources[0].parts.len(), 2, "1 block for each second");
        let balanced = balance(&sources, SR, at(2.0), &BalanceRule::default()).unwrap();
        (sources[0].parts[1].at, balanced.mix)
    };
    let (exact_at, exact) = mix([0, 0]);
    let (moved_at, moved) = mix([94, 115]);
    assert_eq!((exact_at, moved_at), (48_000, 48_000));
    assert!(
        moved == exact,
        "the mix has a hole or a shift at the block border"
    );
}

/// 30 s of the 4 sources of a game clip in the track ring: a quiet game with a click each
/// second (+30 dB; the clicks make the rule take steps), voices of friends, music, the
/// microphone.
fn game_clip_ring(seconds: f64) -> TrackRing {
    ring_of(&[
        clicks(
            noise(TrackId::Game, seconds, 0.002, 71, bursts(0.5, 0.0)),
            0.04,
        ),
        noise(TrackId::Discord, seconds, 0.06, 72, bursts(0.6, 0.3)),
        noise(TrackId::Music, seconds, 0.004, 73, bursts(0.8, 0.1)),
        noise(TrackId::Mic, seconds, 0.03, 74, bursts(0.7, 0.6)),
    ])
}

/// Test 21: the time of the rule alone (no encode) on 30 s with 4 tracks from the 16-bit
/// ring. It is not a limit; the document guessed 20 to 50 ms. Run it in a release build.
#[test]
#[ignore = "measurement: run in a release build"]
fn measure_rule_time_30s_4_tracks() {
    let ring = game_clip_ring(30.0);
    let tracks = ring.clip(T0, T0 + Ticks::from_secs(30));
    let sources = tracks.sources(T0);
    let mut times = Vec::new();
    let mut last = None;
    for _ in 0..5 {
        let started = Instant::now();
        let out = balance(&sources, SR, at(30.0), &BalanceRule::default()).unwrap();
        times.push(started.elapsed());
        last = Some(out.report);
    }
    times.sort();
    println!(
        "the rule alone, 30 s, 4 tracks: median {:.1} ms (runs {:?}) | {}",
        times[2].as_secs_f64() * 1e3,
        times
            .iter()
            .map(|t| (t.as_secs_f64() * 1e4).round() / 10.0)
            .collect::<Vec<_>>(),
        last.unwrap()
    );
}

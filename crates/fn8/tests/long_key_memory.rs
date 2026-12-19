//! WP-MD1, the memory of the long key: the extra memory of the rings with
//! `clip.long_seconds` = 120 and 300 at the default profile (Fluid, 20 MB, 30 s clips), for
//! the packet ring and the track ring separately. No GPU, no capture, no audio device: the
//! rings get made-up packets at the bitrate of the budget, and the track ring 16-bit PCM.
#![cfg(windows)]

use std::mem::size_of;
use std::path::{Path, PathBuf};

use fn8::cli::Args;
use fn8::recorder::ring_lengths;
use fn8::settings::{RunSettings, resolve};
use fn8_media::TrackRing;
use fn8_ring::PacketRing;
use fn8_types::Ticks;
use fn8_types::budget::video_bitrate;
use fn8_types::config::Config;
use fn8_types::media::{AudioChunk, Packet, PacketSink, StreamKind};
use fn8_types::tracks::TrackId;

/// Limit of the extra memory of the packet ring with a 2-minute long key.
const PACKET_LIMIT_120: usize = 64_000_000;
/// Limit of the extra memory of the packet ring with a 5-minute long key.
const PACKET_LIMIT_300: usize = 180_000_000;
/// The brief: the track ring follows the long key only if that adds 100 MB or less at 300 s.
const TRACK_RULE: usize = 100_000_000;
/// The separate tracks of the default settings: game, Discord, music and microphone.
const DEFAULT_TRACKS: usize = 4;
const FPS: i64 = 60;
/// AAC frames per second: 48,000 / 1024.
const AAC_PER_SECOND: f64 = 48_000.0 / 1024.0;

fn settings(long_seconds: Option<u32>) -> RunSettings {
    let mut config = Config::default();
    if let Some(seconds) = long_seconds {
        config.hotkey.long_vk = 0x78;
        config.clip.long_seconds = seconds;
    }
    let env = |name: &str| match name {
        "USERPROFILE" | "LOCALAPPDATA" => Some(PathBuf::from(r"C:\Users\Sam")),
        _ => None,
    };
    resolve(&config, &Args::default(), env, Path::to_path_buf).unwrap()
}

/// The keeps of the packet ring and of the track ring of a buffer with `settings`, as the
/// live recorder makes them (highlights off, the default).
fn keeps(settings: &RunSettings) -> (Ticks, Ticks) {
    ring_lengths(settings.seconds, settings.long_margin(settings.seconds))
}

/// The memory of a packet ring that keeps `keep`, after it got `keep` + 3 s of video at
/// `video_bps` (60 fps, a keyframe each second) and AAC at `audio_bps`: the payloads, and
/// for each packet its `Arc` (2 counts and the `Packet`) and its queue slot.
fn packet_ring_bytes(keep: Ticks, video_bps: u32, audio_bps: u32) -> usize {
    let ring = PacketRing::new(keep);
    let frame = Packet {
        stream: StreamKind::Video,
        data: vec![0u8; (f64::from(video_bps) / 8.0 / FPS as f64) as usize].into(),
        pts: 0,
        dts: 0,
        duration: 1,
        keyframe: false,
        time: Ticks::ZERO,
    };
    let aac = Packet {
        stream: StreamKind::Audio,
        data: vec![0u8; (f64::from(audio_bps) / 8.0 / AAC_PER_SECOND) as usize].into(),
        keyframe: true,
        ..frame.clone()
    };
    let seconds = keep.0 / Ticks::PER_SECOND + 3;
    let mut audio_index = 0i64;
    for i in 0..seconds * FPS {
        let time = Ticks(i * Ticks::PER_SECOND / FPS);
        ring.push(Packet {
            pts: i,
            dts: i,
            keyframe: i % FPS == 0,
            time,
            ..frame.clone()
        });
        loop {
            let audio_time =
                Ticks((audio_index as f64 * Ticks::PER_SECOND as f64 / AAC_PER_SECOND) as i64);
            if audio_time > time {
                break;
            }
            ring.push(Packet {
                pts: audio_index * 1024,
                dts: audio_index * 1024,
                time: audio_time,
                ..aac.clone()
            });
            audio_index += 1;
        }
    }
    let stats = ring.stats();
    let per_packet = size_of::<Packet>() + 2 * size_of::<usize>() + size_of::<usize>();
    stats.bytes + stats.packets * per_packet
}

/// The bytes of one stereo 48 kHz track (not silent) in a track ring that keeps `keep`,
/// after `keep` + 3 s of sound in chunks of 100 ms.
fn track_ring_bytes(keep: Ticks) -> usize {
    let ring = TrackRing::new(keep);
    let seconds = keep.0 / Ticks::PER_SECOND + 3;
    for i in 0..seconds * 10 {
        ring.push(
            TrackId::Game,
            &AudioChunk {
                time: Ticks(i * Ticks::PER_SECOND / 10),
                sample_rate: 48_000,
                channels: 2,
                samples: vec![0.25; 9_600],
            },
        );
    }
    ring.bytes()
}

#[test]
fn the_ring_length_follows_the_long_key() {
    let off = keeps(&settings(None));
    assert_eq!(off, (Ticks::from_secs(30), Ticks::from_secs(35)));
    for long in [60, 120, 180, 300] {
        let (packet, track) = keeps(&settings(Some(long)));
        assert_eq!(packet, Ticks::from_secs(i64::from(long)), "{long} s");
        assert_eq!(
            track, off.1,
            "the track ring keeps the clip length ({long} s)"
        );
    }
}

#[test]
fn the_extra_memory_of_the_long_key_stays_under_its_limits() {
    let base = settings(None);
    let encode = &base.encode;
    let limit = base.limit_bytes().unwrap();
    let audio_bps = encode.audio_bitrate;
    // The budget bitrate of the default clip: the most that the encoder uses (the cap of
    // `MAX_BITS_PER_PIXEL` can only lower it).
    let video_bps = video_bitrate(limit, base.seconds, audio_bps).unwrap();
    let (base_packet, base_track) = keeps(&base);
    let base_packet_bytes = packet_ring_bytes(base_packet, video_bps, audio_bps);
    let base_track_bytes = DEFAULT_TRACKS * track_ring_bytes(base_track);

    for (long, packet_limit) in [(120, PACKET_LIMIT_120), (300, PACKET_LIMIT_300)] {
        let (packet, track) = keeps(&settings(Some(long)));
        let packet_extra = packet_ring_bytes(packet, video_bps, audio_bps) - base_packet_bytes;
        let track_extra = DEFAULT_TRACKS * track_ring_bytes(track) - base_track_bytes;
        // What the track ring would add if it followed the long key too.
        let follow_extra = DEFAULT_TRACKS
            * track_ring_bytes(Ticks::from_secs(i64::from(long)) + (base_track - base_packet))
            - base_track_bytes;
        println!(
            "long {long} s: packet ring +{:.1} MB (limit {:.0} MB), track ring +{:.1} MB (if it followed: +{:.1} MB)",
            packet_extra as f64 / 1e6,
            packet_limit as f64 / 1e6,
            track_extra as f64 / 1e6,
            follow_extra as f64 / 1e6,
        );
        assert!(
            packet_extra <= packet_limit,
            "packet ring +{packet_extra} B at {long} s, limit {packet_limit} B"
        );
        assert_eq!(
            track_extra, 0,
            "the track ring keeps its length at {long} s"
        );
        if long == 300 {
            // The rule of the brief: over 100 MB, so the track ring keeps its length.
            assert!(follow_extra > TRACK_RULE, "{follow_extra} B");
        }
    }
}

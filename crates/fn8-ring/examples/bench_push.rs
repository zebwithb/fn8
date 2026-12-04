//! Measures the median `PacketSink::push` latency over 100,000 pushes.
//!
//! Run with: `cargo run --release -p fn8-ring --example bench_push`

use std::hint::black_box;
use std::time::{Duration, Instant};

use bytes::Bytes;
use fn8_ring::PacketRing;
use fn8_types::Ticks;
use fn8_types::media::{Packet, PacketSink, StreamKind};

const TOTAL_PUSHES: usize = 100_000;
const WARMUP_PUSHES: usize = 5_000;
const VIDEO_FPS: i64 = 60;
const GOP_FRAMES: i64 = 60;
const AUDIO_SAMPLE_RATE: i64 = 48_000;
const AUDIO_FRAME_SAMPLES: i64 = 1024;

fn make_sequence(count: usize, start_video: &mut i64, start_audio: &mut i64) -> Vec<Packet> {
    let mut out = Vec::with_capacity(count);
    let video_payload = Bytes::from(vec![0u8; 10_000]);
    let audio_payload = Bytes::from(vec![0u8; 340]);

    for _ in 0..count {
        let v_time = *start_video * Ticks::PER_SECOND / VIDEO_FPS;
        let a_time = *start_audio * AUDIO_FRAME_SAMPLES * Ticks::PER_SECOND / AUDIO_SAMPLE_RATE;

        if v_time <= a_time {
            let f = *start_video;
            *start_video += 1;
            out.push(Packet {
                stream: StreamKind::Video,
                data: video_payload.clone(),
                pts: f,
                dts: f,
                duration: 1,
                keyframe: f % GOP_FRAMES == 0,
                time: Ticks(v_time),
            });
        } else {
            let a = *start_audio;
            *start_audio += 1;
            let sample_pos = a * AUDIO_FRAME_SAMPLES;
            out.push(Packet {
                stream: StreamKind::Audio,
                data: audio_payload.clone(),
                pts: sample_pos,
                dts: sample_pos,
                duration: AUDIO_FRAME_SAMPLES,
                keyframe: true,
                time: Ticks(a_time),
            });
        }
    }
    out
}

fn main() {
    let ring = PacketRing::new(Ticks::from_secs(30));
    let mut video_frame: i64 = 0;
    let mut audio_idx: i64 = 0;

    // Warm up the ring past 31 s so steady-state GOP evictions occur during measurement.
    for pkt in make_sequence(WARMUP_PUSHES, &mut video_frame, &mut audio_idx) {
        ring.push(pkt);
    }

    let packets = make_sequence(TOTAL_PUSHES, &mut video_frame, &mut audio_idx);
    let mut samples: Vec<Duration> = Vec::with_capacity(TOTAL_PUSHES);

    for pkt in packets {
        let t0 = Instant::now();
        ring.push(black_box(pkt));
        samples.push(t0.elapsed());
    }

    // Separate un-instrumented batch to measure mean without per-push Instant overhead.
    let batch_packets = make_sequence(TOTAL_PUSHES, &mut video_frame, &mut audio_idx);
    let batch_start = Instant::now();
    for pkt in batch_packets {
        ring.push(black_box(pkt));
    }
    let batch_elapsed = batch_start.elapsed();

    samples.sort_unstable();
    let median = samples[samples.len() / 2];
    let p95 = samples[(samples.len() * 95) / 100];
    let p99 = samples[(samples.len() * 99) / 100];
    let max = *samples.last().expect("non-empty samples");
    let mean_ns = batch_elapsed.as_nanos() as f64 / TOTAL_PUSHES as f64;

    println!("pushes: {TOTAL_PUSHES} (30 s ring, steady-state 60 fps video + 48 kHz audio)");
    println!("median: {} ns", median.as_nanos());
    println!("p95:    {} ns", p95.as_nanos());
    println!("p99:    {} ns", p99.as_nanos());
    println!("max:    {} ns", max.as_nanos());
    println!("mean (un-instrumented): {mean_ns:.1} ns (batch total: {batch_elapsed:?})");
    println!("final stats: {:?}", ring.stats());
}

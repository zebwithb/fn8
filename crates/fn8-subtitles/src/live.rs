//! Tests with the real model, the network or a public speech sample. All are `#[ignore]`:
//! run them with `scripts/low.cmd cargo test -p fn8-subtitles --release -- --ignored`.
//!
//! - The model goes to `scratch/models` (gitignored) with [`ModelStore::download`]: a complete
//!   `.part` file there is checked and unpacked without a new download.
//! - The speech is the LibriSpeech sample of the Parakeet model card (`2086-149220-0033.wav`,
//!   CC-BY-4.0), downloaded into `scratch/sb2` at test time and never committed.
//! - No sound plays and no microphone opens: the samples stay in memory.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use fn8_types::edit::{VoiceTrack, validate_lines};

use crate::audio::{SAMPLE_RATE, decode_voice};
use crate::lines::{LineRules, make_lines};
use crate::model::{Manifest, ModelStore};
use crate::{Engine, threads};

/// The LibriSpeech sample of the Parakeet model card.
const SPEECH_URL: &str = "https://dldata-public.s3.us-east-2.amazonaws.com/2086-149220-0033.wav";
/// The speed limit of acceptance 2 for 30 s of speech.
const MAX_SECONDS_PER_30_S: f64 = 4.0;

/// The folder `scratch` of the repository (gitignored).
pub(crate) fn scratch() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scratch")
}

/// The real model in `scratch/models`, installed on the first call (one test at a time).
pub(crate) fn engine() -> Engine {
    static INSTALL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = INSTALL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let store = ModelStore::new(scratch().join("models"));
    if store.installed().is_none() {
        let started = Instant::now();
        store.download(&|_, _| {}, &AtomicBool::new(false)).unwrap();
        eprintln!(
            "model installed in {:.1} s",
            started.elapsed().as_secs_f64()
        );
    }
    Engine::load(&store.paths().unwrap()).unwrap()
}

/// 30 s of speech at 16 kHz: the sample, again and again.
fn speech_30s() -> Vec<f32> {
    let dir = scratch().join("sb2");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("2086-149220-0033.wav");
    if !file.exists() {
        let body = ureq::get(SPEECH_URL)
            .call()
            .unwrap()
            .into_body()
            .read_to_vec()
            .unwrap();
        std::fs::write(&file, body).unwrap();
    }
    let audio = decode_voice(&file, None, &AtomicBool::new(false)).unwrap();
    assert!(
        audio.samples.len() > SAMPLE_RATE as usize * 3,
        "the sample is too short"
    );
    let want = SAMPLE_RATE as usize * 30;
    audio.samples.iter().copied().cycle().take(want).collect()
}

/// 30 s of synthetic music: chords, a bass, a kick and a hi-hat, no voice.
fn music_30s() -> Vec<f32> {
    let rate = f64::from(SAMPLE_RATE);
    let chords = [
        [261.6, 329.6, 392.0],
        [220.0, 261.6, 329.6],
        [174.6, 220.0, 261.6],
        [196.0, 246.9, 293.7],
    ];
    let mut noise = 0x2545_F491_u32;
    (0..SAMPLE_RATE as usize * 30)
        .map(|i| {
            let t = i as f64 / rate;
            let chord = chords[(t / 2.0) as usize % 4];
            let pad: f64 = chord
                .iter()
                .map(|f| (std::f64::consts::TAU * f * t).sin())
                .sum::<f64>()
                / 3.0;
            let bass = (std::f64::consts::TAU * chord[0] / 2.0 * t).sin();
            let beat = t % 0.5;
            let kick = (std::f64::consts::TAU * (60.0 + 90.0 * (-beat * 30.0).exp()) * beat).sin()
                * (-beat * 12.0).exp();
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let hat_t = (t + 0.25) % 0.5;
            let hat = (f64::from(noise) / f64::from(u32::MAX) * 2.0 - 1.0) * (-hat_t * 60.0).exp();
            (0.25 * pad + 0.2 * bass + 0.4 * kick + 0.1 * hat) as f32
        })
        .collect()
}

/// Acceptance 1: no made-up text. 0 words on 30 s of digital silence and on 30 s of synthetic
/// music.
#[test]
#[ignore = "needs the speech model (live)"]
fn live_no_words_on_silence_and_music() {
    let engine = engine();
    let cancel = AtomicBool::new(false);
    let silence = vec![0.0f32; SAMPLE_RATE as usize * 30];
    let words = engine.transcribe(&silence, &|_| {}, &cancel).unwrap();
    assert_eq!(words.len(), 0, "silence: {words:?}");
    let words = engine.transcribe(&music_30s(), &|_| {}, &cancel).unwrap();
    assert_eq!(words.len(), 0, "music: {words:?}");
}

/// Acceptance 2: 30 s of speech on 4 threads at below-normal priority in at most 4.0 s (run it
/// in release). Also checks the priority of the model threads and of the job thread.
#[test]
#[ignore = "needs the speech model and the network; run in release"]
fn measure_30_s_of_speech_on_4_threads() {
    let engine = engine();
    assert!(
        !engine.model_threads().is_empty(),
        "the model made no threads"
    );
    for &id in engine.model_threads() {
        assert_eq!(
            threads::priority(id),
            Some(-1),
            "thread {id} is not below normal"
        );
    }
    let samples = speech_30s();
    let cancel = AtomicBool::new(false);
    let job_priority = std::sync::Mutex::new(None);
    let started = Instant::now();
    let words = engine
        .transcribe(
            &samples,
            &|_| {
                // SAFETY: the pseudo handle of the calling thread needs no close.
                let p = unsafe {
                    windows::Win32::System::Threading::GetThreadPriority(
                        windows::Win32::System::Threading::GetCurrentThread(),
                    )
                };
                *job_priority.lock().unwrap() = Some(p);
            },
            &cancel,
        )
        .unwrap();
    let seconds = started.elapsed().as_secs_f64();
    eprintln!("30 s of speech: {seconds:.2} s, {} words", words.len());
    assert_eq!(
        *job_priority.lock().unwrap(),
        Some(-1),
        "the job thread is not below normal"
    );
    assert!(words.len() > 40, "{} words", words.len());
    assert!(
        seconds <= MAX_SECONDS_PER_30_S,
        "30 s of speech took {seconds:.2} s, the limit is {MAX_SECONDS_PER_30_S} s"
    );
}

/// Acceptance 3 with the model: the word times rise and lie inside the track, and the lines of
/// 2 voices that speak at the same time do not overlap and hold their words.
#[test]
#[ignore = "needs the speech model and the network (live)"]
fn live_words_rise_inside_the_track_and_lines_do_not_overlap() {
    let engine = engine();
    let samples = speech_30s();
    let cancel = AtomicBool::new(false);
    let words = engine.transcribe(&samples, &|_| {}, &cancel).unwrap();
    let track_s = samples.len() as f64 / f64::from(SAMPLE_RATE);
    for pair in words.windows(2) {
        assert!(pair[0].start_s <= pair[1].start_s, "{pair:?}");
    }
    for w in &words {
        assert!(
            w.start_s >= 0.0 && w.end_s <= track_s + 0.1 && w.start_s <= w.end_s,
            "{w:?}"
        );
    }
    let to_words = |offset_ms: u32| {
        words
            .iter()
            .map(|w| fn8_types::edit::SubtitleWord {
                text: w.text.clone(),
                start_ms: offset_ms + (w.start_s * 1000.0) as u32,
                end_ms: offset_ms + (w.end_s * 1000.0) as u32,
            })
            .collect::<Vec<_>>()
    };
    // The same speech on Mic and, 0.4 s later, on Discord: 2 people at the same time.
    let lines = make_lines(
        &[
            (VoiceTrack::Mic, to_words(0)),
            (VoiceTrack::Discord, to_words(400)),
        ],
        60_000,
        &LineRules::default(),
    );
    validate_lines(&lines, 60_000).unwrap();
    assert!(lines.iter().any(|l| l.track == VoiceTrack::Mic));
    assert!(lines.iter().any(|l| l.track == VoiceTrack::Discord));
}

/// Cancel stops a job within 1 s.
#[test]
#[ignore = "needs the speech model and the network (live)"]
fn live_cancel_stops_within_1_s() {
    let engine = engine();
    let samples: Vec<f32> = speech_30s()
        .into_iter()
        .cycle()
        .take(SAMPLE_RATE as usize * 120)
        .collect();
    let cancel = AtomicBool::new(false);
    let result = std::thread::scope(|scope| {
        let job = scope.spawn(|| engine.transcribe(&samples, &|_| {}, &cancel));
        std::thread::sleep(Duration::from_millis(500));
        let asked = Instant::now();
        cancel.store(true, Ordering::Relaxed);
        let result = job.join().unwrap();
        (result, asked.elapsed())
    });
    assert!(matches!(result.0, Err(crate::SubtitleError::Cancelled)));
    assert!(result.1 < Duration::from_secs(1), "{:?}", result.1);
}

/// The real download path from GitHub with its SHA-256 check, on the small VAD file.
#[test]
#[ignore = "needs the network (live)"]
fn live_vad_download_from_github_passes_its_check() {
    let dir = tempfile::tempdir().unwrap();
    let store = ModelStore::new(dir.path().to_path_buf());
    let vad = Manifest::parakeet().single;
    let part = store
        .fetch(
            &crate::model::agent(),
            &vad,
            0,
            vad.bytes,
            &|_, _| {},
            &AtomicBool::new(false),
        )
        .unwrap();
    assert_eq!(std::fs::metadata(part).unwrap().len(), 643_854);
}

/// The peak working set of this process in MB.
fn peak_ram_mb() -> f64 {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    // SAFETY: `counters` is a valid output of the size that the call gets; the pseudo handle
    // of this process needs no close.
    unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
        .unwrap();
    }
    counters.PeakWorkingSetSize as f64 / 1e6
}

/// The whole job path: a tracks file with `Game` (music), `Discord` (speech from 0 s) and
/// `Mic` (the same speech from 2 s), decoded by track title, transcribed, merged into lines
/// that do not overlap. Prints the peak RAM of the process.
#[test]
#[ignore = "needs the speech model and the network (live)"]
fn live_a_clip_job_reads_mic_and_discord_from_its_tracks_file() {
    use fn8_types::edit::VoiceTrack;
    use fn8_types::media::AudioChunk;
    use fn8_types::time::Ticks;
    use fn8_types::tracks::{TrackId, tracks_path};

    let engine = engine();
    let speech = speech_30s();
    let music = music_30s();
    // 16 kHz to 48 kHz by linear interpolation.
    let at = |samples: &[f32], n: i64| -> f32 {
        if n < 0 {
            return 0.0;
        }
        let x = n as f64 / 3.0;
        let i = x as usize;
        let f = (x - i as f64) as f32;
        let a = samples.get(i).copied().unwrap_or(0.0);
        let b = samples.get(i + 1).copied().unwrap_or(0.0);
        a + (b - a) * f
    };
    let ring = fn8_media::TrackRing::new(Ticks::from_secs(30));
    for block in 0..2_000i64 {
        let chunk = |channels: u16, value: &dyn Fn(i64) -> f32| {
            let mut samples = Vec::with_capacity(480 * usize::from(channels));
            for frame in 0..480 {
                let v = value(block * 480 + frame);
                samples.extend(std::iter::repeat_n(v, usize::from(channels)));
            }
            AudioChunk {
                time: Ticks::from_millis(block * 10),
                sample_rate: 48_000,
                channels,
                samples,
            }
        };
        ring.push(TrackId::Game, &chunk(2, &|n| 0.5 * at(&music, n)));
        ring.push(TrackId::Discord, &chunk(2, &|n| at(&speech, n)));
        ring.push(TrackId::Mic, &chunk(1, &|n| at(&speech, n - 96_000)));
    }
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("Valorant").join("Flick.mp4");
    std::fs::create_dir_all(clip.parent().unwrap()).unwrap();
    let tracks = ring.clip(Ticks::ZERO, Ticks::from_secs(20));
    fn8_media::write_tracks(
        &tracks,
        Ticks::ZERO,
        fn8_media::TrackGains::default(),
        &tracks_path(&clip),
    )
    .unwrap()
    .expect("the tracks have sound");

    let voices = crate::ClipVoices {
        clip,
        duration_ms: 20_000,
        tracks: vec![TrackId::Game, TrackId::Discord, TrackId::Mic],
    };
    let last = std::sync::Mutex::new((0, 0));
    let transcript = crate::transcribe_clip(
        &engine,
        &voices,
        &|p| *last.lock().unwrap() = (p.done_ms, p.total_ms),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(*last.lock().unwrap(), (20_000, 20_000));
    assert_eq!(
        transcript.tracks,
        vec![VoiceTrack::Mic, VoiceTrack::Discord]
    );
    validate_lines(&transcript.lines, 20_000).unwrap();
    let first = |track| {
        transcript
            .lines
            .iter()
            .find(|l| l.track == track)
            .map(|l| l.words[0].start_ms)
            .expect("a line of the track")
    };
    let (discord, mic) = (first(VoiceTrack::Discord), first(VoiceTrack::Mic));
    assert!(discord < 1_500, "Discord starts at {discord} ms");
    assert!(
        mic >= 1_900,
        "Mic starts at {mic} ms, its speech starts at 2 s"
    );
    let words: usize = transcript.lines.iter().map(|l| l.words.len()).sum();
    eprintln!(
        "{} lines, {words} words; peak RAM of the test process {:.0} MB",
        transcript.lines.len(),
        peak_ram_mb()
    );
    assert!(words > 40, "{words} words");
}

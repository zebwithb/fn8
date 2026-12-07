//! Live tests of the voice split (WP-SB4 acceptance 2 and 3). All are `#[ignore]`: run them
//! with `scripts/low.cmd cargo test -p fn8-subtitles --release -- --ignored live_split`.
//!
//! - The voice model goes to `scratch/models` with [`ModelStore::download`], the speech model
//!   as in `live.rs`.
//! - The speech is LibriSpeech `test-clean` (CC-BY-4.0, as WP-SB3), downloaded into
//!   `scratch/sb4` at test time and never committed. Windows `tar.exe` unpacks only the
//!   folders of 4 speakers, with no window.
//! - A window is 30 s of turns of 3 speakers, 2 s to 4.5 s each, with short gaps, mixed to 1
//!   track as Discord sends it. The truth of a word is the turn that holds its middle.
//! - No sound plays and no microphone opens: the samples stay in memory.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use fn8_types::edit::{
    MIN_LINE_MS, SubtitleStyle, SubtitleWord, Transcript, VoiceTrack, validate_lines,
};

use crate::assign::{RawSegment, SplitInput, best_pairs, own_speech, split_lines};
use crate::audio::{SAMPLE_RATE, decode_voice};
use crate::diarize::VoiceEngine;
use crate::lines::{LineRules, track_lines};
use crate::live::{engine, scratch};
use crate::model::ModelStore;
use crate::voices::VoiceStore;
use crate::{Engine, threads};

/// LibriSpeech `test-clean` (WP-SB3 section 10).
const LIBRI_URL: &str = "https://www.openslr.org/resources/12/test-clean.tar.gz";
const LIBRI_SHA256: &str = "39fde525e59672dc6d1551919b1478f724438a95aa55f874b576be21967e6c23";
/// 3 speakers of the windows and 1 stranger, from the 40 speakers of `test-clean`.
const SPEAKERS: [&str; 4] = ["1089", "121", "2300", "4446"];
/// Invented names for the 3 known speakers.
const NAMES: [&str; 3] = ["Mira", "Jonas", "Kai"];
/// Acceptance 2: the split of 30 s takes at most this long on 4 threads.
const MAX_SPLIT_SECONDS: f64 = 4.0;
/// Acceptance 2: the part of the lines with the right speaker.
const MIN_LINES_RIGHT: f64 = 0.8;

fn data_dir() -> PathBuf {
    scratch().join("sb4")
}

/// The voice model in `scratch/models`, installed on the first call.
fn voice_engine() -> VoiceEngine {
    let store = ModelStore::voice(scratch().join("models"));
    if store.installed().is_none() {
        store.download(&|_, _| {}, &AtomicBool::new(false)).unwrap();
    }
    VoiceEngine::load(&store.voice_paths().unwrap()).unwrap()
}

/// The FLAC files of the 4 speakers, unpacked from `test-clean` on the first call.
fn speaker_files() -> Vec<Vec<PathBuf>> {
    let root = data_dir().join("LibriSpeech").join("test-clean");
    if SPEAKERS.iter().any(|s| !root.join(s).is_dir()) {
        let archive = data_dir().join("test-clean.tar.gz");
        std::fs::create_dir_all(data_dir()).unwrap();
        if !archive.exists() {
            let part = archive.with_extension("gz.part");
            let mut body = ureq::get(LIBRI_URL)
                .call()
                .unwrap()
                .into_body()
                .into_reader();
            let mut file = std::fs::File::create(&part).unwrap();
            std::io::copy(&mut body, &mut file).unwrap();
            drop(file);
            std::fs::rename(&part, &archive).unwrap();
        }
        assert_eq!(sha256(&archive), LIBRI_SHA256, "the LibriSpeech archive");
        let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32")
            .join("tar.exe");
        let mut command = std::process::Command::new(tar);
        command.arg("-xzf").arg(&archive).arg("-C").arg(data_dir());
        for s in SPEAKERS {
            command.arg(format!("LibriSpeech/test-clean/{s}"));
        }
        // CREATE_NO_WINDOW: nothing shows on the desktop.
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        assert!(command.status().unwrap().success(), "tar.exe failed");
    }
    SPEAKERS
        .iter()
        .map(|s| {
            let mut files = Vec::new();
            collect_flac(&root.join(s), &mut files);
            files.sort();
            files
        })
        .collect()
}

fn collect_flac(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_flac(&path, files);
        } else if path.extension().is_some_and(|e| e == "flac") {
            files.push(path);
        }
    }
}

fn sha256(path: &Path) -> String {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path).unwrap();
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = file.read(&mut buffer).unwrap();
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// One window: the mixed samples and the turns `(start_ms, end_ms, speaker)`.
struct Window {
    samples: Vec<f32>,
    turns: Vec<(u32, u32, usize)>,
}

/// The next piece of speech of each speaker: (file, ms already used).
struct Cursor {
    files: Vec<Vec<PathBuf>>,
    at: Vec<(usize, u32)>,
    seed: u32,
}

impl Cursor {
    fn new(files: Vec<Vec<PathBuf>>, first_file: usize) -> Self {
        let at = vec![(first_file, 300); files.len()];
        Cursor {
            files,
            at,
            seed: 0x5EED_0001,
        }
    }

    fn random(&mut self, below: u32) -> u32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed % below.max(1)
    }

    /// The next 2 s to 4.5 s of `speaker`, from its files in order.
    fn piece(&mut self, speaker: usize) -> Vec<f32> {
        let want_ms = 2_000 + self.random(2_500);
        loop {
            let (file, used) = self.at[speaker];
            let audio = decode_voice(&self.files[speaker][file], None, &AtomicBool::new(false))
                .unwrap()
                .samples;
            let per_ms = SAMPLE_RATE as usize / 1000;
            let from = used as usize * per_ms;
            let to =
                (from + want_ms as usize * per_ms).min(audio.len().saturating_sub(300 * per_ms));
            if to > from + 1_500 * per_ms {
                self.at[speaker].1 = (to / per_ms) as u32;
                return audio[from..to].to_vec();
            }
            self.at[speaker] = ((file + 1) % self.files[speaker].len(), 300);
        }
    }

    /// 30 s of turns of `speakers`: each speaks first once, then in a random order with no
    /// speaker twice in a row; gaps of 0.2 s to 0.9 s.
    fn window(&mut self, speakers: &[usize]) -> Window {
        let total = SAMPLE_RATE as usize * 30;
        let mut samples = vec![0.0f32; total];
        let mut turns = Vec::new();
        let mut t_ms: u32 = 300;
        let mut last = usize::MAX;
        let mut n = 0;
        while t_ms < 28_000 {
            let speaker = if n < speakers.len() {
                speakers[n]
            } else {
                loop {
                    let s = speakers[self.random(speakers.len() as u32) as usize];
                    if s != last {
                        break s;
                    }
                }
            };
            let piece = self.piece(speaker);
            let gain = [0.9f32, 0.7, 1.0, 0.8][speaker % 4];
            let start = t_ms as usize * SAMPLE_RATE as usize / 1000;
            let len = piece.len().min(total - start);
            for (out, x) in samples[start..start + len].iter_mut().zip(&piece) {
                *out += gain * x;
            }
            let end_ms = t_ms + (len * 1000 / SAMPLE_RATE as usize) as u32;
            turns.push((t_ms, end_ms, speaker));
            t_ms = end_ms + 200 + self.random(700);
            last = speaker;
            n += 1;
        }
        Window { samples, turns }
    }
}

/// The true speaker of a word: the turn that holds its middle.
fn truth_of(word: &SubtitleWord, turns: &[(u32, u32, usize)]) -> Option<usize> {
    let mid = (word.start_ms + word.end_ms) / 2;
    turns
        .iter()
        .find(|t| (t.0..t.1).contains(&mid))
        .map(|t| t.2)
}

/// The result of one window.
struct WindowResult {
    transcript: Transcript,
    /// (found speaker number, true speaker) of each line with a truth.
    lines: Vec<(u8, usize)>,
    /// The time of the split (diarization and prints) in seconds.
    seconds: f64,
}

fn run_window(
    asr: &Engine,
    voices: &VoiceEngine,
    window: &Window,
    known: &[crate::assign::VoiceCandidate],
) -> WindowResult {
    let cancel = AtomicBool::new(false);
    let words: Vec<SubtitleWord> = asr
        .transcribe(&window.samples, &|_| {}, &cancel)
        .unwrap()
        .into_iter()
        .map(|w| SubtitleWord {
            text: w.text,
            start_ms: (w.start_s * 1000.0).round() as u32,
            end_ms: (w.end_s * 1000.0).round() as u32,
        })
        .collect();
    let mut lines = track_lines(&words, VoiceTrack::Discord, &LineRules::default());
    lines.retain(|l| l.end_ms <= 30_000 && l.end_ms >= l.start_ms + MIN_LINE_MS);
    let started = Instant::now();
    let raw: Vec<RawSegment> = voices.diarize(&window.samples, &|_| {}, &cancel).unwrap();
    let clusters = raw.iter().map(|s| s.cluster + 1).max().unwrap_or(0);
    let prints: Vec<Option<Vec<f32>>> = (0..clusters)
        .map(|c| voices.print(&window.samples, &own_speech(&raw, c)))
        .collect();
    let seconds = started.elapsed().as_secs_f64();
    let split = split_lines(
        &mut lines,
        &SplitInput {
            track: VoiceTrack::Discord,
            segments: &raw,
            prints: &prints,
            mic: false,
            owner_print: None,
            voices: known,
            exclusions: &[],
        },
    );
    validate_lines(&lines, 30_000).unwrap();
    let truth: Vec<(u8, usize)> = lines
        .iter()
        .filter_map(|line| {
            let mut votes = [0usize; 4];
            for w in &line.words {
                if let Some(t) = truth_of(w, &window.turns) {
                    votes[t] += 1;
                }
            }
            let (best, &n) = votes.iter().enumerate().max_by_key(|(_, n)| **n)?;
            (n > 0).then_some((line.speaker, best))
        })
        .collect();
    WindowResult {
        transcript: Transcript {
            lines,
            tracks: vec![VoiceTrack::Discord],
            split: Some(split),
        },
        lines: truth,
        seconds,
    }
}

/// The best 1:1 map from found speaker numbers to true speakers (on the count of lines),
/// and the count of lines with the right speaker.
fn map_speakers(lines: &[(u8, usize)]) -> (Vec<(u8, usize)>, usize) {
    let found: Vec<u8> = {
        let mut f: Vec<u8> = lines.iter().map(|l| l.0).collect();
        f.sort_unstable();
        f.dedup();
        f
    };
    let score: Vec<Vec<f32>> = found
        .iter()
        .map(|&f| {
            (0..4)
                .map(|t| lines.iter().filter(|l| l.0 == f && l.1 == t).count() as f32)
                .collect()
        })
        .collect();
    let pairs: Vec<(u8, usize)> = best_pairs(&score)
        .into_iter()
        .zip(&found)
        .filter_map(|(t, &f)| t.map(|t| (f, t)))
        .collect();
    let right = lines.iter().filter(|l| pairs.contains(&(l.0, l.1))).count();
    (pairs, right)
}

/// Acceptance 2 and 3 of WP-SB4 on LibriSpeech: 3 windows of 3 speakers (at least 80 % of
/// the lines right, at most 4 s for the split of 30 s), then voice memory: a fourth window of
/// the same 3 voices gets the stored names for at least 2 of 3, and a stranger gets no name.
#[test]
#[ignore = "needs the speech model, the voice model and LibriSpeech (live); run in release"]
fn live_split_3_speakers_and_remember_their_voices() {
    let _priority = threads::BelowNormal::new();
    let asr = engine();
    let voices = voice_engine();
    for &id in voices.model_threads() {
        if let Some(priority) = threads::priority(id) {
            assert!(priority <= -1, "thread {id} has priority {priority}");
        }
    }
    let mut cursor = Cursor::new(speaker_files(), 0);

    // Acceptance 2: 3 windows of the 3 speakers.
    let mut right = 0;
    let mut total = 0;
    let mut slowest: f64 = 0.0;
    let mut first: Option<(WindowResult, Vec<(u8, usize)>)> = None;
    for w in 0..3 {
        let window = cursor.window(&[0, 1, 2]);
        let result = run_window(&asr, &voices, &window, &[]);
        let (pairs, ok) = map_speakers(&result.lines);
        eprintln!(
            "window {w}: {ok}/{} lines right, {} speakers found, split {:.2} s",
            result.lines.len(),
            pairs.len(),
            result.seconds
        );
        right += ok;
        total += result.lines.len();
        slowest = slowest.max(result.seconds);
        if first.is_none() {
            first = Some((result, pairs));
        }
    }
    let share = right as f64 / total.max(1) as f64;
    eprintln!(
        "lines right: {right}/{total} = {:.1} %, slowest split of 30 s: {slowest:.2} s",
        share * 100.0
    );
    assert!(total >= 15, "only {total} lines");
    assert!(
        share >= MIN_LINES_RIGHT,
        "{:.1} % of the lines right",
        share * 100.0
    );
    assert!(
        slowest <= MAX_SPLIT_SECONDS,
        "the split of 30 s took {slowest:.2} s"
    );

    // Acceptance 3: name the speakers of the first window, store their voices.
    let store = VoiceStore::memory();
    let (first, pairs) = first.unwrap();
    let mut subtitles = first
        .transcript
        .subtitles(SubtitleStyle::default())
        .unwrap();
    for &(number, truth) in &pairs {
        let id = store.voice_for_name(NAMES[truth], "#33E0FF").unwrap();
        let speaker = subtitles.speaker_mut(number).unwrap();
        speaker.name = Some(NAMES[truth].into());
        speaker.voice = Some(id);
    }
    store
        .sync_clip("window 0", Some(&subtitles), Some(&first.transcript), "You")
        .unwrap();
    let known = store.candidates();
    assert_eq!(known.len(), pairs.len());

    // A new window of the same 3 voices (other sentences).
    let window = cursor.window(&[2, 0, 1]);
    let result = run_window(&asr, &voices, &window, &known);
    let (pairs, _) = map_speakers(&result.lines);
    let split = result.transcript.split.as_ref().unwrap();
    let named: Vec<(usize, Option<&str>)> = pairs
        .iter()
        .map(|&(number, truth)| {
            let found = split.speakers.iter().find(|s| s.number == number).unwrap();
            (truth, found.voice.as_ref().map(|v| v.name.as_str()))
        })
        .collect();
    eprintln!("second window: {named:?}");
    let right_names = named
        .iter()
        .filter(|(truth, name)| *name == Some(NAMES[*truth]))
        .count();
    let wrong_names = named
        .iter()
        .filter(|(truth, name)| name.is_some_and(|n| n != NAMES[*truth]))
        .count();
    assert!(right_names >= 2, "{right_names} of 3 voices got their name");
    assert_eq!(wrong_names, 0, "a voice got a wrong name");

    // A stranger with a known voice: the stranger gets no name.
    let window = cursor.window(&[3, 1]);
    let result = run_window(&asr, &voices, &window, &known);
    let (pairs, _) = map_speakers(&result.lines);
    let split = result.transcript.split.as_ref().unwrap();
    let stranger = pairs
        .iter()
        .find(|p| p.1 == 3)
        .expect("the split finds the stranger");
    let found = split
        .speakers
        .iter()
        .find(|s| s.number == stranger.0)
        .unwrap();
    eprintln!("stranger: {:?}", found.voice);
    assert!(
        found.voice.is_none(),
        "the stranger got a name: {:?}",
        found.voice
    );
}

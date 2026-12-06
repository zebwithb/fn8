//! Speech to words: Silero VAD finds the speech, Parakeet TDT 0.6B v3 (sherpa-onnx) turns each
//! speech part into tokens with a start and a duration, and the tokens join into words.
//!
//! CPU only: the provider is `cpu`, 4 threads, below-normal priority (`design/v2/spec.md`
//! section 18.10 rule 8). A GPU provider needs the owner's yes first (COMMON.md rule 2.10).

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

use sherpa_onnx::{
    OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig, SileroVadModelConfig,
    VadModelConfig, VoiceActivityDetector,
};

use crate::audio::SAMPLE_RATE;
use crate::error::SubtitleError;
use crate::model::ModelPaths;
use crate::{runtime, threads};

/// The CPU threads of the speech model.
pub const THREADS: i32 = 4;
/// The samples that the VAD takes at a time.
const VAD_WINDOW: usize = 512;
/// The length of a token without a duration, in seconds.
const TOKEN_SECONDS: f64 = 0.08;
/// The SentencePiece mark of a word start.
const WORD_MARK: char = '\u{2581}';

/// One word that the model found, in seconds from the first sample of the track.
#[derive(Clone, Debug, PartialEq)]
pub struct TimedWord {
    /// The word with its punctuation.
    pub text: String,
    /// Start in seconds.
    pub start_s: f64,
    /// End in seconds.
    pub end_s: f64,
}

/// Joins the tokens of one speech part into words. A token that starts with a space or the
/// SentencePiece mark starts a word; any other token continues the word before it.
/// `offset_s` is the time of the part in the track. Words without text are dropped.
pub fn tokens_to_words(
    tokens: &[String],
    timestamps: &[f32],
    durations: Option<&[f32]>,
    offset_s: f64,
) -> Vec<TimedWord> {
    let mut words: Vec<TimedWord> = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let Some(&at) = timestamps.get(i) else { break };
        let start_s = offset_s + f64::from(at);
        let duration = durations
            .and_then(|d| d.get(i))
            .map(|&d| f64::from(d))
            .filter(|&d| d > 0.0)
            .unwrap_or(TOKEN_SECONDS);
        let end_s = start_s + duration;
        let starts_word = token.starts_with(' ') || token.starts_with(WORD_MARK);
        let text = token.trim_start_matches([' ', WORD_MARK]).trim_end();
        match words.last_mut() {
            Some(last) if !starts_word => {
                last.text.push_str(text);
                last.end_s = last.end_s.max(end_s);
            }
            _ => words.push(TimedWord {
                text: text.to_string(),
                start_s,
                end_s,
            }),
        }
    }
    words.retain(|w| !w.text.trim().is_empty());
    words
}

/// The loaded speech model: about 0.9 GB of RAM. Load it for a job and drop it when the queue
/// has no subtitles job (`Risk 3` of WP-SB2).
pub struct Engine {
    recognizer: OfflineRecognizer,
    vad: VadModelConfig,
    /// The threads that the load made, at below-normal priority.
    model_threads: Vec<u32>,
}

impl Engine {
    /// Loads Parakeet and the VAD from `paths` on the CPU with [`THREADS`] threads. Takes 2 s
    /// to 3 s (WP-SB1).
    pub fn load(paths: &ModelPaths) -> Result<Engine, SubtitleError> {
        runtime::prepare()?;
        let text = |p: &std::path::Path| Some(p.to_string_lossy().into_owned());
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.transducer = OfflineTransducerModelConfig {
            encoder: text(&paths.encoder),
            decoder: text(&paths.decoder),
            joiner: text(&paths.joiner),
        };
        config.model_config.tokens = text(&paths.tokens);
        config.model_config.model_type = Some("nemo_transducer".into());
        config.model_config.num_threads = THREADS;
        config.model_config.provider = Some("cpu".into());
        config.decoding_method = Some("greedy_search".into());
        let before: HashSet<u32> = threads::snapshot();
        let recognizer = OfflineRecognizer::create(&config)
            .ok_or_else(|| SubtitleError::Model("Parakeet did not load".into()))?;
        let model_threads = threads::lower_new(&before);
        let vad = VadModelConfig {
            silero_vad: SileroVadModelConfig {
                model: text(&paths.vad),
                threshold: 0.5,
                min_silence_duration: 0.3,
                min_speech_duration: 0.25,
                window_size: VAD_WINDOW as i32,
                max_speech_duration: 20.0,
            },
            sample_rate: SAMPLE_RATE as i32,
            num_threads: 1,
            provider: Some("cpu".into()),
            ..VadModelConfig::default()
        };
        Ok(Engine {
            recognizer,
            vad,
            model_threads,
        })
    }

    /// The threads that the model made, for the priority check.
    pub fn model_threads(&self) -> &[u32] {
        &self.model_threads
    }

    /// The words in `samples` (16 kHz mono), in seconds from the first sample. `progress` gets
    /// the part of the samples that is done, 0.0 to 1.0. Stops at `cancel` within 1 speech
    /// part (at most 20 s of speech, under 1 s of work).
    pub fn transcribe(
        &self,
        samples: &[f32],
        progress: &dyn Fn(f64),
        cancel: &AtomicBool,
    ) -> Result<Vec<TimedWord>, SubtitleError> {
        let _priority = threads::BelowNormal::new();
        let vad = VoiceActivityDetector::create(&self.vad, 30.0)
            .ok_or_else(|| SubtitleError::Model("Silero VAD did not load".into()))?;
        let mut words = Vec::new();
        let total = samples.len().max(1) as f64;
        let decode = |vad: &VoiceActivityDetector, words: &mut Vec<TimedWord>| {
            while let Some(segment) = vad.front() {
                if cancel.load(Ordering::Relaxed) {
                    return Err(SubtitleError::Cancelled);
                }
                let stream = self.recognizer.create_stream();
                stream.accept_waveform(SAMPLE_RATE as i32, segment.samples());
                self.recognizer.decode(&stream);
                if let Some(result) = stream.get_result() {
                    let offset_s = segment.start() as f64 / f64::from(SAMPLE_RATE);
                    let timestamps = result.timestamps.unwrap_or_default();
                    words.extend(tokens_to_words(
                        &result.tokens,
                        &timestamps,
                        result.durations.as_deref(),
                        offset_s,
                    ));
                }
                vad.pop();
            }
            Ok(())
        };
        for (i, chunk) in samples.chunks(VAD_WINDOW).enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err(SubtitleError::Cancelled);
            }
            vad.accept_waveform(chunk);
            decode(&vad, &mut words)?;
            if i % 64 == 0 {
                progress(((i * VAD_WINDOW) as f64 / total).min(1.0));
            }
        }
        vad.flush();
        decode(&vad, &mut words)?;
        progress(1.0);
        Ok(words)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(list: &[&str]) -> Vec<String> {
        list.iter().map(|t| t.to_string()).collect()
    }

    #[test]
    fn tokens_join_into_words_at_the_word_mark() {
        let t = tokens(&[
            "\u{2581}he",
            "\u{2581}is",
            "\u{2581}lo",
            "w",
            ",",
            " one",
            ".",
        ]);
        let ts = [0.0, 0.3, 0.6, 0.7, 0.8, 1.0, 1.2];
        let d = [0.2, 0.2, 0.1, 0.1, 0.05, 0.2, 0.05];
        let words = tokens_to_words(&t, &ts, Some(&d), 10.0);
        let text: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(text, vec!["he", "is", "low,", "one."]);
        assert!((words[2].start_s - 10.6).abs() < 1e-6);
        assert!((words[2].end_s - 10.85).abs() < 1e-6, "{}", words[2].end_s);
        assert!((words[3].end_s - 11.25).abs() < 1e-6);
    }

    #[test]
    fn tokens_without_durations_get_a_short_length() {
        let words = tokens_to_words(&tokens(&["\u{2581}gg"]), &[2.0], None, 0.0);
        assert_eq!(words.len(), 1);
        assert!((words[0].end_s - 2.08).abs() < 1e-6);
        assert!(tokens_to_words(&tokens(&["\u{2581}", " "]), &[0.0, 0.1], None, 0.0).is_empty());
    }
}

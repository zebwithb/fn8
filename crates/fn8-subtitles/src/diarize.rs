//! The model part of the voice split (`design/v2/spec.md` section 22.11, WP-SB3): pyannote
//! segmentation 3.0 and CAM++ through the sherpa-onnx `OfflineSpeakerDiarization` with an
//! automatic count of the voices, and a second CAM++ pass over the own speech of each voice
//! for its print (the diarization does not return its embeddings).
//!
//! CPU only: the provider is `cpu`, [`THREADS`](crate::THREADS) threads for each model,
//! below-normal priority (section 22.11 rule 7). A GPU provider needs the owner's yes first
//! (COMMON.md rule 2.10).

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sherpa_onnx::{
    FastClusteringConfig, OfflineSpeakerDiarization, OfflineSpeakerDiarizationConfig,
    OfflineSpeakerSegmentationModelConfig, OfflineSpeakerSegmentationPyannoteModelConfig,
    SpeakerEmbeddingExtractor, SpeakerEmbeddingExtractorConfig,
};

use crate::THREADS;
use crate::assign::RawSegment;
use crate::audio::SAMPLE_RATE;
use crate::error::SubtitleError;
use crate::model::VoiceModelPaths;
use crate::{runtime, threads};

/// The clustering threshold of CAM++ (WP-SB3 section 3.4: the lowest DER on `libri_dev`).
pub const CLUSTER_THRESHOLD: f32 = 0.7;
/// The shortest speech in a segment (s) and the shortest pause that splits a voice (s): the
/// crate defaults that WP-SB3 measured.
const MIN_DURATION_ON: f32 = 0.3;
const MIN_DURATION_OFF: f32 = 0.5;
/// The shortest own speech for a print, in milliseconds.
const MIN_PRINT_MS: u32 = 500;
/// The longest speech that goes into one print, in milliseconds.
const MAX_PRINT_MS: u32 = 30_000;
/// The expected time of the diarization for each second of sound (WP-SB3: 2.4 s to 2.6 s for
/// 30 s), for the progress while the model runs.
const EXPECTED_PER_SECOND: f64 = 0.09;

/// The loaded voice model: about 150 MB of RAM (WP-SB3: 236 MB for the whole Python process).
/// Load it for a job and drop it when the queue has no subtitles job.
pub struct VoiceEngine {
    diarizer: OfflineSpeakerDiarization,
    extractor: SpeakerEmbeddingExtractor,
    model_threads: Vec<u32>,
}

impl VoiceEngine {
    /// Loads both models from `paths` on the CPU with [`THREADS`](crate::THREADS) threads
    /// each (0.6 s to 1.0 s, WP-SB3).
    pub fn load(paths: &VoiceModelPaths) -> Result<VoiceEngine, SubtitleError> {
        runtime::prepare()?;
        let text = |p: &std::path::Path| Some(p.to_string_lossy().into_owned());
        let embedding = SpeakerEmbeddingExtractorConfig {
            model: text(&paths.embedding),
            num_threads: THREADS,
            debug: false,
            provider: Some("cpu".into()),
        };
        let config = OfflineSpeakerDiarizationConfig {
            segmentation: OfflineSpeakerSegmentationModelConfig {
                pyannote: OfflineSpeakerSegmentationPyannoteModelConfig {
                    model: text(&paths.segmentation),
                    ..Default::default()
                },
                num_threads: THREADS,
                debug: false,
                provider: Some("cpu".into()),
            },
            embedding: embedding.clone(),
            clustering: FastClusteringConfig {
                num_clusters: -1,
                threshold: CLUSTER_THRESHOLD,
                compute_confidence: false,
            },
            min_duration_on: MIN_DURATION_ON,
            min_duration_off: MIN_DURATION_OFF,
        };
        let before: HashSet<u32> = threads::snapshot();
        let diarizer = OfflineSpeakerDiarization::create(&config)
            .ok_or_else(|| SubtitleError::Model("the voice split model did not load".into()))?;
        let extractor = SpeakerEmbeddingExtractor::create(&embedding)
            .ok_or_else(|| SubtitleError::Model("the voice print model did not load".into()))?;
        if diarizer.sample_rate() != SAMPLE_RATE as i32 {
            return Err(SubtitleError::Model(format!(
                "the voice split model wants {} Hz",
                diarizer.sample_rate()
            )));
        }
        let model_threads = threads::lower_new(&before);
        Ok(VoiceEngine {
            diarizer,
            extractor,
            model_threads,
        })
    }

    /// The threads that the models made, for the priority check.
    pub fn model_threads(&self) -> &[u32] {
        &self.model_threads
    }

    /// The speech segments of `samples` (16 kHz mono) with a cluster for each voice, in
    /// milliseconds from the first sample. `progress` gets 0.0 to 1.0: an estimate while the
    /// model runs (it reports nothing), 1.0 at the end. The model call cannot stop in the
    /// middle: `cancel` stops before and after it (the call takes about 0.09 s for each
    /// second of sound).
    pub fn diarize(
        &self,
        samples: &[f32],
        progress: &dyn Fn(f64),
        cancel: &AtomicBool,
    ) -> Result<Vec<RawSegment>, SubtitleError> {
        let _priority = threads::BelowNormal::new();
        if cancel.load(Ordering::Relaxed) {
            return Err(SubtitleError::Cancelled);
        }
        let seconds = samples.len() as f64 / f64::from(SAMPLE_RATE);
        let expected = (seconds * EXPECTED_PER_SECOND).max(0.1);
        let done = AtomicBool::new(false);
        let result = std::thread::scope(|scope| {
            let job = scope.spawn(|| {
                let _priority = threads::BelowNormal::new();
                let result = self.diarizer.process(samples);
                done.store(true, Ordering::Relaxed);
                result
            });
            let started = Instant::now();
            while !done.load(Ordering::Relaxed) {
                let part = started.elapsed().as_secs_f64() / expected;
                progress((part * 0.95).min(0.95));
                std::thread::sleep(Duration::from_millis(100));
            }
            job.join()
        })
        .map_err(|_| SubtitleError::Model("the voice split stopped unexpectedly".into()))?
        .ok_or_else(|| SubtitleError::Model("the voice split gave no result".into()))?;
        if cancel.load(Ordering::Relaxed) {
            return Err(SubtitleError::Cancelled);
        }
        progress(1.0);
        let to_ms = |s: f32| (f64::from(s.max(0.0)) * 1000.0).round() as u32;
        Ok(result
            .sort_by_start_time()
            .into_iter()
            .filter(|s| s.speaker >= 0 && s.end > s.start)
            .map(|s| RawSegment {
                start_ms: to_ms(s.start),
                end_ms: to_ms(s.end),
                cluster: s.speaker as usize,
            })
            .collect())
    }

    /// The print of the speech in `spans` (milliseconds from the first sample of `samples`),
    /// or `None` for less than 0.5 s of speech. At most the first 30 s of speech count.
    pub fn print(&self, samples: &[f32], spans: &[(u32, u32)]) -> Option<Vec<f32>> {
        let _priority = threads::BelowNormal::new();
        let per_ms = f64::from(SAMPLE_RATE) / 1000.0;
        let mut speech: Vec<f32> = Vec::new();
        let max = (f64::from(MAX_PRINT_MS) * per_ms) as usize;
        for &(start, end) in spans {
            let a = ((f64::from(start) * per_ms) as usize).min(samples.len());
            let b = ((f64::from(end) * per_ms) as usize).min(samples.len());
            speech.extend_from_slice(&samples[a..b.max(a)]);
            if speech.len() >= max {
                speech.truncate(max);
                break;
            }
        }
        if speech.len() < (f64::from(MIN_PRINT_MS) * per_ms) as usize {
            return None;
        }
        let stream = self.extractor.create_stream()?;
        stream.accept_waveform(SAMPLE_RATE as i32, &speech);
        stream.input_finished();
        if !self.extractor.is_ready(&stream) {
            return None;
        }
        self.extractor.compute(&stream)
    }
}

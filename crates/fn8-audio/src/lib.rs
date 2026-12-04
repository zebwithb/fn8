//! Audio capture for clips.
//!
//! Work package WP-A1 (`docs/workplan/WP-A1.md`). Windows only.
//!
//! # API to deliver
//!
//! - `AudioTarget::{Process(u32), System}`.
//! - `AudioCapture::start(target, microphone: bool, sink: Arc<dyn AudioSink>) -> Result<AudioCapture, AudioError>`:
//!   48 kHz, 32-bit float, stereo, delivered as `AudioChunk` with the QPC `Ticks` of the first sample.
//!   `Process(pid)` uses `wasapi::AudioClient::new_application_loopback_client(pid, true)`.
//!   If process loopback fails, it falls back to `System` and reports why.
//! - `AudioCapture::active_target(&self)`, `fallback_reason(&self)`, `stop(self)`.
//! - Pure functions with tests: the mixer (game + microphone, clipping-safe) and the silence fill
//!   (loopback sends nothing during silence, so gaps in QPC time become zero samples).

#![cfg(windows)]

pub mod capture;
pub mod mixer;
pub mod silence;

pub use capture::{
    AudioCapture, AudioError, AudioTarget, CHANNELS, MIN_PROCESS_LOOPBACK_BUILD, SAMPLE_RATE,
    qpc_now_ticks,
};
pub use mixer::{
    StreamMixer, mix_chunks, mix_sample, mix_samples, mix_samples_in_place, upmix_mono_to_stereo,
};
pub use silence::{
    DEFAULT_MIN_SILENCE_GAP, SilenceFiller, fill_silence_gaps, silence_frames_for_gap,
};

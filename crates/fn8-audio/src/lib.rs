//! Audio capture for clips.
//!
//! Work packages WP-A1 (`docs/workplan/WP-A1.md`) and WP-A2 (`docs/workplan/WP-A2.md`).
//! Windows only.
//!
//! # API to deliver
//!
//! - `AudioTarget::{Process(u32), System}`.
//! - `AudioPlan { primary: AudioTarget, discord_voice: bool, microphone: bool }`.
//! - `AudioCapture::start(target, microphone: bool, sink: Arc<dyn AudioSink>) -> Result<AudioCapture, AudioError>`:
//!   48 kHz, 32-bit float, stereo, delivered as `AudioChunk` with the QPC `Ticks` of the first sample.
//!   `Process(pid)` uses `wasapi::AudioClient::new_application_loopback_client(pid, true)`.
//!   If process loopback fails, it falls back to `System` and reports why.
//! - `AudioCapture::start_plan(plan: &AudioPlan, sink: Arc<dyn AudioSink>) -> Result<AudioCapture, AudioError>`:
//!   mixes the primary source, running Discord voice trees (`Discord.exe`, `DiscordPTB.exe`,
//!   `DiscordCanary.exe`, rescanned every 5 s), and optional microphone into one stereo float track.
//!   Ignores `discord_voice` when `primary` is `System` (or falls back to `System`).
//! - `AudioCapture::active_target(&self)`, `fallback_reason(&self)`, `sources(&self) -> Vec<SourceStatus>`, `stop(self)`.
//!   `has_failed(&self)`: the primary stream or the microphone had a read error (device
//!   removed). The capture does not recover by itself; the recorder starts a new one.
//! - Pure functions with tests: the Discord root-finder (`find_discord_roots`), plan rules
//!   (`should_capture_discord`), the N-stream QPC mixer (`MultiStreamMixer`, plus WP-A1's
//!   `StreamMixer` and `mix_sample`), and silence fill (`SilenceFiller`, `silence_frames_for_gap`).

#![cfg(windows)]
#![warn(missing_docs)]

pub mod capture;
pub mod discord;
pub mod mixer;
pub mod silence;

pub use capture::{
    AudioCapture, AudioError, AudioPlan, AudioTarget, CHANNELS, MIN_PROCESS_LOOPBACK_BUILD,
    SAMPLE_RATE, SourceKind, SourceStatus, qpc_now_ticks, should_capture_discord,
};
pub use discord::{
    DISCORD_EXES, DiscordRoot, ProcessInfo, find_discord_roots, find_running_discord_roots,
    is_discord_exe, list_running_processes,
};
pub use mixer::{MultiStreamMixer, StreamId, StreamMixer, mix_sample};
pub use silence::{DEFAULT_MIN_SILENCE_GAP, SilenceFiller, silence_frames_for_gap};

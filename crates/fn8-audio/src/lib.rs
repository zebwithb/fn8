//! Audio capture for clips.
//!
//! Work packages WP-A1 (`docs/workplan/WP-A1.md`) and WP-A2 (`docs/workplan/WP-A2.md`).
//! Windows only.
//!
//! # API to deliver
//!
//! - `AudioTarget::{Process(u32), System}`.
//! - `AudioPlan { primary: AudioTarget, discord_voice: bool, music: bool, microphone: bool,
//!   microphone_device: Option<String>, noise_suppression: bool, push_to_talk:
//!   Option<Arc<TalkSwitch>> }` (WP-A5: the endpoint ID of the microphone, `None` = the
//!   default input device; WP-A6: `music`; WP-MD4: `noise_suppression`; WP-MD5:
//!   `push_to_talk`).
//! - `AudioCapture::start(target, microphone: bool, sink: Arc<dyn AudioSink>) -> Result<AudioCapture, AudioError>`:
//!   48 kHz, 32-bit float, stereo, delivered as `AudioChunk` with the QPC `Ticks` of the first sample.
//!   `Process(pid)` uses `wasapi::AudioClient::new_application_loopback_client(pid, true)`.
//!   If process loopback of the game fails, it records like `System` and reports why.
//! - `AudioCapture::start_plan(plan: &AudioPlan, sink: Arc<dyn AudioSink>) -> Result<AudioCapture, AudioError>`:
//!   mixes the primary source, running Discord voice trees (`Discord.exe`, `DiscordPTB.exe`,
//!   `DiscordCanary.exe`), running music apps and browsers (`MUSIC_EXES`, both rescanned
//!   every 5 s), and optional microphone into one stereo float track.
//! - WP-A6 (`docs/workplan/WP-A6.md`): `System` (no game, or the game loopback failed)
//!   records each app that plays sound by process loopback, found through the audio sessions
//!   of all active render devices (polled every 1 s). Without process loopback (Windows
//!   build before `MIN_PROCESS_LOOPBACK_BUILD`, or activation fails) it records the system
//!   loopback as one track and ignores `discord_voice` and `music`. `route_sources` keeps
//!   each app in one track only (`apps` module documentation).
//! - `AudioCapture::active_target(&self)`, `per_app(&self)` (WP-A6: each app on its own),
//!   `fallback_reason(&self)`, `sources(&self) -> Vec<SourceStatus>`, `stop(self)`.
//!   `has_failed(&self)`: the primary stream had a read error (device removed). The
//!   capture does not recover by itself; the recorder starts a new one.
//!   WP-A9: the microphone reopens by itself (the same device, or the default device when it
//!   is gone) after a read error or 2 s without a packet, and logs it (`mic_watch`).
//!   `missing_microphone(&self) -> Option<&str>`: the name of a chosen microphone that was
//!   not active at the start (the capture records the default microphone instead).
//! - WP-A4 (`docs/workplan/WP-A4.md`): `AudioCapture::start_plan_with_tracks(plan, sink,
//!   tracks: Arc<dyn TrackSink>)` also pushes each source on its own (`TrackSink::push(track:
//!   fn8_types::tracks::TrackId, chunk)`): the game (the Desktop apps, or the system
//!   loopback), the sum of the Discord clients, the sum of the music apps (WP-A6), the
//!   microphone (mono). `AudioCapture::tracks(&self) -> &[TrackId]`.
//!   `MultiStreamMixer::with_groups(.., group_channels)`, `add_stream_to_group(g)` and
//!   `emit_until_split(target, out, group_out)` give the group sums next to the mix.
//! - WP-A5 (`docs/workplan/WP-A5.md`): `list_input_devices() -> Result<Vec<InputDevice>, AudioError>`,
//!   `InputDevice { id, name, is_default }`: the active capture endpoints, without an audio
//!   client (listing never opens a microphone). `choose_input_device(configured, devices) ->
//!   MicChoice { endpoint: MicEndpoint, missing }`: the pure device choice.
//!   `is_endpoint_active(enumerator, id)`: the state of one endpoint, for the device watch.
//! - WP-U15 (`docs/workplan/WP-U15.md`, `design/v2/spec.md` section 25, way 2): the level
//!   meter of Settings > Audio. `MicMeter::start(device: Option<String>, noise_filter: bool,
//!   sink: FnMut(MeterReading) -> ControlFlow<()>) -> Result<MicMeter, AudioError>` opens its own
//!   shared-mode capture stream on the microphone (chosen as the recorder chooses it) and gives
//!   a `MeterReading { health: MeterHealth, peak_db: i8 }` for each 100 ms window
//!   (`METER_WINDOW`): the peak of all
//!   channels in dB, rounded, from -60 (`METER_FLOOR_DB`, also for only zeros) to 0.
//!   `MeterHealth::{Open, Muted, Reopening, Failed}` follow the rules of `mic_watch`. A drop of the
//!   `MicMeter`, or `Break` from the sink, closes the stream. `peak_db(peak: f32) -> i8`.
//!   WP-MD4: with `noise_filter`, the peak is of the sound after the noise filter.
//! - WP-MD4 (`docs/workplan/WP-MD4.md`): the noise filter of the microphone (`denoise`,
//!   RNNoise through `nnnoiseless`). With `AudioPlan::noise_suppression`, the microphone is
//!   averaged to mono and cleaned before it reaches the `Mic` track and the mix; its packets
//!   keep the time of their input, so the filter adds no delay to the clip.
//! - WP-MD5 (`docs/workplan/WP-MD5.md`): push-to-talk (`talk`). `TalkSwitch` (`new`,
//!   `set_enabled(bool)`, `set_held(bool)`, `state() -> TalkState { Off, Up, Down }`,
//!   `mic_held()`) is the shared state of the key. With `AudioPlan::push_to_talk`, the gate of
//!   the microphone stream (after the noise filter, before its track and the mix) gives zeros
//!   while the key is up, fades each edge over `TALK_FADE_FRAMES` (20 ms) and keeps the voice
//!   `TALK_TAIL_FRAMES` (150 ms) after the key-up. A change of the switch applies at the next
//!   packet, also in a running capture.
//! - Pure functions with tests: the app root-finders (`find_discord_roots`, `find_music_roots`,
//!   `find_app_roots`), the app routing (`route_sources`), plan rules (`should_capture_discord`,
//!   `should_capture_music`), the N-stream QPC mixer (`MultiStreamMixer`, plus WP-A1's
//!   `StreamMixer` and `mix_sample`), and silence fill (`SilenceFiller`, `silence_frames_for_gap`).

#![cfg(windows)]
#![warn(missing_docs)]

pub mod apps;
pub mod capture;
mod denoise;
pub mod device;
pub mod discord;
mod meter;
mod mic_watch;
pub mod mixer;
pub mod silence;
pub mod talk;

pub use apps::{
    AUDIO_ROUTER_EXES, AppSource, AudioSession, FN8_EXES, MUSIC_EXES, RouteRules, find_music_roots,
    is_audio_router_exe, is_fn8_exe, is_music_exe, route_sources,
};
pub use capture::{
    AudioCapture, AudioError, AudioPlan, AudioTarget, CHANNELS, MIN_PROCESS_LOOPBACK_BUILD,
    SAMPLE_RATE, SourceKind, SourceStatus, TrackSink, qpc_now_ticks, should_capture_discord,
    should_capture_music,
};
pub use device::{
    InputDevice, MicChoice, MicEndpoint, choose_input_device, is_endpoint_active,
    list_input_devices,
};
pub use discord::{
    AppRoot, DISCORD_EXES, ProcessInfo, find_app_roots, find_discord_roots,
    find_running_discord_roots, is_discord_exe, list_running_processes,
};
pub use meter::{METER_FLOOR_DB, METER_WINDOW, MeterHealth, MeterReading, MicMeter, peak_db};
pub use mixer::{MultiStreamMixer, StreamId, StreamMixer, mix_sample};
pub use silence::{DEFAULT_MIN_SILENCE_GAP, SilenceFiller, silence_frames_for_gap};
pub use talk::{TALK_FADE_FRAMES, TALK_TAIL_FRAMES, TalkState, TalkSwitch};

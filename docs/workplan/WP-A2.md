# WP-A2: game + Discord voice + microphone in one audio track

Lane: Gemini 4 Neon, thought level high (agy). Wave 2. Depends on: WP-A1 (merged).

## Goal

The owner chose the default sound of a clip: **the game, the Discord voice chat of friends, and the owner's microphone**, each as a separate on/off setting (`fn8_types::config::AudioConfig`: `source`, `discord_voice`, `microphone`; all on by default). Other PC sounds (music, browser) stay out. Discord plays only the first audio track of a clip, so all sources go into one mixed track.

## Your files

- `crates/fn8-audio/**`

## Read first

1. `docs/PLAN.md` section 5.5 and `docs/research/audio-mux-hotkey.md` question 1.
2. `crates/fn8-audio/src/{lib,capture,mixer,silence}.rs` (WP-A1: process loopback, system fallback, `StreamMixer` for game + mic, silence fill, 100 ms lag for late packets).
3. `crates/fn8-types/src/config.rs` (`AudioConfig`, `AudioSource`).
4. `docs/workplan/wave1-review.md`, WP-A1 entry (device change risk).

## Deliver

1. A new entry point. Keep `AudioCapture::start` working.
   - `AudioPlan { primary: AudioTarget, discord_voice: bool, microphone: bool }`
   - `AudioCapture::start_plan(plan: &AudioPlan, sink: Arc<dyn AudioSink>) -> Result<AudioCapture, AudioError>`
   - `AudioCapture::sources(&self) -> Vec<SourceStatus>`: one entry for each source (kind, PID, attached or not, fallback or error text). The recorder prints it and the tray tooltip will show it.
2. Discord sources:
   - Find the root process of each running `Discord.exe`, `DiscordPTB.exe` and `DiscordCanary.exe` (a process whose parent has a different exe name). The owner runs Discord and DiscordPTB at the same time. Attach one process loopback (include the process tree) to each root.
   - Look again every 5 s: attach when Discord starts, drop the source when it exits.
   - With `primary = System`, ignore `discord_voice`: system audio already contains Discord.
   - Put the root-finder in a pure function over a process list `(pid, parent_pid, exe)`, so tests need no running Discord.
3. Mixer for N sources: generalize the mixer to any number of streams aligned on the QPC clock, one 48 kHz stereo float output, silence fill for each stream, sum limited to -1.0..1.0 without wrap-around. A source that attaches later starts with silence before its first packet. A source that drops ends with silence.
4. Keep the 100 ms lag for late packets and the QPC time of each output chunk.

## Rules for this package

- **Never open the microphone, in tests or in any run.** Test the microphone path only through the pure mixer with synthetic samples. Live tests use `microphone: false`.
- No audio output streams without `FN8_ALLOW_AUDIO_RENDER=1` (COMMON.md desktop rule 1).
- Do not change the owner's Discord or Windows sound settings.

## Acceptance (fail when a limit is exceeded)

1. Pure tests: the root-finder (Discord and DiscordPTB together, child processes, a process named `discord.exe` in another tree, no Discord); the N-stream mixer (3 streams, clipping, a late source, a dropped source, different chunk lengths); the plan rules (`System` ignores `discord_voice`).
2. `live_plan_two_process_sources`: a plan with `primary = Process(own PID)` and the own PID also as a second process source (through a test-only hook or the same code path). 2 s. The output is continuous within 1% of 96,000 frames, and both sources show as attached.
3. `live_discord_attach`: if Discord or DiscordPTB runs, `start_plan` with `discord_voice: true` attaches at least one Discord source within 6 s. If none runs, print "skipped: Discord is not running" and pass.
4. `cargo clippy -p fn8-audio --all-targets -- -D warnings` and `cargo test -p fn8-audio` pass. Run the `live_` tests with `-- --ignored`.
5. Report: the number of Discord roots found on this PC, and the output frame count of each live test.

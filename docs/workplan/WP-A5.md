# WP-A5: choose the microphone (input device)

Lane: Opus 5.5, thinking medium (omp). Wave 2. Depends on: WP-REC, WP-U2, WP-X1 (merged). Contract on master: `AudioConfig::microphone_device` in `crates/fn8-types/src/config.rs`, the TypeScript field in `ui/src/lib/types.ts`, and the config writer in `crates/fn8-ui/src/config_store.rs`.

## Goal

The owner asked (2026-12-04): "it should be possible to change audio input/output devices", then "do input only". Today fn8 always records the Windows default microphone. Let the owner choose the microphone in Settings. Output devices stay as they are (fn8 records game and Discord audio by process, not by device).

The owner uses SteelSeries Sonar, which adds virtual devices (for example "Sonar - Microphone"), so the list can have several similar names: show the full Windows device name.

The look is design v2, which the owner approved: black and white only, square corners, few words (labels of 1 to 3 words, explanations in a `?` tooltip), symbols for states. See `design/v2/spec.md` sections 7 (settings rows) and 10.

## Your files

- `crates/fn8-audio/**`, `crates/fn8/**`
- `crates/fn8-ui/**`
- `ui/src/lib/screens/Settings.svelte`, `ui/src/lib/backend.ts`, `ui/src/lib/mock.ts`, `ui/src/lib/types.ts`, `ui/src/lib/fixtures/**`, new test files in `ui/src/lib/`

Read-only: everything else. WP-U2F works at the same time on the editor (`Editor.svelte`, `Timeline.svelte`, `ui/src/styles/**`, `ui/scripts/**`, `ui/package.json`): do not edit those. If you need a style, use the existing components and classes.

## Deliver

1. `fn8_audio::list_input_devices() -> Result<Vec<InputDevice>, AudioError>`, `InputDevice { id: String, name: String, is_default: bool }`: the active capture endpoints (`IMMDeviceEnumerator::EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)`) with their friendly names. It must not activate an audio client: listing never opens a microphone.
2. The recorder opens the chosen device by ID (`IMMDeviceEnumerator::GetDevice`). `None` keeps today's behavior (the default device, which follows a change of the default). When the chosen device is missing at audio start, record the default device, print one line, and send `Event::Error` once with the device name. The device-change watch of WP-REC watches the chosen device when one is set (it comes back, or it goes away) and the default device otherwise.
3. A config reload that changes only `microphone_device` restarts only the audio, like the other audio switches (the video ring stays).
4. `fn8-ui`: a `list_input_devices` command on the `Backend` trait (real: `fn8_audio::list_input_devices`; mock: 3 sample devices, one of them the default, one with a long Sonar-style name).
5. Settings, section Audio: a row `Mic device` with a `Select`: first `Default` with the current default name in it, then each active device by name. Disabled while `Microphone` is off. A saved device that is not active shows a warning mark and the text `Missing`, and the tooltip says that fn8 records the default device. The help tooltip is 1 short sentence.

## Rules

COMMON.md applies: never open a microphone (listing endpoints is allowed, activating an audio client on a capture device is not), nothing visible or audible, do not start the Tauri window (check in `bun run dev:mock` with a headless browser). Tests that touch live Windows audio are `#[ignore]` with names that start with `live_`.

## Acceptance (fail when a limit is exceeded)

1. Unit tests for the device choice (a pure function: configured ID and device list in, endpoint and a "missing" flag out): ID present, ID missing (default chosen, flag set), `None` (default), empty list.
2. A `live_` test lists the input devices and checks that each has a non-empty ID and name and that at most one is the default. It must not open a stream.
3. A recorder test with a fake device source: a reload that changes only `microphone_device` restarts the audio and keeps the video ring (the next clip is longer than the time since the reload).
4. `cargo clippy -p fn8-audio -p fn8 -p fn8-ui --all-targets -- -D warnings`, `cargo test -p fn8-audio -p fn8 -p fn8-ui`, `bun run check`, `bun test`, `bun run design-check` pass.
5. In the final report, show one headless screenshot of Settings, section Audio, in mock mode (dark), with the device list open (Markdown image, absolute path).
6. Report the owner test: choose another microphone in Settings while `fn8.exe` runs, save one clip, and hear that microphone in it.

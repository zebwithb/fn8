# WP-GP9: Settings in GPUI: the sections Clip, Audio and Save

Lane: Opus 5.5, thinking medium (omp). Depends on: the base of the GPUI app (merged). Beside you: WP-GP10 and WP-GP11 build the other sections of Settings, each in its own files.

## Goal

`docs/workplan/GPUI-SCREENS.md` has the rules of each screen package. You build 3 sections of Settings. A row of Settings is a label, a control and a help glyph: the owner asked for exactly this ("explanation can be solved with little symbols or helps symbols"). Each change is stored at once, and the window shows it at once.

These sections hold choices that the owner made in words, so each text and each default is fixed:

- Clip: the profiles `Fluid` (the default), `Sharp` and `Classic`; the resolution `Auto`, `720p`, `1080p`, `1440p`, `4K`; `Advanced` with the larger limits, the bitrate, the quality floor, the encoder speed `Fast`, `Balanced`, `Slow`, the frame rate, the audio bitrate and the GPU.
- Audio: the game, Discord voice and the microphone as separate settings, the microphone device, the bar `Mic level` (the app opens the microphone while Settings > Audio is open, the owner's choice; the number next to the bar stays), `Noise filter`, `Push to talk`, `Loudness` (off by default), and `Balance` (while `Balance` is on, the row `Loudness` is disabled with the help text `Balance already sets the loudness of each clip.`).
- Save: the save key (F8 by default: "I always press the f8 key to clip"), the long key, the sound.

## Sources

- `ui/src/lib/screens/Settings.svelte` (1,310 lines: read all of it; your parts are the sections Clip, Audio and Save with their script logic), `ui/src/lib/components/KeyRecorder.svelte`, `MicLevel.svelte`.
- `design/v2/spec.md`: sections 7 (Settings), 15 (the resolution, `Advanced`, the GPU), 17 (the rows that follow the buffer), 25 (the mic level: read all of it), 23 (motion), and the parts about the save key, the long key and push to talk.
- Mockups: `design/v2/screens/settings-*.html` of your sections.
- Logic: `fn8_view::{budget, format, mic_level, buffer, motion}`, `fn8_types::config`, `fn8_ui::config_store`.
- The rules of the web checks: `ui/scripts/settings-check.ts`, `mic-check.ts`, `talk-check.ts`.
- The pattern: `screens/settings/capture.rs`.

## Your files

`crates/fn8-app/src/screens/settings/clip.rs`, `audio.rs`, `save.rs`, `crates/fn8-app/src/kit/level.rs`, a new file `crates/fn8-app/src/kit/key_recorder.rs` (with its 1 `pub mod` line in `kit/mod.rs`, the only line that you add outside your files), `crates/fn8-app/tests/screens/settings_clip_audio_save.rs`.

## What to build

1. Each row of the 3 sections, in the order of the Svelte screen, with its control, its help text, its disabled rule and what it writes to the config (`update_config`; a change that restarts the buffer shows the notice `Buffer restarts` through the model).
2. The rows that depend on other values: `Advanced` shows and hides its rows; the limit field changes its maximum (`kit::number`, `set_spec`); the floor follows the profile; the GPU list comes from the backend; `No AV1` when the PC has no AV1 encoder.
3. The key recorder (`kit/key_recorder.rs`): on `kit::keycap`. It listens for the next key or mouse button with its modifiers, shows what it hears, refuses the keys that the Svelte recorder refuses (with its text), ends on Esc, and takes each key while it listens (the key context `kit::KEY_CAPTURE`: no key of the shell or of the screen acts). The key names come from `fn8_types::config` (`key_label`, `KeyChord::label`). The save key, the long key and push to talk use it. The route orders `Test` and `Change` of the section Save (`Section::order`).
4. The mic level (`kit/level.rs` and the row in `audio.rs`): the bar with its states (`Loud`, `Muted`, `Reconnecting`, `Cannot open`), the number, and the lease: the section asks the model for the meter only while it shows (`Section::shown`), and stops it when it hides. In a test and in the demo the meter is the quiet one: you never open a microphone. The bar draws only when its value changes.
5. The tests of the keys of Settings (the save key test, the push to talk test, `Play sound`): through the model; the real calls are gated.

## Acceptance (beside `GPUI-SCREENS.md` section 5)

1. Each row writes its value: a test changes each control and reads the config of the mock.
2. With `Balance` on, `Loudness` is disabled with its help text. With `Advanced` off, its rows are gone and the limit ends at 50.
3. The key recorder: Ctrl+Shift+F9 is heard as that chord; Esc ends with no change; while it listens, `?`, `Q` and Ctrl+, do nothing; a refused key shows its text.
4. The mic meter runs only while the section Audio shows: leave the section, leave Settings, hide the window: each stops it. With a still level the window draws 0 frames.
5. Pictures: each of the 3 sections, `Advanced` on, the recorder while it listens, the mic level in each of its states, `Loudness` disabled by `Balance`.

## Not your work

The sections of WP-GP10 and WP-GP11, the section list of Settings, the audio engine.

## Notes from the last review of the base

1. The map from what GPUI gives (the name of a key, a mouse button, the held modifiers) to a Windows virtual-key code is yours: `ui/src/lib/format.ts` has the rules (`codeToVk`, `mouseButtonToVk`, `isModifierCode`, `reservedKeyName`, `eventMods`), and they have no Rust form yet. Put it in `kit/key_recorder.rs`, with a test for each key of the Svelte map.
2. A key that the Svelte recorder takes and that GPUI 0.3.0 does not name (the reviewers expect PrintScreen, Scroll Lock and Pause): say so in your report, with the place in the GPUI source.
3. The Svelte recorder listens on the whole window. Yours needs the focus. Decide what ends the listening when the focus leaves it, by what the Svelte recorder does when the window loses the focus.
4. `GPU` is a select whose list has disabled entries (`kit::MenuButton` with the look of a select), and `Profile` has a help glyph after each of its cells: `GPUI-KIT.md` has both.

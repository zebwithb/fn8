# WP-GP12: the first run in GPUI

Lane: Gemini 4 Neon, thought level high (agy). Depends on: the base of the GPUI app (merged). Beside you: 8 other screen packages, each in its own files.

## Goal

`docs/workplan/GPUI-SCREENS.md` has the rules of each screen package. You build the first run: the 3 steps that a new user sees once. It is the first thing that a friend of the owner sees of fn8, so each step is short and each control works with the mouse and with the keys. The name of the app comes from its last step: "I always press the f8 key to clip" (the user presses the save key, and fn8 shows that it heard it).

## Sources

- `ui/src/lib/screens/FirstRun.svelte` (202 lines), `ui/src/lib/components/PcFindings.svelte`, `Slider.svelte`, and the part of `ui/src/lib/components/TopBar.svelte` for the mode `setup`.
- `design/v2/spec.md`: section 8 (the first run), the part of section 21 about the PC check in step 1 (`Blocks` shows and `Next` stays on; one list, the worst first), section 23 (motion).
- Mockups: `design/v2/screens/first-*.html`.
- Logic: `fn8_view::{pc_check, format}`, `fn8_types::config` (the key names), the backend calls `is_first_run`, `complete_first_run`, `test_hotkey`, the PC check part of the model.

## Your files

`crates/fn8-app/src/screens/first_run.rs`, `crates/fn8-app/tests/screens/first_run.rs`.

## What to build

1. The 3 steps with their texts, their help glyphs and their buttons (`Back`, `Next`, the last button): step 1 with the state of the recorder and the encoder and the line of the PC check (`kit::findings`), step 2 with the size limit, step 3 with the test of the save key on the large keycap (`kit::keycap`, hero size) in its states (waiting, received, missed).
2. The rules that block `Next` (the recorder absent, the encoder failed, a check that runs, the key test that waits), each as in the Svelte screen.
3. The end: `complete_first_run` with the chosen limit, then the Library. The top bar shows `fn8` and `Setup` only while the first run shows (the shell does this for the route `Setup`).
4. The keys: Enter for the main button, Esc and the others of the Svelte screen; the focus is on the main button of each step when the step opens.
5. The key test goes through the model: in a test and in the demo the mock answers; no real key is read.

## Acceptance (beside `GPUI-SCREENS.md` section 5)

1. Each step from mock states: the recorder absent, the encoder failed, a PC check with a finding of the level `Blocks` (it shows, and `Next` stays on), no finding.
2. The key test: waiting, then received; waiting, then missed; `Next` is off while it waits.
3. The end writes the chosen limit and opens the Library; a second start shows no first run.
4. The focus is on the main button of each step, and Enter goes on.
5. Pictures: each of the 3 steps, step 1 with a finding, step 3 in each of its 3 states.

## Not your work

The top bar, the Library, Settings, the PC check itself.

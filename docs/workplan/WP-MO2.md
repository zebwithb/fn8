# WP-MO2: build the motion of the fn8 window

Lane: build, Gemini 4 Neon thinking high (Antigravity). Depends on: WP-MO1 on master (`design/v2/spec.md` section 23 with the owner's answers in 23.10, `design/v2/motion/demo.html`), WP-PF3 on master (UI performance).

## Goal

The owner said (2026-12-10): "what i want to do is add clean, responsive and fast animations to the app".

The owner saw the demo and chose (section 23.10, binding):
1. Variant `Quick` (100 to 180 ms, `cubic-bezier(0.2, 0, 0, 1)`). Build only the `Quick` column of section 23.1.
2. A `Motion` switch in Settings > App, On by default.
3. The clip card grows into the player (place 1, View Transition).
4. The timeline does NOT move (place 7 is not built: folds, the workspace swap and the panel tabs stay 0 ms).
5. A new F8 clip: the other cards shift and the new card wipes in (place 6).

Build places 1, 2, 3, 4, 5, 6 and 8 of section 23.3 in the app, with the rules of section 23.2 and the checks of section 23.7. When you are done, section 3.11 of the spec says what section 23.6 says (with place 7 removed).

## The owner's direction (binding)

- The look: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)". Grayscale only, monospace, `border-radius: 0` in every frame, minimal. Modern, not retro.
- No "AI slop" motion: no fade-in of each element on load or scroll, no springs, no bounce, no overshoot, no glow or blur, no animated gradients.
- fn8 runs beside a game: zero work while idle (no `infinite`, no decorative `requestAnimationFrame` loop), only `transform`, `opacity`, `clip-path`. Input never waits for an animation, each animation can be interrupted. `prefers-reduced-motion: reduce` gives 0 ms.
- No new npm dependency: CSS, Svelte 5 `svelte/transition`, `svelte/animate` (`flip`), and `document.startViewTransition`.

## What to build

1. **Tokens.** `ui/src/styles/tokens.css` and `design/v2/tokens.css`: the 8 tokens of section 23.1 with the `Quick` values; `--dur-progress` goes (replaced by `--dur-fast`); the reduced-motion block and `:root[data-motion="off"]` set the 5 animated durations to `0ms`. Keep `--dur-instant`, `--dur-confirm`, `--dur-snackbar`, `--dur-undo`, `--dur-tray-flash`.
2. **One helper** in `ui/src/lib/` (for example `motion.ts`): reads whether motion is on (the setting AND not reduced motion), gives the duration of a token in ms for Svelte `flip` and transitions, and wraps `document.startViewTransition` (calls `skipTransition()` on a transition that still runs before it starts a new one; with motion off it changes the screen at once with no transition).
3. **The places** (section 23.3): 1 `App.svelte` screen change Library to Editor and back; 2 `Segmented.svelte` and `Switch.svelte` indicator; 3 menus, popovers, tooltips, `Wheel`; 4 `Snackbar.svelte`; 5 `Queue.svelte` rows; 6 `Library.svelte` new card after F8; 8 the 2 progress fills to `transform: scaleX()` and the `Copied` check wipe. Not place 7: `Timeline.svelte` and `SubtitlesPanel.svelte` get no motion.
4. **The setting `ui.motion`** (bool, default `true`). Contract files granted to you by name (follow this order; all in the same commit):
   - `crates/fn8-types/src/config.rs`: the field in `UiConfig` with a doc comment (the owner's words, 2026-12-10, section 23.10) and `motion: true` in `impl Default`.
   - `crates/fn8-ui/src/config_store.rs`: the writer line in the `UiConfig` destructure, and `motion: false` in `changed_config()` (the value that is NOT the default).
   - `crates/fn8-ui/tests/contract.rs`: `"ui.motion"` in the sorted key list of `old_settings_survive_the_advanced_settings`.
   - `ui/src/lib/types.ts` and `ui/src/lib/contract.test.ts` (shape `bool`).
   - Fixtures: `FN8_UPDATE_FIXTURES=1 scripts/low.cmd cargo test -p fn8-ui --test contract`. Only `ui/src/lib/fixtures/config.json` must have a real change. If other fixtures show as changed only by line ends, restore their line ends (do not commit line-end noise).
   - Proof of the stored value: a test that writes a config with `motion = false`, reads it back, and finds `false`. It must fail if the writer drops the key.
5. **Settings > App:** a row `Motion` with an `Off`/`On` switch below `Theme`, label only (1 word), a help glyph with the tooltip `Short moves when a state changes. Windows reduced motion turns them off.` (section 3: no visible text over 6 words). The switch sets `data-motion` on `<html>` at once, with no restart. Add the row to the Settings mockup of `design/v2/screens/` so the design check sees app and mockup equal.
6. **Checks.** Add the 8 rules of section 23.7 to `design/v2/check.py` and `ui/scripts/design-check.ts`, each with its self-test bad input that must fail. Rule 3 and rule 8 run in the headless browser (`document.getAnimations()` after settling, and on first mount of Library, Editor, Settings, FirstRun). Add one rule for answer 4: no `transition` or `animation` in the timeline styles.
7. **Spec.** Rewrite section 3.11 as section 23.6 says, without place 7. Add a line `23.11 The build (WP-MO2)` with what was built and the checks.

## Acceptance (each must be able to fail)

1. The 9 motion checks pass on the app; each self-test bad input fails.
2. An idle Library, Editor and Settings in the headless browser: `document.getAnimations().length === 0` after 1 s.
3. With `emulateMedia({ reducedMotion: "reduce" })`, and with `ui.motion = false`, each of the 5 duration tokens computes to `0ms`, and a click on `Queue`, `...` and a clip card starts 0 animations.
4. Interruption: 2 clicks on a clip card and `Esc` within 50 ms leave the Library screen shown with no error in the console, and a new click works in the next frame.
5. The 2 progress fills have no `width` transition (`grep` in `ui/src`).
6. `bun run check` 0 errors, `bun test`, `bun run design-check`, `bun run queue-check`, `bun run settings-check`, `bun run timeline-check` pass; `cargo fmt --all --check`, `cargo clippy -p fn8-types -p fn8-ui --all-targets -- -D warnings`, `cargo test -p fn8-types -p fn8-ui` pass. Run each through `scripts/low.cmd`.

## Your files

- `ui/src/**` (not `ui/src/lib/fixtures/` except `config.json`), `ui/scripts/design-check.ts`, `ui/scripts/*-check.ts` only where a motion check needs it.
- `design/v2/tokens.css`, `design/v2/check.py`, `design/v2/spec.md` (sections 3.11 and 23 only), `design/v2/screens/` (only the Settings > App mockup row and its screenshots).
- The contract files of step 4, only for `ui.motion`.

Read-only: everything else.

## Rules

1. COMMON.md applies. Section 3.7: synthetic data only (the user `Sam`, invented clips and games).
2. Open no window: browsers run headless. Play no sound. Run each build and test through `scripts/low.cmd`: the owner may play a game. Run no `gpu_` test. Never start or stop the owner's fn8.
3. Commit early and often on your branch (a quota limit can stop the run). Do not merge, do not push.
4. Give counts in your report, not time estimates.

## Report

Per COMMON.md section 5: what you built (the 7 places, the switch), the checks with counts, 2 PNG frames of the real app (mock mode, headless) in the middle of a motion as Markdown images with absolute paths, contract change requests, and what only the owner can test (the feel on a real monitor beside a game).

# WP-U13: the switch `Balance` in Settings > Audio (the row in the app, the rows of the spec, the mockup)

Lane: Opus 5.5, thinking medium (omp). Depends on: the contract commit `2315e29` (`audio.balance` in the Rust type, in `ui/src/lib/types.ts`, in the shape test and in the config fixture). WP-A8 (the engine of the rule) runs at the same time. It touches none of your files.

## Goal

The owner said (2026-12-09): "loudness should be default off, might mess it up too much, normalizing sound night be better for example different speaker volumes but still equalized". After the owner heard examples, the owner chose: "Build the rule for the sources (my advice). Agents build it into fn8. I get a test package and test 1 session."

The owner chose the name of the switch in a form: `Balance`. The form showed its help text: "fn8 makes the game, the voices and the music about equally loud in each saved clip." The form also said: the switch is in Settings > Audio, it is off by default, and "With the switch on, `Loudness` has no effect, because the new rule also sets the loudness of the clip."

You build this row, and you write it into the spec and into the mockup. The engine reads `audio.balance` (WP-A8). After both packages the integrator makes a test package, and the owner tests 1 session.

Read first: `design/v2/spec.md` sections 7 (the control table and its rules), 10.6 (the tooltips) and 13.4, `ui/src/lib/screens/Settings.svelte` (the section `Audio`, the rows `Discord voice` and `Loudness`), `design/v2/build.py` (`settings_audio`), and `ui/scripts/settings-check.ts`.

## Decisions of the integrator

They are fixed. The owner approved the name and the help text. If one cannot hold, stop and write why.

1. The row. Section `Audio`, directly after the row `Loudness`. The name is `Balance`. The control is a switch. It reads and writes `audio.balance`. Its look is the look of the row `Loudness`.
2. Its tooltip: `fn8 makes the game, the voices and the music about equally loud in each saved clip.`
3. `Balance` is disabled when `Source` is `Off` and `Microphone` is off. That is the rule of `Loudness`.
4. While `Balance` is on, the row `Loudness` is disabled. Its switch keeps the stored value: the app does not change `audio.normalize`. Its tooltip is then: `Balance already sets the loudness of each clip.` This is the pattern of the row `Discord voice` with `Source` at `System`.
5. A click on `Balance` changes only `audio.balance` in the settings file.
6. No other text and no other look of the app changes.

## What to build

### Part A: the spec (`design/v2/spec.md`)

1. Section 7, the control table: a row after `Loudness`: `| Audio | `Balance` | Switch | `audio.balance` (new, WP-A8) |`.
2. Section 7, "More rules", rule 3: add the rules of decisions 3 and 4, with the tooltip of decision 4. Say that `Balance` is off by default (the owner, 2026-12-09).
3. Section 10.6, the tooltip table: a row after `Loudness` with the tooltip of decision 2. The row `Loudness` gets its second tooltip: "While `Balance` is on: ...".
4. Section 13.4, point 5. The new text: "The separate tracks hold the sound as recorded. fn8 stores the gain of the saved mix in the tracks file: the loudness gain of `audio.normalize`, or with `Balance` the mix gain and the gain of each track. The player and the export apply these gains below the volume of a lane. If not, rule 4 of section 6.13 is false."
5. Keep the style of the spec: short sentences, the words of the app in code marks.

### Part B: the mockup (`design/v2`)

1. `build.py`, `settings_audio`: the row `Balance` after `Loudness`, with its tooltip, off. Change no other row.
2. Build the pages and the screenshots as the design packages do (`build.py`, then `check.py --screenshots`). Commit only files with a real change: a file that differs in its line ends only is not a change. Give the count of the pages that changed.

### Part C: the app (`ui/`)

1. `ui/src/lib/screens/Settings.svelte`: the row of decisions 1 to 5.
2. The doc comments that name the gain of a track: `gainDb` of `TrackAudio` in `ui/src/lib/audio.ts`, `fileGainDb` of `MixLane`, and `trackLevels` in `ui/src/lib/backend.ts`. The new meaning: the gain of this track in the saved mix (the gain of the mix, and with `Balance` also the gain of the track). No code of the player changes: it applies this gain to each lane today.

## Tests (each test fails without its change)

1. `ui/scripts/settings-check.ts` (headless, muted, no window), new steps for the section `Audio`:
   1. The rows of the section in their order end with `Loudness`, `Balance`.
   2. `Balance` is off in the mock settings, and its tooltip is the text of decision 2.
   3. A click on `Balance`: the config has `audio.balance` true and no other value changed. The switch `Loudness` is disabled and keeps its state, and its tooltip is the text of decision 4.
   4. A second click: `audio.balance` false, `Loudness` is enabled, and its tooltip is the text of today.
   5. With `Source` at `Off` and `Microphone` off: `Balance` and `Loudness` are disabled.
2. The checks of today pass: `bun run check`, `bun test`, `bun run design-check`, `bun run settings-check`, and the design check of `design/v2` (`check.py`). If `design-check` compares the app with the mockup of the section `Audio`, the row must be equal in both.

## Deliver

1. The row, the spec, the mockup and the check. One commit or more with a clear subject.
2. Your final message: each file that changed with 1 line, the count of the pages and the screenshots that changed, each check with its result, 2 screenshots of the section `Audio` (dark and light) by their repository paths, and each place where you differ from this brief, with the reason.

## Your files

- `design/v2/spec.md`: only the 4 places of part A.
- `design/v2/build.py`: only `settings_audio`. Each generated page and each screenshot that changes because of it.
- `ui/src/lib/screens/Settings.svelte`: only the section `Audio`.
- `ui/scripts/settings-check.ts`.
- `ui/src/lib/audio.ts` and `ui/src/lib/backend.ts`: only the doc comments of part C, point 2.

Read-only: everything else. This includes `crates/**`, `ui/src/lib/types.ts`, `ui/src/lib/fixtures/**`, `ui/src/lib/contract.test.ts`, `docs/**` and `CHANGELOG.md`.

## Rules

1. COMMON.md applies. Note section 3.7: the repository is public. A screenshot shows invented data only (the user `Sam`).
2. Run no `cargo` command: this package needs no Rust build, and the disk has little room. If a check needs one, stop and report.
3. Run each check and each long script through `scripts/low.cmd`: the owner may play.
4. Never show a window, never play a sound. The browser of a check runs headless and muted. Never start, stop or change the installed `fn8.exe` and `fn8-ui.exe`.
5. Give counts in your report, not time estimates.

## Not in this package

The rule itself and each Rust file (WP-A8), a switch for `Music`, a new look, a change of the row `Loudness` other than decision 4, the lanes of the editor, the test package, and `CHANGELOG.md`.

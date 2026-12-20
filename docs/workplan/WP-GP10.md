# WP-GP10: Settings in GPUI: the sections Storage, Games and Highlights

Lane: Opus 5.5, thinking medium (omp). Depends on: the base of the GPUI app (merged). Beside you: WP-GP9 and WP-GP11 build the other sections of Settings, each in its own files.

## Goal

`docs/workplan/GPUI-SCREENS.md` has the rules of each screen package. You build 3 sections of Settings.

- Games: the owner's rule is "if overwatch is on only capture overwatch video". fn8 finds the games by itself (`docs/games.md`), and this section is the 1 list of them: `Index`, `Add game`, `Ignore`, `Add folder`, and the settings for each game. A lesson from the owner: a bare plus symbol was not found, so each add action is a button with words.
- Highlights: the clips that fn8 saves by itself. `Save highlights` is off by default; the games and the kinds; the cap of the list.
- Storage: the clip folder, the storage cap and what fn8 does when the disk is low.

## Sources

- `ui/src/lib/screens/GamesSection.svelte` (517 lines), `ui/src/lib/components/GameSettings.svelte`, `ui/src/lib/screens/HighlightsSection.svelte` (175 lines), `LostBar.svelte`, `CapMeter.svelte`, `DiskBar.svelte`, and the section Storage of `ui/src/lib/screens/Settings.svelte` (read the whole file for the script logic that your sections use).
- `design/v2/spec.md`: sections 14 (the game index: read all of it), 20 (Highlights: the settings part), 7 (Settings), 23 (motion), and the parts about the storage and the disk guard.
- Mockups: `design/v2/screens/settings-*.html` of your sections.
- Logic: `fn8_view::{games, highlights, disk, format, buffer}`, `fn8-games` (the scan types), `fn8_types::config`.
- The rules of the web checks: `ui/scripts/games-check.ts` and the rules `games` and `games-list` of `design-check.ts`.
- The pattern: `screens/settings/capture.rs`.

## Your files

`crates/fn8-app/src/screens/settings/storage.rs`, `games.rs`, `highlights.rs`, `crates/fn8-app/tests/screens/settings_storage_games_highlights.rs`.

## What to build

1. Games: the index as a list that fills the pane and scrolls by itself (`Section::FILL`), each row with the name, the source, its switch and its settings; the search; `Add game` (the menu of the programs with a window), `Add folder` and the pick of a program (the pickers of the model: never a real picker in a test; a folder that can never be right is refused, and the count of a pick shows at once); `Ignore`; remove with its undo; the settings for each game (`GameSettings.svelte`: the length, the profile, the microphone, Discord voice, the tag `Custom`); the missing folders; the keys of the section through `Section::key` and its Keys list.
2. Highlights: `Save highlights` with its first-time help (the mark `highlights.introduced` of the model: the tip of `Reads` opens once), the games and the kinds with their switches, the cap (`kit::bars`, `kit::number`), the `No detection` bar (`kit::lost_bar`) with `Turn off`, the state of each game.
3. Storage: each row of the Svelte section, the disk bar (`kit::bars`), the folder with its button (the call of the model).
4. A change that restarts the buffer shows `Buffer restarts` through the model.
5. The reads of the section (the scan of the games, the programs) come from the model; in the demo they give sample data.

## Acceptance (beside `GPUI-SCREENS.md` section 5)

1. The list of Games fills the pane down to the status bar and scrolls by itself, with 200 mock games: only the rows in view are built, and after a scroll the window draws 0 frames.
2. Each rule of `fn8_view::games` holds through your controls for 6 cases of your choice (add, ignore, remove and undo, a folder that is refused, a game with its own settings, the search).
3. The keys of the section act while Games shows, also with the focus in the section list, and not in another section.
4. Each switch of a row names its game and its state for a screen reader.
5. Pictures: Games with the index, the open `Add game` menu, a row with its own settings open, a missing folder; Highlights off, on, and with `No detection`; Storage with a low disk.

## Not your work

The sections of WP-GP9 and WP-GP11, the section list of Settings, the game index itself (`fn8-games`).

# WP-D8: Settings > Games, the game list (design)

Lane: Fable 5.2, thinking high (omp). Depends on: WP-D3 (design v2, approved and merged). WP-G2 (the engine) runs at the same time.

## Goal

The owner said (2026-12-06): "need to work on game detection index, directory and adding executables".

What happened before that (measured by the integrator):

1. fn8 did not detect a game, because its window was 1 pixel short of the monitor. The owner turned the buffer on by hand, and fn8 recorded the desktop for a full session.
2. Settings > Games has the rows `Always` and `Never`: a plus symbol opens a menu with the programs that run. The `Always` list of the owner was empty. So the owner did not find this fix, or the 2 words did not say what the rows do.
3. A screen capture tool started the buffer as a game.

WP-G2 builds the engine now: fn8 gets a list of the games on the PC from launcher data, a setting for folders with games, and names from the launchers. The engine works without a new screen. This package designs the screen that shows the index to the user: which games fn8 knows, how to add a folder or a program, and how to turn one game off.

The look stays design v2, which the owner approved: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... it's way too verboses, and also explanation can be solved with little symbols or helps symbols". The owner wants to see screens before anyone builds them. The integrator shows your screens to the owner. WP-U4 builds them after the owner says yes.

## The data that the screen has (from WP-G2, binding)

| Data | Content |
|---|---|
| Games | A list. Each game has a name, a source and a folder. Sources: `Steam`, `Epic`, `Riot`, `Battle.net`, `Ubisoft`, `EA`, `GOG`, `Xbox`, `Folder`. A PC of a player has 20 to 200 games. The scan takes less than 1 s, so there is no progress state. |
| `games.auto_arm` | Switch: fn8 starts the buffer by itself. |
| `games.folders` | Folders that the user adds. Each folder inside is one game with the name of that folder (source `Folder`). For games without a launcher. |
| `games.allow` | Programs that the user adds by hand. They always start the buffer. An entry is a file name (`cs2.exe`) or a full path. |
| `games.deny` | Programs and games that never start the buffer. An entry is a file name, a full path, or a folder. A game from the list is turned off by its folder in `games.deny`. `deny` wins over all. |
| Now | The name of the game that fn8 records now, or none. |
| Programs that run | File name and full path of each program that has a window now. |
| Built-in lists | fn8 ships a list of programs that are not games (browsers, players, capture tools, launchers) and names for known game programs. The user does not edit them. An unknown program still starts the buffer when it is fullscreen. |

You can group and name the rows as you think best. You cannot add a config field. If the design needs one (for example a name that the user gives to a program), write a contract change request and show the design without it.

## Deliver

1. References first (`design/v2/references.md`, new section): how 3 or more real apps do this. For example the NVIDIA app (the game list and the scan locations), Medal (game detection, add a game), Discord (Registered Games, "Add it!"), Steam ("Add a Non-Steam Game"). For each: URL, what you took, what you rejected. Copy no asset.
2. Mockups at 1280 x 800, dark and light, synthetic data only:
   - the section with about 8 games from 3 sources, 1 folder and 1 added program;
   - 40 games or more: how the list stays easy to scan (for example a list that scrolls, a filter field, a count);
   - the add flow open: add a program that runs, add a program with the file picker, add a folder;
   - one game turned off, and how the user turns it on again;
   - a folder that is missing (the drive is not connected);
   - a PC with no game: no launcher game, no folder;
   - `Now` with a game, and `Now` with none.
3. The shortest path for this case: "my game runs and fn8 does not record it". Target: 2 clicks or fewer from this section to the state in which fn8 records that game at its next focus.
4. Words. Decide if `Always` and `Never` stay. A row name must say what the row does in 1 to 3 words. Give each new label, tooltip, menu item, snackbar and `aria-label` in the text tables.
5. Keyboard: each action of the section works with the keyboard. List new keys in the Keys list, with no conflict.
6. `design/v2/spec.md`: section 7 (the rows of Games), section 10.6 (the text), and a new section for the behavior of the list: each control, and the exact config change that it makes (for example: switch off = add the folder of the game to `games.deny`).

WP-G2 builds one small row now, before your design: `Folders`, after `Now`, with the tooltip `Folders with games that have no launcher: each folder inside is one game.`, the folders as cells with a cross, and a plus button that opens the folder picker. Keep it or change it in the spec. WP-U4 follows your spec.

## Your files

- `design/v2/**`: the `settings-games*` screens, `build.py`, `check.py`, `components.css`, `tokens.css` (add only), `spec.md` (sections 7 and 10.6 for Games, and your new section), `references.md` (add a section), `screenshots/settings-games*`, and the index page

Read-only: the other screens and their spec sections (approved), and everything outside `design/v2/`.

## Read first

1. `design/v2/spec.md` (whole), `design/v2/screens/settings-games.html`, `design/v2/screenshots/settings-games-dark.png`, and one other settings screen.
2. `docs/workplan/WP-G2.md`: sections "Result for the user" and "Design" 3, 4 and 5 (the sources, the rules, the names).
3. `ui/src/lib/screens/Settings.svelte`: the section Games of the built app.

## Acceptance (each check fails when its limit is exceeded)

1. `python design/v2/check.py` exits 0 with your new pages: no radius, grayscale only, contrast, few words, tooltips, `aria-label`, no overflow at 1280 x 800, the build is equal to `build.py`.
2. A new check: each game in the list has an accessible name, and the control that turns a game off names that game and has a state (`aria-checked` or `aria-pressed`). Show that the check fails on a bad input.
3. A new check: the list with 40 games does not make the page higher than the window (the list scrolls, not the page), or your design gives the reason for another choice.
4. The screenshots of the new pages are in `design/v2/screenshots/` (`python design/v2/check.py --screenshots`).
5. After your last commit, with a clean working tree: `git diff --stat master...HEAD -- . ":(exclude)design/v2"` prints nothing.
6. In your final report: show 4 screens as Markdown images with absolute paths (the default section, 40 games, the add flow, the empty PC), give your decisions in 5 lines or fewer, and list the contract change requests.

## Rules

1. COMMON.md applies: nothing visible or audible (headless browser only), start no sub-agents, commit only on your branch. New: section 2.9 (`scripts/low.cmd` for `check.py` runs) and section 3.7 (the repository is public).
2. Synthetic data only: invented games or games that everybody knows, the user `Sam`. Never read or show the games, programs or folders of this PC.
3. Give counts in your report (screens, checks, rows, clicks for each task), not time estimates.

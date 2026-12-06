# WP-U4: Settings > Games, the game list (build)

Lane: Opus 5.5, thinking high (omp). Depends on: WP-G2 (engine, merged), WP-D8 (design, merged).

## Goal

The owner said (2026-12-06): "need to work on game detection index, directory and adding executables".

WP-G2 built the engine: fn8 knows the installed games from launcher data, from game folders (`games.folders`) and from an index file, and it gives each game its name. It ships in fn8 0.1.172. WP-D8 designed the screen that shows this index to the user. The owner saw the screens and said yes to the look and to the 3 new words: `Index`, `Ignore`, `Added`. You build that screen.

The history that the screen answers:

1. fn8 did not record a game in a window. The fix was the row `Always` with a plus symbol. The owner did not find it. So: each add action is a button with words.
2. A screen capture tool started the buffer as a game. So: `Ignore`, 1 click, next to the name of the program that fn8 records.
3. The owner did not see which games fn8 knows. So: the index, one row for each game.
4. The first use of the row `Folders` in 0.1.172 (measured, 2026-12-06): the first pick was a wrong folder with 53 folders that are not games. fn8 accepted it and counted 53 games. The owner removed it and added the right folder (11 games). So: fn8 refuses the folders of Windows and of the user that are never game folders (decision 2 below), and it tells the count of games after each add.

The look is design v2, which the owner approved: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols". A label has 1 to 3 words, an explanation is the tooltip of a help glyph, and there is no hue and no radius.

## Result for the user

1. Settings > Games shows `Auto start`, `Now`, `Folders` and `Index`: one row for each game, with its source and an `Off`/`On` switch.
2. "My game runs and fn8 does not record it": `Add game`, then the program. 2 clicks.
3. "fn8 records a program that is not a game": `Ignore`. 1 click. The recording stops at once.
4. A switch turns one game off and on. Search and `Off` find a game in a long list.
5. `Add folder` adds a folder with games and tells the count. A folder that cannot hold games is refused.
6. The rows `Always` and `Never` are gone. Their entries are rows of the index with the source `Added`.

## The spec (binding)

`design/v2/spec.md` section 14, with sections 7.2 and 10.6 (the rows and the text of Games), and the 12 mockups `design/v2/screens/settings-games*.html` with their screenshots. Section 14 gives each control, the exact config change that it makes, each text, each `aria` name, the keys and the states. Build what it says. If the spec and this brief differ, this brief wins: say so in your report.

## Decisions of the integrator (binding)

### 1. Where the rules are

1. The recorder decides what records (`fn8_games::GameIndex`). The app is an editor of the 3 lists `games.allow`, `games.deny` and `games.folders`, and it shows the scan.
2. The list logic is one pure TypeScript module (for example `ui/src/lib/games.ts`). It gives the rows of the index from the settings and the scan (spec 14.4). It gives the new `GamesConfig` for each control of spec 14.5 and 14.6: the switch of a scan game and of an added program, remove, `Add game` with its 2 steps, `Ignore` with its 3 rules, add and remove a folder, `Undo`. The Tauri app and the mock use this same module, so the checks in the browser test the real logic.
3. The module needs the path rule of the engine (`docs/games.md`): no case, `/` equal to `\`, no `\\?\` prefix, a match only at a folder border, and "an entry fits a program". This is a second implementation, so a shared fixture keeps the 2 equal: a Rust contract test writes cases with the answers of `fn8_games` to a JSON file in `ui/src/lib/fixtures/`, and a TypeScript test reads that file (the pattern of `crates/fn8-ui/tests/contract.rs`). At least 30 cases, with the cases of the tests in `crates/fn8-games/src/paths.rs` and `index.rs`.
4. A write goes through the write path of today (`saveConfig`, `write_config`). The recorder then reloads the settings, and the comments in `config.toml` stay.

### 2. Folders that are not game folders (new rule)

fn8 refuses a folder in the app (snackbar `Not a game folder`), and it ignores such a folder in the settings file (one log line, as today), when the folder:

1. is a drive root;
2. is the Windows folder, holds it, or is below it;
3. is or holds a Program Files folder (`%ProgramFiles%`, `%ProgramFiles(x86)%`), `%ProgramData%`, or the profile folder of the user (`%USERPROFILE%`);
4. is one of these folders of the user: Desktop, Documents, Downloads, Music, Pictures, Videos, `AppData\Local`, `AppData\Roaming`. Ask the shell for them (`SHGetKnownFolderPath`), because a user can move them.

A folder below a folder of line 3 or 4 is a game folder: `C:\Program Files\Epic Games`, `Documents\Games`.

One function in `fn8-games` has this rule (today: `scan::folder::usable`, with the drive root and the Windows folder only). The scan, the index and the app use it. The app asks the backend: no copy of the rule in TypeScript, so `isDriveRoot` in `ui/src/lib/format.ts` goes away. The rule takes the folders of the PC as input, so its test does not depend on the PC. Update spec 14.5 and 14.7, and `docs/games.md`.

### 3. What `fn8-ui.exe` gives to the screen

`fn8-ui` gets `fn8-games` as a dependency. New or changed commands (you choose the names and the shapes; each shape is in `crates/fn8-ui/src/types.rs`, in `ui/src/lib/types.ts`, in the contract test and in a fixture):

1. The scan: the games (`id`, `name`, `source`, `folder`), and the folders of `games.folders` that are missing. It runs off the window thread. The screen asks for it when the section opens and after each change of `games.folders`.
2. The menu of `Add game` (spec 14.6): the programs that have a window now, with the file name and the full path, without the programs that the spec leaves out. The engine decides what to leave out. Ask `GameIndex::decide` with a window that is not fullscreen: leave out a program with the reason `NotAGame` or `SteamTool`, each program of fn8, and each program that records already (`record` is true). No copy of the index file in TypeScript.
3. The folder check of decision 2.
4. The program picker gives the full path (today: the file name).

`Ignore` uses `Status.game_path` (new in WP-G2). When it is `null`, `Ignore` is disabled.

The row `Key` of the section Save uses `runningPrograms` for its warning. Keep that working.

### 4. Cutover

1. Remove the rows `Always` and `Never` and each part that only they use (the snippet `programs`, `openAdd`, the old menu). No second way to edit the lists stays.
2. An older settings file has file names in `allow` and `deny` (`cs2.exe`). They are rows with the source `Added`, and each control works on them (spec 14.4).
3. `Add game` and `Ignore` write full paths (spec 14.5).
4. The component sheet of the design (`design/v2/screens/components.html`, from `design/v2/build.py`) still shows the old menu `Add program`. Change it to the menu of `Add game`, and run `python design/v2/check.py`.

## Your files

- `ui/**`
- `crates/fn8-ui/**`
- `crates/fn8-games/**`: the folder rule, and small helpers that the commands need. No change to the 8 rules of the decision.
- `docs/games.md`
- `design/v2/spec.md` (section 14, and the Games rows of 7.2 and 10.6), `design/v2/build.py`, `design/v2/screens/components.html` and its screenshots (the component sheet only)
- `Cargo.lock`

Read-only: everything else. `crates/fn8` and `crates/fn8-types` need no change. If you find that they do, write a contract change request and work without it.

No new third-party crate and no new npm package. You may add `windows` features.

## Read first

1. `design/v2/spec.md` sections 3, 5.7 (the search field of the library), 7, 10.6 and 14. The mockups `settings-games*.html` and their screenshots.
2. `docs/games.md`, and `crates/fn8-games/src/lib.rs`, `index.rs`, `paths.rs` and `scan/folder.rs`.
3. `ui/src/lib/screens/Settings.svelte` (the section Games of today), `ui/src/lib/screens/Library.svelte` (the search field, the keys, the snackbar with `Undo`), `ui/src/lib/app.svelte.ts`, `ui/src/lib/backend.ts`, `ui/src/lib/mock.ts`.
4. `ui/scripts/design-check.ts` and `ui/scripts/timeline-check.ts` (the checks in a headless browser).
5. `crates/fn8-ui/src/commands.rs`, `system.rs` (`running_programs`, `pick`) and `tests/contract.rs`.

## Acceptance (each check fails when its limit is exceeded)

1. Table tests of the list module: each row of the tables in spec 14.4, 14.5 and 14.6. Include: a scan game that goes off and on again leaves each other entry as it was; an entry in `allow` and in `deny` is one row that is off; `Add game` for a program below a scan game that is off removes the `deny` entry and adds no `allow` entry; `Add game` while `Auto start` is off adds the path; `Ignore` by each of its 3 rules; `Undo` gives the 3 lists of before.
2. The shared path fixture: the Rust test writes it, the TypeScript test reads it, and each of the 2 fails when one answer changes.
3. The folder rule: a table test with each line of decision 2 and the "below is a game folder" cases. The app refuses each such folder with `Not a game folder` and writes nothing.
4. The mock has the 12 states of the mockups. `bun run design-check` renders each state next to its mockup, dark and light, with the rules of spec 14.12 (games, the list, overflow, words). Each new rule fails on a bad input in the self-test. The list with 44 games scrolls, and the page does not.
5. A new check in a headless browser (`bun run games-check`, in the style of `timeline-check`), with the mock:
   - `A` opens the menu. Down and Enter add the program. Its row is on, with the source `Added`.
   - Space turns a game off. The settings have the entry that spec 14.5 gives.
   - Del removes an added program. The snackbar has `Undo`, and Ctrl+Z gives the lists of before.
   - `/` puts the focus in Search. The text filters the list, and Esc clears it. `Off` shows only the rows that are off.
   - `Ignore` gives a row that is off, `Now` shows `None`, and the snackbar has `Undo`.
   - `Add folder` gives the cell and the snackbar with the count. A refused folder gives `Not a game folder`.
   - The path of spec 14.8: 2 clicks from the section to a program in the index.
6. Old settings survive: a `config.toml` of fn8 0.1.172 with file names in `allow` and `deny`, 2 folders, a value that is not the default in each other section, and comments. One switch, one `Add game` and one `Ignore` change only the entries that spec 14.5 names. Each other value and each comment stays.
7. A live test (`live_`, ignored) of the scan command on this PC, with default settings: it does not fail, it takes less than 1 s, and it prints counts only. Never write the name of a game or a program of this PC to a file or to your report.
8. Through `scripts/low.cmd`: `cargo fmt --all --check`; `cargo clippy -p fn8-games -p fn8-ui --all-targets -- -D warnings`; `cargo test -p fn8-games -p fn8-ui`; in `ui/`: `bun run check`, `bun test`, `bun run design-check`, `bun run games-check`, `bun run timeline-check`; `python design/v2/check.py`.
9. In your report: show 4 pictures of the built screen from the design check as Markdown images with absolute paths (the default state, 44 games, the open menu, the state after `Ignore`). List what only the owner can test in the real window: the real pickers, a real game, the pointer and the keyboard.

## Rules

1. COMMON.md applies. Note section 2.9 (`scripts/low.cmd` for each build and test run) and section 3.7 (the repository is public).
2. Synthetic data only in fixtures, in the mock and in pictures: invented games or games that everybody knows, the user `Sam`. The mockups of WP-D8 give the data.
3. The owner uses fn8 while you work: `fn8.exe` and `fn8-ui.exe` run from the install folder. Never start, stop or change them. Open no window: the browser of the checks is headless. Run no `gpu_` test.
4. Give counts in your report (files, tests, states, checks), not time estimates.

## Not in this package

The items of spec 14.14. A quieter look of the switch. A change of the 8 rules of the decision. A release: the integrator merges, checks and releases.

# WP-G2: game index, game folders and game names

Lane: Opus 5.5, thinking high (omp). Depends on: WP-G1, WP-REC, WP-U2 (merged).

## Goal

The owner said (2026-12-06): "need to work on game detection index, directory and adding executables".

What happened before that (measured by the integrator, 2026-12-06):

1. fn8 calls a program a game when its window covers the whole monitor and its file name is not in `NON_GAME_EXES` (a list in the code). A game in "windowed fullscreen" mode had a window of 2560 x 1439 on a monitor of 2560 x 1440: 1 pixel short. fn8 did not start the buffer. The owner turned the buffer on by hand, and fn8 recorded the desktop for a full session.
2. A screen capture tool (`ShareX.exe`) started the buffer as a game. Its capture overlay covers all monitors.
3. A detected game gets the name of its program: `VALORANT-Win64-Shipping`, not `VALORANT`.
4. The `Always` list of the owner was empty. The owner did not find it, or did not see it as the fix.

The integrator's reading of the owner's 3 words:

| Word | Meaning | In this package |
|---|---|---|
| Index | fn8 knows games from lists, not only from the window size. | A data file that ships with fn8 (contributors extend it), and the games that are installed on the PC, read from launcher data. |
| Directory | A folder that holds games without a launcher. Each folder in it is one game. | The setting `games.folders` and the row `Folders`. |
| Adding executables | The user adds one program by hand. | `games.allow` and `games.deny` accept a file name, a full path or a folder. |

Rules that stay: the FPS cost is the main goal, so detection reacts to events and never polls. fn8 reads local files and the registry only: no network (COMMON.md 1.3), no injection (1.4).

A second package (WP-D8, design, runs now) designs the visible game list for Settings. A third package (WP-U4) builds that list on your work. So: you build the engine and one small row. You do not build a game list.

## Result for the user

1. A game from Steam, Epic, Riot, Battle.net, Ubisoft Connect, the EA app, GOG or the Xbox app starts the buffer when its window gets focus, in each window size. The clip folder has the name of the game from the launcher.
2. The user adds a folder in Settings > Games > `Folders`. Each game below that folder starts the buffer, with the name of its folder.
3. A program in `Always` starts the buffer. A program in `Never` does not. This is the behavior of today, and an entry can now also be a full path or a folder.
4. A program that is not a game (browser, player, capture tool, overlay, launcher, crash reporter) does not start the buffer, also when it is fullscreen or in the folder of a game.
5. An unknown program starts the buffer when it is fullscreen, as today. A window that is 1 or 2 pixels short at an edge is fullscreen.

## Your files

- `crates/fn8-games/**` (new crate)
- `crates/fn8-input/**`, `crates/fn8/**`
- `Cargo.toml` (root): only the line `fn8-games = { path = "crates/fn8-games" }` in `[workspace.dependencies]`. `Cargo.lock`.
- Contract files, only the named parts: `crates/fn8-types/src/config.rs` (`GamesConfig`), `crates/fn8-types/src/events.rs` (`ForegroundWindow`), `crates/fn8-types/src/ipc.rs` (`Status.game`, and the new `Status.game_path`)
- For the new config field and the new `Status` field: in `crates/fn8-ui/**` only what the 2 fields need (the writer and its tests in `src/config_store.rs`, a test that builds a `GamesConfig`, the `Status` literals in `src/backend.rs` and `src/real.rs`), `ui/src/lib/types.ts`, `ui/src/lib/contract.test.ts`, and the fixtures `config.json`, `status.json` and `events.json` in `ui/src/lib/fixtures/`
- For the row and the name: `ui/src/lib/screens/Settings.svelte` (section Games only), `ui/src/lib/format.ts`, `ui/src/lib/components/TopBar.svelte`, `ui/src/lib/mock.ts`, the CSS file of the row if needed
- `docs/games.md` (new), `docs/PLAN.md` (the game detection texts), `CONTRIBUTING.md` (2 lines that point to `docs/games.md`), other docs that name `should_arm` or `NON_GAME_EXES`

Read-only: everything else. `design/v2/**` belongs to WP-D8.

No new third-party crate. You may add `windows` features (for example `Win32_System_Registry`). The workspace has `serde_json` and `toml`.

## Read first

1. `crates/fn8-input/src/game_detect.rs` (`GameWatcher`, `should_arm`, `is_fullscreen`, `NON_GAME_EXES`), `crates/fn8-input/src/win_util.rs` (`query_process_info` reads the full path and keeps only the file name).
2. `crates/fn8/src/game.rs` (`GameController`), `crates/fn8/src/app.rs` (`on_game_command`, `start_recorder`, `status`, the config reload), `crates/fn8/src/settings.rs` (`game_name`).
3. `ui/src/lib/screens/Settings.svelte`: the section Games and the snippet `programs`.

## Design (binding)

### 1. The crate `fn8-games`

Pure rules and the scan. `fn8.exe` uses it now. `fn8-ui.exe` uses it in WP-U4 to show the list, so the public types derive `serde` with snake_case names. Write the API in the doc comment of `lib.rs`. It has at least:

- `Game { id, name, source, folder }`. `id` is stable between scans, for example `steam:730`, `riot:valorant.live`, `folder:d:\games\celeste`. `source` is one of `steam`, `epic`, `riot`, `battle_net`, `ubisoft`, `ea`, `gog`, `xbox`, `folder`.
- `scan(&GamesConfig) -> Vec<Game>`: reads the disk and the registry. Sorted by name. One folder gives one game: the first source in the table of section 3 wins.
- An index type that holds the config, the scan result and the index file, with one decision function: foreground window in, decision out (record or not, the name, the reason as an enum).

### 2. The index file

One data file in the crate (TOML, read with `include_str!`), for example `crates/fn8-games/index.toml`. It has 3 lists:

1. `not_games`: file names that never start the buffer. Start with each entry of `NON_GAME_EXES`. Add at least: `sharex.exe`, `nvidia overlay.exe`, `nvidia share.exe`, `nvidia app.exe`, `textinputhost.exe`, `gamebar.exe`, `losslessscaling.exe`, `wallpaper32.exe`, `wallpaper64.exe`, the launchers (`battle.net.exe`, `epicgameslauncher.exe`, `riot client.exe`, `riotclientservices.exe`, `riotclientux.exe`, `leagueclient.exe`, `leagueclientux.exe`, `leagueclientuxrender.exe`, `upc.exe`, `ubisoftconnect.exe`, `eadesktop.exe`, `galaxyclient.exe`), and the helper programs that are in game folders (`unitycrashhandler64.exe`, `unitycrashhandler32.exe`, `crashreportclient.exe`, `crashpad_handler.exe`, `createdump.exe`, `epicwebhelper.exe`, `ueprereqsetup_x64.exe`, `vc_redist.x64.exe`, `vc_redist.x86.exe`, `dxsetup.exe`). Add more capture tools, overlays and launchers that you can verify.
2. `steam_not_games`: Steam app IDs that are tools. At least 228980 (Steamworks Common Redistributables), 250820 (SteamVR), 993090 (Lossless Scaling), 431960 (Wallpaper Engine). Verify each ID on the Steam store page.
3. `games`: file name and game name, for games that the scan cannot find (own launcher, or no launcher) and for the most played games. At least 25 entries. Seeds (verify each): `valorant-win64-shipping.exe` = `VALORANT`, `overwatch.exe` = `Overwatch`, `league of legends.exe` = `League of Legends`, `cs2.exe` = `Counter-Strike 2`, `robloxplayerbeta.exe` = `Roblox`, `osu!.exe` = `osu!`, `genshinimpact.exe` = `Genshin Impact`, `fortniteclient-win64-shipping.exe` = `Fortnite`, `escapefromtarkov.exe` = `Escape from Tarkov`. Leave out a file name that you cannot verify from a public source. Leave out a generic file name (`javaw.exe`, `game.exe`, `launcher.exe`).

A test fails when the file is wrong: a name not in lowercase, a list not sorted, a duplicate, a file name without `.exe`, a file name in `not_games` and in `games`, an app ID that is not a number.

`NON_GAME_EXES`, `is_non_game_exe` and `should_arm` leave `fn8-input`: the index file and the crate replace them. Keep no copy.

### 3. The scan

A game folder is the install folder of one game. A library folder holds game folders.

| Source | Read | Name | Game folder | Leave out |
|---|---|---|---|---|
| `steam` | The Steam folder: `HKCU\Software\Valve\Steam`, value `SteamPath` (fallback: `HKLM\SOFTWARE\WOW6432Node\Valve\Steam`, value `InstallPath`). The libraries: each `path` in `steamapps\libraryfolders.vdf`. The games: each `steamapps\appmanifest_<id>.acf`. | `name` | `<library>\steamapps\common\<installdir>` | An app ID in `steam_not_games`: its folder is known as not a game. A manifest whose folder is missing. |
| `epic` | `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item` (JSON) | `DisplayName` | `InstallLocation` | A file without `"games"` in `AppCategories` (engines, plugins). A file whose `MainGameAppName` is not equal to its `AppName` (extra content). A file with `bIsIncompleteInstall` true. An empty `InstallLocation`. |
| `riot` | Uninstall keys with the name `Riot Game <product>.<patchline>` | `DisplayName` | `InstallLocation` | The Riot Client (`Riot Game Riot_Client.`) |
| `battle_net` | Uninstall keys whose `UninstallString` has `Blizzard Uninstaller.exe` | `DisplayName` | `InstallLocation` | The launcher (key `Battle.net`) |
| `ubisoft` | `HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\<id>`, value `InstallDir` | `DisplayName` of the uninstall key `Uplay Install <id>`. Else the folder name. | `InstallDir` | |
| `ea` | Uninstall keys whose `UninstallString` has `\EAInstaller\` | `DisplayName` | `InstallLocation` | |
| `gog` | `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<id>` | `gameName` | `path` | An entry with a `dependsOn` value (extra content) |
| `xbox` | `<drive>:\XboxGames` on each fixed drive is a library folder. The hidden file `<drive>:\.GamingRoot` can name another folder: read it if you can, else use `XboxGames` only. | `DefaultDisplayName` of `ShellVisuals` in `Content\MicrosoftGame.config`, if it does not start with `ms-resource`. Else the folder name. | Each folder in it that has `Content\MicrosoftGame.config` | |
| `folder` | Each entry of `games.folders` is a library folder | Folder name | Each folder directly in it | An entry that is a drive root or that holds the Windows folder: ignore it and log it once. |

1. Uninstall keys: `SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall` in `HKLM` (the 64-bit and the 32-bit view) and in `HKCU`.
2. Each `steamapps\common` folder is a library folder too.
3. The formats of `steam`, `epic`, `riot` and `battle_net` are measured on a real PC. The integrator compared `epic`, `ubisoft`, `ea`, `gog` and `xbox` with an open-source scanner (MIT license): https://github.com/VantaCode420/SmartHdrManager/blob/main/Library.cs. The table has the result. Read that file or the library plugins of Playnite for more detail. Write your own code: copy none. Cite your sources in your report. If a format is different, follow the source and say so.
4. Paths: compare with no case, `/` equal to `\`, no `\\?\` prefix, and only at a folder border (`d:\games\ab` is not below `d:\games\a`). The registry of one launcher has `C:/Riot Games/VALORANT/live`.
5. A source that fails (a missing key, a broken file) gives no games and one log line. It never removes the games of another source, and it never panics.
6. The readers of the disk and the registry are thin. The parsers take plain data (text, or a list of key name and values), so that fixtures test them.
7. `vdf` and `acf` are the same text format: quoted keys and values, `{ }` blocks, `\\` for a backslash. Write the small parser.

### 4. The rules

For the window that gets focus, with the full path and the file name of its program. The first row that fits decides.

| # | Condition | Buffer |
|---|---|---|
| 1 | The program path is not readable | No |
| 2 | The program fits an entry of `games.deny` | No |
| 3 | The program fits an entry of `games.allow` | Yes |
| 4 | `games.auto_arm` is off | No |
| 5 | The file name is in `not_games`, or the program is below the folder of a Steam app in `steam_not_games` | No |
| 6 | The program is below a game folder or a library folder, or its file name is in `games` | Yes, in each window size |
| 7 | The window is fullscreen | Yes |
| 8 | Else | No |

An entry of `games.allow` or `games.deny` fits when:

- it has no `\` and no `/`, and it is equal to the file name (no case): `cs2.exe`. This is the form of today.
- it is an absolute path, and it is the path of the program or of a folder above the program: `D:\Games\Celeste\Celeste.exe`, `D:\Games\Celeste`. WP-U4 uses the folder form to turn one game off.

### 5. Names

One name for one game: the clip folder, the clip file, the tray, `Status.game` and the library use it. The first rule that fits:

1. The program is below a game folder: the name of that game.
2. The file name is in `games` of the index file: that name.
3. The program is below a library folder, in a folder that the last scan did not see: the name of the first folder below the library folder.
4. Else: the file name without `.exe` (the name of today).

Each name is safe for a Windows folder: no `< > : " / \ | ? *`, no control character, no `®`, `™` or `©`, single spaces, no dot or space at the end, at most 80 characters. `F.E.A.R.` gives `F.E.A.R`, and `The Elder Scrolls V: Skyrim` gives `The Elder Scrolls V Skyrim`. A reserved name (`CON`, `NUL`, `COM1`, ...) or an empty result gives the file name without `.exe`.

### 6. The recorder (`crates/fn8`)

1. `GameController` decides with the index. `ArmedGame` holds the name. The line in the log becomes `Game: VALORANT (VALORANT-Win64-Shipping.exe, process 1234), window client 2560x1439.`
2. `Status.game` is the name of the game, not the file name. Update its doc comment and the consumers (`gameName` in the UI strips `.exe`: remove what is obsolete). New field `Status.game_path: Option<PathBuf>`, directly after `game`: the full path of the program of the armed game, and `None` when `game` is `None`. `ArmedGame` holds the path. The UI of WP-U4 needs it (the button `Ignore` of WP-D8). The UI does not show it in this package, and fn8 does not write it to the log at the info level. A status line of an older recorder has no such field: it reads as `None`.
3. fn8 scans:
   - at the start, on a worker thread. The hotkey, the tray and the watcher do not wait for it. Until it ends, the index has the settings and the index file only.
   - after each config reload.
   - when a program gets focus that is not in the index and not in `not_games`, and it is fullscreen or below a library folder, and the last scan started more than 60 s ago. The decision for that window waits for this scan, at most 1 s. So the first clip of a new game has the name from the launcher.
4. When a scan ends and no game is armed, fn8 decides again for the window that has focus. A scan request that comes while a scan runs does not start a second scan at the same time: one more scan follows. A game that is armed stays armed, with one exception (a request of WP-D8): after a config reload, if an entry of `games.deny` fits the program of the armed game, fn8 disarms it at once. The buffer stops, and fn8 waits for a game. So `Never`, and later `Ignore` and the switch of a game, apply at once. No other change disarms a game: `auto_arm` off, an entry removed from `games.allow`, a folder removed from `games.folders`, a scan with a new result.
5. The scan never runs on a capture, encode, audio or save thread.
6. After a scan with a changed result, and at the start, one line in the log with counts only, for example `Games: 41 found (Steam 30, Epic 6, Riot 2, Folder 3).` No game names at the info level: users paste logs into public issues.
7. `--game <exe>` stays: it adds the file name to the allow list for this run.

### 7. `fn8-input`

1. `ForegroundWindow` gets the full path of the program (`path`). `exe` stays the file name. An unreadable program has an empty path, as today.
2. `is_fullscreen` allows 2 pixels at each edge: the window can end 2 pixels before the edge of the monitor. Update the doc comment of `ForegroundWindow.fullscreen`.

### 8. The setting and the row `Folders`

1. `GamesConfig.folders: Vec<PathBuf>`, default empty, with a doc comment. Update the doc comments of `allow` and `deny` (the 2 forms). The files that must change together: `config.rs`; `config_store.rs` (the writer destructures `GamesConfig`: add the field, and a value that is not the default in the round-trip test); `types.ts` (`folders: string[]`); `contract.test.ts` (the shape entry); the fixture.
2. The fixture: `FN8_UPDATE_FIXTURES=1 cargo test -p fn8-ui` writes all fixture files again with LF line ends. Most then show as changed with no change of content. Commit only the real change (`git diff --ignore-cr-at-eol ui/src/lib/fixtures`), then `git checkout -- ui/src/lib/fixtures/`.
3. Settings > Games: a row `Folders` after `Now`. Tooltip: `Folders with games that have no launcher: each folder inside is one game.` Each folder is a cell with its path (`data-content`) and a cross (`aria-label="Remove <path>"`), as the programs of `Always`. The add button (plus symbol, `aria-label="Add game folder"`) opens the Windows folder picker (`backend.pickFolder`). A drive root is refused with the snackbar `Not a game folder`. A folder that is in the list is not added again. A long path does not overflow the row: cut it and give the full path as `title`.
4. The rows `Auto start`, `Now`, `Always` and `Never` stay. WP-D8 can change the section later.

### 9. Docs

`docs/games.md`, in the style of the other docs (short active sentences): how fn8 decides (the table of section 4), the names, the settings (`auto_arm`, `folders`, `allow`, `deny` with examples), the sources of the scan, and "Add a game to the index" (which list, the format, and that a pull request names a public source for the file name). Update the game detection texts in `docs/PLAN.md`.

## Acceptance (each check fails when its limit is exceeded)

1. Rules: a table test with one case or more for each row of section 4, and the order: `deny` wins over `allow`; `allow` wins when `auto_arm` is off and when the file name is in `not_games`; `not_games` wins over a game folder; a game folder wins over a window that is not fullscreen.
2. The measured cases: (a) a program below a `riot` game folder with a window of 2560 x 1439 on a monitor of 2560 x 1440 starts the buffer with the name `VALORANT`; (b) `ShareX.exe` with a window of 4480 x 1440 over 2 monitors does not; (c) `NVIDIA Overlay.exe` with 2559 x 1440 does not; (d) an unknown program with 2560 x 1439 does (fullscreen with the 2 pixels), and with 2560 x 1437 does not.
3. Scan parsers, with fixtures for each of the 9 sources: the games are found with name and folder, and each "Leave out" of the table is left out. Include: 2 Steam libraries with escaped backslashes; a path with `/`; a folder border case; one folder from 2 sources gives one game; a broken file in one source leaves the games of the others.
4. The index file test of section 2. It also fails on a bad input for each rule.
5. Names: a table test for section 5, with at least `F.E.A.R.`, `The Elder Scrolls V: Skyrim`, a name with `?`, a name with `®`, `CON`, an empty name, and a name of 120 characters.
6. A live test (`live_`, ignored): a scan of this PC does not panic, each game has a name and a folder that exists, the IDs are unique, and the scan takes less than 1 s. It prints the count for each source and the time. Report these numbers. Never write the names of the games of this PC to a file or to your report.
7. Controller tests with fake events: a known game starts the buffer in a small window; it stays on at a focus loss; a second game switches; `auto_arm` off leaves only `allow`; the scan rule of section 6.3 with a fake clock (one scan in 60 s, no scan for a program in `not_games`, the decision waits for the scan). Config reload: a new `deny` entry in each of the 3 forms (file name, full path, folder) disarms the armed game; a reload that only turns `auto_arm` off, or only removes the `allow` entry of the armed game, does not.
8. `Status.game` and the clip folder have the name of section 5 (a test at the level where the path is made). `Status.game_path` is the full path of the armed program while its buffer runs, and `None` with no game. The wire test reads a status line without `game_path` as `None`. The UI contract test has the field.
9. Old settings survive: a `config.toml` of an older fn8 (no `folders` key, values that are not the default in each section, comments) keeps each value and each comment after the first write that adds a folder.
10. The idle cost test of `crates/fn8` passes: the index adds no work while fn8 waits.
11. Through `scripts/low.cmd`: `cargo fmt --all --check`; `cargo clippy -p fn8-games -p fn8-input -p fn8 -p fn8-types -p fn8-ui --all-targets -- -D warnings`; `cargo test -p fn8-games -p fn8-input -p fn8 -p fn8-types -p fn8-ui`; the `live_` tests of `fn8-games` and `fn8-input`; in `ui/`: `bun run check`, `bun test`, `bun run design-check`.
12. In your report: what only the owner can test (a real game from each launcher that the PC has, a game folder, a game in a window), and each source that only fixtures tested.

## Rules

1. COMMON.md applies. Note section 2.9 (`scripts/low.cmd` for each build and test run) and section 3.7 (the repository is public: no personal data, no list of the games of this PC).
2. The owner plays now. Do not run the `gpu_` tests: the integrator runs them at the merge. Run no test that needs the foreground window of the owner to be a certain program.
3. Never start or stop the fn8 of the owner. Your runs of `fn8.exe` use their own pipe, `--no-tray --mic off --no-sound --no-clipboard`, and `--out-dir` and `--library-db` in `scratch/`, as the tests of today.
4. Read the registry and launcher files only. Never write them. The tests of the scan use fixtures and temp folders, not the real launchers (only the live test of acceptance 6 reads them).
5. Give counts in your report (files, tests, games for each source), not time estimates.

## Not in this package

The game list in Settings and a switch for each game (WP-D8, WP-U4). A name that the user gives. A second look at a window that becomes fullscreen after it got focus. The app type from the binary `appinfo.vdf` of Steam. Names from the version data of a program file.

# Games: how fn8 finds a game

fn8 starts the buffer when a game gets focus. This page tells how fn8 decides, how it names a game, and how you add a game.

fn8 reads local files and the registry only. It uses no network, it injects nothing into a game, and it writes no launcher data. Detection reacts to focus changes: fn8 does no work while you play.

## How fn8 decides

Each time a window gets focus, fn8 reads the full path of its program. The first row that fits decides.

| # | Condition | Buffer |
|---|---|---|
| 1 | Windows gives no path for the program (a protected process). | No |
| 2 | The program fits an entry of `games.deny` (a row of the index that is `Off`). | No |
| 3 | The program fits an entry of `games.allow` (an added program that is `On`). | Yes |
| 4 | `games.auto_arm` (`Auto start`) is off. | No |
| 5 | The file name is in `not_games` of the index file, or the program is in the folder of a Steam tool. | No |
| 6 | The program is in the folder of an installed game or in a library folder, or its file name is in `games` of the index file. | Yes, in each window size |
| 7 | The window is fullscreen. | Yes |
| 8 | Else. | No |

Notes:

1. A fullscreen window covers its monitor. Each edge of the window can end 2 pixels before the edge of the monitor. A "windowed fullscreen" game of 2560 x 1439 on a monitor of 2560 x 1440 is fullscreen.
2. The buffer stays on while the game runs, also when it loses focus. It stops when the game ends.
3. When a second game gets focus, fn8 switches to it.
4. Row 5 stops browsers, players, chat programs, capture tools (for example ShareX), overlays (for example NVIDIA Overlay), launchers and crash reporters. It also stops them when they are fullscreen or in the folder of a game.

## Names

One name for one game: the clip folder, the clip file, the tray and the app use it. The first rule that fits gives the name:

1. The program is in the folder of an installed game: the name from the launcher. Example: `VALORANT`.
2. The file name is in `games` of the index file: that name.
3. The program is in a library folder, in a folder that the last scan did not see: the name of the first folder below the library folder. Example: `D:\Games\Celeste\bin\Celeste.exe` gives `Celeste`.
4. Else: the file name without `.exe`. Example: `MyGame.exe` gives `MyGame`.

fn8 makes each name safe for a Windows folder:

1. It removes `< > : " / \ | ? *`, control characters, `®`, `™` and `©`.
2. It keeps single spaces only.
3. It removes a dot or a space at the end.
4. It keeps at most 80 characters.

Examples: `F.E.A.R.` gives `F.E.A.R`. `The Elder Scrolls V: Skyrim` gives `The Elder Scrolls V Skyrim`. A name that Windows reserves (`CON`, `NUL`, `COM1`, ...) or an empty name gives the file name without `.exe`.

## Settings

The settings are in `%APPDATA%\fn8\config.toml`, section `[games]`, and in the app, Settings > Games.

| Setting | In the app | What it does |
|---|---|---|
| `auto_arm` | `Auto start` | On (default): rows 5 to 8 apply. Off: only `allow` starts the buffer. |
| `folders` | `Folders` | Library folders of games without a launcher. Each folder inside is one game. |
| `allow` | `Index`: an added program that is `On` | Programs that always start the buffer. |
| `deny` | `Index`: a row that is `Off` | Programs that never start the buffer. `deny` wins over `allow`. A new entry that fits the game that fn8 records now stops its buffer at once. |

An entry of `allow` or `deny` has one of 2 forms:

1. A file name: `cs2.exe`. It fits each program with that file name. The case does not matter.
2. An absolute path of a program or a folder: `D:\Games\Celeste\Celeste.exe` or `D:\Games\Celeste`. A folder fits each program below it.

fn8 compares paths without case, with `/` equal to `\`, and only at a folder border: `D:\Games\Ab` is not below `D:\Games\A`.

Example:

```toml
[games]
auto_arm = true
folders = ['D:\Games', 'E:\Emulators']
allow = ['D:\Games\osu!\osu!.exe', "javaw.exe"]
deny = ['D:\Games\Benchmark', "blender.exe"]
```

### The index in the app

Settings > Games shows the index: one row for each game that the scan found, and one row for each entry of `allow` and `deny` (the source `Added`). Each row has an `Off`/`On` switch.

1. The switch of a game of the scan writes its folder to `deny` (off) or removes it (on).
2. `Add game` lists the programs that have a window now and that fn8 does not record. It writes the full path of the program to `allow`. `Browse…` picks a program file.
3. `Ignore`, next to the game that fn8 records now, turns that game off. fn8 stops its buffer at once.
4. A file name in `allow` or `deny` of an older settings file is a row with the source `Added`. Each control works on it.

### Folders that fn8 refuses

A library folder holds game folders. fn8 refuses a folder that cannot be one. The app shows `Not a game folder` and writes nothing. fn8 ignores such a folder in the settings file and writes one log line. fn8 refuses a folder that:

1. is a drive root (`D:\`);
2. is the Windows folder, holds it, or is below it;
3. is or holds a Program Files folder (`%ProgramFiles%`, `%ProgramFiles(x86)%`), `%ProgramData%`, or your profile folder (`%USERPROFILE%`);
4. is one of your folders Desktop, Documents, Downloads, Music, Pictures, Videos, `AppData\Local` or `AppData\Roaming`. fn8 asks Windows for them, so a folder that you moved also counts.

A folder below a folder of line 3 or 4 can be a library folder: `C:\Program Files\Epic Games`, `Documents\Games`.

## Sources of the scan

fn8 scans the installed games when it starts, after each change of the settings, and when an unknown program gets focus that is fullscreen or in a library folder (at most once in 60 s). The decision for such a program waits for a scan that runs at that moment, at most 1 s. The log gets one line with counts only, for example `Games: 41 found (Steam 30, Epic 6, Riot 2, Folder 3).`

A game folder is the install folder of one game. A library folder holds game folders. When 2 sources name one folder, the first source of this table wins.

| Source | fn8 reads | Name | Game folder | Left out |
|---|---|---|---|---|
| Steam | `HKCU\Software\Valve\Steam`, value `SteamPath` (else `HKLM\SOFTWARE\WOW6432Node\Valve\Steam`, value `InstallPath`). The libraries in `steamapps\libraryfolders.vdf`. Each `steamapps\appmanifest_<id>.acf`. | `name` | `<library>\steamapps\common\<installdir>` | An app ID in `steam_not_games` (fn8 knows its folder as not a game). A manifest whose folder is missing. |
| Epic | `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item` | `DisplayName` | `InstallLocation` | No `games` in `AppCategories` (engines, plugins). `MainGameAppName` not equal to `AppName` (extra content). `bIsIncompleteInstall` true. An empty `InstallLocation`. |
| Riot | Uninstall keys `Riot Game <product>.<patchline>` | `DisplayName` | `InstallLocation` | The Riot Client (`Riot Game Riot_Client.`) |
| Battle.net | Uninstall keys whose `UninstallString` has `Blizzard Uninstaller.exe` | `DisplayName` | `InstallLocation` | The launcher (key `Battle.net`) |
| Ubisoft | `HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\<id>`, value `InstallDir` | `DisplayName` of the uninstall key `Uplay Install <id>`, else the folder name | `InstallDir` | |
| EA | Uninstall keys whose `UninstallString` has `\EAInstaller\` | `DisplayName` | `InstallLocation` | |
| GOG | `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<id>` | `gameName` | `path` | An entry with a `dependsOn` value (extra content) |
| Xbox | `<drive>:\XboxGames` on each fixed drive, and the folders that the hidden file `<drive>:\.GamingRoot` names, are library folders. | `DefaultDisplayName` of `ShellVisuals` in `Content\MicrosoftGame.config`, else the folder name | Each folder in a library folder with `Content\MicrosoftGame.config` | A name that starts with `ms-resource` gives the folder name. |
| Folder | Each entry of `games.folders` is a library folder. | The folder name | Each folder directly in it | A folder that fn8 refuses (see "Folders that fn8 refuses") |

The uninstall keys are `SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall` in `HKLM` (the 64-bit and the 32-bit view) and in `HKCU`.

Each source leaves out a game whose folder does not exist. A source that fails (a missing key, a broken file) gives no games and one log line. It never removes the games of another source.

## Add a game to the index

The index file is `crates/fn8-games/index.toml`. It ships with fn8. It has 3 lists.

| List | Use it for | Format |
|---|---|---|
| `not_games` | A program that is not a game and that can be fullscreen or in the folder of a game: a capture tool, an overlay, a launcher, a crash reporter. | `"sharex.exe",` |
| `steam_not_games` | A Steam app that is a tool, not a game. | `993090,` |
| `games` | A game that the scan cannot find (its own launcher, or no launcher), or a game that many people play. | `["osu!.exe", "osu!"],` |

Rules (a test checks them):

1. Write file names in lowercase, with `.exe`, without a folder.
2. Keep each list sorted. Do not add a duplicate.
3. A file name is not in `not_games` and in `games`.
4. Do not add a generic file name to `games` (`game.exe`, `launcher.exe`, `javaw.exe`).
5. Write the game name as the launcher or the store writes it, safe for a folder (see "Names").

Steps:

1. Find a public source for the file name, for example the list of games that Discord detects (`https://discord.com/api/v9/applications/detectable`), the store page, or the support page of the game. For a Steam app ID, use the store page or SteamDB.
2. Add the entry at its sorted place.
3. Run `cargo test -p fn8-games`.
4. Open a pull request. Name the public source of each new entry.

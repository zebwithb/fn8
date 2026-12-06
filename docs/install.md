# Install and update fn8

fn8 installs into one folder and has one shortcut, `fn8`. Updates come from GitHub Releases or from a local update folder. Every update is signed: fn8 installs only files that a manifest with a valid signature of the release key lists.

## Install

1. Open [Releases](https://github.com/zebwithb/fn8/releases/latest).
2. Download `fn8-setup.exe`.
3. Run `fn8-setup.exe`.

The setup downloads the newest release, checks the signature and each file, installs fn8, makes the `fn8` shortcut on the Desktop and in the Start menu, and starts fn8. On an error it shows one line, for example `no internet connection` or `the release signature is invalid`, and installs nothing.

fn8 is not code-signed yet, so Windows SmartScreen can warn: click `More info`, then `Run anyway`.

Alternative: download `fn8-<version>-windows-x64.zip`, unzip it, and run `install.cmd`.

## Update

The app looks for a new version when its window opens and once an hour. A click on `Check` in Settings > App looks at once.

1. Look at the info bar `Update ready` with the version. Point to its `?` to read the notes.
2. Click `Install`.

fn8 downloads only the files that changed and shows the progress. `Cancel` stops the download. A failed or cancelled download changes nothing. Then the app closes, the updater replaces the files and starts the new version, and Settings > App shows `Updated · <version>`. At this start fn8 asks Windows to load its icons again, so the icons of the Desktop can blink one time.

Settings > App > `Online check` off: fn8 makes no network calls. `Check` still looks on GitHub when you click it.

Only the app and the updater contact `github.com` (and its download host), only for updates. They send no user data. The recorder never uses the network, and the app does no update work while a game runs.

## Roll back

The updater rolls back by itself:

- When the new recorder does not answer within 10 s, the updater puts the old version back and starts it.
- When fn8 does not stop within 15 s, the updater changes nothing and starts the app again.
- The updater never ends a program by force.

## Folders

| What | Folder |
|---|---|
| Programs | `%LOCALAPPDATA%\Programs\fn8\app\` (`fn8.exe`, `fn8-ui.exe`, `fn8-update.exe`, FFmpeg DLLs, `version.json`) |
| Downloads | `%LOCALAPPDATA%\fn8\downloads\<version>+<sha>\` (the newest download; the next download deletes it) |
| Local packages | `%LOCALAPPDATA%\fn8\updates\<version>+<sha>\` (the files, `manifest.json`, `manifest.sig`) |
| Logs | `%LOCALAPPDATA%\fn8\logs\` (`fn8.log` and 4 older logs, `fn8-update.log`) |
| Settings | `%APPDATA%\fn8\config.toml` (an update does not change it) |
| Clip index | `%LOCALAPPDATA%\fn8\library.db` (an update does not change it) |
| Clips | The clip folder of the settings (an update does not change it) |

The version is `<major>.<minor>.<number of commits>`, for example `0.1.412`. The sha is the short git commit.

## Find a problem

1. Open `%LOCALAPPDATA%\fn8\logs\`.
2. Read `fn8-update.log` for the setup, the download, the install and the update.
3. Read `fn8.log` for the recorder.

## Test the video encoder (`--self-test`)

Use this test on a PC with an AMD or another GPU before you use fn8 there, or when fn8 shows `No video encoder on this GPU`.

1. Open PowerShell.
2. Run `& "$env:LOCALAPPDATA\Programs\fn8\app\fn8.exe" --self-test | Out-Host; "exit code $LASTEXITCODE"`. The `| Out-Host` makes PowerShell wait for the end of the test and show its lines.
3. Wait for the line `exit code`.
4. Copy all lines and send them to the developer.

The test lists the GPUs. Then it records 3 seconds of a test pattern (1920 x 1080 at 60 fps) with each codec of the GPU (H.264, and AV1 when the GPU has it), at the speeds `Fast` and `Balanced`. It checks each file (codec, frames, duration, constant frame rate) and deletes it. Each row shows the encoder, the speed, the time per frame, the file size and `pass` or `FAIL`. The exit code is 0 only when all rows pass.

The test opens no window, records nothing from the screen, plays no sound, uses no microphone and no network. It also runs while fn8 runs.

## Release (integrator)

### The release key (one time)

1. Run `fn8-update --keygen %LOCALAPPDATA%\fn8-release\release.key`. Only your Windows user can read the file. Keep a backup offline.
2. Add the printed public key line to `TRUSTED_KEYS` in `crates/fn8-update/src/sign.rs`, and commit.

To change the key: add the new key to `TRUSTED_KEYS`, release, sign the next releases with the new key, then remove the old key.

### Publish and release

1. Merge the work, commit it, and push it to `origin/main`.
2. Run `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/publish.ps1`. It builds the release, writes the package to the local update folder and signs it (`-Key` or `FN8_RELEASE_KEY` for another key file).
3. Run `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/release.ps1`. It checks the signature, then creates the release `v<version>` with these assets: `manifest.json`, `manifest.sig`, `fn8-setup.exe`, the zip, and each package file named by its SHA-256. Add `-DryRun` to only list the assets.

`publish.ps1 -Install` also installs the package on this PC (first install, or while fn8 does not run).

### Recorder with a console (integrator and tests)

`fn8.exe --console` prints each line in the console. Without `--console`, the lines go to `fn8.log`.

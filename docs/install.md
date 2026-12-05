# Install and update fn8

fn8 installs into one folder and has one shortcut, `fn8`. The app finds new versions in a local update folder. fn8 makes no network calls: the integrator fills the update folder on this PC.

## Folders

| What | Folder |
|---|---|
| Programs | `%LOCALAPPDATA%\Programs\fn8\app\` (`fn8.exe`, `fn8-ui.exe`, `fn8-update.exe`, FFmpeg DLLs, `version.json`) |
| Update packages | `%LOCALAPPDATA%\fn8\updates\<version>+<sha>\` (the files and `manifest.json`) |
| Logs | `%LOCALAPPDATA%\fn8\logs\` (`fn8.log` and 4 older logs, `fn8-update.log`) |
| Settings | `%APPDATA%\fn8\config.toml` (an update does not change it) |
| Clip index | `%LOCALAPPDATA%\fn8\library.db` (an update does not change it) |
| Clips | The clip folder of the settings (an update does not change it) |

The version is `<major>.<minor>.<number of commits>`, for example `0.1.412`. The sha is the short git commit.

## Publish a package (integrator)

1. Merge the work and commit it.
2. Run this command in the repository:

   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/publish.ps1
   ```

3. Read the last lines. The script shows the package folder and the number of notes.

The script builds the release, writes the package and its `manifest.json` last, and does not touch the install folder. The notes are the subjects of the merge commits since the previous package.

## First install

1. Stop the old test build: right-click the fn8 tray icon, then click `Quit`.
2. Run this command in the repository:

   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/publish.ps1 -Install
   ```

3. Double-click the `fn8` shortcut on the Desktop or in the Start menu.

The install makes one shortcut, `fn8`, to the installed `fn8-ui.exe`. It removes only the old shortcuts that point into a `scratch\fn8-test` folder. Other shortcuts stay.

`-Install` stops with an error when fn8 runs from the install folder. Then use the update in the app.

## Start fn8

1. Double-click the `fn8` shortcut.

The library window opens. When the recorder does not run, the app starts it. The recorder has no console window. Its icon is in the tray.

- Close the library window: the recorder runs on in the tray.
- Click the shortcut again while the window is open: the open window comes to the front.

## Update from the app

1. Publish a package (see above).
2. Look at the open library window. Within 10 minutes it shows the info bar `Update ready` with the version.
3. Point to the `?` of the info bar to read the notes (5 lines or fewer).
4. Click `Install`.

The app closes. The recorder finishes a running save, then it stops. The updater replaces the files, then it starts the new version. The library opens on Settings > App with the message `Updated · <version>`. Settings > App shows `Version <version> · <sha>`.

The app looks for packages only while its window is open: when it opens and every 10 minutes. The recorder does no update work, so an update costs nothing during play.

## Roll back

The updater rolls back by itself:

- When the new recorder does not answer within 10 s, the updater puts the old version back and starts it.
- When fn8 does not stop within 15 s, the updater changes nothing and starts the app again.
- The updater never ends a program by force.

To install an older package by hand:

1. Close the library window.
2. Right-click the fn8 tray icon, then click `Quit`.
3. Run this command in PowerShell. Replace `<package>` with the folder name of the older package, for example `0.1.410+1a2b3c4`:

   ```powershell
   $p = "$env:LOCALAPPDATA\fn8\updates\<package>"; Start-Process -Wait "$p\fn8-update.exe" -ArgumentList '--install', "`"$p`""
   ```

4. Double-click the `fn8` shortcut.

## Find a problem

1. Open `%LOCALAPPDATA%\fn8\logs\`.
2. Read `fn8-update.log` for the install and the update.
3. Read `fn8.log` for the recorder. Each start of the recorder makes a new `fn8.log` and keeps the 4 older logs.

## Recorder with a console (integrator and tests)

`fn8.exe --console` prints each line in the console, as the old test build did. Use it when you run the recorder as a service or in a test. Without `--console`, the lines go to `fn8.log`.

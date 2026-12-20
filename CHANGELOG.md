# Changelog

## 0.1.783

- The fn8 window is new. It is no longer a web page (no WebView2): it is 1 program that uses about 120 MB of memory while it waits (before: 8 programs with about 340 MB), and it draws nothing while nothing changes. The screens, the texts and the keys are the same.
- `Split voices` keeps the edits that you make to the lines while it runs.
- Not in the new window yet: the move of a clip card into the player, and the highlight of a bar or a mark of the timeline under the pointer.

## 0.1.536

- `Push to talk` (Settings > Audio, off at first): the microphone is in the clip only while you hold a key or a mouse side button. While the key is up, `Mic level` shows `Held`.
- Settings for each game: in Settings > Games, `...` > `Settings` sets the clip length, the profile, the microphone and Discord voice for one game, with `Reset`. A game with its own settings shows `Custom`. The size limit stays the same for all games.
- `Mark key` (Settings > Save, off at first): a press marks the moment in a game with a short, higher sound. Saved clips show the marks on the editor timeline. B and Shift+B jump to the next and the previous mark.
- One key can do one job: each key row refuses a key that another row uses (`Same key`).

## 0.1.521

- Clip cards play a short muted preview when the pointer rests on them, and show their state: `Export 40%`, `Queued`, `Edited` or `Broken`. `Preview` in Settings > App turns the preview off.
- A full drive no longer breaks a save: if a clip would not fit, F8 saves nothing and plays the error sound. Under 5 GB free, the Library shows `Disk low` with a `Storage` button.
- `Noise filter` (Settings > Audio, off at first) removes keyboard clicks, fans and room noise from the microphone. With it on, the microphone track is mono.
- The save key can be a key with Ctrl, Alt, Shift or Win, or a mouse side button. The game still receives it.
- `Long key` (Settings > Save, off at first) saves the last 1, 2, 3 or 5 minutes. A long clip has one mixed sound track and can be over the size limit: `Fit` makes it fit.
- `Length` (Settings > Clip) goes up to 5 minutes.

## 0.1.490

- Highlights work on more screen shapes: Valorant at 4:3 (stretched) and at 16:10, and Overwatch at 16:10. The 16:10 places are a first guess: the log says `(guess)` until a match proves them. Other shapes still show `No detection`.
- The microphone comes back by itself when its stream stops during a session (for example when mixer software restarts its devices). Before, the `Mic` track stayed silent for the rest of the session.
- When a game makes a new window (for example at the switch to exclusive fullscreen), fn8 finds it and records the window. If the window capture still fails, fn8 records 1 monitor, never all monitors side by side.
- `Mic level` in Settings > Audio: a bar that moves when you speak, with the loudest level of the last 2 s (for example `-9 dB`). fn8 opens the microphone only while this page is open and the window shows, also with the buffer off. It shows `Muted`, `Reconnecting` or `Cannot open` when the microphone gives no sound.

## 0.1.468

- Back from a clip returns to the same list (`Clips` or `Highlights`), with the same game, search and sort. The clip you watched is selected and in view.
- `Prev` and `Next` in the editor open the clip before or after it in that list (PageUp, PageDown).
- A click on the clip name in the editor renames it (F2 still works).

## 0.1.463

- The window moves: short, quick moves when something changes. A clip card grows into the player, a new F8 clip slides in, menus and the queue open and close, the selected switch cell slides. The timeline stays instant.
- `Motion` in Settings > App turns it off. Windows reduced motion also turns it off.

## 0.1.448

- The library shows its pictures at once, also after a switch from a game: fn8 keeps one small picture of each clip.
- A save is faster: a 30 s clip with `Loudness` or `Balance` takes about 0.4 s (0.5 to 0.9 s before). F8 never waits for a highlight save or for the separate tracks.
- The recorder uses less processor time: the sound encoder takes about half the time, with the same sound. The video pacer misses no frame on an idle desktop.
- A minimized game no longer makes the memory of fn8 grow.
- `Wait for game` is on by default: an export starts after the game. If you turned it off, it stays off.
- The app costs less beside a game: exports run at low priority, no update check runs during a game, and the window opens without a library scan first.

## 0.1.352

- `Balance` (Settings > Audio): fn8 makes the game, the voices and the music about equally loud in each saved clip. It is off at first. While it is on, `Loudness` has no effect.
- The sound of a clip is 256 kbps by default (128 kbps before). With `Advanced` on, `Audio bitrate` keeps your value.
- `Loudness` is off by default. fn8 then saves the sound as recorded. If you had it on, it stays on.
- `Highlights` works in Overwatch 2 now: fn8 saves a clip when the game shows `DOUBLE KILL` or more. The label has the count of the game, from `2 kills` to `6 kills`.
- In Overwatch 2, `Death` finds your deaths, and `Kill` finds no single kill yet.
- In Overwatch 2, fn8 reads 2 small parts of its own recording 4 times each second. The game text must be English.
- `Highlights`: fn8 saves a clip by itself when you get a multi-kill in Valorant. Turn on `Save highlights` in Settings > Highlights. `Kill` and `Death` have their own switches.
- In Valorant, fn8 reads only the kill feed of its own recording. Nothing runs in a game.
- The library has 2 lists: `Clips` and `Highlights`. `Keep` (K) keeps a highlight for good.
- `Highlights` has a size cap (10 GB at first). The oldest ones go to the Recycle Bin.
- The editor marks each kill and each death of a clip. N and Shift+N jump between the marks.
- Subtitles: fn8 writes what you and Discord say, on your PC (editor tab `Subtitles`). The export shows them as `Line` or `Word pop`.
- Settings > App: `Logs` with `Export` makes one zip for a bug report. `Last F8` shows what the last press did.
- Settings > PC check: other recorders, programs that take F8, overlays, and the state of the PC.
- One buffer switch in the top bar and the tray: `Off`, `Auto`, `On`. `Auto` starts the buffer when a game gets focus and stops it when the game closes.
- The buffer starts again by itself when the video stops. The top bar shows `Restarting` or `No video`.
- Valorant: fn8 records the monitor when the game window gives no picture.
- The tray menu: `Open fn8`, `Buffer`, `Settings`, `Restart`, `Exit`.
- Clip versions: `Save` puts your edits into the clip itself (one card, a pencil mark). `Save as new` makes a separate clip. `Original` goes back.
- After `Save`, the clipboard gets the edited clip if it held the original. Ctrl+C on unsaved edits saves, then copies.
- `Fit` on a card keeps one card. `Quick cut` is the instant cut of before.
- `Desktop` (Settings > Capture): records the desktop between games and switches by itself.
- The top bar and the tray show `Auto` while fn8 waits for a game.
- Faster switch between sources, and no handle leak at each buffer start.

## 0.1.219

- Settings > Clip: `Resolution` (Auto, 720p, 1080p, 1440p, 4K) at 60 fps. fn8 never scales a picture up.
- `Advanced`: limits up to 1 GB, a fixed bitrate or a fixed quality, quality floor, up to 240 fps, audio bitrate, encoder speed, GPU choice.
- AMD graphics cards record with their own encoder (AV1 on RX 7000 and newer).
- Export queue: export several clips, keep working. `Wait for game` holds exports while you play.
- Faster export: up to 2 times faster with edits.
- Music apps (Spotify, browsers) get their own `Music` track. Desktop clips split the sound per app.
- `fn8.exe --self-test` checks the video encoder of a PC.
- Updates try again when Windows holds a file for a moment.
- New app icon: the F8 key with a gray front side.
- The title bar shows a sharp icon.
- Settings > Games: `Index` lists your games. Each game has an `Off`/`On` switch.
- `Add game` adds a program that runs now, in 2 clicks.
- `Ignore` turns off the program that fn8 records now.
- `Add folder` gives the count of games. fn8 refuses a folder that cannot hold games, such as Documents.

## 0.1.172

- Finds installed games: Steam, Epic, Riot, Battle.net, Ubisoft, EA, GOG, Xbox. A known game records in any window size.
- Clips get the real name of the game.
- Settings > Games: `Folders` for games without a launcher.
- Capture tools, overlays and launchers no longer start the buffer.

## 0.1.164

- Install with one file: `fn8-setup.exe`.
- Updates come from GitHub Releases. Every update is signed, and only changed files download.
- Settings > App: `Online check` switch.

## 0.1.156 (first public release)

- F8 saves the last 30 s as an MP4 under 20 MB or 50 MB.
- Game detection and game-window capture.
- Game, Discord voice and mic as separate tracks.
- Profiles: Fluid and Sharp (AV1), Classic (H.264).
- Library and editor: cut, speed, 9:16 crop, text, track volume, Smooth export.
- Install folder, one shortcut, in-app updates from a local folder.

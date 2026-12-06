# Changelog

## 0.1.238

- Clip versions: `Save` puts your edits into the clip itself (one card, a pencil mark). `Save as new` makes a separate clip. `Original` goes back.
- After `Save`, the clipboard gets the edited clip if it held the original. Ctrl+C on unsaved edits saves, then copies.
- `Fit` on a card keeps one card. `Quick cut` is the instant cut of before.
- The buffer follows your games: a game starts it, its exit stops it. `Off` lasts until that game closes. Setting: `Follow games`.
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

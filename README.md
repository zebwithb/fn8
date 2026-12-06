<img src="assets/app/fn8.svg" width="64" height="64" alt="">

# fn8

Press F8. Keep the last 30 seconds. Share it on Discord.

A lean game clip recorder for Windows, written in Rust. It captures the game window on the GPU, keeps the last 30 s in memory, and saves an MP4 that fits Discord's upload limit.

## Features

- **F8 to clip.** The game still receives the key.
- **Game window only.** Finds your installed games (Steam, Epic, Riot, Battle.net and more); notifications and other windows stay out.
- **Separate sound tracks.** Game, Discord voice and mic, each with its own volume.
- **Fits Discord.** 20 MB (free) or 50 MB (Nitro).
- **Profiles.** Fluid (AV1, 60 fps), Sharp (AV1, largest picture), Classic (H.264).
- **Editor.** Cut, speed, 9:16 crop, text, Smooth motion.
- **Private.** No account, no upload, no ads.

## Requirements

- Windows 10 (2004 or later) or Windows 11, x64
- NVIDIA GPU with NVENC. AV1 needs an RTX 40 series card; older cards use H.264.
- AMD and Intel GPUs: planned.

## Install

1. Download [`fn8-setup.exe`](https://github.com/zebwithb/fn8/releases/latest/download/fn8-setup.exe).
2. Run it. It installs fn8, makes the `fn8` shortcut and starts fn8.

Alternative: download `fn8-<version>-windows-x64.zip` from the [latest release](https://github.com/zebwithb/fn8/releases/latest), unzip it and run `install.cmd`.

fn8 updates itself from GitHub Releases. Every update is signed; Settings > App > `Online check` turns the automatic check off. More: [docs/install.md](docs/install.md).

fn8 is not code-signed yet, so Windows SmartScreen may warn: choose **More info**, then **Run anyway**.

## Build

See [docs/dev-setup.md](docs/dev-setup.md). Design notes: [docs/PLAN.md](docs/PLAN.md). Game detection: [docs/games.md](docs/games.md).

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. Bundled third-party software: [THIRD-PARTY.md](THIRD-PARTY.md).

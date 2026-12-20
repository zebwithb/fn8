<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/banner/fn8-dark.svg">
    <img src="assets/banner/fn8-light.svg" width="100%" alt="fn8. Press F8. Keep the last 30 seconds.">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/zebwithb/fn8/releases/latest"><img src="https://img.shields.io/github/v/release/zebwithb/fn8?style=flat-square&label=release&labelColor=000000&color=555555" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-555555?style=flat-square&labelColor=000000" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-555555?style=flat-square&labelColor=000000" alt="License: MIT or Apache-2.0">
</p>

A lean game clip recorder for Windows, written in Rust. It captures the game window on the GPU, keeps the last 30 s in memory, and saves an MP4 that fits Discord's upload limit.

## Features

- **F8 to clip.** The game still receives the key.
- **Game window only.** Finds your installed games (Steam, Epic, Riot, Battle.net and more); notifications and other windows stay out.
- **Separate sound tracks.** Game, Discord voice, music and mic, each with its own volume.
- **Fits Discord.** 20 MB (free) or 50 MB (Nitro Basic).
- **Profiles.** Fluid (AV1, 60 fps), Sharp (AV1, largest picture), Classic (H.264).
- **Editor.** Cut, speed, 9:16 crop, text, Smooth motion. Exports wait in a queue.
- **Advanced mode.** Resolution, size limits up to 1 GB, fixed bitrate or quality, up to 240 fps.
- **Private.** No account, no upload, no ads.

## Requirements

- Windows 10 (2004 or later) or Windows 11, x64
- NVIDIA GPU with NVENC, or AMD GPU with a video encoder (RX 5000 and newer). AV1 needs an RTX 40 or RX 7000 series card; older cards use H.264.
- AMD support is new and not yet tested on real hardware: run `fn8.exe --self-test` and open an issue with the result.
- Intel GPUs: planned.

## Install

1. Download [`fn8-setup.exe`](https://github.com/zebwithb/fn8/releases/latest/download/fn8-setup.exe).
2. Run it. It installs fn8, makes the `fn8` shortcut and starts fn8.

Alternative: download `fn8-<version>-windows-x64.zip` from the [latest release](https://github.com/zebwithb/fn8/releases/latest), unzip it and run `install.cmd`.

fn8 updates itself from GitHub Releases. Every update is signed; Settings > App > `Online check` turns the automatic check off. More: [docs/install.md](docs/install.md).

fn8 is not code-signed yet, so Windows SmartScreen may warn: choose **More info**, then **Run anyway**.

## Build

fn8 is Rust only, in 3 programs: the recorder `fn8.exe`, the app `fn8-ui.exe` (its window is [GPUI](https://github.com/zed-industries/gpui), the UI framework of the Zed editor) and the updater `fn8-update.exe`. Set up the tools with [docs/dev-setup.md](docs/dev-setup.md), then build the 3 programs:

```
cargo build --release -p fn8 -p fn8-update
cargo build --release -p fn8-app
```

`fn8-app` builds `fn8-ui.exe`. Design notes: [docs/PLAN.md](docs/PLAN.md). Game detection: [docs/games.md](docs/games.md).

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. Bundled third-party software: [THIRD-PARTY.md](THIRD-PARTY.md).

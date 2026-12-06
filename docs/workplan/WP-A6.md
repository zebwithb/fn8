# WP-A6: a Music track, and Desktop clips split per app

Lane: Opus 5.5, thinking high (omp). Depends on: WP-A2, WP-A4 (merged). Runs at the same time as WP-U6 (other integrator thread, owns `ui/**` and `crates/fn8-ui/**`).

## Goal

The owner said (2026-12-06): "in one of recent clips i could tell game audio, discord audio and music audio were all getting recorded, but i would like to split them all, is that feasible without modifying the system too much (device?)".

What the integrator found:

1. The 2 clips in question (2026-12-06 02:40 and 03:02, local time) are `Desktop` clips. fn8 found no game, so the recorder used `AudioTarget::System`: the loopback of the default output device (SteelSeries Sonar "Gaming"). Game, music and Discord all went into one `Game` track. The tracks file held only `Game` and `Mic`.
2. With a detected game (Overwatch), the recorder already keeps `Game`, `Discord` and `Mic` as separate tracks (WP-A4). Music is not recorded at all in that mode.
3. No device or Sonar change is needed: WASAPI process loopback taps one app's process tree on any output device. The recorder does this for Discord today.

The owner chose (form, 2026-12-06):

- Music: its own `Music` track, and **in the clip mix by default** (the editor can mute it).
- Desktop clips (no game found): **split per app**: `Game` (all other apps), `Discord`, `Music`, `Mic`.
- Apps that count as music: Spotify, other music players (Apple Music, iTunes, foobar2000, AIMP, MusicBee, VLC, TIDAL, Deezer, Amazon Music), and **browsers** (the owner accepts that all browser sound then counts as music).
- No editable list of music apps in Settings. A fixed list in code, like `DISCORD_EXES`.

Standing owner rules that apply here: "Clip sound default: game + Discord voice + microphone, each a separate setting"; the Discord clip keeps one mixed AAC track and its size; the separate tracks go into `<clip name>.tracks.m4a`; the FPS cost is the main goal (COMMON.md 1.1).

## Your files

- `crates/fn8-audio/**`, `crates/fn8-media/**`, `crates/fn8-library/**`, `crates/fn8-export/**` (only if a 4th track needs it)
- `crates/fn8/src/**`, `crates/fn8/tests/**`: only the audio start, audio ring, track and save paths, and the `Buffer on:` audio text.
- `crates/fn8-types/src/tracks.rs` and `crates/fn8-types/src/config.rs` (contract below)
- Small, named edits that the contract forces, in files that WP-U6 owns. Keep each one as small as you can, because WP-U6 edits `ui/` at the same time:
  - `crates/fn8-ui/src/config_store.rs`: write `audio.music` (one `set` line, plus the round-trip test config).
  - `ui/src/lib/types.ts`: `TrackId` gets `"music"`, `AudioConfig` gets `music: boolean`.
  - `ui/src/lib/contract.test.ts`: the `oneOf` lists of `TrackId` and the `Music` title, and `music: bool` in `AudioConfig`.
  - `ui/src/lib/mock.ts`: a `music` entry in `MOCK_TONE_HZ` (needed by `Record<TrackId, number>`).
  - `ui/src/lib/screens/Editor.svelte`: `"music"` in `TRACK_ORDER` only, so a Music lane shows.
  - Regenerated fixtures in `ui/src/lib/fixtures/` (only the files with a real change, see the CRLF note in COMMON.md and the integrator's skill).
- `Cargo.lock`

Read-only: everything else. No Settings row in this package: the `Music` switch in Settings comes in a later UI package after WP-U6 merges. Until then `audio.music` is set in `config.toml`.

## Contract (do this first, in its own commit)

1. `fn8_types::tracks::TrackId::Music`, title `Music`. File order: `Game`, `Discord`, `Music`, `Mic`. Old tracks files (3 tracks, no `Music`) must still read correctly: the reader matches tracks by title, never by position. The library test that uses `"Music"` as an unknown title (`library_tests.rs`, the `odd` file) must change to another unknown title.
2. `AudioConfig::music: bool`, default `true`, doc comment with the owner's words and the date. `false` = fn8 records no music app at all (no Music track, and music apps stay out of the Desktop `Game` track).

## Deliver

1. **Music apps:** a module like `discord.rs` with `MUSIC_EXES` (the list above; browsers: `chrome.exe`, `msedge.exe`, `firefox.exe`, `brave.exe`, `opera.exe`, `vivaldi.exe`, `zen.exe`, `Arc.exe`; NOT `msedgewebview2.exe`, which fn8's own window uses). Find the root process of each running music app and attach one process loopback (include the process tree) to each root. Rescan for apps that start or exit later, like Discord. All music roots mix into ONE `Music` track.
2. **Game mode** (a game was found): sources `Game` (game tree), `Discord`, `Music`, `Mic`. If the game exe is itself in `MUSIC_EXES` (a browser game), the game wins and that process is not attached as music.
3. **Desktop mode** (no game, `source = system`, or the game process loopback failed): replace the one system loopback with per-app capture. `Discord` and `Music` as in game mode. `Game` = every other app that plays sound, on any output device, excluding fn8's own processes. Find those apps through the audio sessions of all active render devices (`IAudioSessionManager2` / `IAudioSessionEnumerator`), and pick up a new app within 2 s of its first sound. The sum of the tracks must not count one app twice. Document what stays out (for example the Windows system sounds session) and why.
4. **Fallback:** if process loopback is not available (Windows build < `MIN_PROCESS_LOOPBACK_BUILD`, or activation fails), keep today's single system loopback as the `Game` track and say so in the log, as today.
5. **Mix:** the MP4 keeps one mixed AAC track at today's size. With `audio.music = true` the Music track is in that mix. Loudness normalization works on the mix as today, and the tracks file carries the same gain.
6. **Log:** the `Buffer on:` audio text names the music sources, for example `+ music (Spotify.exe, zen.exe)`, and Desktop mode says `apps` instead of `system audio`. Process names only, never a list of everything on the PC in a committed file (COMMON.md 3.7).

## Rules

COMMON.md applies, in full. In short: never open a microphone, never start an audio output stream (also not an inaudible one: it shows in the Volume Mixer), no windows. Process loopback capture of running apps is allowed (it is silent, `examples/audio_probe.rs` does it). Tests that touch live Windows audio are `live_` and `#[ignore]`. Builds and tests go through `scripts/low.cmd` (the owner may play). Run no `gpu_` test: the integrator runs them at the merge. Never start or stop the owner's fn8. No D3D11 export tests (COMMON.md 2.10).

## Acceptance (each limit fails a test when it is exceeded)

1. Synthetic recorder test with 4 sources, each a distinct tone: the MP4 has 1 audio track at today's size within 1%; the tracks file has 4 tracks titled `Game`, `Discord`, `Music`, `Mic` in this order; each track's dominant frequency matches its source; each track starts within 21 ms of the MP4 video.
2. `audio.music = false`: 3 tracks, and the music tone is in no track and not in the mix.
3. Desktop mode with fake sessions (a fake session source, no live audio): 3 apps (other, Discord, music) land in `Game`, `Discord`, `Music`; no app is in 2 tracks; an app whose session starts later lands in its track within 2 s of stream time.
4. A browser game: the game exe from `MUSIC_EXES` is in `Game` only.
5. An old 3-track tracks file still reads as `Game`, `Discord`, `Mic` (library and editor read API).
6. Extra recorder CPU for the Music track: measure with the method of the integrator (6,000 steps of 10 ms on one thread, release, median of 5, interleaved; `cargo test -p fn8 --release --test tracks -- --ignored --nocapture measure_`). Limit: 0.5% of one core more than the 3-track case. Report the ring memory growth.
7. `live_` test (ignored): attach process loopback to each running music app root and each session app for 3 s, print counts and levels by exe name only. Run it once and put the output in your report (not in a committed file).
8. `cargo fmt --all --check`; `cargo clippy -p fn8-types -p fn8-audio -p fn8-media -p fn8-library -p fn8 -p fn8-ui -p fn8-export --all-targets -- -D warnings`; `cargo test` for those crates; in `ui/`: `bun run check` (0 errors) and `bun test`.
9. Owner test to report (you cannot do it): play music in Spotify, talk on Discord, record a Desktop clip and an Overwatch clip; each tracks file has 4 tracks, each with only its own sound.

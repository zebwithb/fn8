# WP-G3: the buffer follows the games, and desktop capture between games (engine)

Lane: Opus 5.5, thinking high (omp). Depends on: the contract commit "Contract: capture.auto_buffer, capture.desktop" on master.

## Goal

The owner said (2026-12-06): "upon game detection it would be nice if the buffer turns on or off automatically (this being an option in the settings too, by default should be on)".

Then, asked how it should work, the owner answered: "the switch always follows game, manual on/off allow for desktop -> could be another option to turn on/off to allow for desktop capture. should switch seamlessly between games and desktop though." While fn8 waits for a game, the top bar shows a third state, `Auto`. When a game closes and the user had the desktop on before, fn8 goes back to the desktop.

Today (`crates/fn8/src/game.rs`, `app.rs` `stop_buffer` / `start_buffer`):

1. A game that gets focus starts the buffer (`games.auto_arm`). Its exit stops the buffer.
2. A manual Off (tray or the top bar `Buffer` switch, `Request::SetBuffer { on: false }`) turns game detection off until a manual On: the next game is NOT recorded.
3. A manual On with no game records the desktop until a game gets focus.
4. While fn8 waits for a game, `Status.state` is `Off`, the same as a real Off.

## The rules (decisions of the integrator, binding)

Contract on master: `capture.auto_buffer` (default `true`) and `capture.desktop` (default `false`), with doc comments in `crates/fn8-types/src/config.rs`.

With `auto_buffer` on:

1. A game that the rules arm starts the buffer, as today, whatever the user clicked before. A manual Off stops the buffer of the game that runs now; the next game (or the same game after it exits and starts again) starts the buffer again.
2. When the armed game exits: with `desktop` on, the buffer goes back to the desktop; with `desktop` off, the buffer stops and fn8 waits for a game.
3. A manual On with no game records the desktop until the next game, then after that game it goes back to the desktop (the owner's answer 3), as if `desktop` were on for this session. A manual Off while the desktop records stops it; games still start the buffer.
4. `desktop` on: fn8 records the desktop whenever no game is armed, and switches desktop -> game when a game arms and game -> desktop when it exits, with no click.

With `auto_buffer` off: the behavior of today (rule 2 of "Today"), and `desktop` still works as rule 4 while detection is on.

## Seamless switch

The owner: "should switch seamlessly between games and desktop". Measure the switch today: the time from the game's focus (or exit) to the first encoded frame of the new source, and what F8 saves in the seconds after a switch. Then make it as seamless as the design allows:

1. Target: the new source records within 1 s of the event (a test fails above 1 s with the synthetic source).
2. F8 right after a switch must save a clip, never "no buffer". You choose: keep the old ring until the new one has frames, or keep one ring across the switch when the output format allows it. Document the choice and its cost (memory, a clip with 2 sources) in `docs/games.md`.
3. Game -> desktop -> game must not leak memory or GPU sessions: a test with 20 switches, ring memory and process handles back to their start value within 5%.

## Status

Add to `fn8_types::ipc::Status` one field that tells the app that fn8 watches for games and no buffer runs (for example `watching: bool`, `#[serde(default)]` so an older recorder reads as `false`). The top bar shows `Auto` for it (WP-D12 designs the look; WP-U8 builds it). Also tell whether the buffer records the desktop (today `game` is `None` for the desktop: keep that, or add a field; say which).

You may edit `crates/fn8-types/src/ipc.rs` for this field, and each `Status { .. }` literal that the field breaks (in `crates/fn8-ui/**`, `crates/fn8-ipc/**`, `crates/fn8/**`), plus the fixtures `status.json` and `events.json` (regenerate with `FN8_UPDATE_FIXTURES=1 cargo test -p fn8-ui --test contract`; keep only files with a real change, CRLF note in COMMON.md) and the shape in `ui/src/lib/types.ts` and `contract.test.ts`.

## Your files

- `crates/fn8/**`, `crates/fn8-input/**` (game detection), `crates/fn8-capture/**` only if the switch needs it
- `crates/fn8-types/src/ipc.rs` (the Status field only)
- The `Status` literals and fixtures named above; `ui/src/lib/types.ts` and `ui/src/lib/contract.test.ts` (the Status shape only)
- `docs/games.md`
- `Cargo.lock`

Read-only: everything else, also `crates/fn8-types/src/config.rs`. WP-L2 (clip versions) edits `crates/fn8-ui/**` and `ui/src/lib/**` at the same time: keep your edits there to the Status field.

## Acceptance (each check fails when its limit is exceeded)

1. Controller tests (fake watcher, fake clock) for each rule above, with `auto_buffer` on and off, and `desktop` on and off: manual Off then the next game arms; game exit with `desktop` on goes back to the desktop; manual On without a game, then a game, then its exit goes back to the desktop; `auto_buffer` off keeps today's behavior (the existing tests stay green).
2. A recorder test (synthetic source) of desktop -> game -> desktop: each switch within 1 s, F8 right after each switch saves a valid clip.
3. The 20-switch leak test.
4. `Status` reports `watching` correctly in each state (IPC test with `--synthetic`).
5. A config reload that changes `auto_buffer` or `desktop` applies at once (no restart of fn8).
6. Through `scripts/low.cmd`: `cargo fmt --all --check`; `cargo clippy -p fn8 -p fn8-input -p fn8-types -p fn8-ui --all-targets -- -D warnings`; `cargo test -p fn8 -p fn8-input -p fn8-types -p fn8-ui`; the `gpu_` tests of `fn8` with `--test-threads=1` when no game records; in `ui/`: `bun run check`, `bun test`.

## Rules

1. COMMON.md applies, in full (2.9 `scripts/low.cmd`, 2.10 no D3D11 GPU runs, 3.7 public repository).
2. No live screen capture unless `FN8_ALLOW_LIVE_CAPTURE=1` for that command (COMMON.md 2.3); use the synthetic source.
3. The owner uses fn8 while you work. Never start, stop or change the installed `fn8.exe` or `fn8-ui.exe`. Open no window. Run `gpu_` tests only when no game records (read the last lines of `%LOCALAPPDATA%\fn8\logs\fn8.log`).
4. Give counts in your report, not time estimates.

## Not in this package

The look of `Auto` and the Settings rows (WP-D12, then WP-U8). A release.

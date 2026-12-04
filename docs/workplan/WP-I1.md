# WP-I1: save hotkey and game detection

Lane: Gemini 4 Neon, thought level high (agy). Wave 1. Depends on: nothing.

## Goal

F8 saves a clip, and the game still receives F8. The buffer starts by itself when a game gets focus. The owner always presses F8 to clip, so this key must work in every game that it can work in.

## Your files

- `crates/fn8-input/**`

## Read first

1. `docs/PLAN.md` sections 3.2 and 5.10.
2. `docs/research/audio-mux-hotkey.md` question 6, and `docs/research/ui-ux.md` question 6.
3. The API in `crates/fn8-input/src/lib.rs` and `fn8_types::{events, config::GamesConfig}`.

## Deliver

The API in `crates/fn8-input/src/lib.rs`. Details:

1. Raw Input with `RIDEV_INPUTSINK` on a message-only window, on its own thread. Never `RegisterHotKey`, never `WH_KEYBOARD_LL`, never `RIDEV_NOLEGACY` or `RIDEV_NOHOTKEYS`.
2. The QPC time of the key event is the `time` of `SaveKey`. Ignore auto-repeat (key held down).
3. The built-in list of non-games (for example `explorer.exe`, browsers, video players, `fn8.exe`, `fn8-ui.exe`) is a constant that the tests cover.
4. Also deliver `is_elevated(pid) -> Option<bool>`. It returns `None` when Windows denies access. The recorder uses it to show "F8 may not work: run fn8 as administrator", because Raw Input gets no keys while an elevated game has focus.

Do not simulate key presses (`SendInput`) and do not change the focus. The owner tests F8 in a real game later.

## Acceptance (tests that fail when a limit is exceeded)

1. `is_fullscreen` tests: exact monitor size, borderless with a 1 px offset (not fullscreen), multi-monitor coordinates, a window larger than the monitor.
2. `should_arm` tests: the deny list wins over the allow list, case-insensitive names, a fullscreen browser does not arm, a fullscreen unknown exe arms, `auto_arm = false` arms nothing except the allow list.
3. `RAWKEYBOARD` parser tests: key-down, key-up, auto-repeat, the E0 and E1 prefix flags, a different key.
4. `live_hotkey_listener_starts`: start and stop within 1 s, no events without key presses.
5. `live_game_watcher_starts`: start and stop within 1 s.

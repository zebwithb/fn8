# WP-S1: tray, sounds, clipboard, autostart

Lane: Gemini 4 Neon, thought level high (agy). Wave 1. Depends on: nothing (the icon and sound files come from WP-D1 later; your API takes bytes).

## Goal

Give the recorder its only visible parts: a tray icon that always shows the buffer state, a save sound, the clipboard copy that lets the owner press Ctrl+V in Discord, and start with Windows.

## Your files

- `crates/fn8-shell/**`

## Read first

1. `docs/PLAN.md` sections 3.1, 3.5 and 5.10.
2. `docs/research/ui-ux.md` questions 2 and 4, and `docs/research/audio-mux-hotkey.md` question 7.
3. The API in `crates/fn8-shell/src/lib.rs`.

## Deliver

The API in `crates/fn8-shell/src/lib.rs`. Details:

1. Tray: `tray-icon` and `muda`. The menu has: a status line (disabled item), "Save clip (F8)", "Buffer on" (check item), "Open library", "Settings", "Quit". `flash()` shows the saving icon for about 1 s, then the previous state.
2. Sounds: play from memory with `PlaySoundW` and `SND_MEMORY | SND_ASYNC`. `PlaySoundW` has no volume control, so scale a copy of the samples. Keep the scaled copies alive while they play.
3. Clipboard: `CF_HDROP` with a `DROPFILES` header and wide paths, plus the `Preferred DropEffect` format set to copy.
4. Autostart: HKCU `Software\Microsoft\Windows\CurrentVersion\Run`, value `fn8`, data `"<exe path>"` with quotes.

**Desktop rules for this WP:** do not create a tray icon, play a sound, write the clipboard or write the `Run` key in any test or run. These calls are visible to the owner. Test them through pure functions. The registry code may run against `HKCU\Software\fn8-test` only, and the test deletes that key.

## Acceptance (tests that fail when a limit is exceeded)

1. `DROPFILES` builder: header size, `fWide`, offsets, the double NUL at the end, a path with spaces and non-ASCII characters.
2. `Run` value string: quotes, a path with spaces.
3. Volume scaling: 0 gives silence, 100 keeps the samples, 50 halves them, and the WAV header stays valid. A test fails on a header that is not PCM 16-bit.
4. Registry helper: write, read back and delete under `HKCU\Software\fn8-test`.
5. `cargo clippy -p fn8-shell --all-targets -- -D warnings` passes.

Owner test after integration: the tray, the sounds and Ctrl+V into Discord (`docs/owner-tests.md`).

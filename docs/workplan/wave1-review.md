# Wave 1 review notes

The integrator writes one entry for each merged work package. Wave 2 briefs use these notes.

## WP-S1: tray, sounds, clipboard, autostart

- Merged in `a80db4a`. Model reported: `gemini-4-neon-high`.
- Checks on `master`: clippy clean, 16 tests passed. The test key `HKCU\Software\fn8-test` is removed after the run.
- `Sounds` stops the current sound before it frees a scaled buffer (safe `SND_MEMORY | SND_ASYNC` use).
- The crate exports general HKCU helpers (`write_hkcu_string`, `delete_hkcu_key`). Wave 2 code uses only `set_start_with_windows`.

## WP-I1: save hotkey and game detection

- Merged in this commit's parent merge. Model reported: `gemini-4-neon-high`.
- Checks on `master`: clippy clean, 18 tests passed, 2 live tests passed (`live_game_watcher_starts` 1.3 ms, `live_hotkey_listener_starts` 110 ms with no spurious events).
- Raw Input uses `RIDEV_INPUTSINK` only, on a message-only window.
- For wave 2 (WP-REC): `GameWatcher` tracks every process that was in the foreground, not only games, and checks all of them every 250 ms (`PID_CHECK_INTERVAL`) until they exit. The cost is small, but the recorder wakes 4 times a second during play. WP-REC must use an unbounded channel or drain it, because the watcher drops events when a bounded channel is full (`try_send`). Wave 3 review: limit tracking to the processes that armed the buffer.

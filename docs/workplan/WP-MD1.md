# WP-MD1: save key with modifiers and mouse buttons, and a long clip key

Lane: Opus 5.5, thinking high (omp). Read `COMMON.md`, then `WP-MD.md`, then this file.

## Goal

Medal lets a player bind a clip to any key, a key combination or a mouse side button, and to bind several clip keys, each with its own length ("Clip the last 30 seconds", "Clip the last 2 minutes"). fn8 has one key (`hotkey.save_vk`, default F8), no modifiers and no mouse buttons. Gap ratings: both S+.

## Change

1. **Save key as a chord.** Add `hotkey.save_mods` (Ctrl, Alt, Shift, Win as a bit set, default 0 = none, so F8 alone works as before). The key can also be a mouse side button (`VK_XBUTTON1`, `VK_XBUTTON2`), read through Raw Input as the keyboard is today. The game still receives each key and each click: fn8 never swallows input. A chord triggers on the key down of the main key while exactly the chosen modifiers are down. Auto-repeat never triggers a second save.
2. **Long key.** Add `hotkey.long_vk` (default none = off), `hotkey.long_mods`, and `clip.long_seconds` (choices 60, 120, 180, 300; default 120). With a long key set, the rings keep `max(clip.seconds, clip.long_seconds)` plus the existing margin. A press saves the last `clip.long_seconds`. The long clip is a normal clip in the library (same folder, same index), saved with no re-encode, like a normal save. It can be over the size limit: then its card shows the size badge over the limit, and the user can use the existing `Fit` action. Do not add an automatic re-encode.
3. **Memory.** Measure the extra memory of the rings with `long_seconds = 120` and `300` at the default profile, with a test that fails above a limit you state (packet ring and track ring separately). If the track ring (separate sound tracks) would grow by more than 100 MB at 300 s, keep the track ring at its current length: then a long clip has the mixed sound only. Say which you built.
4. **Settings > Save (UI).** Row `Key`: `Change` records a chord or a mouse side button, and shows it as `Ctrl+F8` or `Mouse 4`. New rows `Long key` (`Change`, `Off`) and `Long length` (`1 min`, `2 min`, `3 min`, `5 min`; disabled while `Long key` is off). The clash check and the `Test` button of `Key` also work for `Long key`. Each row has a help glyph with 1 short sentence.
5. Log lines: one per press of each key, like the existing F8 line.

## Your files

- `crates/fn8-input/**`, `crates/fn8/**` (hotkey, press, settings, buffer and ring sizing only), `crates/fn8-ring/**` if the ring length needs it
- `crates/fn8-types/src/config.rs` (`HotkeyConfig` and the `long_seconds` field of the clip section only), the fixtures and the TypeScript contract (see `WP-MD.md` section 2)
- `crates/fn8-ui/**` for any command the rows need
- `ui/**` for the Settings > Save rows and the first-run key step if it shows the key

## Acceptance

- Tests: chord parsing and matching (modifiers down and up, wrong modifier, auto-repeat), mouse button mapping, an old config with only `save_vk` loads and behaves as before, the ring length follows the long key, the memory limit test.
- `cargo fmt --all --check`, clippy with `-D warnings` and `cargo test` for each crate you changed, the UI checks, and the screenshots of Settings > Save.

## Note

Later packages (push-to-talk, bookmark key) reuse your chord type and your key recorder in the UI. Make both reusable: one chord type in `fn8-types`, one matcher in `fn8-input`, one key-recorder component in `ui/`.

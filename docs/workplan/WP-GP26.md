# WP-GP26: the key recorder stores the key that is down

Lane: Opus 5.5, thinking medium (omp). Depends on: master with the 10 screen packages and the kit round merged.

## Goal

The key recorder of the kit (`kit/key_recorder.rs`) takes the next key press and stores it as a Windows virtual key with its modifiers: the save key, the long key, the mark key and the push-to-talk key of fn8. The recorder (the program `fn8.exe`) then listens for that virtual key. Today the kit builds the virtual key from the NAME of the key that GPUI gives, with a map of the US layout. So it stores a wrong key in these cases, which both first reviews of WP-GP9 found:

1. Numpad: GPUI names Numpad 5 as `5` and Numpad `*` as `*`. The kit stores the digit row `5`, and `Shift+8` for `*`. The old window (Svelte) ignores the numpad keys (`codeToVk` takes only `Digit0` to `Digit9`).
2. A German layout: Shift+6 gives `&`, and the US map stores Shift+7. Shift+8 stores Shift+9. Shift+9 stores Shift+0.
3. A French layout: the plain key `&` (the place of the digit 1) stores Shift+7.
4. A layout with no Latin letters: the 26 letter keys are refused (inferred).
5. PrintScreen, Scroll Lock and Pause: the old window accepts them as a key of fn8, the new window refuses them, because GPUI 0.3.0 gives no key event for them.

A wrong stored key means: the user presses the key that the screen shows, and fn8 saves no clip. The new window replaces the old one in the next public release, so this must be right before it.

## Your files

`crates/fn8-app/src/kit/key_recorder.rs`, `crates/fn8-app/Cargo.toml` (only a feature of the `windows` crate that you need, for example `Win32_UI_Input_KeyboardAndMouse`: no new dependency), the kit tests of the recorder in `crates/fn8-app/tests/kit.rs`, and its row in `docs/workplan/GPUI-KIT.md`. No other file.

## What to build

1. Read first: `kit/key_recorder.rs` whole; the Svelte recorder (`ui/src/lib/components/KeyRecorder.svelte` and `codeToVk` in `ui/src/lib/format.ts`): which keys it accepts, refuses with a text, and ignores; finding 6 of `WP-GP9-fable.md` and finding 8 of `WP-GP9-neon.md` (the folder that your task names); and how GPUI 0.3.0 on Windows builds a keystroke (`gpui_platform_windows` `keyboard.rs` and `events.rs` in the Cargo registry).
2. The stored key is the virtual key that is physically down at the key event, read from Windows (for example `GetKeyState` over the keys that the recorder accepts, or the virtual key of the message if GPUI gives it), not a map from the name. The result must be the key that the Svelte recorder stores for the same physical key, on each layout. The numpad keys are ignored, as in Svelte. The name map stays only for the test platform, which has no Windows keyboard.
3. The name on the keycap is the name that the Svelte app shows for that virtual key (`chordLabel`), so the screen shows the key that fn8 listens for.
4. PrintScreen, Scroll Lock and Pause: say in your report if the recorder can take them while it listens (for example a short poll of the key state only while it listens, with no cost while it does not), and build it if it is small and has no frame with no input after the recorder ends. If not, leave them refused and say why.
5. A seam for the tests: the read of the key state goes through 1 function that a test replaces, so that a kit test can say "the physical key VK_NUMPAD5 is down and GPUI names it `5`" and "the key at the place of digit 6 with Shift is down and GPUI names it `&`". Test each case of the goal: the 2 numpad cases, the 3 German cases, the French case, a letter on a layout with no Latin letters, and that each key that worked before on a US layout still gives the same stored key (F1 to F24, A to Z, 0 to 9, Insert, Delete, the modifiers, the mouse side buttons).
6. The recorder still listens only while its row has asked for it, ends when its focus or its section leaves, and reads no key state while it does not listen.

## Not in this round

The screens that use the recorder (Settings > Save, Settings > Audio, the first run): they keep their calls. The key bindings of the editor on other layouts: another package.

## Acceptance

1. Each case of the goal stores the key that the Svelte recorder stores, proven by a test that fails without the change.
2. No screen file changed, and each screen test passes unchanged.
3. `cargo fmt`, `cargo clippy -p fn8-app --all-targets -- -D warnings` and `cargo test -p fn8-app` pass.
4. An idle window with a recorder that does not listen draws 0 frames in 10 s and reads no key state.
5. Only the owner can check a real keyboard: list in your report the 5 key presses that prove the change on a real PC.

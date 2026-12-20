# WP-GP15: the editor in GPUI: the fullscreen player and the wide player

Lane: Opus 5.5, thinking high (omp). Depends on: WP-GP6 merged (the editor layout and the player), and the 3 changes of the integrator in "Before the launch". Not launched before both.

This package is the first one of the move that adds a feature. The Svelte app has neither. So there is no old screen to compare with: the rules below are the whole design.

## The owner's words (2026-12-20)

Question: "do we also have exclusive fullscreen or larger player resize (both are good) as features/buttons planned?" The answer was no. The owner then chose, in a form:

1. Fullscreen player: "Yes, borderless (my advice). 1 button on the player and the key F. Esc leaves. The video and its bar fill the monitor." The key `F` is `Favorite` in the editor, so the owner chose a second time: the key is `F11`, and `F` stays `Favorite`.
2. Larger player: "1 button Wide (my advice). It hides the panel, and the player takes the full width. The timeline stays. The app keeps the choice."
3. When: "After WP-GP6 is merged, as its own package WP-GP15 (my advice)."

The look of fn8 stays: gray only, radius 0, monospace, labels of 1 to 3 words, no sentence on the screen.

## Before the launch (the integrator, in the base)

1. The shell owns the fullscreen of the window. A screen can not call `toggle_fullscreen` (the gate of `model/real.rs` blocks it). The shell gets an order "player fullscreen on / off" and a value that the editor reads. While it is on, the shell draws no tab bar and no status bar. With the quiet model the shell records the order and changes no window.
2. `fn8_types::config::UiConfig` gets `editor_wide: bool` (default `false`; a stored config without the field loads). The Svelte page ignores it.
3. `fn8_view::editor_keys` gets the rows `("F11", "Fullscreen")` and `("W", "Wide")`.

## What to build

1. The button `Fullscreen` in the transport, at its right end, and the key `F11`. Both turn the fullscreen on and off. `Esc` turns it off, and only a second `Esc` leaves the editor.
2. In fullscreen, the window covers the monitor that it is on (borderless: GPUI changes the window style and the bounds; there is no change of the display mode). The editor draws the picture box and the transport, and nothing else: no header, no tools row, no timeline, no panel. The picture fits the box with its aspect, as in the window. The decode size stays at most the size of the clip.
3. The transport stays visible in fullscreen. No part hides on a timer: a paused clip with no input still draws 0 frames.
4. Each key of the editor that acts on the player or on the playhead acts in fullscreen as in the window (Space, Left/Right, `,` and `.`, `M`, `N`, `Shift+N`, PageUp/PageDown). A key whose result shows only in a hidden part (a tool, the panel) does nothing in fullscreen.
5. The fullscreen is not stored. A leave of the editor, a close of the window and the next start are windowed. After the fullscreen, the window has the size, the place and the maximized state of before.
6. The button `Wide` in the transport, beside `Fullscreen`, and the key `W`. `Wide` hides the right panel, and the picture box takes its width. The header, the tools rows and the timeline stay. The button shows its on state as a pressed button of the kit.
7. `Wide` is stored in `UiConfig.editor_wide`: the next clip and the next start open the editor with it. The write goes through the settings path of the model, and it changes no other value of the config.
8. With `Wide` on, an order that selects a tab of the panel (the key `U`, a click that opens `Export` or `Subtitles`) turns `Wide` off and shows the panel. The slot `save` of the header works with the panel hidden.
9. The panel hides and shows with the motion of the kit (`kit::motion_on`, the helpers of `GPUI-KIT.md` section 4). No new curve, and no motion with `Motion` off.

## Acceptance (beside `GPUI-SCREENS.md` section 5)

1. A test for each: the button and `F11` turn the fullscreen order on and off; `Esc` in fullscreen turns it off and the editor stays open; a leave of the editor turns it off.
2. In fullscreen (quiet model, a window of 2560 x 1440), the picture box and the transport are the only parts of the editor that have bounds, and the picture has the aspect of the clip.
3. `Wide` on: the panel has no bounds, the picture box is wider by the width of the panel and its gap, and the timeline has the bounds of before.
4. First write: load a config with values that are not the defaults and without `editor_wide`, turn `Wide` on, load the config again, and compare each other value (the rule of the owner for a feature that starts to write stored data).
5. A paused clip with no input draws 0 frames in fullscreen and with `Wide` on.
6. Pictures, hidden GPU runs: the editor with `Wide` on at 1280 x 800 and at 2560 x 1440, and the fullscreen layout at 2560 x 1440 (a hidden window of that size; the real fullscreen of a visible window is the owner's check).
7. Measure and report, hidden GPU run, a test clip of 1600 x 900 at 60 fps from the FFmpeg of `.dev`: the frames shown and dropped and the CPU time for each second in the fullscreen layout at 2560 x 1440, beside the numbers of WP-GP6 for the window layout.

## Not your work

The player crate (a need there is a contract change request). Exclusive fullscreen with a change of the display mode: GPUI does not have it. A drag handle for the panel width: the owner chose the button. No Direct3D video code.

## Not proven by this package

No agent shows a window. So the real fullscreen (the window covers the monitor, the taskbar is hidden, the window comes back as before) is checked by the owner in the test build, and the report says so.

# WP-GP17: the kit round after the screens

Lane: Opus 5.5, thinking high (omp). Depends on: master with all 10 screen packages merged.

## Goal

The 10 screen packages are on master. Each one found a control or an option that the kit did not have. A package may not change the kit, so each built a local solution in its own file and marked the place `// CCR <n>:`. This round puts those controls and options into the kit, once, so that the 3 rounds after it can replace each local solution by a kit call. You build the kit side only. You change no screen.

The rule of the move holds: port, do not design again. Each control below exists as a local solution that 2 reviewers read and that has pictures. The kit version has the same look and the same behavior as its local solution: a screen that switches to it must show no difference. Where the local solution has a fault that this brief names, the kit version has the fix.

## Your files

`crates/fn8-app/src/kit/` (each file but `card.rs`, which the Library round owns), `crates/fn8-app/src/gallery.rs`, `crates/fn8-app/tests/kit.rs`, `crates/fn8-app/tests/kit_shared.rs`, and `docs/workplan/GPUI-KIT.md`. No other file. A new control gets a new file in `kit/`.

Each change is an addition: each screen on master compiles and behaves as before, with no edit of a screen. `cargo test -p fn8-app` runs all screen tests: they must pass unchanged. One exception is named in item 3 (`OpenMenu`).

## The items

Each item names the place of its local solution on master (file and the line of the `// CCR` mark). Read that code and its screen test first: it is the spec of the look and of each key.

1. `Button` and `IconButton` (`kit/button.rs`).
   1. `Button::busy(bool)`: the button of a job that runs (`aria-busy`, the look of a selected item, it takes no click and keeps its focus), and `Button::min_width(Pixels)`, so that a label change (`Check` to `Checking`) does not move the row. Local: `screens/settings/app.rs:294`, `screens/settings/pc_check.rs:231`.
   2. `Button::state()`: the look of `.btn-state` of the design: a block button with the symbol next to the word at the left, no hover look, the default cursor, a 12 px symbol. Local: `screens/editor/panel.rs:1934` (a spacer in `extra`).
   3. `Button::compact()` and `IconButton::compact()`: 24 px high in place of 28 px, the same type, the key hint stays. Used by the row buttons of the queue (`shell/queue.rs:630`, `:720`), the foot buttons of a Library card and the icon buttons of the timeline rows.
   4. A heading button: text with the subtitle type, an underline on hover and on focus, no frame (`.editor-title-btn`). Local: `screens/editor/mod.rs:1651`.
2. `Mark` and the findings (`kit/info.rs`, `kit/findings.rs`).
   1. The look of a level with no finding (count 0), and a decorative mark (no role, no name). Local: `screens/settings/pc_check.rs:144`.
   2. The dim mark of a cancelled job. Local: the queue row in `shell/queue.rs` (search `Cancelled`).
   3. A 28 px mark for the figure line of the export panel (`screens/editor/panel.rs`, the check beside `PREDICTED`).
   4. `findings::mark_kind` is public. Local copy: `screens/settings/pc_check.rs:56`.
3. `MenuButton` (`kit/menu.rs`). Today a kit menu opens only from its own `...` button or from a select.
   1. `MenuHandle`: a screen keeps it and calls `open(window, cx)` (Shift+F10, the ContextMenu key, a right click on a row) and `is_open()`. `MenuButton::track(&MenuHandle)`.
   2. `MenuButton::on_close(impl Fn(bool, &mut Window, &mut App))`: `true` after an item ran, `false` after Esc, Tab or a press outside. Local: `kit/card.rs:607` reads Esc itself.
   3. `MenuButton::tab_stop(bool)`.
   4. A menu that a word button opens (`Add game` of Settings > Games: `screens/settings/games.rs:256`), and a cell look for the `...` button: 22 px, the scrim fill, no frame (the card of the Library).
   5. Items that change while the menu is open (`Merge into` of the speaker menu replaces the items in place). Today this is `OpenMenu` in `kit/wheel.rs`, a second menu that the screen opens itself. Compare `OpenMenu` with `kit/menu.rs` line by line, make `kit/menu.rs` able to do what `OpenMenu` does, and keep `OpenMenu` as a thin wrapper over it, so that `screens/editor/subtitles.rs` compiles with no edit. Say in your report which call replaces it.
   6. Known trap, no change wanted: the menu opens with a shutter motion (80 to 180 ms). A test must advance the clock before it clicks an item. Write this into `GPUI-KIT.md`.
4. `Segmented::block()` (`kit/switch.rs`): the group fills its row and each cell has the same width, the text in the center. Local: `screens/editor/panel.rs:2252`.
5. The text input (`kit/input.rs`, `kit/mod.rs`).
   1. `InputLook::Heading`: 28 px high, the subtitle type, at most 60 % of its row. Local: `screens/editor/mod.rs:1506`.
   2. `InputLook::Caption`: the caption type, for a 64 px hex field that shows `#RRGGBB` whole. Local: `kit/wheel.rs:61` (the field is 80 px wide today).
   3. `pub use input::{Backspace, Delete}` in `kit/mod.rs`. Local: a re-export in `kit/wheel.rs:44`; keep that one until the editor round removes its use.
6. Focus handles from outside: `Select::with_focus(FocusHandle)` (local: `screens/settings/games.rs:1342`), `Help::with_focus(FocusHandle)` (local: `screens/settings/highlights.rs:364`), and `Help::inert(bool)`: the glyph with no Tab stop and no tip, for a popup that closes (local: `shell/queue.rs:1485`, `:1598`).
7. Panel tabs: a new control, 28 px high, no count, a group name that the screen gives, a tip and a Tab stop for each tab, Enter and Space choose, Left and Right are not taken (they stay keys of the screen). Local: `TabsView` in `screens/editor/mod.rs:1833`. `ListTabs` of `kit/select.rs` stays as it is (44 px, with counts).
8. A gain slider: -24 to +12 dB, a mark at 0, a double click sets 0, the Page keys step 6, the arrow keys step 1. Local: `GainSlider` in `screens/editor/timeline.rs:4487`. If `kit/slider.rs` can take this as options, do that; no second slider with copied drag code.
9. `ScrollArea` (`kit/scroll.rs`): an option with which the bar shows, and the area is a Tab stop, only while its content is higher than its box. The content keeps 1 element path in both cases (a move to another parent resets the state of each control inside). `render` can read the largest offset of the last layout from the scroll handle; a change of it draws the view again, once. Local: `screens/editor/panel.rs:1879` measures with 2 canvases and switches the parent; the list of the queue in `shell/queue.rs` moves into the scroll area only when it overflows. No frame with no input: an idle window draws 0 frames in 10 s with this option on.
10. `GridHandle::scroll_page(down: bool) -> bool` (`kit/grid.rs`): a scroll by the height of the grid, by the same step rule as `ScrollArea` (`scroll::key_scroll`); `true` when the grid moved. Local: `screens/library/mod.rs:1488`.
11. A small meter, 56 x 8 px: 3 places draw it by hand (`screens/editor/panel.rs:1962`, `shell/status_bar.rs:297`, `shell/top_bar.rs:218`). 1 kit control with the role of a progress bar, a name and a value.

## For each item

1. A sample in the gallery (`gallery.rs`), in each state that the local solution shows, so that the pictures of the kit show it in both themes.
2. A test in `tests/kit.rs` or `tests/kit_shared.rs` for each key, each click path and the focus after it. A test window sends no focus events until the test calls `window.activate_window()`: a test of a blur needs that call.
3. The role, the name and the value for the accessibility tree; a focus ring; a Tab stop where the local solution has one.
4. A row in `docs/workplan/GPUI-KIT.md` section 2, in the form of the rows there: the need at the left, the exact call at the right.
5. The look gate of the kit passes: gray only, radius 0, the type of the theme.

## Not in this round

Each screen file, `kit/card.rs`, the model, the shell, `fn8-player`, `fn8-view`. A need there goes into your report as a contract change request. The switch of each `// CCR` place to the kit is the work of the 3 rounds after you: for each item, give in your report the exact call that replaces the local solution, and each difference that the screen author must know.

## Acceptance

1. Each item is done, or your report says with the line why it cannot be done as written, and what you built instead.
2. No screen file changed, and each screen test passes unchanged.
3. Each new option has a gallery sample, a test and a `GPUI-KIT.md` row.
4. `cargo fmt`, `cargo clippy -p fn8-app --all-targets -- -D warnings` and `cargo test -p fn8-app` pass. The hidden GPU pictures of the kit pass with 0 driver events, and your report shows the pictures of the new samples at 1280 x 800, dark and light.
5. An idle gallery draws 0 frames in 10 s.

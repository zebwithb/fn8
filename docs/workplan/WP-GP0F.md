# WP-GP0F: the review fixes of the GPUI base, before the screens start

Lane: Opus 5.5, thinking high (omp). Depends on: WP-GP0 (branch `t3/gpui-app-base`, not merged) and WP-GP2 (branch `t3/gpui-backend-no-webview`, not merged). The 10 screen packages of phase 1 depend on you.

## Goal

`docs/workplan/GPUI.md` has the owner's direction and the rules. WP-GP0 built the base of `crates/fn8-app`. Two reviewers (Claude Fable 5.2 and Gemini 4 Neon) read it. Their ratings are medium and high risk, with 15 findings each. Most findings are in the shared API that 10 screen packages will copy. You fix them in 1 round, and you move the app onto the API with no Tauri of WP-GP2.

The owner opens this window for the first time after your work. The owner's words about the last native test are the bar: "i couldn't click the settings button, and i dont seem to experience the same speed". A control that does not react, a menu that stays open, or a value that jumps back fails that test.

The 2 review texts are not in the repository. Your task text names their files. Read both in full: each finding has the file, the line, a sequence that shows the fault, and a fix. Below, `F3` is finding 3 of the Fable review and `N4` is finding 4 of the Neon review. Where this brief and a review differ, this brief wins. Where a review is wrong (check each claim against the GPUI 0.3.0 source), say so in your report and do not "fix" it.

## Decisions of the integrator

1. **The app uses `fn8_ui::AppState`** (WP-GP2: `crates/fn8-ui/src/app.rs`, `launch.rs`, the `lib.rs` section "API with no Tauri"), not `Backend` alone. The start: `Flags::parse`, `claim_instance`, `open_backend`, `AppState::new`, `AppState::start` with an `AppSink`. The sink gets its events on any thread and must not block: hand each event to the thread of the window. `AppEvent::ShowWindow` and `HideWindow` use `fn8_ui::window::show` and `hide` (GPUI 0.3.0 cannot hide a window on Windows). A close of the window asks `AppState::close_requested`; each exit calls `AppState::shutdown`. The window title is `fn8` (a second start finds the window by it). Tests and pictures build the `AppState` on a `MockBackend`.
2. **One way to the backend.** `AppModel::call` (or its successor) runs a closure with the `AppState` on the background executor. No public way gives a screen the backend on the thread of the window (N9c). The calls that the API marks for the thread of the window are the exception.
3. **Motion is in scope.** The owner approved the motion of the window (`design/v2/spec.md` section 23), and the rule of the move is parity. The times, the curves and the rules are in `fn8_view::motion` (on `master`). The kit gets it now, because it changes each control: the slide of the pill of the switch and of the segments, the shutter of the menu, the snackbar. It follows `ui.motion` and the reduced-motion setting of Windows. A motion that ended draws no frame.
4. **`unicode-segmentation` and `image`** are in the root `[workspace.dependencies]` now. The text input moves by what the user sees as 1 character.
5. **A demo mode for the owner's first look:** `fn8-app.exe --demo` uses a `MockBackend` (sample clips, no file of the user, no recorder start, no single-instance claim) and adds the gallery as a screen with the tab `Kit`. So the owner can click each control and no real setting changes. Without `--demo`, the program has no gallery.
6. **Numbers of a real window:** `fn8-app.exe --stats` writes 1 log line each second with the frames drawn and the CPU time of the process in that second. The owner's run then gives the idle cost of a visible window, which no agent can measure (rule 7 of `GPUI.md` section 4).

## Change

### A. The model and the shell

1. Config writes (F1, N2): the local config is the truth. 1 write in flight; the newest config replaces the one that waits; a reply changes the model only when no newer local change exists. A drag of a slider gives few writes, and the thumb never jumps back.
2. No notify without a change (F10, N13b). A screen can observe 1 part of the state (status, config, jobs, snackbar), so that 1 percent step of an export does not draw the whole window again.
3. Order of replies (F10, N13c): a stale status reply never replaces a newer one; `Off` then `On` then `Off` ends in `Off`. The 3 s status poll runs only while the recorder is absent (N7).
4. Events (N13a): the sink holds no strong reference that outlives the model.
5. The shell keeps 1 view for each screen (F10): Library to Editor and back keeps the scroll position, the selection, the search and the picture cache. A typed route replaces `(&str, Option<SharedString>)` (N9d).
6. The shell draws the status bar, the Keys list and the queue popup, not each screen (F10, N: "API changes").
7. The top bar (N11): the `Start` button when the recorder is absent, the mode for First run (`fn8` and `Setup` only), the right icon color of a failed queue. The source text of the buffer comes from `fn8_view::buffer` (the report of WP-GP0 names this gap).
8. `Snack` gets `tag` and `badge` (F10, N12).
9. `main.rs`: the window shows before the backend opens (F15); the font list is not read on the thread of the window (F15).

### B. Keys and focus

1. One rule for a control that takes keys (a menu, a select list, a text input, the key recorder of a later package): a key context that the shell bindings exclude, so `q`, `?`, Esc and Tab reach the control first (F2, N1). Tab and a press outside close a menu; the focus goes back to its opener; a preview ends (N10a).
2. Tab scrolls the focus into view in a scroll area; the scroll area has Page Up, Page Down, Home and End (F12).
3. The segmented control (N14): no panic with 0 options; the focus follows the checked cell.

### C. The controls

1. Slider (F5, N6): a drag state with pointer capture. It follows the pointer outside its box, and a drag that started on another element never changes it. A press gives it the focus.
2. Text input (F11, F13, N3): the line scrolls with the caret; the focus ring shows; IME text stays readable; caret by grapheme; Ctrl+Left, Ctrl+Right, Ctrl+Backspace, double-click on a word, Ctrl+Z; a drag selection goes on outside the box; a disabled input does nothing.
3. Menu and select (N10): the list height of the design (264 px) with the square scroll bar, the active item in view, no panic with 0 enabled items, the active item for a screen reader, a disabled menu button.
4. Snackbar (F14, N12): keyboard focus pauses it, as hover does.
5. Help (F14, N15): the `up` and `center` places; the tooltip never covers its glyph.
6. Scroll bar (N15): no hover through a popup.
7. State keys (F6): a control in a list item never shares its state with the other items. The grid gives each cell a key. Correct the sentence in the kit document.
8. Screen reader (F14): what GPUI 0.3.0 can say (the active item of a menu). List what it cannot say (a disabled state) in your report.

### D. The grid and the picture cache (the Library has 500 or more cards)

1. Sections (F3): groups with a header row (the day headers of the Library), `columns()` and `scroll_to(index)` for the arrow keys.
2. The row height (N4): right with a `Thumb` in the card, also in the first frame. No frame with 1 large card (F15).
3. The cache (F4, N5): never evict a picture that the current frame shows; the capacity follows the visible cards (at least 2 times); a failed load is not kept, and `ThumbReady` makes the picture load again; the key is the resource, not only its hash. A test with more visible cards than the old capacity of 96 proves that the grid stops drawing.

### E. Parallel packages (F9, N9)

1. A Settings section is a view with its own state (inputs, async lists, subscriptions), built once and kept, not a function that returns rows.
2. A screen package edits no line that another screen package edits. Put each slot of a list on its own line and each screen, section, popup and editor part in its own file, made by you with its doc comment and its slot (a slot with nothing built shows as today: the title only). The look tests iterate the lists; each screen has its own test file `tests/<screen>.rs`.
3. Proof: make 2 scratch branches from your head, each adds 1 dummy section to 2 different slots (and 2 screens the same way), and `git merge-tree` reports no conflict. Delete the scratch branches. Put the commands and the result in your report.
4. Rewrite `docs/workplan/GPUI-KIT.md` for the new API: how a package fills its slot, the state rules, the key rule of B.1, the state-key rule of C.7, the motion rule, the test file, and the table of the phase 1 packages with the files of each (no file in 2 rows).

### F. The checks (F7, F8, N7, N8)

1. Look checks that can fail for each case that the reviews name: a string child with more than 6 words, a clickable element with no role and no name, a fill, a text or an icon with a hue, a rounded image, a border with a hue, an empty picture. Each has a self-test with 1 bad input. They pass in a release build too.
2. `gpu_shot` waits until the view has its data and draws until the layout is stable, then checks the picture and the tree.
3. `gpu_idle` fails on limits: 0 frames in 10 s, and the limits that you can defend for memory and CPU time; say how you chose them.
4. `docs/research/gpui-base.md`: the idle cost of a visible window is "not measured" (GPUI wakes the window thread on each vertical blank of a visible window). Name the `--stats` switch as the way to measure it.

## Acceptance (each is a test that fails when the limit is exceeded)

1. Config: the sequence A, B, wait for A, C stores A, B and C (a backend with a slow write in the test). 40 changes in 1 drag give at most 3 writes, and the shown value never goes back.
2. Keys: Tab closes an open menu and the focus is on the opener; `q` in a list menu goes to the item and does not open the queue; Esc closes the menu while the Keys list is open.
3. Slider: a drag that leaves the box by 50 px still follows; a drag that started outside changes nothing.
4. Text input: 40 characters in a 240 px input keep the caret in the box; Backspace after a flag emoji removes all of it.
5. Grid: sections with headers; a control in card 3 does not open in card 4; 140 visible cards with a cache of 96 reach 0 frames while idle.
6. Model: an export percent step notifies only the observers of the jobs.
7. Parallel: the `git merge-tree` proof of E.3.
8. Look (hidden GPU runs): the new checks pass on each view, dark and light, at 1280 x 800 and 2560 x 1440, and each self-test fails on its bad input.
9. `fn8-app.exe --demo`: a test builds the demo app on the test platform and finds the tab `Kit`; the program without `--demo` has no such tab.

## Your files

- `crates/fn8-app/**`
- `docs/workplan/GPUI-KIT.md`, `docs/research/gpui-base.md`

Read-only: everything else, also `crates/fn8-ui` (a need there is a contract change request with the exact change), `crates/fn8-view`, `crates/fn8-player` and the root `Cargo.toml`.

## Not your work

The Library, the Editor, the other Settings sections, First run, the queue popup content, the player. Do not start a screen "to test the API": the dummy sections of E.3 are the test.

## Checks

Through `scripts/low.cmd`: `cargo fmt -p fn8-app --check`, `cargo clippy -p fn8-app --all-targets -- -D warnings`, `cargo test -p fn8-app`, the hidden GPU tests (`gpu_shot`, `gpu_idle`), and `cargo build --release -p fn8-app`. After each GPU run, read the driver log before the next one.

## Final message

The format of `COMMON.md` section 5, and: a table with each finding of the 2 reviews (F1 to F15, N1 to N15) and its state (fixed with the test that proves it, not a fault with the reason, or not fixed with the reason); the pictures (gallery and Settings, dark and light) as Markdown images with absolute paths; what GPUI 0.3.0 cannot do; what the owner must test by hand, as numbered steps for `fn8-app.exe --demo`.

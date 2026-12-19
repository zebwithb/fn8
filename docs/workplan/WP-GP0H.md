# WP-GP0H: the third fix round of the GPUI base (the shared API, before the screens start)

Lane: Opus 5.5, thinking high (omp). Depends on: WP-GP0G (branch `t3/gpui-base-second-fix-round`, not merged). The 10 screen packages of phase 1 depend on you. WP-GP0K (the shared kit controls) runs beside you in its own files.

## Goal

`docs/workplan/GPUI.md` has the owner's direction and the rules. `docs/workplan/WP-GP0F.md` and `docs/workplan/WP-GP0G.md` have the 2 fix rounds before you and the decisions of the integrator: they stay valid. Two reviewers (Claude Fable 5.2 and Gemini 4 Neon) checked the result of round 2 again, with 2 ratings each. For the owner's demo the code holds: the integrator fixed the 3 small findings, and the owner looks at that build now. For the base of the 10 screen packages both rate medium risk. You close that part.

Each finding below is in a file that no screen package may edit, and each one hits 1 to 3 of the 10 packages. This round changes the shared API for the last time. After it, 10 agents that never talk to each other build the screens on it. So judge each change by one question: can an agent that starts blank, with `docs/workplan/GPUI-KIT.md` and its own files only, build its part right?

Your task text names the files with the 2 review texts. Below, `N3` is finding 3 of the Neon text and `F3` finding 3 of the Fable text (the lists under "(3)"), and `claim 6` is a point of their lists "(4) Claims of the report that are not true". Check each claim against the code and the GPUI 0.3.0 source. Where a claim is wrong, say so in your report and change nothing for it.

## Change

### A. Faults

1. **The config (N1, F10).** No call on the thread of the window waits for a write of the config: the lock of the write queue is never held across the write. After a failed write, the config that the window took back is also what a close writes (never the failed change). The test of a close uses a backend with a slow write (WP-GP0G brief B.9 asked for that) and a failed write.
2. **The config after a backend call that writes it (F5).** One call of the model reads the config again, in order behind a write in flight. The Svelte app does this after `Remove` of a model, after the first run and in Settings > App (`loadConfig()` in `Editor.svelte`, `FirstRun.svelte`, `Settings.svelte`). A test: the backend changes a value by itself, the model reads again, and the next `update_config` does not write the old value back.
3. **The snackbar of a job that ended (F5):** its home is the model (`handle_event`), with the set of claimed jobs of `ui/src/lib/app.svelte.ts` (lines 240 to 276), so it shows also when the queue popup never opened. The texts come from `fn8-view`.
4. **The drag-out (F3).** The Windows drag loop pumps messages, so it must not run inside an update of the app or of an entity. Read the window handle in a short update, run the drag in the body of the task on the thread of the window, report the result in a second update. Never start a real drag: test the order of the steps through the seam, and write "not run" for the real call.
5. **The editor state (N2, N5, F6, F7, F8).**
   1. A load that arrives for a clip that is no longer open changes nothing (`set_loaded` checks the path). A test with 2 clips and the slow read first.
   2. The stored edits: one public call stores now and gives a task that ends when the edits are on the disk. Save, Save as new, Copy, Keep, Start subtitles and Split voices wait for it (`flushEdits()` of `Editor.svelte`). The state stores when the user leaves the editor and when the app ends (as the config does). A hold of the store while a subtitles job writes its lines (`Editor.svelte`, the store hold). `hold_clip` and `release_clip` of the backend when a clip opens and when the user leaves.
   3. The playhead does not notify the whole state on each frame of the player. A part that draws the playhead observes it alone; a part that does not draw it draws no frame while a clip plays. A test counts the notifies of a part that does not observe the playhead.
   4. Each value that 2 or more of the 3 editor packages share has its home in the state, with its getter, its change and its event. Go through `ui/src/lib/screens/Editor.svelte` line by line for this; the reviews name: the library card of the clip (with `edited` and `last_target`), the export target, the shown Quick cut, the previewed font, the transcript, the chosen speaker and the line filter, the edit mode of the selected item, and the size of the picture. Write the list of the shared values, with the package that writes and the packages that read each one, into `GPUI-KIT.md`.
   5. What is drawn over the video (the subtitles of `VideoSubs.svelte`, the text boxes and their tools) has an owner and a file. Decide it, make the slot, and name it in the package table.
6. **The keys of a screen (F4).** A plain key of a screen (Space, Enter, the arrows, Home, End, a letter) never takes that key from a focused control. The kit controls that take keys set one key context (the constant `kit::CONTROL`, the string `Control`; WP-GP0K uses the same string in its files), and the helper for the keys of a screen excludes it for the keys that a control takes. The rule of the Svelte editor is at `Editor.svelte:1329`. Tests: with Space bound by a screen, Space on a focused button clicks the button, and Space with the focus on the screen runs the key of the screen; the same for Left on a slider.
7. **The gate of real calls (N3, F9).** No way past it in a screen file:
   1. A status event with a new game starts no PC check in a quiet app (`AppState::on_event` in `fn8-ui` starts it). If this needs a change in `crates/fn8-ui`, write the exact change as a contract change request, and block it in `fn8-app` as far as you can.
   2. The source check also fails on: a real call with no `RealCall` in the same statement, a free function of `fn8_ui` that reaches the PC (`fn8_ui::drag::drag_files`, `fn8_ui::open_backend`), and the GPUI calls that reach the PC (`open_url`, `prompt_for_paths`, `write_to_clipboard`, `read_from_clipboard`, and the others that you find in GPUI 0.3.0), in `screens/`, `shell/queue.rs` and `kit/` (the text input is the 1 allowed place for the clipboard).
   3. The demo and the clipboard: a text input in the demo uses the real clipboard for Ctrl+C, Ctrl+X and Ctrl+V. This is the action of the user, so it stays. Say it in `GPUI-KIT.md`.
8. **The update (N4, F12c).** The automatic check waits until the time that the checker gives (`fn8_view::update_check`), so an early wake of the timer skips no hour, and a manual check moves the next automatic one as the Svelte app does. `install`: the download state exists at once, a cancel is a cancel (no `Failed` snackbar), and a found update stays while a download runs (`app.svelte.ts`, lines 393 to 442).
9. **The picture cache (N6):** `forget` notifies only when it removed an entry.
10. **A menu follows its opener (F11):** when the opener moves while the menu is open (the page scrolls), the menu moves in the same frame or closes. Take what `Menu.svelte` does.
11. **The stats line (F12d):** it has the scale factor of the window, and its doc comment says what `frames` counts.

### B. Tests that cannot fail (N8, N9, claims 6 and 7)

1. The wheel test of an inner area fails when the inner area never hands the wheel to the outer one.
2. The source check for a clickable element with no role also finds a `div()` chain that holds a `::new(` of a kit control.
3. The walk of the gallery (`each_live_control_of_the_kit_reacts`) runs with motion on, and it presses a letter in the list select with motion on.
4. A test fails when `main` ignores the log plan of the demo (move the choice into a function that `main` calls and the test calls).
5. `docs/research/gpui-base.md`: the size of the release exe of this round.

### C. The contract

`docs/workplan/GPUI-KIT.md`: each change of this round, the table of the shared editor values (A.5.4), the key rule (A.6), and the gate (A.7). Then read the document once as an agent that starts blank and builds 1 package of the table, and repair each place where that agent must guess.

## Acceptance (each is a test that fails when the limit is exceeded)

1. Each item of A has the test that its text names, or a test of your choice that fails when the fault comes back. For 4 of them, of your choice, remove the fix once and see the test fail; say which 4.
2. The parallel proof again, for the editor: 3 scratch branches fill the timeline, the panel and the subtitles part, each uses 2 shared values of the state (one that it writes, one that it reads), and `git merge-tree` reports no conflict between any 2 of them; the merged result compiles. Delete the scratch branches.
3. Look (hidden GPU runs): the pictures and their checks pass on each view, dark and light, at 1280 x 800 and 2560 x 1440. `gpu_idle` passes its limits.

## Your files

- `crates/fn8-app/**`, except the 8 kit files of WP-GP0K (`kit/hatch.rs`, `kit/bars.rs`, `kit/keycap.rs`, `kit/number.rs`, `kit/findings.rs`, `kit/update_bar.rs`, `kit/lost_bar.rs`, `kit/speaker_name.rs`) and `gallery/shared.rs`
- `docs/workplan/GPUI-KIT.md`, `docs/research/gpui-base.md`

Read-only: everything else, also `crates/fn8-ui` (a need there is a contract change request with the exact change), `crates/fn8-view`, `crates/fn8-player` and the root `Cargo.toml`.

## Not your work

No screen and no kit control of WP-GP0K. Not for this round (name them as open in your report): the stale hover of other controls during a slider drag, IME with a real input method, the help cursor.

## Checks

Through `scripts/low.cmd`: `cargo fmt -p fn8-app --check`, `cargo clippy -p fn8-app --all-targets -- -D warnings`, `cargo test -p fn8-app`, the hidden GPU tests (`gpu_shot`, `gpu_idle`), and `cargo build --release -p fn8-app`. After each GPU run, read the driver log before the next one.

## Final message

The whole report in your LAST message (the integrator reads only that one): the format of `COMMON.md` section 5, a table with each finding (N1 to N9, F3 to F12, the claims) and its state (fixed with the test that proves it, not a fault with the reason, or not fixed with the reason), the contract change requests, and what is open.

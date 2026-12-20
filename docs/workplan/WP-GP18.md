# WP-GP18: the base round after the screens

Lane: Opus 5.5, thinking high (omp). Depends on: master with all 10 screen packages and the kit round (WP-GP17) merged.

## Goal

The 10 screen packages are on master. Each one found a call that the base did not have: in the model, in the mock backend, in the shared state of the editor, in the Settings frame, in the player, or in `fn8-view`. A package may not change the base, so each built a local solution in its own file and marked the place `// CCR <n>:`. The kit round (WP-GP17) served the places that need a control. This round serves the places that need a base call. After it, 3 rounds replace each local solution in the screens. You build the base side only.

The rule of the move holds: port, do not design again. The Svelte app is the truth for the behavior. Each call below has a local solution on master that 2 reviewers read: read it and its test first, they are the spec.

## Your files

1. `crates/fn8-app/src/model.rs` and `crates/fn8-app/tests/model.rs`.
2. `crates/fn8-app/src/screens/settings/mod.rs` (the frame of Settings: the trait `Section`, the rows, the shared state). No section file.
3. `crates/fn8-app/src/screens/editor/state.rs`. In `crates/fn8-app/src/screens/editor/mod.rs`: only the call `state.leave(cx)` of item 5. In the part files of the editor: only an empty `match` arm for the new event, where the compiler asks for it.
4. `crates/fn8-player/src/`.
5. `crates/fn8-view/src/` (new shared rules and re-exports).
6. `crates/fn8-ui/src/backend.rs`: only `MockBackend` (the mock of the tests, the pictures and `--demo`). No change of the trait `Backend` and no change of a real call.
7. `docs/workplan/GPUI-KIT.md` section 2: 1 row for each new call.

No other file. Each change is an addition: each screen on master compiles and each screen test passes with no edit. Where a new call must replace an old one at once (a changed signature), keep the old call and say in your report which screen lines switch.

## The items

Each item names the place of its local solution on master (file and the line of the `// CCR` mark) or the review text that asks for it. The reports and review texts are in the folder that your task names.

1. Sample states of a quiet model (`model.rs`). A quiet model (`m.is_quiet()`: tests, pictures, `--demo`) cannot reach some states, because the gate blocks the real call that sets them. Add setters that work only in a quiet model, in the form of `set_sample_games`:
   1. `set_sample_pc(PcState)`: an older result and `Running` (the mockup `settings-pc-check-running`). Asked by WP-GP11F request 10.
   2. `set_sample_update(UpdateState)`: the 2 update states of Settings > App. Asked by WP-GP11 request 4.
   3. `set_sample_running_programs(..)`: the programs of `Add game`. Asked by WP-GP10F.
   4. `set_sample_pick(..)`: the answer of a file picker and of a folder picker in a quiet model (a path, or "cancelled"), so that `Browse…` and `Change folder` have a test. A quiet model never opens a real picker: check that the gate holds.
   5. The demo shows sample voices in Settings > Subtitles (WP-GP11 request 5), as it shows a sample PC check.
2. The mock backend (`fn8-ui/src/backend.rs`, `MockBackend` only).
   1. A key test that answers "not pressed", "held by another program" or stays pending, set by the test. Local: `screens/first_run.rs:138` and `:255` (a hook that holds step 3 in `Waiting`). Asked by WP-GP12 request 2 and WP-GP9.
   2. `highlights_usage` with a count over the cap (WP-GP10F request 12).
3. Config writes (`model.rs`).
   1. `update_config_task(change, cx) -> Task<bool>`: `true` when the write landed, `false` when it failed (the model keeps the value of the disk then, as `update_config` does). Local: `after_write` of `screens/settings/games.rs:677` flushes the config and reads the file back.
   2. `scan_games` writes the newest config before it scans. Local: `screens/settings/games.rs:620`.
   3. `watch_mic` waits for the config write in flight before it opens the meter (the review of WP-GP9, request C).
4. The frame of Settings (`screens/settings/mod.rs`).
   1. `Section::left(&mut self, window, cx)`: Settings is left (another screen shows). Today a section hears only `shown(false)`, which also comes for another section. Local: `screens/settings/save.rs:284`.
   2. A shared state of the key rows, so that Save and the first run show 1 state of a key test. Local: `KeyRows` in `screens/settings/save.rs:304` and `:313`. Build the shared entity in the frame (the Settings view holds it and gives it to each section); `save.rs` keeps its own type until its round switches.
   3. `RowHelp::Focus(tip, FocusHandle)`: a help glyph of a row that takes its focus handle from the section (the kit has `Help::with_focus`). Local: `screens/settings/highlights.rs:364`.
   4. `pub use` of the 5 section types that the tests cannot reach (`ClipSection`, `AudioSection`, `GamesSection`, `HighlightsSection`, `StorageSection`), 1 shared test helper that builds a quiet app on a section, and `model::quiet_sample_app()`. Local: the `#[cfg(test)]` modules of `games.rs:2223`, `clip.rs:210`, `save.rs:465`.
   5. `spaced_bar` (an info bar with the gap of a section above it): 3 section files have a copy (`subtitles.rs`, and the fix rounds of Clip and Games). 1 function in the frame.
   6. A row in `GPUI-KIT.md` for `config_flush` (the call exists, the row does not).
5. The shared state of the editor (`screens/editor/state.rs`).
   1. `EditorState::shown() -> bool`: `true` from `open()`, `false` after `leave(cx)`. `leave(cx)` sends the new event `EditorEvent::Left`. `EditorView::left` calls `state.leave(cx)`: that 1 call is your only edit of the behavior in `editor/mod.rs`. A `match` on `EditorEvent` in a part needs the new arm: add the arm with no action in each part, and name each place in your report. Local: `panel::editor_shows` (`panel.rs:422`) and `speakers::shows` (`speakers.rs:51`) read the route of the app view.
   2. `EditorState::opens()` exists. The parts `panel.rs:732` and `save.rs:60` still count the `Clip` events themselves: leave them, their round switches them.
   3. `EditorState::edits_revision() -> u64`: up by 1 at each change of the edits (a commit, an undo, a redo, the load of the stored edits, an open). `video_subs.rs` keeps its own count of `Edits` events as the key of its measure today, and that count can be 1 event behind (the review `WP-GP8F-fable.md`, finding F1).
   4. The drags of the timeline and of the text items end at `EditorEvent::Clip` (the review `WP-GP6F-fable.md`, finding 2): say in your report if that is a change of `state.rs` or of the parts, and do only the `state.rs` side.
6. The player (`crates/fn8-player/src/`).
   1. A cached view that draws `video()` misses the frame of a paused seek, because the wake notifies only the `Player` entity. `Video::paint` stores `window.current_view()` in the player, and the wake task, `seek`, `play`, `pause` and `toggle` also notify that view (`play` needs it: the frame chain starts only in a paint). Local: the observer of `PictureView` in `screens/editor/timeline.rs` (marked CCR 13 in the report of WP-GP6F). Add a player test with a cached view: a paused seek shows its frame.
   2. `Player::set_looping(bool)` and `video(..).cover()` (the picture fills its box and is cut, in place of fit). Local: `CardPlayer` in `screens/library/preview.rs:11`, built on `Playback`, because `Player` had neither.
   3. The player decodes on the CPU only, holds no lock on the clip file and frees its pictures: these stay. Run the tests of the crate.
7. Shared rules in `fn8-view` (`crates/fn8-view/src/`), each with its test moved or copied:
   1. The lengths and the profiles of Settings > Clip (`LENGTHS`, `PROFILES`): `screens/settings/clip.rs` has them, `games.rs:90` has a copy.
   2. The symbol of a state of the recorder: `fn8_view::icon::Icon` is a private function. Local: `games.rs:147`.
   3. The path rule of the game index (no case, `/` is `\`, no trailing separator): `fn8-app` cannot use `fn8_games::paths::normalize`. Local: `games.rs:162`. A re-export or a copy with the tests of the original, your choice; say which.
   4. The limiter of the export: `fn8-app` cannot use `fn8_media::limit`. Local: `screens/editor/timeline.rs:381`.

## For each item

1. A test in `tests/model.rs`, or in the crate of the change, that fails without the new call.
2. The safety gate holds: a quiet model reaches no real recorder, microphone, picker or disk of the owner. `gate_failures` of `tests/model.rs` covers each new read and write.
3. A row in `docs/workplan/GPUI-KIT.md` section 2: the need at the left, the exact call at the right.
4. In your report, the exact call that replaces the local solution in the screen, and each difference that the screen author must know.

## Not in this round

Each screen file but the named calls of item 5. The kit. The trait `Backend` and each real backend call: `Backend::decode_mix` (an old clip plays with no sound) and the keys of other keyboard layouts are packages of their own. `pc_check` gives no error: the bar `PC check failed` goes in the Settings round, not here.

## Acceptance

1. Each item is done, or your report says with the line why it cannot be done as written, and what you built instead.
2. No screen file changed but the named calls, and each screen test passes unchanged.
3. `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass for `fn8-app`, `fn8-view`, `fn8-player` and `fn8-ui`.
4. The hidden GPU run of the editor pictures passes with 0 driver events (the player changed), and the play measure of the editor (`FN8_EDITOR_GPU=play`, release) shows no higher CPU cost than before your change: give both numbers from the same session.

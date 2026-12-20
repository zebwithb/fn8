# The GPUI kit: the contract for the screen packages

Read `docs/workplan/COMMON.md` and `docs/workplan/GPUI.md` first. This file tells a screen package how to fill its part of the GPUI app (`crates/fn8-app`). The base gives the theme, the controls, the window, the state of the app and the checks of the look. WP-GP0F made each file of phase 1 with an empty slot, WP-GP0G gave the slots the shared state that 2 or more packages need, WP-GP0H, WP-GP0L and WP-GP0M closed the shared API that the reviews found: a package edits only its own files. A screen uses the kit and adds nothing of its own that the kit already has.

If you need a change in a base file, do not edit it. Write the exact change as a contract change request in your report, and build your part with a local solution in your own files until the integrator adds it.

## 1. How a package fills its slot

Each screen, each section of Settings, each part of the editor and the queue popup is a view in its own file. The file exists already, with its doc comment and a view that draws nothing (a screen shows its title only). Its line in the list of the shell is there too. A package changes only the files of its row in section 8.

1. A screen implements `shell::Screen`: `new(model, app, focus, window, cx)` builds the view once, `open(route, window, cx)` gets each route that opens it, `left(window, cx)` tells it that the user went to another screen (stop a player or a meter there), and `bind_keys(cx)` binds its keys (section 4). The screen draws its root with `shell::screen_root("Library", &self.focus)`: the shell gives that handle the focus each time the screen opens, so the keys reach the screen and the shell after each change of the screen.
2. `new` and `open` run inside an update of the `AppView`: a read or an update of `app` there panics. Set the status data and the keys through the model (item 6), and defer a navigation with `cx.defer`.
3. A section of Settings implements `screens::settings::Section`. Settings builds it the first time that the user opens it and keeps it. Draw 1 `row(id, name, tip, control, cx)` for each setting; `screens/settings/capture.rs` is the pattern. A row with no help glyph or with a tip that opens upward is `row_with(id, name, RowHelp::None, ..)` or `RowHelp::Up(tip)`. `shown(true or false, window, cx)` tells the section that it shows or hides (another section, or the user left Settings): a mic meter runs only while its section shows. `order(SectionOrder::Test or Change, window, cx)` gives the section the order of a route (`Route::Settings { section, test, change }`) once for each route, also when the section exists already. The save key, its test and its change are in the section `Save` (`Settings.svelte`, line 121). The keys of a section (`A`, `/`, Ctrl+F and Ctrl+Z of Games, `GamesSection.svelte` line 333; Ctrl+Z of Subtitles, `Settings.svelte` line 486) come to `Section::key(&event, typing, window, cx) -> bool` while the section shows, also with the focus in the list of the sections, and not while the Keys list or the queue is open or a menu has the focus: return `true` for a key that the section takes. 2 sections may take the same key, because only the shown one gets it. The Keys list shows `Section::KEYS` (for example `GAMES_KEYS`) while the section shows (`only_the_shown_section_gets_its_keys_and_the_keys_list_shows_them`, with 2 test sections through `settings::use_sections`). Games sets `Section::FILL = true` (`settings-pane--fill`, `Settings.svelte` line 634): the root of the section (`.flex().flex_col().flex_1()`) takes the height below the title down to the status bar, and its list goes into `settings::fill_list(list)`, which gives it at least 160 px (`FILL_LIST_MIN_HEIGHT`, `components.css` line 2510) and the rest of the height; the list scrolls by itself in its own `ScrollArea`, and in a window too low for it (800 x 500) the pane scrolls (`a_fill_section_takes_the_pane_and_the_pane_scrolls_in_a_low_window`). Subtitles keeps `FILL = false`: in Svelte its `settings-group--fill` has no effect without `settings-pane--fill`.
4. A part of the editor implements `screens::editor::EditorPart`: `new(model, app, state, window, cx)`. Section 3 has the shared state of the editor, its slots and the owner of each value. The layout of `screens/editor/mod.rs` belongs to WP-GP6.
5. Open another screen with a typed route: `app.update(cx, |app, cx| app.navigate(Route::Editor { path }, window, cx))`, outside `new` and `open`. `navigate` opens the route at the end of the current update (`cx.defer_in`), so a screen calls it from its own handler (a key or a click with `cx.listener`, which runs inside an update of the screen view) and the route changes when the handler returned (`a_screen_navigates_from_its_own_handler`: Esc of the editor, the next clip, a card of the Library). The routes are `Library`, `Editor { path }`, `Settings { section, test, change }`, `Setup { step }` and `Kit` (the demo only).
6. The shell draws the top bar, the status bar, the Keys list, the queue popup and the snackbar. A screen sets its data item of the status bar with `model.update(cx, |m, cx| m.set_screen_data(ScreenId::Library, Some(text), cx))`, a folder that the item opens with a click with `m.set_screen_folder(ScreenId::Library, Some(folder), cx)` (`Library.svelte` line 992: the item is then a button `Open folder`), its word while its state changes it with `m.set_screen_mode(ScreenId::Library, Some("Select".into()), cx)` (`Subtitles` in the workspace of the editor, `Editor.svelte` line 2319), and a Keys list that depends on its state with `m.set_screen_keys(...)`. Each works in `new`, and an equal value notifies nobody. The Keys list of the entry (`ScreenEntry::keys`) is the default; an empty list means no Queue and no Keys button (the first run).
7. A control that 2 or more packages need is a kit file of WP-GP0K (section 8). A package uses it from there (`kit::hatch::Hatch`) and asks the integrator for a change of it. A new control of a package that takes Space, Enter, an arrow, Home, End, Page Up or Page Down sets the key context `kit::CONTROL` (section 4).
8. The queue popup (`shell/queue.rs`, WP-GP13) gets the app view in `QueuePopup::new(model, app, window, cx)` as a screen does, and the contract in the doc comment of the file: the shell builds it at its first open and keeps it; `shown(true or false, window, cx)` tells it each open and close; at an open it takes the focus (the base: its root; `Queue.svelte` line 168: the first job); Esc, `Q` and a press outside above the status bar close it; at a close with the focus in the popup, the focus goes back to the `Queue` button when the button opened the queue and a key closed it (`Queue.svelte` line 119), else to the screen; the shell keeps the popup for its close motion (`Queue.svelte` line 194) with `shown(false)`, and the popup then takes no pointer. The popup is outside the key context `Popup`, so the keys of the shell work in it; a row that moves with the arrows sets `kit::CONTROL`, and the popup sets no `kit::KEY_CAPTURE` (`the_queue_takes_the_focus_at_each_open_and_gives_it_back`).
   Corrections to item 8: the shell moves the focus at a close, not the popup. It goes to the `Queue` button only when the button had the focus at the open, the focus is in the popup and a key closed the queue (a rule of this app, not of `Queue.svelte`); else it goes to the open screen, also after a press on the status bar and after a route from the queue. `shown` runs inside an update of the app view, as `new` does: do not read or update `app` there. While the close motion runs (`!is_open()`), the popup takes no focus: draw no click handler and no Tab stop then.

## 2. How to read state and call the app

`AppModel` (`src/model.rs`) holds the state that more than one screen reads, in parts. Each part notifies only when its value changes, so an export percent step draws only the views that observe the jobs.

| Part (`PartKind`) | Value | Read by |
|---|---|---|
| `Status` | the recorder status, `Restarting`, and the time when the recorder went into an error (`error_at`, `app.errorAt`: the info bar of the Library, `Library.svelte` line 874) | the top bar, the Library, Settings |
| `Config` | the config, `Settings not saved`, and `Buffer restarts` (`restarts`, `buffer_restarts(cx)`) | each screen |
| `Jobs` | the jobs of the export queue | the queue, the Library, the editor |
| `Snack`, `Popups` | the snackbar, the Keys list and the queue | the shell |
| `Update` | the found update, the state of the last check, the download of `Install`, and `installing` (from the click of `Install` to its failure or cancel; after a good start of the updater it stays until the app exits, `UpdateBar.svelte` line 18) | WP-GP5 (update bar), WP-GP11 (Settings > App) |
| `Models` | the speech model and the voice model with their download state | WP-GP8, WP-GP11 |
| `Pc` | the last PC check, a run that runs, its error | WP-GP11, WP-GP12 |
| `Library` | the state of the Library that outlives the screen, with the order of Prev and Next (`fn8_view::navigation::LibraryViewState`) | WP-GP5, WP-GP6 |
| `QueueNames` | the names of the clips of the queue and `revertedThrough` | WP-GP13, WP-GP5 |
| `Screens` | the data item and the Keys list of each screen | the shell |

| Need | Call |
|---|---|
| Read a part | `model.read(cx).status(cx)`, `.config(cx)`, `.jobs(cx)`, `.update(cx)`, `.models(cx)`, `.pc(cx)`, `.library(cx)`, `.queue_names(cx)` |
| Draw again after a change of 1 part | `AppModel::observe(&model, PartKind::Config, cx, \|_, cx\| cx.notify())` once, in `new` |
| Change the config | `model.update(cx, \|m, cx\| m.update_config(\|c\| c.capture.desktop = on, cx))` |
| Change the config with a change that restarts the buffer (`update(change, true)` of `Settings.svelte`: Settings > Clip and Games) | `m.update_config_restarting(\|c\| ..., cx)`: after the write, while the recorder buffers, `buffer_restarts(cx)` is true for 4 s (the info bar `Buffer restarts`) |
| Read the config again after a backend call that writes it (`loadConfig` of Svelte: `Remove` of a model, the end of the first run, Settings > App) | `model.update(cx, \|m, cx\| m.reload_config(cx))` |
| Call the app (the backend) | `let task = model.read(cx).call(cx, \|app\| app.list_gpus());` then `cx.spawn(async move \|this, cx\| { let r = task.await; ... })` |
| Call the real PC (section 2.1) | `model.update(cx, \|m, cx\| m.real(RealCall::OpenLogFolder, cx, \|app\| app.open_log_folder()))`: a task, or `None` in the demo |
| Read the real PC when a screen opens | `m.scan_games(cx)`, `m.game_programs(cx)`, `m.running_programs(cx)`, `m.log_folder(cx)`: a task; the demo gives sample data and shows no `Not in demo`. A test of an empty game list or a scan error sets the scan of the quiet model first: `m.set_sample_games(Ok(GameScan { games: Vec::new(), missing_folders: Vec::new() }))` or `m.set_sample_games(Err(text))` |
| A picker, a drag of files, a folder in File Explorer | `m.choose_folder(start, window, cx)`, `m.choose_program(window, cx)`, `m.drag_out(paths, window, cx)`, `m.open_folder(folder, cx)` (the backend: the mock records it) |
| The update, the PC check | `m.check_update_now(cx)`, `m.install(online, cx)` (a second call while `installing` does nothing; a failure shows `Update failed`), `m.cancel_install(cx)`, `m.run_pc_check(cx)` |
| Read the recorder status now and act when the read ends (`check()` of the first run) | `m.refresh_status_task(cx)`: a task that ends after the model took the reply, also when the status did not change (no observer runs then). Keep the task: a dropped task reads nothing. `m.refresh_status(cx)` is the same read with no task |
| A call of the speech or the voice model that gives the state of the model back (`Download`, `Cancel`, `Remove`, `Undo`) | `m.model_action(ModelKind::Speech, cx, \|app\| Ok(app.download_subtitle_model()))`: a task with the error of the call. The model takes the reply, unless a backend event of that model came while the call ran (the newer event stays). Never give the reply to the model as an event of your own: an older reply then replaces a newer state |
| A button or a switch in a row of a list that is 1 Tab stop (`tabindex="-1"` of Svelte) | `Button::tab_stop(false)`, `IconButton::tab_stop(false)`, `Switch::tab_stop(false)`: no Tab stop, the click stays. `Switch::with_focus(handle)`: the list holds the focus handle of the switch of each row. `Switch::locked(true)`: the switch keeps the focus, takes no click and has the dim look (`aria-disabled` of Svelte) |
| A screen with a part that draws often (the picture of the player) | `ScreenEntry::of::<V>(..).own_cache()`: the shell draws the screen with no cache around it, and the screen draws each heavy part as a cached view with a fixed box. With the cache of the shell, GPUI 0.3.0 draws each cached part inside again for each picture |
| U on the tab `Export` of the editor starts the subtitles | `EditorOrder::StartSubtitles`: WP-GP6 sends it after `set_workspace(Subtitles)`, WP-GP8 runs it. A `match` on `EditorOrder` needs the new arm |
| A reply that comes late in a part of the editor (a read, a job start, a download) | `EditorState::opens()`: take it at the call and compare it in the reply. It is the same clip of the same open, also after `Keep` changed the path; a compare of `state.path()` drops the reply after `Keep` |
| Know that the model is a quiet one (a test, a picture, `--demo`) | `m.is_quiet()`. The demo also shows a sample PC check (`show_sample_pc_check`, the shell calls it) |
| Prev and Next of the editor | `m.open_clip_from_list(path, order, cx)` in the Library, `m.step_clip(Step::Next, cx)` in the editor (it gives the path to open, then navigate to it). Whether Prev or Next exists (the buttons are off at an end): `let library = model.read(cx).library(cx); fn8_view::navigation::neighbor_path(&library.editor_order, library.editor_index, Step::Prev).is_some()`; observe `PartKind::Library` to draw again |
| Show an error or a message | `m.fail(&error, cx)` (`Failed` or `Not running`); `m.show_snack(Snack::new(Some(IconName::Check), "Copied"), cx)`; a button: `SnackAction::new("Undo", run)`; a size badge: `SnackBadge::of(bytes, limit, edited)` |
| A job whose end the screen shows itself (the Fit of the Library, Quick cut, a Copy of the editor) | `m.claim_job(id)` right after the job was added; the snackbar of its end is `model::done_snack(&job, &made, copied, &model)`, the one copy of `doneSnack` |
| A mark that the window keeps, also after a restart (`localStorage` of Svelte) | `m.first_time("highlights.introduced", cx)`: `true` once (`HighlightsSection.svelte` line 24). The real app keeps the marks in `%LOCALAPPDATA%\fn8\ui-marks.txt`; the demo keeps them in memory |
| The local time of a stored time (a card, `Last F8`, `Last run`, a voice) | `model::local_now()` gives `(now in ms since 1970, offset of the local time in minutes)`; `model::local_offset_min()` gives the offset alone. A test that reads a time in the tree builds its expected text with the same offset: the PC of the owner and the CI have other time zones |
| Get an event of the recorder or the queue | `cx.subscribe(&model, \|this, _, event: &AppEvent, cx\| ...)`, then match `AppEvent::Ui(UiEvent::...)` |
| The level of the microphone | `model.read(cx).watch_mic(true, cx)` every 5 s while the row shows (the stream closes 15 s after the last ask): the app reads the window state itself, and the level comes as `AppEvent::Ui(UiEvent::MicLevel { health, peak_db })` through `cx.subscribe(&model, ...)` (each 100 ms). A test and the demo have the mic meter of `model::quiet_app`, which opens no microphone and sends no level; the source check (`shot::quiet_app_failures`) fails on `AppState::new` outside the real start |

The rules:

1. Each call of the app runs through `AppModel::call` or `AppModel::real`, on the background executor. No screen gets the backend on the thread of the window: a slow disk then freezes the window.
2. `update_config` shows the change at once. 1 write runs at a time, and the newest change replaces the one that waits, so a drag of a slider gives few writes. No call on the thread of the window waits for a write: the write lock is held only on the background executor and at the end of the app. A reply changes the shown config only when no newer local change exists, so a value never jumps back. A failed write sets `config_not_saved`, and the window shows the config of the file again; a close then writes no change that the window took back. A close of the window writes the newest config before the app ends.
3. `reload_config` reads the file after a write in flight, and a local change after the call wins over the read. Call it after each backend call that writes the config itself, or the next `update_config` writes the old value back.
4. A status reply that is older than the shown status changes nothing, and 1 buffer mode request runs at a time. The status poll runs only while the recorder is absent.
5. The model shows the snackbar of each job that ended (`snackForEnd` of `app.svelte.ts`): `Saved` or `Copied` with the size badge, `Subtitles ready` for a clip that the editor does not show (`m.set_editor_clip`, which the base code of the editor calls), or the title of the error with `Retry`. It shows none while the queue popup is open and none for a claimed job. The texts come from `fn8-view`. The queue popup (WP-GP13) shows no second snackbar.
6. Notify a view only when its value changes. An idle window draws 0 frames.
7. The texts and the rules of a screen with no window are in `fn8-view`. Take them from there; do not copy a rule into `fn8-app`.
8. Each app that is not the real one (a test, a picture, `--demo`) comes from `model::quiet_app`, which takes only `MockBackend`: its mic meter opens no microphone, and the mock sends no recorder event, so no status starts a PC check of the real PC. A source check fails on `AppState::new` outside the real start.
9. The automatic update check belongs to the shell (`AppModel::start_update_checks`, the rules of `fn8_view::update_check`): at the start, then at the time that the checker gives, and an hour after a manual check. It never runs in the demo. `install(online)` shows the download state at once; `cancel_install` stops it with no `Failed`; a found update stays while a download runs.

### 2.1 The calls that reach the real PC

Most calls of `fn8_ui::AppState` go to the backend, and a test, a picture and `--demo` have the mock backend. The calls of `model::RealCall` do not: the updater (`check_update`, `install_update`, `cancel_update`), a sound (`play_save_sound`), File Explorer and other programs (`open_config`, `open_log_folder`, `open_windows_settings`, `start_recorder`), the files of the user (`log_folder`, `export_logs`), the programs and the folders of the PC (`running_programs`, `pc_check`, `scan_games`, `game_programs`, `check_game_folder`), the pickers and the drag-out. A screen makes each of them through `AppModel::real` with its `RealCall` (or the window methods above). A quiet model runs none of them and shows the snackbar `Not in demo` with the name of the action, so no screen can start the real updater from the demo. The 4 reads that a screen makes when it opens (`RealCall::is_read`: `scan_games`, `game_programs`, `running_programs`, `log_folder`) show no snackbar; their methods of the model give the sample data of `fn8_ui::backend` (`sample_game_scan` and the others), so the Games list of the demo and of the pictures is not empty.

Three checks guard the rule; a reviewer has nothing to check by hand.

1. `tests/model.rs` (`each_call_of_the_app_that_reaches_the_pc_is_gated`) reads `crates/fn8-ui/src/app.rs` and fails on a public method of `AppState` that reaches the PC and is neither a `RealCall` nor in `model::REAL_READS` (the reads that change and show nothing: the font names, the version file).
2. The source check of `tests/look.rs` (`model::gate_failures`) fails on each use of the method of a `RealCall` with no `RealCall::<name>` in the same statement: a call `.x(` (also with spaces, `. x (`), a call by path `AppState::x(app, ..)` or `<fn8_ui::AppState>::x(app, ..)` and a method passed as a function `AppState::x`. A comment (`//`, `/* */`) and the text of a string do not count. Write the call as 1 statement: `m.real(RealCall::X, cx, move |app| app.x())`.
3. The same check fails in each file under `src/screens/`, `src/kit/` and in `src/shell/queue.rs` on an item of `fn8_ui` outside the list `model::FN8_UI_ALLOWED` (the data types, `AppState`, `AppResult`, the module `types`; not `drag`, `window`, `log_export`, `games`, `claim_instance`, `use fn8_ui as ..` and the others; also with spaces before `::`), on a free function of `fn8_ui` that reaches the PC (`model::FREE_CALLS`: `drag_files`, `open_backend`), and on a call of GPUI that reaches the PC or shows something outside the window, as a method or by path (`Window::activate_window(w)`) (`model::GPUI_CALLS`: `open_url`, `prompt_for_paths`, `write_to_clipboard`, `read_from_clipboard`, `activate_window`, `open_window`, `remove_window`, `resize` with 1 argument on any receiver, `http_client`, `screen_capture_sources` and the others of that list). A method of a package with the name of a GPUI call (`.quit(`, `.prompt(`) fails too: rename it.

The clipboard of the demo: the text input of the kit (`kit/input.rs`) is the 1 place that may use the Windows clipboard, for Ctrl+C, Ctrl+X and Ctrl+V in the input. This is the action of the user, so it works also in `--demo`. A copy of clip files (`copy_to_clipboard`) goes to the backend, and the mock of the demo has a fake clipboard.

## 3. The editor: its slots and its shared state

3 packages build the editor in parallel: WP-GP6 (the player, the timeline, the layout and the keys), WP-GP7 (the tab `Export` and `Keep` and `Copy` of the header) and WP-GP8 (the subtitles and the speakers). `screens/editor/mod.rs` builds 1 view for each slot (`EditorParts`), and the layout of WP-GP6 places them:

| Slot (`EditorParts`) | File | Package | Place (`Editor.svelte`) |
|---|---|---|---|
| `timeline` | `screens/editor/timeline.rs` | WP-GP6 | the picture (the video frames), the transport, the tools row `Edit`, the timeline with the filmstrip, the trims, the splits, the text and line bars, the speaker lanes and the sound lanes |
| `video_texts` | `screens/editor/video_texts.rs` | WP-GP6 | over the picture box, below the subtitles: the crop frame with its shades, the text item at the playhead with its drag, its typing and its tools (`S`, `M`, `L`, `Remove text`) |
| `video_subs` | `screens/editor/video_subs.rs` | WP-GP8 | over the picture box, on top: the subtitles at the playhead (`VideoSubs.svelte`) with the previewed font, a click selects, a double click types, a drag moves the position |
| `save` | `screens/editor/save.rs` | WP-GP7 | at the end of the header: `Keep` and `Copy` |
| `panel` | `screens/editor/panel.rs` | WP-GP7 | the tab `Export` of the right panel: the targets, Custom, Smooth, the info bars, Save, Save as new, Quick cut, Original |
| `subtitles` | `screens/editor/subtitles.rs` | WP-GP8 | the tab `Subtitles` of the right panel (`SubtitlesPanel.svelte`), with the current speaker |
| `speakers` | `screens/editor/speakers.rs` | WP-GP8 | in the workspace `Subtitles` only, between the transport and the timeline: the tools row `Line` |

WP-GP6 draws in `mod.rs` the header (Library, Prev, Next, the title and its rename, the facts, the tag, the size badge, then the slot `save` with `Keep` and `Copy`, then `More`: `Editor.svelte` lines 1693 to 1712), the 2 tabs of the right panel (they set `workspace`), and the status bar data (its word is `Subtitles` in the workspace: `set_screen_mode`). The base code of `mod.rs` opens a clip (the card, the hold of a clip of the list Highlights, the stored edits, the transcript), shows a clip that is gone (`EditorView::missing`), follows a clip that `Keep` moved (`EditorEvent::Moved`: the hold, the clip of the shell, the route), and leaves it (the store of the edits, the end of the hold, the pause); WP-GP6 keeps it.

The values that 2 or more slots read or write are in 1 entity, `screens::editor::EditorState` (`screens/editor/state.rs`), which each part gets in `EditorPart::new`. Each change is 1 method, which notifies the state and sends 1 `EditorEvent` (the event of each row is its name). Observe the state (`cx.observe(&state, ...)`) to draw again, or subscribe (`cx.subscribe(&state, ...)`) to act on 1 event.

| Value | Read | Change | Written by | Read by |
|---|---|---|---|---|
| The clip: its path, the facts of its original, its tracks | `path()`, `clip()`, `duration_ms()`, `tracks()` | `open`, `set_card`, `set_clip` (base code); `moved(from, card)` after `Keep` | base, 7 (`Keep`) | 6, 7, 8 |
| The card of the clip (`edited`, `last_target`, `highlight`, the size) and its clip | `card()`, `clip()` | `set_card` (base, at the open), `update_card` (after a Save, an Original, a Favorite, a rename of the title: the card and its clip), `moved` (after a Keep: the new path) | base, 6 (Favorite, Rename: `Editor.svelte` lines 1215 and 1229), 7 | 6 (tag, badge, marks, status bar), 7 |
| The edits, their undo and redo steps | `edits()`, `can_undo()`, `can_redo()` | `commit(next, key, cx)`, `undo(cx)`, `redo(cx)` | 6, 7 (Smooth, the mix), 8 | 6, 7, 8 |
| The playhead | `playhead()` (an entity: observe it alone), `playhead_ms(cx)` | `set_playhead` (the player), `seek(ms, cx)` | 6, 8 (a selected line seeks) | 6, 8 |
| Play and pause, the seek order | `playing()`, `seeks()`, the event `Seek(ms)` | `set_playing`, `seek` | 6 | 6 |
| The open tab of the right panel | `workspace()` (`Export`, `Subtitles`), `in_workspace()` | `set_workspace` (the tabs, U) | 6, 8 (a double click on a line over the video opens the tab: `Editor.svelte` lines 669 and 1873) | 6, 7, 8 |
| The 1 selected thing | `selection()` (`None`, `Text(i)`, `Line(i)`) | `select` (it ends the typing) | 6, 8 | 6, 8 |
| The edit mode of the selected item (`editingText`, `editingLine`) | `editing()` | `set_editing` (Enter, a double click, Esc) | 6, 8 | 6, 8 |
| The lanes of the workspace | `lanes()` | `set_lanes` | 6 | 6 |
| The target of the export | `target()` | `set_target`; the first target comes with the card | 7 | 7 (panel and Copy) |
| The versions of the clip (`loadedEdits`, `rendered`, `jobKeys`, `copyWait`), the prediction of the selected target and `alreadyFits` | `versions()` (`prediction`, `already_fits`) | `update_versions`; a load sets `rendered` from the card (`Editor.svelte` line 1456) | 7 (the panel writes the prediction) | 7 (the panel; `Copy` and Save read `already_fits`: `Editor.svelte` lines 354 to 371 and 1136) |
| Quick cut has the pointer or the focus | `quick_cut_shown()` | `set_quick_cut_shown` | 7 | 6 (the hatched range) |
| The previewed font | `preview_font()` | `set_preview_font` | 8 (the font list) | 8 (`video_subs`) |
| The transcript | `transcript()` | `set_transcript` (base at the open, 8 after a job) | base, 8 | 6 (the voice of a lane), 8 |
| The speaker chosen by its name | `chosen_speaker()` | `choose_speaker` | 6 (a lane), 8 | 6, 8 |
| The filter of the lines | `line_filter()` | `set_line_filter` | 8 | 6 (Up and Down), 8 |
| The name of a speaker that the user types, and where | `rename()` (`SpeakerRename { speaker, place: Lane or Panel }`) | `set_rename` | 6, 8 | 6, 8 |
| The `More` menu of the current speaker | `speaker_menu()` | `set_speaker_menu` | 6 (a lane), 8 | 8 |
| The voices that fn8 remembers | `voices()` | `set_voices` | 8 | 6 (the list below a name in a lane), 8 |
| The word before the caret of a typed line | `caret_word()` | `set_caret_word` | 8 (`subtitles`) | 8 (`speakers`: `Split`) |
| The size of the picture box | `picture_size()` | `set_picture_size` | 6 | 6, 8 |

A value that only 1 slot uses stays in its view: the volume and the mute of the player, the waveform columns, the fonts of the font list, `Smooth` available, `Kept`, the menu `More` of the header, the rename of the title, the predictions of the other targets.

The rules:

1. An edit is a new `ClipEdits` from a rule of `fn8_view` (`edits`, `subtitles`, `speakers`), given to `commit`. 1 commit is 1 undo step; commits with the same key in 800 ms (a drag, a slider, typing) make 1 step. Undo and Redo keep the selected line by its words and its track.
2. The keys of the editor are bound by WP-GP6 on the root of the screen (`shell::screen_key`, section 4). A key whose action is in a slot of another package is an order: WP-GP6 calls `state.order(EditorOrder::Copy, cx)`, and the slot of the action hears `EditorEvent::Order`. The orders: `Save` (Ctrl+S, Ctrl+Enter), `SaveAsNew` (Ctrl+Shift+S), `Copy` (Ctrl+C), `Keep` (K), `Target(i)` (1 to 4) for WP-GP7; `SplitLine` (Shift+Enter), `JoinLine` (J), `HideSpeaker { only }` (H, Shift+H), `MoveLine(n)` (1 to 7 in the tab `Subtitles`) for WP-GP8. Each other key changes the state or the player itself (Esc clears the selection, then the chosen speaker, then goes back). A key of a screen never reaches a text input (`screen_keys`), so the owner of a text input ends its typing itself: `TextInputEvent::Cancelled` (Esc) and `TextInputEvent::Blurred(text)` (the loss of the focus), then `set_editing(false)`.
3. The playhead is an entity of its own: only a part that draws it observes it (`state.read(cx).playhead()`), so a part that does not draw it draws no frame while a clip plays. The state does not notify for a frame of the player.
4. The state stores the edits with the clip 400 ms after the last change (`SAVE_DELAY`). `state.flush(cx)` stores now and gives a task that ends when the edits are on the disk: Save, Save as new, Copy, Keep, Start subtitles and Split voices await it before their backend call (`flushEdits` of `Editor.svelte`). The editor stores when the user leaves it, and the end of the app stores each change that waits. WP-GP8 follows the subtitles jobs of the clip (`AppModel::observe(&model, PartKind::Jobs, ...)`): when a job wrote its lines, it calls `hold_store(true)`, reads the transcript and the stored edits, commits the lines, then calls `hold_store(false)` (`syncingSubtitles`, spec section 18.12 rule 4). During a hold no store writes the clip: not the timed store, not `flush`, not the leave and not the end of the app, so older edits never replace the lines of the job; an open of another clip during a hold drops the change that waits. WP-GP7 follows the Save jobs of the clip the same way and calls `update_card` with the card of a done job.
5. A read of a clip that is no longer open changes nothing (`set_loaded(path, ...)`, `set_card`). Each open reads the clip again, also the clip that was open last: a rename, `Original` or a delete in the Library shows (a clip that is gone is `EditorView::missing`).
6. The player (`fn8-player`, a dependency of the crate already) is the work of WP-GP6. The state holds the order, not the player. Leaving the editor sets `playing` to false.
7. `Keep` (WP-GP7) moves a clip of the list Highlights to a new path: after `flush` and `keep_clip`, call `state.moved(&old_path, kept_card, cx)` (`keepNow` of `Editor.svelte` lines 1050 to 1055; `save()` runs it first for each listed clip, line 1080). The path, the card, the clip and the change that waits for its store follow; the edits and the undo steps stay; the base code moves the hold, the clip of the shell and the route. The mock keeps a listed clip after `MockBackend::add_listed_clip()`, so a test of a package can run it (`keep_moves_the_editor_its_store_and_its_hold_to_the_new_path`).
8. A clip of the mock (a test, a picture, `--demo`) has a card and no video file. The player then shows an empty picture of the size of the clip and shows no error to the user (a log line is enough), and in `--demo` and a test the sound output never opens (`app.read(cx).demo()`, and `model::quiet_app` in a test).

## 4. The rules of the kit

**State keys.** A control keeps its state (its focus, an open menu, a drag) under its ID and the IDs of its ancestors. The ID must be unique in the nearest ancestor that has an ID. A control in a list item shares its state with the other items unless each item has its own ID. `VirtualGrid` gives each cell an ID (`.key(...)`, for example from the path of the clip) and each header row; a list that a screen draws itself gives each row `div().id(...)`.

**Kept and cached views.** The shell keeps the view of each screen, but GPUI drops the element state of an element that is not drawn: a `ScrollArea` with no `.track(..)` and a `VirtualGrid` with no `.track(..)` start at the top after another screen showed. Keep each scroll handle that must outlive a change of the screen in the view (`ScrollArea::track`, `VirtualGrid::track`); the tab `Kit` and Settings do (`a_kept_screen_keeps_its_scroll_position`). A screen is a cached view: a notify of an entity that is no view (a cache, a part of the state) does not draw it again. Observe that entity in the screen; the picture cache notifies each view that drew its grid itself (`a_picture_that_arrives_later_shows_in_a_cached_view`).

**Keys.** A control that takes keys for itself sets the key context `kit::KEY_CAPTURE` (the menu does; the key recorder of WP-GP9 must). The bindings of the shell and Tab of the kit exclude that context, so `q`, `?`, Esc and Tab reach the control first. A text input has the context `TextInput`: the plain keys of the shell skip it and Tab moves the focus; Esc and the loss of the focus are events of the input (`Cancelled`, `Blurred`), and its Esc goes on to the key listeners of its owner. A menu closes on Tab, Esc and a press outside; the focus goes back to its opener, and a preview ends. Esc on a help glyph hides its tip first; the next Esc goes on. With the Keys list or the queue open, Esc closes the popup first, also on a help glyph (`App.svelte` line 64 takes Esc on the window; `esc_closes_the_keys_list_before_the_tip_of_a_help_glyph`).

**The popups of the shell.** While the Keys list or the queue is open, the shell puts the key context `kit::POPUP` around the open screen: no key of the screen and no Esc of a text input acts, and Esc closes the popup first (`App.svelte` line 64, `Editor.svelte` line 1312, `Library.svelte` line 612; `with_the_keys_list_open_no_key_of_the_screen_acts_and_esc_closes_it_first`).

**The keys never stop.** When the focused control goes away or turns off (a button that its click turned off, a snackbar that closed), and after a click in the top bar or the status bar, the shell gives the focus back to the open screen (`the_keys_go_on_after_a_control_goes_away_and_after_a_click_in_a_bar`). The click counts only when the press began in that bar and the queue is closed: a drag from a field or a slider that ends over a bar keeps the focus, and so does the open queue (`a_release_over_a_bar_gives_the_focus_back_only_after_a_press_in_that_bar`). A Tab stop in the top bar or the status bar that the keyboard reached keeps the focus: the keys of the screen wait until the focus is back in the screen.

**Controls keep their keys.** There are 2 kinds (`Editor.svelte` lines 1329 to 1355). A control that only presses (a button, an icon button, a help glyph, a switch, the speaker name) sets the key context `kit::PRESS`: it keeps Space, Enter, Up and Down, and Left, Right, Home, End, Page Up and Page Down reach the screen (Left seeks while `Play` has the focus). A control that takes the arrows (a segmented control, a slider, a select, the list tabs, the number field) sets `kit::CONTROL`: it keeps each key of `shell::CONTROL_KEYS`. A new control of a screen package sets the context of its kind (a card or the color wheel that moves with the arrows: `CONTROL`).

**The keys of a screen.** A key of a screen (`F`, `Del`, Space, `J`, Ctrl+C) is an action, bound with `shell::screen_key(keystroke, action, "Library")` in `Screen::bind_keys` of the screen (`fn bind_keys(cx: &mut App) { cx.bind_keys([screen_key("f", Favorite, "Library")]) }`; the shell calls it once at the start) and handled with `.on_action(cx.listener(...))` on the root of `screen_root`. `screen_key` picks the context (`shell::screen_keys`), so a package never writes one. Each form has `!Popup`:

1. Space, Enter, Up and Down (`shell::PRESS_KEYS`, also with Shift, except Shift+Enter): `Library && !TextInput && !KeyCapture && !Popup && !Control && !Press`. Each focused control keeps them: Space on a focused button clicks the button (`a_key_of_a_screen_never_takes_the_key_of_a_focused_control`).
2. Left, Right, Home, End, Page Up and Page Down (the rest of `shell::CONTROL_KEYS`): `Library && !TextInput && !KeyCapture && !Popup && !Control`. A slider keeps Left; a button does not.
3. A key with Ctrl or Alt: `Library && !KeyCapture && !Popup`. It works also from a text input; a text input binds its own Ctrl keys deeper, and they win there.
4. Shift+Enter and each other plain key: `Library && !TextInput && !KeyCapture && !Popup`. It works also while a button has the focus (`Editor.svelte` line 1357: Shift+Enter splits the selected line; `shift_enter_of_a_screen_acts_also_while_a_button_has_the_focus`).

**Motion.** The kit follows `design/v2/spec.md` section 23 with the times of `fn8_view::motion`: the pill of a switch and of a segmented control slides (150 ms), a menu opens and closes with a shutter, the snackbar slides in and out. `kit::motion_on(cx)` is false when `ui.motion` is off or Windows reduces motion; then each change is instant. Use `gpui::AnimationExt::with_animation` for a new motion: it asks for frames only while it runs, so a motion that ended draws no frame. Keep the element path of a control the same while its motion runs and after it, or a press during the motion and its release after it is no click. The tests run the menu, the select and the snackbar with motion on too.

**Scroll.** `ScrollArea` scrolls a control that Tab focused into view, and takes Page Up, Page Down, Home and End when the focused control does not use them. The wheel moves the innermost area (a scroll area, a grid, a list menu) while it can move; at its end the area around it moves.

**Popups.** A popup that covers controls (a menu, the Keys list, the queue, the snackbar) calls `.occlude()`, so the pointer on it reaches no control below it. A menu takes its place from the layout of its opener in the same frame: when the page scrolls, the open menu moves with its opener.

## 5. The kit API

Each control is in `crates/fn8-app/src/kit`. Each one has a name for a screen reader, works with a click, with Tab and with its keys, and shows the focus ring after keyboard input. A callback gets `(&value, &mut Window, &mut App)`. `.look(Look::Hover)` and the other looks are for the gallery only.

| Control | Example | Keys |
|---|---|---|
| `kit::root` | `kit::root("app", window, cx).child(...)` | Tab, Shift+Tab |
| `text`, `data` | `text("title", "Length")`, `data("path", folder)` | |
| `Button` | `Button::new("copy", "Copy").hint("Ctrl+C").on_click(\|_, _, cx\| ...)`; `.with_focus(handle)`: the screen sees and gives the focus (`Quick cut`) | Enter, Space (`PRESS`) |
| `IconButton` | `IconButton::new("fav", IconName::Star, "Favorite").pressed(true)`, `.with_focus(handle)` | Enter, Space (`PRESS`) |
| `Icon` | `Icon::new(IconName::Check, theme(cx).colors.text)` | |
| `Help` | `Help::new("help-desktop", "Desktop", TIP_DESKTOP)`, `.end()`, `.center()`, `.up()`; `.with_focus(handle)`, then `window.focus(&handle, cx)` opens the tip from code (`Reads`, `HighlightsSection.svelte` line 53) | Esc hides the tip (`PRESS`) |
| `Switch` | `Switch::new("desktop", "Desktop", on).on_change(\|on, _, cx\| ...)` | Enter, Space (`PRESS`) |
| `Segmented` | `Segmented::new("source", "Source", vec![Segment::new(v, "Window")], Some(v))`; `Segment::help(tip)`: a help glyph after the cell, its own Tab stop (`Profile`, `Settings.svelte` lines 691 to 710) | arrows; the focus follows the checked cell |
| `Select` | `Select::new("fps", "Max FPS", vec![(60, "60".into())], 60).on_change(...)`, `.list()` | Up and Down open; then the keys of a menu |
| `MenuButton`, `MenuItem` | `MenuButton::new("more", "More", vec![Some(MenuItem::new("Rename", run).hint("F2")), None])`; `.select("Auto")`: the look and the keys of a select for a menu with separators (`None`), data with a detail (`.detail("AV1 · H.264")`), check marks (`.checked(..)`) and disabled items (`.disabled(true)`): Settings > Clip > GPU (`Settings.svelte` lines 805 to 824 and 556 to 565) | Up, Down, Home, End, Enter, Esc, Tab, a letter in a list; with `.select`, Up and Down open it |
| `Slider` | `Slider::new("volume", "Volume", 40).min(1).on_change(...)` | arrows 1, Page 10, Home, End; a drag follows outside the slider |
| `TextInput` | `cx.new(\|cx\| TextInput::new("Search", cx))`, then `.child(input.clone())` and `cx.subscribe(&input, ...)` (`TextInputEvent::Changed`, `Submitted` on Enter, `Cancelled` on Esc, `Blurred(text)` on the loss of the focus); `set_filter(\|text\| ..)` refuses a change whose text it refuses, `set_max_chars(24)` (graphemes, a paste is cut), `set_align_end(true)` (a number), `select_all(cx)`; `set_look(InputLook::Title, cx)` (`.input--title`, the rename of a title: `ClipCard.svelte` line 233, `Editor.svelte` line 1650), `InputLook::Bare(size_px)` (the text over the video, `Editor.svelte` line 1826: no box, bold, the color of the parent, as wide as its text), `InputLook::Line` (`.sub-edit`, `SubtitlesPanel.svelte` line 592) | the caret by grapheme, Ctrl+arrows by word, Ctrl+Backspace, Ctrl+A, Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+Z (a typed run is 1 step), Ctrl+Y, Ctrl+Shift+Z, Enter, Esc |
| `ScrollArea` | `ScrollArea::new("pane").track(&self.scroll).child(content)` | the wheel, Page Up, Page Down, Home, End |
| `ListTabs` | `ListTabs::new("lists", vec![(List::Clips, "Clips".into(), "124".into())], list)` | Left, Right |
| `InfoBar` | `InfoBar::new("f8", MarkKind::Warning, "F8 clash").detail("Medal").tip(TIP).action(button)`; `.tip_lines(notes)` for a tip of data lines | |
| `SizeBadge`, `KindTag`, `Mark`, `KeysList` | `SizeBadge::new("size", "18.4/20 MB", Some(false))`, `KindTag::new("new", "New")`, `Mark::new("m", MarkKind::Error).label("Blocks")` | |
| `hatch::Hatch` | `Hatch::new().absolute().top_0().right_0().bottom_0().w(px(40.0))`, `.clear()`, `.line(color)` | |
| `bars::ProgressBar`, `DiskBar`, `CapMeter` | `ProgressBar::new("export", "Export progress", 62.0)`, `DiskBar::new("disk", disk_bar(..), \|_, cx\| ...)`, `CapMeter::new("cap", used, cap)` | Enter, Space on `Storage` |
| `keycap::Keycap` | `Keycap::new("key", "F8").state(KeycapState::Listening)`, `.hero()`, `.dim(true)` | none: it only draws |
| `number::NumberField` | `cx.new(\|cx\| NumberField::new(NumberSpec::new("Bitrate in Mbps", "Mbps").range(1.0, Some(200.0)).fallback(20.0), 20.0, window, cx))`, then `cx.subscribe(&field, ...)` (`NumberFieldEvent::Changed`); `.step(0.005, 3)` rounds to the grid of the step, `.decimals(2)` takes `12.5` with the step 1 (the limit of the editor); `set_spec` for limits that change, `set_value` (the same value keeps the typed text) | digits, Up, Down, Enter, the keys of `TextInput` |
| `findings::Findings` | `Findings::new("pc", &findings).on_action(\|action, _, cx\| ...)`, `.no_buttons()` (the first run), `.sub()` | Enter, Space on a button |
| `update_bar::UpdateBar` | `UpdateBar::new("update", &model.read(cx).update(cx), \|_, cx\| ..., \|_, cx\| ...)`: `Install` is off while `UpdateState::installing` (`.installing(..)` changes nothing) | Enter, Space |
| `lost_bar::LostBar` | `LostBar::new("lost", view, \|game, _, cx\| ...)` with `view` from `fn8_view::highlights::lost_bar` | Enter, Space |
| `speaker_name::SpeakerName`, `SpeakerCell` | `cx.new(\|cx\| SpeakerName::new(2, "Speaker 2", window, cx))`, `.set_voices(voices, refused, cx)`, `cx.subscribe(&name, ...)` (`SpeakerNameEvent`); `SpeakerCell::new("cell", 2).unsure(true)` | Enter, Space, a double click; while typing Up, Down, Enter, Esc, Tab |
| `VirtualGrid`, `GridSection`, `GridHandle`, `Thumb`, `ThumbCache` | see below | the wheel; arrows through `GridHandle` |

A list menu (`Select::list()`) is as wide as its longest item, from 168 px up to 640 px (`--settings-max-width`).

The grid of the Library:

```rust
let sections = days.iter().map(|day| GridSection::with_header(day.clips.len())).collect();
VirtualGrid::new("grid", sections, self.cache.clone(), move |index, window, cx| card(index))
    .header(DAY_HEADER_HEIGHT, |section, _, _| day_header(section))
    .card_extra(CARD_TEXT_HEIGHT) // the card below its 16:9 picture
    .key(move |index| ElementId::from(paths[index].clone()))
    .track(&self.grid) // a GridHandle: columns() and scroll_to(index); it keeps the place
```

The grid lays out each row in the frame where it knows its width, so the first frame has the right columns and each card its final size. `ThumbCache::new(THUMB_CACHE_SIZE, &model, cx)` keeps at least 96 pictures and 2 times the cards in view, at most `THUMB_CACHE_BYTES` (64 MB) of decoded pictures out of view, never drops a picture of the current frame, and loads a picture again after `ThumbReady`. Keep 1 cache for each screen, in the view.

The theme is in `src/theme.rs`: `theme(cx).colors`, `font::BODY` and the other steps (`.type_style(font::CAPTION)`), `size::CONTROL_HEIGHT` and the other sizes, `motion::MOVE` and the other times.

## 6. The tests, the pictures and the demo

1. Each package has its own test module in `crates/fn8-app/tests/screens/` (1 test binary; the module of each package exists with 1 test that opens its slot). Add the tests of a package there only. `tests/kit.rs` and `tests/model.rs` belong to the base, `tests/kit_shared.rs` to WP-GP0K, and `tests/look.rs` and `tests/gpu_shot.rs` to WP-GP14. A test of the editor builds the window on the first clip of a mock with `common::editor_app(cx)` (`tests/common/mod.rs`: the mock, the app, the model, the window, the shared state, the path and the length of the clip, and the context; `common::editor_state(cx, &view)` gives the state of a window) and calls the methods of `EditorState`; a test of `Keep` adds a clip of the list Highlights with `MockBackend::add_listed_clip()`.
2. `scripts/low.cmd cargo test -p fn8-app` runs the tests on the test platform of GPUI. They use no GPU and open no window.
3. `tests/look.rs` checks each screen of `SCREENS` and each section of `SECTIONS`, dark and light, at 1280 x 800 and 2560 x 1440: no radius, no fill, border or underline with a hue, no visible text of more than 6 words that is not `data`, no control with no name, and no Tab stop that is no named control. It also reads each source file: no string child of more than 6 words (a literal, also on the next line, `format!(..)` and a constant of the same file), no clickable `div()` with no role, no `.rounded`, no real mic meter, no real call outside the gate. A new screen or section is checked with no edit of the test.
4. `scripts/low.cmd cargo test -p fn8-app --test gpu_shot -- --ignored` draws each route in hidden windows on the GPU and writes `scratch/gpui/<route>-<width>x<height>-<theme>.png`. It fails on a pixel with a hue, an empty picture, a radius, or a fill or a border with a hue. A screen declares each area that may have color (a thumbnail of the Library, the video, the color wheel) with `kit::picture_area()`, the last child of the `relative` element that holds the picture: both checks skip the colors inside it (a radius still fails), and the self-tests show that a red picture passes only inside its area (`a_declared_picture_area_may_have_color_and_nothing_else`). Only the visible part of an area counts (a picture scrolled under a bar frees no pixel of the bar), an area that covers more than 80 % of the window fails (`shot::area_failures`), and only a test or a picture run keeps the list (`kit::record_picture_areas`): the shipped app does no work for it (`a_picture_area_counts_its_visible_part_and_never_the_whole_window`). Only this run shows the forced open states of the gallery (`gallery::show_open_states`).
5. `scripts/low.cmd cargo test -p fn8-app --test gpu_idle -- --ignored` measures Settings while it is idle and fails above its limits (0 frames, 0 % GPU, 250 MB, 20 ms of CPU each second in a release build).
6. After each GPU run, read the System log for `nvlddmkm` events before the next one. An event stops all GPU runs.
7. The tab `Kit` of `fn8-app.exe --demo` shows first the live controls of each group, which keep their value and react, and then the forced looks under `STATES`. WP-GP0K adds the rows of the shared controls in `gallery/shared.rs`.

### 6.1 Decisions for the wave

1. The hover preview of a card of the Library (`card_preview.ts`, `Library.svelte` line 105) is the work of WP-GP5, with `fn8-player` (a dependency of the crate already), as the player of the editor is the work of WP-GP6.
2. The morph between the Library and the editor (`startScreenTransition`, `App.svelte` line 80) is no part of the wave: the screens change at once. It is open for a later package.
3. The info bar `Buffer restarts` lives in the model (`ConfigState::restarts`, `update_config_restarting`), so Settings > Clip (WP-GP9) and Games (WP-GP10) show the same notice with no shared file. It needs no change of `fn8-types`.
4. The mark `highlights.introduced` lives in the model (`first_time`): the real app keeps it in `%LOCALAPPDATA%\fn8\ui-marks.txt`, as `localStorage` kept it for the Svelte app. It needs no change of `fn8-types`.

## 7. What a screen must never do

1. Never open a visible window, and never call `Window::activate_window`. The owner opens the window.
2. Never call the app on the thread of the window (section 2, rule 1), and never make a real call outside `AppModel::real` (section 2.1).
3. Never draw its own button, switch, menu, select, slider, input or scroll bar.
4. Never use a color with a hue, a radius, a font other than `theme(cx).font`, or a size that is not a token.
5. Never show a sentence on the screen. An explanation goes into a `Help` glyph.
6. Never notify a view or start a timer while nothing changes.
7. Never add a crate to `Cargo.toml` without a contract change request. No component library.
8. Never use Direct3D video code (D3D11VA, the video processor). The player decodes on the CPU.
9. Never read or update the `AppView` in `new` or `open` (section 1, item 2).

## 8. The packages and their files

No file is in 2 rows, and no row needs a file of another row of the same wave: the controls that 2 or more screens use are the row of WP-GP0K, which runs before the screen packages. WP-GP14 runs last, after the screens.

| Order | Package | Screen files | Kit files | Test module |
|---|---|---|---|---|
| 1 | WP-GP0K Shared kit controls (done) | `gallery/shared.rs` | `kit/hatch.rs`, `kit/bars.rs`, `kit/keycap.rs`, `kit/number.rs`, `kit/findings.rs`, `kit/update_bar.rs`, `kit/lost_bar.rs`, `kit/speaker_name.rs` | `tests/kit_shared.rs` |
| 2 | WP-GP5 Library | `screens/library/*` | `kit/card.rs` | `tests/screens/library.rs` |
| 2 | WP-GP6 Editor: player, timeline, layout, keys, text items | `screens/editor/mod.rs`, `screens/editor/timeline.rs`, `screens/editor/video_texts.rs` | none | `tests/screens/editor.rs` |
| 2 | WP-GP7 Editor: tab Export, Keep and Copy | `screens/editor/panel.rs`, `screens/editor/save.rs` | none | `tests/screens/editor_export.rs` |
| 2 | WP-GP8 Editor: subtitles, speakers, subtitles over the video | `screens/editor/subtitles.rs`, `screens/editor/speakers.rs`, `screens/editor/video_subs.rs` | `kit/wheel.rs` | `tests/screens/editor_subtitles.rs` |
| 2 | WP-GP9 Settings: Clip, Audio, Save | `screens/settings/{clip,audio,save}.rs` | `kit/level.rs`, the key recorder in a new file `kit/key_recorder.rs` | `tests/screens/settings_clip_audio_save.rs` |
| 2 | WP-GP10 Settings: Storage, Games, Highlights | `screens/settings/{storage,games,highlights}.rs` | none | `tests/screens/settings_storage_games_highlights.rs` |
| 2 | WP-GP11 Settings: Subtitles, PC check, App | `screens/settings/{subtitles,pc_check,app}.rs` | none | `tests/screens/settings_subtitles_pc_check_app.rs` |
| 2 | WP-GP12 First run | `screens/first_run.rs` | none | `tests/screens/first_run.rs` |
| 2 | WP-GP13 Export queue | `shell/queue.rs` | none | `tests/screens/queue.rs` |
| 3 | WP-GP14 Look checks for each screen and state | `tests/gpu_shot.rs`, `tests/look.rs` | none | none |

The shared state of the editor (`screens/editor/state.rs`) and the parts of the model (`src/model.rs`, `src/model/shared.rs`) belong to no row: they have each value and each call of sections 2 and 3, and a package that still needs a change of them asks the integrator in its report (the exact change and the reason). `kit/key_recorder.rs` gets its `pub mod` line in `kit/mod.rs` from WP-GP9, the only line that WP-GP9 adds there.

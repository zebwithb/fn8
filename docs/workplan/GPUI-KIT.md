# The GPUI kit: the contract for the screen packages

Read `docs/workplan/COMMON.md` and `docs/workplan/GPUI.md` first. This file tells a screen package how to fill its part of the GPUI app (`crates/fn8-app`). The base gives the theme, the controls, the window, the state of the app and the checks of the look. WP-GP0F made each file of phase 1 with an empty slot, and WP-GP0G gave the slots the shared state that 2 or more packages need, so a package edits only its own files. A screen uses the kit and adds nothing of its own that the kit already has.

## 1. How a package fills its slot

Each screen, each section of Settings, each part of the editor and the queue popup is a view in its own file. The file exists already, with its doc comment and a view that draws nothing (a screen shows its title only). Its line in the list of the shell is there too. A package changes only the files of its row in section 7.

1. A screen implements `shell::Screen`: `new(model, app, focus, window, cx)` builds the view once, `open(route, window, cx)` gets each route that opens it, and `left(window, cx)` tells it that the user went to another screen (stop a player or a meter there). The screen draws its root with `shell::screen_root("Library", &self.focus)`: the shell gives that handle the focus each time the screen opens, so the keys reach the screen and the shell after each change of the screen.
2. `new` and `open` run inside an update of the `AppView`: a read or an update of `app` there panics. Set the status data and the keys through the model (item 6), and defer a navigation with `cx.defer`.
3. A section of Settings implements `screens::settings::Section`. Settings builds it the first time that the user opens it and keeps it. Draw 1 `row(id, name, tip, control, cx)` for each setting; `screens/settings/capture.rs` is the pattern. `shown(true or false, window, cx)` tells the section that it shows or hides (another section, or the user left Settings): a mic meter runs only while its section shows. `order(SectionOrder::Test or Change, window, cx)` gives the section the order of a route (`Route::Settings { section, test, change }`) once for each route, also when the section exists already. The save key, its test and its change are in the section `Save` (`Settings.svelte`, line 121).
4. A part of the editor implements `screens::editor::EditorPart`: `new(model, app, state, window, cx)`. Section 3 has the shared state of the editor. The layout of `screens/editor/mod.rs` belongs to WP-GP6.
5. Open another screen with a typed route: `app.update(cx, |app, cx| app.navigate(Route::Editor { path }, window, cx))`, outside `new` and `open`. The routes are `Library`, `Editor { path }`, `Settings { section, test, change }`, `Setup { step }` and `Kit` (the demo only).
6. The shell draws the top bar, the status bar, the Keys list, the queue popup and the snackbar. A screen sets its data item of the status bar with `model.update(cx, |m, cx| m.set_screen_data(ScreenId::Library, Some(text), cx))`, and a Keys list that depends on its state with `m.set_screen_keys(...)`. Both work in `new`, and an equal value notifies nobody. The Keys list of the entry (`ScreenEntry::keys`) is the default; an empty list means no Queue and no Keys button (the first run).
7. A control that 2 or more packages need is a kit file of WP-GP0K (section 7). A package uses it from there (`kit::hatch::Hatch`) and asks the integrator for a change of it.

## 2. How to read state and call the app

`AppModel` (`src/model.rs`) holds the state that more than one screen reads, in parts. Each part notifies only when its value changes, so an export percent step draws only the views that observe the jobs.

| Part (`PartKind`) | Value | Read by |
|---|---|---|
| `Status` | the recorder status and `Restarting` | the top bar, the Library, Settings |
| `Config` | the config and `Settings not saved` | each screen |
| `Jobs` | the jobs of the export queue | the queue, the Library, the editor |
| `Snack`, `Popups` | the snackbar, the Keys list and the queue | the shell |
| `Update` | the found update, the state of the last check, the download of `Install` | WP-GP5 (update bar), WP-GP11 (Settings > App) |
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
| Call the app (the backend) | `let task = model.read(cx).call(cx, \|app\| app.list_gpus());` then `cx.spawn(async move \|this, cx\| { let r = task.await; ... })` |
| Call the real PC (section 2.1) | `model.update(cx, \|m, cx\| m.real(RealCall::OpenLogFolder, cx, \|app\| app.open_log_folder()))`: a task, or `None` in the demo |
| A picker, a drag of files | `m.choose_folder(start, window, cx)`, `m.choose_program(window, cx)`, `m.drag_out(paths, window, cx)` |
| The update, the PC check | `m.check_update_now(cx)`, `m.install(online, cx)`, `m.run_pc_check(cx)` |
| Prev and Next of the editor | `m.open_clip_from_list(path, order, cx)` in the Library, `m.step_clip(Step::Next, cx)` in the editor |
| Show an error or a message | `m.fail(&error, cx)` (`Failed` or `Not running`); `m.show_snack(Snack::new(Some(IconName::Check), "Copied"), cx)` |
| Get an event of the recorder or the queue | `cx.subscribe(&model, \|this, _, event: &AppEvent, cx\| ...)`, then match `AppEvent::Ui(UiEvent::...)` |
| The level of the microphone | `model.read(cx).watch_mic(true, cx)`: the app reads the window state itself |

The rules:

1. Each call of the app runs through `AppModel::call` or `AppModel::real`, on the background executor. No screen gets the backend on the thread of the window: a slow disk then freezes the window.
2. `update_config` shows the change at once. 1 write runs at a time, and the newest change replaces the one that waits, so a drag of a slider gives few writes. A reply changes the shown config only when no newer local change exists, so a value never jumps back. A failed write sets `config_not_saved`. A close of the window writes the newest config before the app ends.
3. A status reply that is older than the shown status changes nothing, and 1 buffer mode request runs at a time. The status poll runs only while the recorder is absent.
4. Notify a view only when its value changes. An idle window draws 0 frames.
5. The texts and the rules of a screen with no window are in `fn8-view`. Take them from there; do not copy a rule into `fn8-app`.
6. Each app that is not the real one (a test, a picture, `--demo`) comes from `model::quiet_app`: its mic meter opens no microphone. A source check fails on `AppState::new` outside the real start.
7. The automatic update check at the start and each hour belongs to the shell (`AppModel::start_update_checks`, the rules of `fn8_view::update_check`). It never runs in the demo.

### 2.1 The calls that reach the real PC

Most calls of `fn8_ui::AppState` go to the backend, and a test, a picture and `--demo` have the mock backend. The calls of `model::RealCall` do not: the updater (`check_update`, `install_update`, `cancel_update`), a sound (`play_save_sound`), File Explorer and other programs (`open_config`, `open_log_folder`, `open_windows_settings`, `start_recorder`), the files of the user (`log_folder`, `export_logs`), the programs and the folders of the PC (`running_programs`, `pc_check`, `scan_games`, `game_programs`, `check_game_folder`), the pickers and the drag-out. A screen makes each of them through `AppModel::real` with its `RealCall` (or the window methods above). A quiet model runs none of them and shows the snackbar `Not in demo` with the name of the action, so no screen can start the real updater from the demo.

Two tests guard the rule. `tests/model.rs` (`each_call_of_the_app_that_reaches_the_pc_is_gated`) reads `crates/fn8-ui/src/app.rs` and fails on a public method of `AppState` that reaches the PC and is neither a `RealCall` nor in `model::REAL_READS` (the reads that change and show nothing: the font names, the version file). The source check of `tests/look.rs` fails on a file that calls the method of a `RealCall` with no `RealCall::<name>` in it. A reviewer checks a call through a variable or a helper of another file by hand.

## 3. The shared state of the editor

3 packages build the editor in parallel: WP-GP6 (the player and the timeline), WP-GP7 (the export panel and the save) and WP-GP8 (the subtitles and the speakers). The values that 2 or more of them read or write are in 1 entity, `screens::editor::EditorState` (`screens/editor/state.rs`), which each part gets in `EditorPart::new`.

| Value | Read | Change |
|---|---|---|
| The clip: its path, its facts, its tracks | `path()`, `clip()`, `duration_ms()`, `tracks()` | the editor screen (`open`, `set_clip`) |
| The edits and their undo and redo steps | `edits()`, `can_undo()`, `can_redo()` | `commit(next, key, cx)`, `undo(cx)`, `redo(cx)` |
| The playhead, play and pause, the seek order | `playhead_ms()`, `playing()`, `seeks()` | `seek(ms, cx)`, `set_playing(on, cx)`, `set_playhead(ms, cx)` (the player) |
| The open workspace | `workspace()` (`Export`, `Subtitles`) | `set_workspace(w, cx)` |
| The selection | `selection()` (`None`, `Text(i)`, `Line(i)`) | `select(s, cx)` |
| The lanes of the speakers | `lanes()` | `set_lanes(l, cx)` |

The rules:

1. An edit is a new `ClipEdits` from a rule of `fn8_view` (`edits`, `subtitles`, `speakers`), given to `commit`. 1 commit is 1 undo step; commits with the same key in 800 ms (a drag, a slider, typing) make 1 step. Undo and Redo keep the selected line by its words and its track.
2. Each method notifies and sends 1 `EditorEvent`: subscribe to the state (`cx.subscribe(&state, ...)`) to hear the change of another part, for example `EditorEvent::Seek(ms)` in the player.
3. The state stores the edits with the clip 400 ms after the last change (`SAVE_DELAY`), as the Svelte app does.
4. The player (`fn8-player`, a dependency of the crate already) is the work of WP-GP6. The state holds the order, not the player. Leaving the editor sets `playing` to false.

## 4. The rules of the kit

**State keys.** A control keeps its state (its focus, an open menu, a drag) under its ID and the IDs of its ancestors. The ID must be unique in the nearest ancestor that has an ID. A control in a list item shares its state with the other items unless each item has its own ID. `VirtualGrid` gives each cell an ID (`.key(...)`, for example from the path of the clip) and each header row; a list that a screen draws itself gives each row `div().id(...)`.

**Kept and cached views.** The shell keeps the view of each screen, but GPUI drops the element state of an element that is not drawn: a `ScrollArea` with no `.track(..)` and a `VirtualGrid` with no `.track(..)` start at the top after another screen showed. Keep each scroll handle that must outlive a change of the screen in the view (`ScrollArea::track`, `VirtualGrid::track`); the tab `Kit` and Settings do (`a_kept_screen_keeps_its_scroll_position`). A screen is a cached view: a notify of an entity that is no view (a cache, a part of the state) does not draw it again. Observe that entity in the screen; the picture cache notifies each view that drew its grid itself (`a_picture_that_arrives_later_shows_in_a_cached_view`).

**Keys.** A control that takes keys for itself sets the key context `kit::KEY_CAPTURE` (the menu does; the key recorder of WP-GP9 must). The bindings of the shell and Tab of the kit exclude that context, so `q`, `?`, Esc and Tab reach the control first. A text input has the context `TextInput`: the plain keys of the shell skip it and Tab moves the focus. A menu closes on Tab, Esc and a press outside; the focus goes back to its opener, and a preview ends. Esc on a help glyph hides its tip first; the next Esc goes on (it closes the Keys list).

**The keys of a screen.** A plain key of a screen (`F`, `Del`, Space, `J`) is an action with a binding in the context `shell::screen_keys("Library")` (`Library && !TextInput && !KeyCapture`), handled with `.on_action(cx.listener(...))` on the root of `screen_root`. It reaches the screen only while no text input and no menu has the focus. A key with Ctrl (Ctrl+C) uses the context `Library && !KeyCapture`.

**Motion.** The kit follows `design/v2/spec.md` section 23 with the times of `fn8_view::motion`: the pill of a switch and of a segmented control slides (150 ms), a menu opens and closes with a shutter, the snackbar slides in and out. `kit::motion_on(cx)` is false when `ui.motion` is off or Windows reduces motion; then each change is instant. Use `gpui::AnimationExt::with_animation` for a new motion: it asks for frames only while it runs, so a motion that ended draws no frame. Keep the element path of a control the same while its motion runs and after it, or a press during the motion and its release after it is no click. The tests run the menu, the select and the snackbar with motion on too.

**Scroll.** `ScrollArea` scrolls a control that Tab focused into view, and takes Page Up, Page Down, Home and End when the focused control does not use them. The wheel moves the innermost area (a scroll area, a grid, a list menu) while it can move; at its end the area around it moves.

**Popups.** A popup that covers controls (a menu, the Keys list, the queue, the snackbar) calls `.occlude()`, so the pointer on it reaches no control below it.

## 5. The kit API

Each control is in `crates/fn8-app/src/kit`. Each one has a name for a screen reader, works with a click, with Tab and with its keys, and shows the focus ring after keyboard input. A callback gets `(&value, &mut Window, &mut App)`. `.look(Look::Hover)` and the other looks are for the gallery only.

| Control | Example | Keys |
|---|---|---|
| `kit::root` | `kit::root("app", window, cx).child(...)` | Tab, Shift+Tab |
| `text`, `data` | `text("title", "Length")`, `data("path", folder)` | |
| `Button` | `Button::new("copy", "Copy").hint("Ctrl+C").on_click(\|_, _, cx\| ...)` | Enter, Space |
| `IconButton` | `IconButton::new("fav", IconName::Star, "Favorite").pressed(true)` | Enter, Space |
| `Icon` | `Icon::new(IconName::Check, theme(cx).colors.text)` | |
| `Help` | `Help::new("help-desktop", "Desktop", TIP_DESKTOP)`, `.end()`, `.center()`, `.up()` | Esc hides the tip |
| `Switch` | `Switch::new("desktop", "Desktop", on).on_change(\|on, _, cx\| ...)` | Enter, Space |
| `Segmented` | `Segmented::new("source", "Source", vec![Segment::new(v, "Window")], Some(v))` | arrows; the focus follows the checked cell |
| `Select` | `Select::new("fps", "Max FPS", vec![(60, "60".into())], 60).on_change(...)`, `.list()` | Up and Down open; then the keys of a menu |
| `MenuButton`, `MenuItem` | `MenuButton::new("more", "More", vec![Some(MenuItem::new("Rename", run).hint("F2")), None])` | Up, Down, Home, End, Enter, Esc, Tab, a letter in a list |
| `Slider` | `Slider::new("volume", "Volume", 40).min(1).on_change(...)` | arrows 1, Page 10, Home, End; a drag follows outside the slider |
| `TextInput` | `cx.new(\|cx\| TextInput::new("Search", cx))`, then `.child(input.clone())` and `cx.subscribe(&input, ...)` | the caret by grapheme, Ctrl+arrows by word, Ctrl+Backspace, Ctrl+A, Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+Z (a typed run is 1 step), Ctrl+Y, Ctrl+Shift+Z, Enter |
| `ScrollArea` | `ScrollArea::new("pane").track(&self.scroll).child(content)` | the wheel, Page Up, Page Down, Home, End |
| `ListTabs` | `ListTabs::new("lists", vec![(List::Clips, "Clips".into(), "124".into())], list)` | Left, Right |
| `InfoBar` | `InfoBar::new("f8", MarkKind::Warning, "F8 clash").detail("Medal").tip(TIP).action(button)` | |
| `SizeBadge`, `KindTag`, `Mark`, `KeysList` | `SizeBadge::new("size", "18.4/20 MB", Some(false))`, `KindTag::new("new", "New")` | |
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

The grid lays out each row in the frame where it knows its width, so the first frame has the right columns and each card its final size. `ThumbCache::new(THUMB_CACHE_SIZE, &model, cx)` keeps at least 96 pictures and 2 times the cards in view, at most `THUMB_CACHE_BYTES` (160 MB) of decoded pictures out of view, never drops a picture of the current frame, and loads a picture again after `ThumbReady`. Keep 1 cache for each screen, in the view.

The theme is in `src/theme.rs`: `theme(cx).colors`, `font::BODY` and the other steps (`.type_style(font::CAPTION)`), `size::CONTROL_HEIGHT` and the other sizes, `motion::MOVE` and the other times.

## 6. The tests, the pictures and the demo

1. Each package has its own test module in `crates/fn8-app/tests/screens/` (1 test binary; the module of each package exists with 1 test that opens its slot). Add the tests of a package there only. `tests/kit.rs`, `tests/model.rs` and `tests/look.rs` belong to the base, to WP-GP0K and to WP-GP14.
2. `scripts/low.cmd cargo test -p fn8-app` runs the tests on the test platform of GPUI. They use no GPU and open no window.
3. `tests/look.rs` checks each screen of `SCREENS` and each section of `SECTIONS`, dark and light, at 1280 x 800 and 2560 x 1440: no radius, no fill, border or underline with a hue, no visible text of more than 6 words that is not `data`, no control with no name, and no Tab stop that is no named control. It also reads each source file: no string child of more than 6 words (a literal, also on the next line, `format!(..)` and a constant of the same file), no clickable `div()` with no role, no `.rounded`, no real mic meter, no real call outside the gate. A new screen or section is checked with no edit of the test.
4. `scripts/low.cmd cargo test -p fn8-app --test gpu_shot -- --ignored` draws each route in hidden windows on the GPU and writes `scratch/gpui/<route>-<width>x<height>-<theme>.png`. It fails on a pixel with a hue, an empty picture, a radius, or a fill or a border with a hue. Allowed color areas (the video, the color wheel) need a change of that test by WP-GP14. Only this run shows the forced open states of the gallery (`gallery::show_open_states`).
5. `scripts/low.cmd cargo test -p fn8-app --test gpu_idle -- --ignored` measures Settings while it is idle and fails above its limits (0 frames, 0 % GPU, 250 MB, 20 ms of CPU each second in a release build).
6. After each GPU run, read the System log for `nvlddmkm` events before the next one. An event stops all GPU runs.
7. The tab `Kit` of `fn8-app.exe --demo` shows first the live controls of each group, which keep their value and react, and then the forced looks under `STATES`. WP-GP0K adds the rows of the shared controls in `gallery/shared.rs`.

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
| 1 | WP-GP0K Shared kit controls | `gallery/shared.rs` | `kit/hatch.rs`, `kit/bars.rs`, `kit/keycap.rs`, `kit/number.rs`, `kit/findings.rs`, `kit/update_bar.rs`, `kit/lost_bar.rs`, `kit/speaker_name.rs` | `tests/kit.rs` (its own tests at the end) |
| 2 | WP-GP5 Library | `screens/library/*` | `kit/card.rs` | `tests/screens/library.rs` |
| 2 | WP-GP6 Editor: player and timeline | `screens/editor/mod.rs`, `screens/editor/timeline.rs` | none | `tests/screens/editor.rs` |
| 2 | WP-GP7 Editor: export panel and save | `screens/editor/panel.rs`, `screens/editor/save.rs` | none | `tests/screens/editor_export.rs` |
| 2 | WP-GP8 Editor: subtitles and speakers | `screens/editor/subtitles.rs`, `screens/editor/speakers.rs` | `kit/wheel.rs` | `tests/screens/editor_subtitles.rs` |
| 2 | WP-GP9 Settings: Clip, Audio, Save | `screens/settings/{clip,audio,save}.rs` | `kit/level.rs`, the key recorder in a new file `kit/key_recorder.rs` | `tests/screens/settings_clip_audio_save.rs` |
| 2 | WP-GP10 Settings: Storage, Games, Highlights | `screens/settings/{storage,games,highlights}.rs` | none | `tests/screens/settings_storage_games_highlights.rs` |
| 2 | WP-GP11 Settings: Subtitles, PC check, App | `screens/settings/{subtitles,pc_check,app}.rs` | none | `tests/screens/settings_subtitles_pc_check_app.rs` |
| 2 | WP-GP12 First run | `screens/first_run.rs` | none | `tests/screens/first_run.rs` |
| 2 | WP-GP13 Export queue | `shell/queue.rs` | none | `tests/screens/queue.rs` |
| 3 | WP-GP14 Look checks for each screen and state | `tests/gpu_shot.rs`, `tests/look.rs` | none | none |

The shared state of the editor (`screens/editor/state.rs`) and the parts of the model (`src/model.rs`, `src/model/shared.rs`) belong to no row: a package that needs a change of them asks the integrator. `kit/key_recorder.rs` gets its `pub mod` line in `kit/mod.rs` from WP-GP9, the only line that WP-GP9 adds there.

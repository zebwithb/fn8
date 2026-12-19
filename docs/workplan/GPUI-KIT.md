# The GPUI kit: the contract for the screen packages

Read `docs/workplan/COMMON.md` and `docs/workplan/GPUI.md` first. This file tells a screen package how to fill its part of the GPUI app (`crates/fn8-app`). The base gives the theme, the controls, the window, the state of the app and the checks of the look. WP-GP0F made each file of phase 1 with an empty slot, so a package edits only its own files. A screen uses the kit and adds nothing of its own that the kit already has.

## 1. How a package fills its slot

Each screen, each section of Settings, each part of the editor and the queue popup is a view in its own file. The file exists already, with its doc comment and a view that draws nothing (a screen shows its title only). Its line in the list of the shell is there too. A package changes only the files of its row in section 7.

1. A screen implements `shell::Screen`: `new(model, app, window, cx)` builds the view once, and `open(route, window, cx)` gets each route that opens it. The shell keeps the view: going back to a screen keeps its scroll position, its selection, its search and its picture cache. `open` must not update the `AppView`; the shell is in its own update then.
2. A section of Settings implements `screens::settings::Section`. Settings builds it the first time that the user opens it and keeps it. Draw 1 `row(id, name, tip, control, cx)` for each setting. `screens/settings/capture.rs` is the pattern: it observes the config and draws its rows.
3. A part of the editor implements `screens::editor::EditorPart`. It gets the model and the clip of the editor (`Entity<EditorClip>`); observe the clip to follow a new route. The layout of `screens/editor/mod.rs` belongs to WP-GP6.
4. Open another screen with a typed route: `app.update(cx, |app, cx| app.navigate(Route::Editor { path }, window, cx))`. The routes are `Library`, `Editor { path }`, `Settings { section, test, change }`, `Setup { step }` and `Kit` (the demo only).
5. The shell draws the top bar, the status bar, the Keys list, the queue popup and the snackbar. A screen sets its data item of the status bar with `app.set_status_data(ScreenId::Library, Some(text), cx)`, and a Keys list that depends on its state with `app.set_keys(...)`. The Keys list of the entry (`ScreenEntry::keys`) is the default; an empty list means no Queue and no Keys button (the first run).
6. A control that another package also needs goes into the kit file of its row (section 7), as `pub` items. The other package uses it from there (`kit::hatch::Hatch`).

## 2. How to read state and call the app

`AppModel` (`src/model.rs`) holds the state that more than one screen reads, in 5 parts: the status, the config, the jobs of the export queue, the snackbar and the popups. A part notifies only when its value changes, so an export percent step draws only the views that observe the jobs.

| Need | Call |
|---|---|
| Read the status, the config, the jobs | `model.read(cx).status(cx)`, `.config(cx)`, `.jobs(cx)` |
| Draw again after a change of 1 part | `AppModel::observe(&model, PartKind::Config, cx, \|_, cx\| cx.notify())` once, in `new` |
| Change the config | `model.update(cx, \|m, cx\| m.update_config(\|c\| c.capture.desktop = on, cx))` |
| Call the app | `let task = model.read(cx).call(cx, \|app\| app.list_gpus());` then `cx.spawn(async move \|this, cx\| { let r = task.await; ... })` |
| Show an error | `model.update(cx, \|m, cx\| m.fail(&error, cx))` (the snackbar `Failed` or `Not running`) |
| Show a message | `m.show_snack(Snack::new(Some(IconName::Check), "Copied"), cx)`; `Snack` has `tag` and `badge` |
| Get an event of the recorder or the queue | `cx.subscribe(&model, \|this, _, event: &AppEvent, cx\| ...)`, then match `AppEvent::Ui(UiEvent::...)` |
| The level of the microphone | `model.read(cx).watch_mic(true, cx)`: the app reads the window state itself |

The rules:

1. Each call of the app runs through `AppModel::call`, on the background executor. No screen gets the backend on the thread of the window: a slow disk then freezes the window.
2. `update_config` shows the change at once. 1 write runs at a time, and the newest change replaces the one that waits, so a drag of a slider gives few writes. A reply changes the shown config only when no newer local change exists, so a value never jumps back. A failed write sets `config_not_saved`.
3. A status reply that is older than the shown status changes nothing, and 1 buffer mode request runs at a time.
4. Notify a view only when its value changes. An idle window draws 0 frames.
5. The texts and the rules of a screen with no window are in `fn8-view`. Take them from there; do not copy a rule into `fn8-app`.
6. Each app that is not the real one (a test, a picture, `--demo`) comes from `model::quiet_app`: its mic meter opens no microphone. A source check fails on `AppState::new` outside the real start.

## 3. The rules of the kit

**State keys.** A control keeps its state (its focus, an open menu, a drag) under its ID and the IDs of its ancestors. The ID must be unique in the nearest ancestor that has an ID. A control in a list item shares its state with the other items unless each item has its own ID. `VirtualGrid` gives each cell an ID (`.key(...)`, for example from the path of the clip); a list that a screen draws itself gives each row `div().id(...)`.

**Keys.** A control that takes keys for itself sets the key context `kit::KEY_CAPTURE` (the menu does; the key recorder of WP-GP9 must). The bindings of the shell and Tab of the kit exclude that context, so `q`, `?`, Esc and Tab reach the control first. A text input has the context `TextInput`: the plain keys of the shell skip it and Tab moves the focus. A menu closes on Tab, Esc and a press outside; the focus goes back to its opener, and a preview ends.

**Motion.** The kit follows `design/v2/spec.md` section 23 with the times of `fn8_view::motion`: the pill of a switch and of a segmented control slides (150 ms), a menu opens and closes with a shutter, the snackbar slides in and out. `kit::motion_on(cx)` is false when `ui.motion` is off or Windows reduces motion; then each change is instant. Use `gpui::AnimationExt::with_animation` for a new motion: it asks for frames only while it runs, so a motion that ended draws no frame.

**Scroll.** `ScrollArea` scrolls a control that Tab focused into view, and takes Page Up, Page Down, Home and End when the focused control does not use them.

## 4. The kit API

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
| `TextInput` | `cx.new(\|cx\| TextInput::new("Search", cx))`, then `.child(input.clone())` and `cx.subscribe(&input, ...)` | the caret by grapheme, Ctrl+arrows by word, Ctrl+Backspace, Ctrl+A, Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+Z, Enter |
| `ScrollArea` | `ScrollArea::new("pane").child(content)` | the wheel, Page Up, Page Down, Home, End |
| `ListTabs` | `ListTabs::new("lists", vec![(List::Clips, "Clips".into(), "124".into())], list)` | Left, Right |
| `InfoBar` | `InfoBar::new("f8", MarkKind::Warning, "F8 clash").detail("Medal").tip(TIP).action(button)` | |
| `SizeBadge`, `KindTag`, `Mark`, `KeysList` | `SizeBadge::new("size", "18.4/20 MB", Some(false))`, `KindTag::new("new", "New")` | |
| `VirtualGrid`, `GridSection`, `GridHandle`, `Thumb`, `ThumbCache` | see below | the wheel; arrows through `GridHandle` |

The grid of the Library:

```rust
let sections = days.iter().map(|day| GridSection::with_header(day.clips.len())).collect();
VirtualGrid::new("grid", sections, self.cache.clone(), move |index, window, cx| card(index))
    .header(DAY_HEADER_HEIGHT, |section, _, _| day_header(section))
    .card_extra(CARD_TEXT_HEIGHT) // the card below its 16:9 picture
    .key(move |index| ElementId::from(paths[index].clone()))
    .track(&self.grid) // a GridHandle: columns() and scroll_to(index) for the arrow keys
```

The grid lays out each row in the frame where it knows its width, so the first frame has the right columns and each card its final size. `ThumbCache::new(THUMB_CACHE_SIZE, &model, cx)` keeps at least 96 pictures and 2 times the cards in view, never drops a picture of the current frame, and loads a picture again after `ThumbReady`. Keep 1 cache for each screen, in the view.

The theme is in `src/theme.rs`: `theme(cx).colors`, `font::BODY` and the other steps (`.type_style(font::CAPTION)`), `size::CONTROL_HEIGHT` and the other sizes, `motion::MOVE` and the other times.

## 5. The tests and the pictures

1. Each package has its own test module in `crates/fn8-app/tests/screens/` (1 test binary; the module of each package exists with 1 test that opens its slot). Add the tests of a package there only. `tests/kit.rs`, `tests/model.rs` and `tests/look.rs` belong to the base and to WP-GP14.
2. `scripts/low.cmd cargo test -p fn8-app` runs the tests on the test platform of GPUI. They use no GPU and open no window.
3. `tests/look.rs` checks each screen of `SCREENS` and each section of `SECTIONS`, dark and light, at 1280 x 800 and 2560 x 1440: no radius, no fill, border or underline with a hue, no visible text of more than 6 words that is not `data`, no control with no name, and no Tab stop that is no named control. It also reads each source file: no string child of more than 6 words, no `.rounded`, no real mic meter. A new screen or section is checked with no edit of the test.
4. `scripts/low.cmd cargo test -p fn8-app --test gpu_shot -- --ignored` draws each route in hidden windows on the GPU and writes `scratch/gpui/<route>-<width>x<height>-<theme>.png`. It fails on a pixel with a hue, an empty picture, a radius, or a fill or a border with a hue. Allowed color areas (the video, the color wheel) need a change of that test by WP-GP14.
5. `scripts/low.cmd cargo test -p fn8-app --test gpu_idle -- --ignored` measures Settings while it is idle and fails above its limits.
6. After each GPU run, read the System log for `nvlddmkm` events before the next one. An event stops all GPU runs.

## 6. What a screen must never do

1. Never open a visible window, and never call `Window::activate_window`. The owner opens the window.
2. Never call the app on the thread of the window (section 2, rule 1).
3. Never draw its own button, switch, menu, select, slider, input or scroll bar.
4. Never use a color with a hue, a radius, a font other than `theme(cx).font`, or a size that is not a token.
5. Never show a sentence on the screen. An explanation goes into a `Help` glyph.
6. Never notify a view or start a timer while nothing changes.
7. Never add a crate to `Cargo.toml` without a contract change request. No component library.
8. Never use Direct3D video code (D3D11VA, the video processor). The player decodes on the CPU.

## 7. The packages of phase 1 and their files

No file is in 2 rows. The kit files of a row are empty modules until that package fills them.

| Package | Screen files | Kit files | Test module |
|---|---|---|---|
| WP-GP5 Library | `screens/library/*` | `kit/card.rs` | `tests/screens/library.rs` |
| WP-GP6 Editor: player and timeline | `screens/editor/mod.rs`, `screens/editor/timeline.rs` | `kit/hatch.rs` | `tests/screens/editor.rs` |
| WP-GP7 Editor: export panel and save | `screens/editor/panel.rs`, `screens/editor/save.rs` | none (uses `kit::hatch`) | `tests/screens/editor_export.rs` |
| WP-GP8 Editor: subtitles and speakers | `screens/editor/subtitles.rs`, `screens/editor/speakers.rs` | `kit/wheel.rs` | `tests/screens/editor_subtitles.rs` |
| WP-GP9 Settings: Clip, Audio, Save | `screens/settings/{clip,audio,save}.rs` | `kit/keycap.rs`, `kit/level.rs`, `kit/number.rs` | `tests/screens/settings_clip_audio_save.rs` |
| WP-GP10 Settings: Storage, Games, Highlights | `screens/settings/{storage,games,highlights}.rs` | `kit/bars.rs` | `tests/screens/settings_storage_games_highlights.rs` |
| WP-GP11 Settings: Subtitles, PC check, App | `screens/settings/{subtitles,pc_check,app}.rs` | `kit/findings.rs` | `tests/screens/settings_subtitles_pc_check_app.rs` |
| WP-GP12 First run | `screens/first_run.rs` | none (uses `kit::keycap`) | `tests/screens/first_run.rs` |
| WP-GP13 Export queue | `shell/queue.rs` | none | `tests/screens/queue.rs` |
| WP-GP14 Look checks for each screen and state | `tests/gpu_shot.rs`, `tests/look.rs` | none | none |

A package that needs a control of another row of the same wave waits for it, or asks the integrator.

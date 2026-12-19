# The GPUI kit: the contract for the screen packages

Read `docs/workplan/COMMON.md` and `docs/workplan/GPUI.md` first. This file tells a screen package how to build its screen on the base of WP-GP0 (`crates/fn8-app`). The base gives the theme, the controls, the window, the state of the app, and the checks of the look. A screen uses them and adds nothing of its own that the kit already has.

## 1. How to add a screen

A screen is a GPUI view in its own file under `crates/fn8-app/src/screens/`. Settings (`screens/settings/`) is the pattern.

1. Make the file, for example `screens/library.rs`, with a view `LibraryView` and a `pub const ENTRY: ScreenEntry`.
2. Give the entry an ID (`"library"`), the word of its tab (`Some("Library")`, or `None` for the editor and the first run), its key hint (`Some("Ctrl+1")`), and a `build` function. `build` gets the model, the argument of the route (a section, the path of a clip) and the window view, and returns `cx.new(...).into()`.
3. Add 1 line `pub mod library;` to `screens/mod.rs`.
4. Add 1 line `screens::library::ENTRY,` to `SCREENS` in `shell/mod.rs`. The order of the list is the order of the tabs.
5. Draw `StatusBar::new(model, "Library")` at the bottom of the screen, with one data item (`.data(...)`).
6. Open another screen with `app.update(cx, |app, cx| app.navigate("editor", Some(path.into()), window, cx))`.

A section of Settings joins the same way. Write a function `rows(model, window, cx) -> Vec<AnyElement>` in `screens/settings/<section>.rs`, with one `row(id, name, tip, control, cx)` for each setting, add `mod <section>;`, and change `None` to `Some(<section>::rows)` in `SECTIONS`. `screens/settings/capture.rs` is the pattern.

## 2. How to read state and call the backend

`AppModel` (`src/model.rs`) is the state that more than one screen reads. A screen keeps `Entity<AppModel>`.

| Need | Call |
|---|---|
| Read the status, the config, the jobs | `model.read(cx).status()`, `.config()`, `.jobs()` |
| Draw again after a change | `cx.observe(&model, \|_, _, cx\| cx.notify())` once, in the constructor |
| Change the config | `model.update(cx, \|m, cx\| m.update_config(\|c\| c.capture.desktop = on, cx))` |
| Call any other backend function | `let task = model.read(cx).call(cx, \|b\| b.list_gpus());` then `cx.spawn(async move \|this, cx\| { let r = task.await; ... })` |
| Show an error | `model.update(cx, \|m, cx\| m.fail(&error, cx))` (the snackbar `Failed` or `Not running`) |
| Show a message | `m.show_snack(Snack::new(Some(IconName::Check), "Copied"), cx)` |
| Get an event of the recorder or the queue | `cx.subscribe(&model, \|this, _, event: &UiEvent, cx\| ...)` |
| Ask for a buffer mode | `m.set_buffer_mode(BufferMode::On, cx)` |

The rules:

1. A backend call runs only through `AppModel::call`, on the background executor. Never call `Backend` on the thread of the window: a slow disk then freezes the window.
2. `update_config` shows the change at once and writes it in the background, one write after the other. A failed write reads the config again and sets `config_not_saved()`; Settings then shows the info bar `Settings not saved`.
3. The model notifies only when a value changes. Do the same in a screen: an idle window must draw 0 frames.
4. The texts and rules of a screen with no window (`ui/src/lib/*.ts`) are in `fn8-view` (WP-GP3, WP-GP4). Take them from there. Do not copy a rule into `fn8-app`.

## 3. The kit API

Each control is in `crates/fn8-app/src/kit`. Each one takes an `ElementId` that is unique among its siblings, has a name for a screen reader, works with a click, with Tab and with its keys, and shows the focus ring after keyboard input. A callback gets `(&value, &mut Window, &mut App)`. `.look(Look::Hover)` and the other looks are for the gallery only.

| Control | Example | Keys |
|---|---|---|
| `kit::root` | `kit::root("app", window, cx).child(...)` | Tab, Shift+Tab |
| `text`, `data` | `text("title", "Length")`, `data("path", folder)` | |
| `Button` | `Button::new("copy", "Copy").hint("Ctrl+C").on_click(\|_, _, cx\| ...)` | Enter, Space |
| `Button` primary, quiet, small | `.kind(ButtonKind::Primary)`, `.kind(ButtonKind::Quiet)`, `.size(ButtonSize::Small)` | |
| `IconButton` | `IconButton::new("fav", IconName::Star, "Favorite").pressed(true)` | Enter, Space |
| `Icon` | `Icon::new(IconName::Check, theme(cx).colors.text)` | |
| `Help` | `Help::new("help-desktop", "Desktop", TIP_DESKTOP)` | Esc hides the tip |
| `Switch` | `Switch::new("desktop", "Desktop", on).on_change(\|on, _, cx\| ...)` | Enter, Space |
| `Segmented` | `Segmented::new("source", "Source", vec![Segment::new(v, "Window")], Some(v))` | Left, Right, Up, Down |
| `Select` | `Select::new("fps", "Max FPS", vec![(60, "60".into())], 60).on_change(...)` | Up and Down open; then Up, Down, Home, End, Enter, Esc |
| `MenuButton`, `MenuItem` | `MenuButton::new("more", "More", vec![Some(MenuItem::new("Rename", run).hint("F2")), None])` | the keys of a menu |
| `Slider` | `Slider::new("volume", "Volume", 40).min(1).on_change(...)` | arrows 1, Page 10, Home, End |
| `TextInput` | `let input = cx.new(\|cx\| TextInput::new("Search", cx));` then `.child(input.clone())` and `cx.subscribe(&input, ...)` | caret, Shift+arrows, Ctrl+A, Ctrl+C, Ctrl+X, Ctrl+V, Enter |
| `ScrollArea` | `ScrollArea::new("pane").child(content)` | the wheel; the bar drags |
| `ListTabs` | `ListTabs::new("lists", vec![(List::Clips, "Clips".into(), "124".into())], list)` | Left, Right |
| `SnackbarView` | `SnackbarView::new(model)` (the shell draws it) | |
| `InfoBar` | `InfoBar::new("f8", MarkKind::Warning, "F8 clash").detail("Medal").tip(TIP).action(button)` | |
| `SizeBadge` | `SizeBadge::new("size", "18.4/20 MB", Some(false)).edited(true)` | |
| `Mark` | `Mark::new("state", MarkKind::Fail)` | |
| `KeysList` | `KeysList::new("keys", vec![("Tab".into(), "Next".into())])` | |
| `VirtualGrid`, `Thumb`, `ThumbCache` | `VirtualGrid::new("grid", clips.len(), cache, move \|i, _, _\| card(i))` with `Thumb::new(clip.thumb)` in the card | the wheel |

`ThumbCache::new(THUMB_CACHE_SIZE, cx)` keeps the last 96 pictures and drops the oldest one from the atlas of the GPU. Keep 1 cache for each screen, in the view.

The theme is in `src/theme.rs`: `theme(cx).colors` (each token of `tokens.css`), `font::BODY` and the other steps (`.type_style(font::CAPTION)`), `size::CONTROL_HEIGHT` and the other sizes, `motion::SNACKBAR` and the other times.

## 4. How to make pictures and run the checks

1. `scripts/low.cmd cargo test -p fn8-app` runs the tests on the test platform of GPUI. They use no GPU and open no window. They test the controls (`tests/kit.rs`), the model and the shell (`tests/model.rs`), and the look of the element tree and the scene (`tests/look.rs`).
2. `scripts/low.cmd cargo test -p fn8-app --test gpu_shot -- --ignored` draws the gallery and Settings in hidden windows on the GPU and writes `scratch/gpui/<view>-<width>x<height>-<theme>.png`. It fails on a pixel with a hue, a corner that is not square, or a picture of the wrong size. Add a view of a new screen to `VIEWS` and `open` in that file.
3. `scripts/low.cmd cargo test -p fn8-app --release --test gpu_idle -- --ignored` gives the numbers of Settings when it is idle.
4. After each GPU run, read the System log for `nvlddmkm` events before the next one. An event stops all GPU runs.

The checks in `src/shot.rs` fail on: a pixel where R, G and B differ by more than 1 (outside the areas that you allow, such as the video), a quad with a radius above 0, a border color with a hue, a visible text of more than 6 words that is not `data`, and a control with no name. Each check has a self-test with 1 bad input.

## 5. What a screen must never do

1. Never open a visible window, and never call `Window::activate_window`. The owner opens the window.
2. Never call the backend on the thread of the window (rule 1 of section 2).
3. Never draw its own button, switch, menu, select, slider, input or scroll bar. Ask for a new control in your report, or add it to the kit when your brief gives you the file.
4. Never use a color with a hue, a radius, a font other than `theme(cx).font`, or a size that is not a token.
5. Never show a sentence on the screen. An explanation goes into a `Help` glyph.
6. Never notify a view or start a timer while nothing changes: an idle window draws 0 frames.
7. Never add a crate to `Cargo.toml` without a contract change request. No component library.
8. Never use Direct3D video code (D3D11VA, the video processor). The player decodes on the CPU.

## 6. Proposal: the screen packages of phase 1

Each package owns its files and adds 1 line to a list. Two packages never edit the same file.

| Package | Files | What it needs from the kit that is missing |
|---|---|---|
| WP-GP5 Library | `screens/library/*` | A clip card (thumbnail cells on hover, select box, star, `...`), the day header, the empty state, drag-out to other programs (GPUI 0.3.0 has no drag of files out of the window on Windows: a call of `fn8_ui` `start_drag`) |
| WP-GP6 Editor: player and timeline | `screens/editor/{mod,timeline}.rs` | The player element of WP-GP1, the filmstrip, the trim handles, the sound lanes; a hatch fill (GPUI has no repeating gradient: a `canvas` of lines) |
| WP-GP7 Editor: export panel and save | `screens/editor/{panel,save}.rs` | The size meter with the hatch, the target list |
| WP-GP8 Editor: subtitles and speakers | `screens/editor/{subtitles,speakers}.rs` | The color wheel (the only control with a hue: an allowed area of the pixel check), the speaker name input |
| WP-GP9 Settings: Clip, Audio, Save | `screens/settings/{clip,audio,save}.rs` | The key recorder (a keycap that listens), the mic level meter, a number input with a unit |
| WP-GP10 Settings: Storage, Games, Highlights | `screens/settings/{storage,games,highlights}.rs` | The disk bar, the cap meter, a list with a switch in each row |
| WP-GP11 Settings: Subtitles, PC check, App | `screens/settings/{subtitles,pc_check,app}.rs` | The update bar, the PC findings list, a progress bar |
| WP-GP12 First run | `screens/first_run.rs` | The large keycap (`.keycap--hero`) |
| WP-GP13 Export queue | `shell/queue.rs` | A popup above the status bar (the pattern of the Keys list) |
| WP-GP14 Look checks for each screen and state | `tests/gpu_shot.rs`, `tests/look.rs` | Nothing: it adds the views and states of the screens to the pictures |

The kit additions in the third column go to the package that needs them first, in a new file under `kit/`, with 1 line in `kit/mod.rs`. A package that needs a control that another package of the same wave adds waits for it or asks the integrator.

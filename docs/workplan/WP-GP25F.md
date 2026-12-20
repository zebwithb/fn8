# WP-GP25F: the cutover, fix round

The fix round of WP-GP25 (the cutover: the GPUI window is the fn8 app). 2 reviewers read the
cutover branch. Both rate it medium, and both name the same path to low. This round does the
part of that path that is code. The integrator does the rest (the merge, the pull request run
of the CI, the package, the release).

The owner's rule for the release: "No wait for me. Push and publish when all checks pass and
both reviewers say low." So no step of the release waits for a start of the app by the owner.
The checks of this round stand in for that start.

## Files

You may change:

- `crates/fn8-app/src/shell/smoke.rs`, `crates/fn8-app/src/shell/mod.rs`,
  `crates/fn8-app/src/main.rs`
- `crates/fn8-app/src/model/real.rs` (item 9 only)
- `crates/fn8-app/tests/model.rs` (new tests)
- `crates/fn8-ui/src/real.rs` (item 1 only, and only if the smoke run needs a new constructor)
- `scripts/publish.ps1` (item 8 only)
- `design/v2/check.py`, `docs/WORKPLAN.md`, `.gitignore` (item 7 only)
- `docs/workplan/GPUI-KIT.md` (the rows of the items that you add)

Each other file is closed. The 5 area rounds (Settings, shell, editor, subtitles, Library) are
on their own branches and merge before this branch. Do not change a file under
`crates/fn8-app/src/screens/`, `crates/fn8-app/src/kit/` or `crates/fn8-app/tests/screens/`.
In `shell/mod.rs` the shell round changed `start_route` (it takes `first_run` now), `first_page`
and the bars: keep your hunks away from those functions where you can, and say in your report
which functions of `shell/mod.rs` you changed.

## Items

### 1. The smoke run never reaches the recorder (the blocker of both reviews)

Today `smoke.rs` opens `RealBackend::open_default()`. A quiet model still connects to the pipe
of the recorder. Then, read in the code by both reviewers:

- The smoke run takes the 1 client place of the pipe. The owner clicks `Open fn8` in the tray,
  the recorder sends `ShowWindow`, and `window_order` shows the hidden window and takes the
  focus. Tray `Exit` ends the run with code 1.
- From an install layout (`...\app\fn8-ui.exe` with `version.json`) and a recorder of another
  version, `check_recorder_version` sends `Quit` to the recorder of the owner and starts
  `fn8.exe` from the folder of the run.
- A status with a game starts a PC check (with a `RegisterHotKey` probe). A press of F8 with
  automatic subtitles on starts a real subtitles job in the smoke process.

The fix: the backend of the smoke run gets a pipe name that no recorder has, for example
`fn8-smoke-<process id>` (`RealPaths { pipe, ..RealPaths::from_env()? }` and
`RealBackend::new(paths, Arc::new(fn8_ui::RecycleBin))`). Then read each path from that
backend to a process start, a `Quit`, a window order and a job, and write in your report why
none can run: no status ever arrives, so no version check, no PC check, no job. Check also
that a backend with no pipe starts no recorder by itself, and that the status poll each 3 s on
a pipe that does not exist costs no error line that fails the run (`SmokeEnd::Errors`).

The line `recorder` of the smoke log then always says that the smoke run asks no recorder.
Change the module doc and the `--smoke` text in `main.rs` to match.

Test: a test that builds the paths of the smoke run and asserts that the pipe name differs
from `fn8_ipc::pipe_name()` and carries the process id. Put the path building in 1 function
so that the test and `steps` share it.

### 2. The smoke run takes its data from a profile folder that the caller names

The smoke run reads `APPDATA`, `LOCALAPPDATA` and `USERPROFILE` (`RealPaths::from_env`) and
the log folder (`FN8_LOG_DIR`). The integrator runs the release smoke on scratch profiles, not
on the data of the owner. Make that safe to do:

- Find each path that a smoke run reads or writes (the config, `library.db`, the clip folder
  of the config and the default one, the thumbnail cache, the edits, the voices, the models of
  the subtitles, the log, the temp folder) and list in your report from which variable each
  comes. A path that does not follow the 3 variables (a known folder call of Windows, a
  hard path) is a finding: say it, and make the smoke run follow the variables where the
  change is in your files.
- The first line of the smoke log names the config file and the library file that the run
  uses, so that a wrong profile shows in the log. The paths of the log go to a local log file
  only: never write a log of a run into a commit or a document.
- A profile with no config is a first run. The smoke run must pass there: the screen `Setup`
  shows, with at least `MIN_FRAMES` frames, and the smoke run then goes on with the Library,
  the editor (no clip: the line says so) and Settings as it does now. It must NOT press
  `Finish` and must write no config.

### 3. The smoke run goes through the start path of the app

Both reviews: `shell::run` with the real backend and the merged screens never ran. The smoke
run builds its window another way (`AppView::new` in `open_window`), so a fault in the real
path (`Opening`, `open_app`, `replace_root`, `first_page`, `--updated`) shows first on the PC
of a friend. A panic there closes the app, and the update button is inside the app.

Make 1 function for the start of the window that `shell::run` and the smoke run share: the
window opens with the root `Opening`, the backend and the font load on the background
executor, then `replace_root` puts the `AppView` with the route of `start_route`. The smoke
run differs only in what it must not do: the window options (`show: false`, `focus: false`,
never activated: no `cx.activate`), the backend of item 1, `Startup::Quiet`, no instance
claim, no update check. Say in your report each line where the 2 paths still differ, and why.

The smoke run takes `--updated <version>` and `--screen library|settings` beside `--smoke`,
through `Flags::parse` as a normal start does. With `--updated 0.1.999` it asserts that the
first page is Settings with the section `App` and that the snackbar `Updated · 0.1.999`
shows; a failure is `SmokeEnd::Screen` with the reason in the log.

The start jobs of a real model (`Startup::Real`: the PC check, the update check, the
automatic subtitles, the microphone watch) stay off in the smoke run. List them in the module
doc as "not covered by the smoke run".

### 4. The first page after an update has a test

`fn8-ui.exe --updated <v>` is the first page that each friend sees after the update. No test
covers it. In `tests/model.rs`: build `AppState::with_mic(Arc::new(MockBackend::new()),
Some("0.1.999".into()), <a MicWatch with no device>)` and the `AppView` with the route of a
start with no `--screen`; assert that the route is Settings with the section `app` and that
the snackbar text is `Updated · 0.1.999`. A second test: a first run with `--updated` opens
`Setup` and shows no `Updated` snackbar (as `App.svelte:128-133` of the old app did). The
tests must fail when `first_page` ignores `updated`.

### 5. The least window size is 960 x 600

`shell/mod.rs` (`window_options`, about line 1132): the least size goes from 800 x 500 to
960 x 600, the size of the old app. Only the Export panel and Settings have a check at
800 x 500; the Library, the timeline, the top bar and the first run have none below
960 x 600. The tests that draw at 800 x 500 stay: a smaller window than the least size does
not hurt them. 1 test asserts the least size of `window_options`.

### 6. The ends of the app

- **Windows sign-out and shutdown.** GPUI ends the process inside `handle_end_session`
  (`gpui_platform_windows` `platform.rs`, about line 1303): it runs the quit callbacks, then
  `std::process::exit(0)`. `end_app` runs only after `run` returns, so a sign-out skips it:
  no flush of the config, no flush of the edits, and a running export leaves its `.part`
  file. Register the end steps with `cx.on_app_quit` so that they run on both paths, exactly
  1 time (the normal path must not run them twice: `end_app` after `run` returns stays the
  only place, or it becomes the callback; choose 1). Read what `on_app_quit` allows (it gives
  a future and GPUI waits a bounded time for it: say the limit) and keep the steps inside it.
  Test: the function that both paths call runs its steps 1 time when it is called 2 times.
- **The window cannot open.** `cannot open the window` is logged and the app quits (about
  line 1308); a failed graphics start panics in GPUI. The release build has no console, so a
  friend sees nothing and the recorder goes on. Show 1 message box (`MessageBoxW`, the title
  `fn8`, the text `fn8 cannot open its window. The log has the reason.`, then the path of the
  log file) on both paths: the error path, and the panic hook of `main.rs` when the panic is
  on the main thread before the window opened. Never in a `--smoke` run, never in a test:
  the smoke run only logs. Put the text in a function with a test of the text. Do not call
  the box in any check of yours: it is a visible window.
- **The exit code when the backend does not open** is 0 today. Make it 1, as the old app did,
  if the change stays inside `shell::run` and `main.rs`.

### 7. What still names the web page

- `design/v2/check.py`: line 3629 reads `ui_styles["app.css"]`, and line 541 loads
  `ui/src/styles`, which is gone: `self_test` (called from `main()`, line 3781) raises a
  `KeyError`. Remove the checks that read the folder `ui/` (the motion block, lines 3627 to
  3639 and 3759 to 3760, and each other read of `ui/`), then run
  `python design/v2/check.py` and give its last lines in your report. Say which checks went.
- `docs/WORKPLAN.md` line 105 still tells workers to run `bun run check`, `bun run build` and
  `bun test` in `ui/`: replace it with the checks of `fn8-app`.
- `.gitignore` line 8: remove the entry of the web page.

### 8. No Windows user name in the 3 programs

The 3 programs of a package hold the Windows user name of the build PC in the source paths of
the cargo registry and of the checkout (the reviewer counted 1,605 places in the new
`fn8-ui.exe`; the public 0.1.536 has 784). The repository and its releases are public.

In `scripts/publish.ps1`, set `--remap-path-prefix` for the release build so that the home
folder of the user, the cargo home and the root of the checkout each map to a short fixed
name (for example `~`, `cargo` and `fn8`). Read first how the script and `.cargo/config.toml`
set rustflags today: the variable `RUSTFLAGS` replaces the flags of the config, so add the
flags in a way that keeps each flag that a release build has now. Then build the 3 release
programs through the script (or through its build step, in your build folder, through
`scripts/low.cmd`) and count, in each of `fn8.exe`, `fn8-ui.exe` and `fn8-update.exe`, the
places of the user name in ASCII and in UTF-16: each count must be 0. Give the counts before
and after in your report, with the user name written as `<user>`.

If a count stays above 0 (a C library, a path that a build script bakes in), name the crate
and the path shape, and stop there: do not patch a third-party crate.

### 9. Small points of the review

- `model/real.rs` lines 197 and 248: the 2 names in `FN8_UI_ALLOWED` of items that the
  cutover deleted (CCR 3 of the cutover report). Remove them.
- The header text of the stats lines (CCR 6: `stats: fn8-app`): the program is `fn8-ui`.
- `TIME_LIMIT` of the smoke run is 28 s, and the worst case with `--stats` is longer (4 steps
  of 5 s, 1 s, 10 s of idle, the backend open, and now the steps of items 2 and 3). Set the
  limit from the sum of the step limits, and end the process in the watch thread with
  `TerminateProcess` on the own process (a hang that holds the loader lock can block
  `std::process::exit`). Each hidden GPU run of the smoke stays under 60 s: if the sum is
  above 55 s, cut the idle seconds, not the limit.

## Checks

After your last edit:

1. `cargo fmt --all --check`.
2. `cargo clippy -p fn8-app -p fn8-ui --all-targets -- -D warnings`.
3. `cargo test -p fn8-app` and `cargo test -p fn8-ui`, with the counts for each test program.
4. For each new test: remove the fix once, see the test fail, put the fix back.
5. `python design/v2/check.py`.
6. The hidden smoke runs, each under 60 s, each with the driver log check before and after
   (COMMON rule; a driver event stops all runs). Use the release build of item 8, staged as
   an install layout in a scratch folder of your worktree. Each run gets its own 3 scratch
   folders for `APPDATA`, `LOCALAPPDATA` and `USERPROFILE`, and `FN8_LOG_DIR` in scratch:
   - a. no config (a first run): `--smoke`. Expect `Setup`, then the 3 screens, exit 0.
   - b. the same profile with a default config written by the test, no clip: `--smoke --stats`.
   - c. `--smoke --updated 0.1.999`: expect Settings > App and the snackbar.
   - d. a config whose clip folder is on a drive letter that does not exist: `--smoke`.
     Expect exit 0 and the Library with its empty or its missing-folder state, no error line.
   - e. a config of an old version: take the oldest config shape that a test fixture of the
     repository has (search `crates/fn8-types` and `crates/fn8-ui` for a fixture of an older
     `config.toml`); if none exists, say so and skip e.

   Never run the smoke on the real profile of the user of the build PC: the smoke runs of a
   release use scratch profiles only. For each run give the exit code, the lines of the
   screens, and proof that the real profile did not change: the modified time and the size of
   the real `config.toml` and `library.db` before the first run and after the last (read the
   times only; do not open the files).
7. While a smoke run runs, the recorder of the owner may run. Prove item 1 on the real
   recorder state without touching it: the smoke log has no line `another program holds the
   recorder pipe` and no line of a recorder status, and the count of `fn8.exe` processes is
   the same before and after each run (count only; never end or start one).

## Report

1 row for each item (done, not done, claim wrong; file and line; the test or the run), the
checks after the last edit with their results, the table of the smoke runs, the counts of
item 8, the functions of `shell/mod.rs` that you changed, the differences that stay between
the start path of the app and the smoke run, what is not done, and what only the owner can
check.

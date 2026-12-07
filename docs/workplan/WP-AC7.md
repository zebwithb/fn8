# WP-AC7: Highlights in the recorder (`fn8.exe`): watch the kill feed, save the clip, replace, cap, state

Lane: Opus 5.5, thinking high (omp). Depends on: WP-AC3 (`fn8-highlights`, merge `b1a082f`), the contract `98d968b` (`[highlights]`, `Status.highlights`, `Event::HighlightSaved`), WP-AC6 and WP-AC10 (`fn8-library`: the list `Highlights`, merges `15604ec` and `df515b6`), WP-AC9 (`fn8-encode`: the region tap, merge `47432e1`), WP-AC11 (`fn8-highlights`: the rule of the second measurement and the feature `synthetic`, merge `278c887`), WP-R3 (merge `775f862`). The screens (WP-AC8: `ui/**`, `crates/fn8-ui/**`) are another package. It does not touch your files.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" The feature is `Highlights` (`design/v2/spec.md` section 20). The parts exist: the detector and the clip rule (`fn8-highlights`, a pure crate), the tap that gives a picture of the kill feed region 2 times each second (`fn8-encode`), and the list `Highlights` of the library (`fn8-library`). You join them in the recorder.

After your package, `fn8.exe` with `highlights.enabled = true` saves a clip by itself when the player kills or dies in Valorant, replaces a clip that a newer clip covers, holds the list under its cap, and says in `Status` and in the tray what it does.

## The owner's choices (binding)

1. Step 1: "Step 1 now: Kill, Multi-kill and Death. Ace and Clutch come in step 2, after one more measurement. Until then, an ace in 30 s has the label 5 KILLS."
2. "Multi-kill, Ace, Clutch. Kill and Death stay off until you turn them on (2 clicks)."
3. The length: "Always your clip length from Settings (30 s now)".
4. Two kills with 9 s between them: "1 clip, label 2 KILLS. The second clip shows both kills, so it replaces the first clip."
5. The cap: "10 GB: about 500 clips". Over the cap: "It goes to the Recycle Bin. You can get it back, and the Recycle Bin grows with each match."
6. The read: "Yes. fn8 may read this part of the picture." The yes covers the plain copy of the region tap. You add no GPU call.
7. The first words of the owner about fn8: "I always press the f8 key to clip". F8 must work as before, at each moment.

What the owner cares about: an FPS cost near ShadowPlay, nothing on the screen during a match, and no clip that fn8 misses with no sign. In other recorders, players lost clips to automatic deletion, so each rule about what fn8 deletes is a promise.

## The parts on master (the doc comment of each crate is the truth)

- `fn8-highlights`: `KillFeedDetector` (`sample`, `complete_before`, `no_detection`, `reset`), `FeedPicture`, `FEED_REGION`, `SAMPLE_INTERVAL`, `is_16_by_9`, `ClipPlanner` (`push`, `manual_save`, `poll`, `describe`, `set_switches`, `reset`), `ClipPlan`, `replaced`, `ListedClip`, `Switches::from(&HighlightsConfig)`, `detector_for`, `GameDetector::has_work`, `watch_state(config, game)`.
- `fn8-encode` (WP-AC9, the part "Region tap" of its doc comment): `RegionTap::new(interval, region) -> (RegionTap, TapReceiver)` where `region` gives the rectangle (`fn8_capture::Rect`) for a content size, or `None`. The tap starts off: `set_on(bool)`, `is_on()`, `stats()`. `VideoPipeline::start_with_tap(device, target, cursor, settings, sink, &RegionTap)` and `start_synthetic_with_tap`: one tap lives longer than a pipeline, so give the same tap to each pipeline that the recorder starts. `TapReceiver::recv_timeout(Duration)` and `try_recv()` give `TapSample::Picture(TapPicture)` (`bgra`, `width`, `height`, `stride`, `time`: the time of the packet that shows the frame. Its buffer goes back to the tap when the picture drops), `TapSample::Repeat { time }` (a still screen: the same picture again) and `TapSample::NoRegion { width, height, time }` (the function gave no rectangle for this size: 1 time for each size, and again after on and in each new pipeline). The receiver keeps only the newest sample.
- `fn8-library` (WP-AC6, the section "The list Highlights" of its doc comment): `highlight_path(root, game, stamp)`, `Library::add_highlight(&ClipMeta, HighlightLabel, &[HighlightMark])` (the file must be directly in `Library::highlights_folder()`), `Library::set_highlights(path, Option<HighlightLabel>, &[HighlightMark])`, `Library::replace_highlights(new, &[old]) -> Vec<PathBuf>` (the paths that it deleted), `Library::enforce_highlights_cap(cap_bytes, &dyn Recycler) -> Vec<PathBuf>` (the clips that went), `Library::highlights_bytes()`. The library has guards of its own: it never deletes a clip that is touched, kept, newer than the new clip, with no marks, or with the label `Death`. A scan of the app that finds a file of the list before its row exists makes that clip touched, so add the row at once after the file is whole.
- `fn8-types`: `config::HighlightsConfig` (`cap()`, `game_is_off()`), `highlight::{DetectionState, LostReason, LostDetection, HighlightsStatus}`, `ipc::Status::highlights`, `ipc::Event::HighlightSaved`.

## What to build

### 1. The thread of the highlights

1. One thread (`fn8-highlights`) with a priority below normal owns the detector and the planner. It takes the samples of the tap. The video thread and the main loop never wait for it.
2. For each picture: `sample`, then `push` for each highlight, then `poll(detector.complete_before())` until it gives nothing. Each plan goes to the main loop. For a `Repeat` it samples its last picture again with the new time. The hold of the rule is `KillFeedRule::hold` (4 samples after WP-AC11): a test computes its times from the rule, never from a fixed number.
3. It works only while the state is `Watching`, or `Lost` with the reason `black_bars` (the test needs samples to end). In each other state the tap is off, and the thread sleeps: no GPU read and no detector work (spec 20.4, rules 2, 7 and 8).
4. While the state is `Lost`, the thread sends no plan: it drops each highlight and resets the planner. The rule gives wrong kill events in a 4:3 picture with black bars (`docs/research/auto-clip-detector.md`, sections 21 and 26).
5. `reset()` of the detector and the planner at each new buffer, each change of the game, each change of the content size, and after 2 s with no sample. One tap serves one pipeline at a time. At a change of the source, 2 recorders run for a moment (`buffer.rs`: the new recorder starts before the old recorder stops): turn the tap off before the change, and on after the old recorder stopped, so that one detector never gets the pictures of 2 sources.
6. The rule of the detector gives false events and second events in a full match (section 26 of the document). Do not repair the rule in the recorder: another package measures a repair. The log line of each highlight (part 7) is how the owner and the integrator find them.
7. Budget, as a test with a limit: with 2 pictures of 819x504 each second for 60 s, the CPU time of the thread is 0.5% of one core or less. The picture buffers go back to the tap.

### 2. The automatic save

1. A plan `{ start, end, label, highlights }` saves the seconds from `start` to `end` from the ring that holds them (the rules of `buffer::save_source`, as for F8) into the list: the path is `fn8_library::highlight_path`, the row is `Library::add_highlight`, and the tracks file is written as for F8. A plan can come up to 3 s after its `end` (the detector waits for a row that it did not confirm yet), and a ring keeps the clip length + 5 s. So take the packets of a plan from the ring when the plan arrives, not when its save starts.
2. The label and the marks describe the file that exists. A mark is the time of the highlight minus the time of the first video frame of the file. If the file starts after `plan.start` (the buffer was shorter than the clip), the label counts only the highlights that the file shows (`ClipPlanner::describe`). If the file shows none, fn8 saves no clip.
3. What an automatic save does not do (spec 20.15, decision 8, and 20.8): no copy to the clipboard, no `Event::ClipSaved` (so the app starts no subtitles job), no change of the tray icon, no `saving` in `Status.state`, no change of `Status.last_press`. It plays the save sound only with `highlights.sound` on, at the volume of the section Save.
4. **F8 comes first.** Today one save runs at a time, and a request during a save is lost (`Saver`, `SaveStart::Busy`). With automatic saves that rule would lose F8 presses. So: an F8 press while an automatic save runs gives its clip (its save starts when the running save ends, with its own press time). A plan that comes while a save runs waits. An F8 save goes before a plan that waits. Two F8 presses keep the rule of today.
5. An automatic save runs at a low priority for the CPU and the disk (for example `THREAD_MODE_BACKGROUND_BEGIN` for the job). An F8 save keeps the priority of today.
6. A clip over the size limit stays in the list, with 1 log line. A save that fails: 1 log line with the reason, `Event::Error` with `Highlight not saved: <reason>`, no sound, no change of the tray. Then fn8 replaces nothing and applies no cap.
7. **A stop or a change of the buffer during a wait.** The buffer can stop, start again or change its source while a wait of the planner runs: the game closes, the user selects `Off`, the health check starts the buffer again, or a change of the settings makes a new recorder. The highlights of the open group must not go away with no sign. `ClipPlanner::poll` with the largest time gives the plans of the open groups. If the old ring still serves saves (as for F8 right after a change of the source: `buffer::Previous`), fn8 saves the clip from it, and the clip ends at the last frame of the old source. Else fn8 writes 1 log line (`Highlight not saved: the buffer stopped`). Then the detector and the planner reset.

### 3. F8 and a highlight (spec 20.3, "F8 and a highlight", decisions 6 and 7)

While fn8 watches the game, each F8 save calls `ClipPlanner::manual_save(press)`. After the save, `describe` for the seconds of the file gives its label and its marks: `Library::set_highlights`. With `Save highlights` off, an F8 clip gets no label. Each other part of an F8 save stays as it is.

### 4. Replace and cap (spec 20.3 rules 6 to 8, 20.5 "The cap", decision 16)

After each automatic save that is whole, in this order. These steps must not hold back an F8 save: an F8 press during them starts its save at once. Do not run them in the background mode of a thread: a thread in background mode that holds the lock of the index can hold back the index write of an F8 save.

1. `fn8_highlights::replaced` with the clips that this run of the recorder saved (keep their paths and their `ListedClip` data in memory: the times are valid only inside one run, so after a start of the recorder no older clip is replaced). `Library::replace_highlights` deletes them: the library is the guard, and a clip that it does not delete stays.
2. `Library::enforce_highlights_cap(config.highlights.cap(), recycler)` with `fn8_library::TrashRecycler` (the Recycle Bin of Windows). The recorder moves no file to the Recycle Bin today: this call is new in this program, and it runs on a thread of the recorder. Tests use a fake recycler. One live test proves the real call (test 9).
3. `Event::HighlightSaved { path, bytes, replaced, expired }`.

A new value of `highlights.cap_bytes` applies at the next automatic save, not at the reload (spec 20.4, rule 5).

### 5. The state (`Status.highlights`, spec 20.6)

1. `fn8_highlights::watch_state(&config.highlights, game)` for the game that the buffer records (no game for the desktop, and for no buffer).
2. `Lost` in the place of `Watching`, with the reason:
   - `picture_shape`: the frames are not 16:9 (the `NoRegion` sample of the tap), or the buffer records a monitor and the window of the game does not fill it. Then the kill feed is not at the place that fn8 reads.
   - `black_bars`: `KillFeedDetector::no_detection()`.
3. `HighlightsStatus::lost` follows the doc comment of the type: it starts with `Lost` (the game, the wall clock time, the reason), it stays after the game closes, and it goes away when the detection works again in that game, when the user turns the game or `Save highlights` off, and at a start of the recorder.
4. A change between `Watching` and `Lost` comes at most 1 time in 10 s for the black bar test. The shape test applies at once.
5. A status event goes out at each change of the state, never for each sample.
6. A reload of the settings applies `[highlights]` at once: no new recorder, no new pipeline, no gap in the buffer (`ReloadPlan`). The switches go to the planner (`set_switches`).

### 6. The tray (spec 21.8, row 2 of the menu, and spec 20.9)

1. Line 2 of the menu, below the title `fn8`: gray, no click, only while `Save highlights` is on. `idle`: `Highlights: on`. `watching`: `Highlights: watching <game>`. `lost`: `Highlights: no detection in <game>`. `unsupported`: `Highlights: not in <game>`. `game_off`: `Highlights: off for <game>`. A name of more than 24 characters is cut with `…`. The menu of `fn8-shell` is a fixed list today (`MENU`), and Windows gets the styles of its items by position (`style_menu`). The line comes and goes, so the positions and the default item must be right in both states: a pure function gives the lines of the menu for a state, and a test checks both states.
2. The tooltip of a game that records ends with `, highlights on` (`watching`) or `, no highlight detection` (`lost`). It stays inside 127 characters: the name is cut, not the end.
3. No state of the highlights changes the icon. fn8 shows no notification.

### 7. The log

One line in `fn8.log` for each: a change of the state with its reason, the read rectangle and the picture size at a buffer start, a highlight (the kind, and how many seconds ago), an automatic save (the file name, the size, the save time, the label, the counts of replaced and expired clips), a save that failed or that fn8 did not make. No line for each sample. The log export of the app reads this file: the lines are how the owner and the integrator find a missed clip after a match.

### 8. The cost

1. **A kill feed in the synthetic video.** `fn8_capture::SyntheticSource` gets one more mode: a test picture with rows of a kill feed in the kill feed region of the frame (own kill rows, own death rows and rows of other players, with the sizes and the colours of `fn8_highlights::synthetic::Canvas`), on a fixed script by the frame number. The mode uses only the call that the source uses now for its marks (`ClearView` with rectangles on its own render target): no other GPU call. The script is public data, so a test computes the times of its rows. Trap: the right edge of the mode `Pattern` is a black bar, and the black bar test of the detector can read it as black bars.
2. **A test flag of `fn8.exe`** (with `--synthetic` only): the synthetic video shows this kill feed, and the buffer counts as the game `VALORANT` for the highlights. With `highlights.enabled = true` in a temp config, such a run saves automatic clips with no game and with no injection: the tap reads the region from the GPU, the detector finds the rows, the planner gives the plans, and the recorder saves. Write the flag into `cli::USAGE` and `docs/auto-tests.md`. The integrator uses it to check a package before the owner plays.
3. `scripts/auto-fps-ab.ps1` gets a third leg: fn8 with this flag and `highlights.enabled` (a script that gives an automatic save each 20 s or more often), next to `off` and `fn8`. Do not run the script: it shows a fullscreen window, and that needs the owner's yes. Run only its `-SelfTest` and `-WhatIf`. The integrator runs the FPS test.
4. Proxies that you run with no window (synthetic video, 2560x1440, 60 frames each second, 60 s: one run with the highlights off, and one run with this flag and the highlights on). Limits: the CPU of the recorder process with the highlights on is at most 0.3% of all cores higher, `ticks_missed` is at most 2 higher, and the working set is at most 16 MB higher. Print each number, and mark them as proxies in your report. Print the mean encode time of both runs too: it is not a limit, because its noise on this PC is about 10% (measured in WP-AC9).

## Tests (each rule that names a test, and each limit, fails its test when broken)

With no GPU (they run in `cargo test -p fn8`), with synthetic pictures of a kill feed. `fn8-highlights` has them as a public module behind its feature `synthetic` (WP-AC11): use the feature as a dev-dependency of `fn8`, and write no second drawing code.

1. The thread: 2 kills with 9 s between them give the plans `KILL` and `2 KILLS` at the right times, a `Repeat` ends a wait on a still picture in time, a reset forgets the rows, new switches apply, the thread sends no plan while the state is `Lost`, and it does nothing in each state that is not `Watching` or `Lost` with black bars.
2. The state: each row of the table of spec 20.6, the 2 reasons of `Lost`, the limit of 1 change in 10 s, and each rule of `lost` (it stays after the game closes, and each of the 4 ways in which it goes away).
3. The save order: F8 during an automatic save, a plan during an F8 save, and F8 before a plan that waits. `Status.state` is never `saving` for an automatic save.
4. Replace and cap with a real `Library` in a temp folder and a fake recycler: the order of decision 16, a save that fails changes nothing, a kept or touched clip stays, and the event has the right paths and count. With a fake recycler that takes 2 s for each clip and 3 clips over the cap, an F8 press during the cap gives its clip in the save time of a normal F8 save plus 0.5 s or less.
5. The tray: the 5 lines, the cut of a long name, and the 2 tooltips inside 127 characters.
6. The reload: a change of each field of `[highlights]` makes no new recorder.

With the GPU (`#[ignore]`, the name starts with `gpu_`):

7. End to end with the synthetic recorder and the kill feed of the synthetic video (no injection: the pictures come from the tap). A script with 2 own kills that are 9 s apart: a file is in `Highlights\` of a temp clip folder. Its row has the label `2 KILLS` and 2 marks, each within 0.6 s of the time of its row in the script. The first clip `KILL` is gone. `Event::HighlightSaved` names it. An F8 press during the automatic save gives its clip too. A run with a synthetic video that is not 16:9 (for example 1440x1080) gives the state `lost` with the reason `picture_shape`, and no clip.
8. The proxies of "The cost", part 4.

Live (`#[ignore]`, the name starts with `live_`):

9. The cap moves 1 small file that the test made in a temp folder to the real Recycle Bin through `TrashRecycler`, on a thread of the kind that the recorder uses for the cap. The test then finds exactly that item in the Recycle Bin and purges it, as `live_trash_recycler_round_trip` of `fn8-library` does. Print the time of the move. COMMON.md 2.5 gives the real Recycle Bin to WP-T4 only: this brief gives it to this 1 test too, with the same limits (a file that the test made, and exactly that item purged).

Then: `cargo fmt`, `cargo clippy -p fn8 -p fn8-shell -p fn8-capture --all-targets -- -D warnings`, `cargo test -p fn8 -p fn8-shell -p fn8-capture`, and your GPU tests and your live test one time.

## Before each GPU run (binding)

1. Check that no game records: the last line of `%LOCALAPPDATA%\fn8\logs\fn8.log` that names the buffer must say that fn8 waits for a game, or that the buffer is off. If a game records, do not run a GPU test. Never start, stop or change the installed fn8.
2. After your first GPU run, read the System log before any other GPU run:
   `powershell -NoProfile -Command "Get-WinEvent -FilterHashtable @{LogName='System'; ProviderName='nvlddmkm'; StartTime=(Get-Date).AddHours(-1)} -ErrorAction SilentlyContinue | Select TimeCreated, Id, Message"`
3. An `nvlddmkm` event after your run: stop all GPU runs at once, and end with `WP-AC7 BLOCKED` and the event.
4. Each GPU run is shorter than 60 s, except the proxies (70 s each). Run only your own GPU tests. The first run of the new mode of the synthetic source is ONE short test, and then the System log check.

## Deliver

1. The code, the tests, and the new parts in the doc comment of `crates/fn8/src/lib.rs`.
2. Your final message: what a run of `fn8.exe` does now with `highlights.enabled = true` (in 10 lines or fewer), each test count, the numbers of the proxies, the result of the System log check, each place where you changed a rule of this brief (with the reason), and what the first playtest of the owner must show that no test of yours can show.

## Your files

- `crates/fn8/**`.
- `crates/fn8-shell/src/tray.rs`, and the doc lines of `crates/fn8-shell/src/lib.rs`: line 2 of the menu.
- `crates/fn8-capture/src/synthetic.rs`, and the doc lines of `crates/fn8-capture/src/lib.rs`: the mode with the kill feed. The other modes do not change.
- `crates/fn8/Cargo.toml` can name the feature `synthetic` of `fn8-highlights` for tests. You change no file of `crates/fn8-highlights`.
- `scripts/auto-fps-ab.ps1`, `docs/auto-tests.md`, `Cargo.lock`.

Read-only: everything else. This includes `crates/fn8-types`, `crates/fn8-highlights`, `crates/fn8-encode`, `crates/fn8-library`, `crates/fn8-ui`, `ui/`, and each other file of `crates/fn8-capture` and `crates/fn8-shell`. If a part on master has a fault, report it and do not change it.

## Rules

1. COMMON.md applies. Each `unsafe` block has a `// SAFETY:` comment.
2. Each test and each run of `fn8.exe` uses its own pipe name or `--no-ipc`, a temp config, a temp index and a temp clip folder. Never the real settings, the real index, the real clip folder or the real Recycle Bin. Never capture the real screen: use the synthetic video.
3. Run each build and each test through `scripts/low.cmd`: the owner may play.
4. A log line and a test hold no name of a real player. The examples use invented data (the user `Sam`).
5. Give counts in your report, not time estimates. Mark each limit that you measured only on a proxy as proxy, and each limit that you could not measure as not measured.

## Not in this package

The screens. The numbers of the detector rule. Ace, Clutch and Overwatch 2. A scale of the picture on the GPU. The run of the FPS test with a visible window. A test for a game update that moved the kill feed (step 1 cannot find it: `docs/research/auto-clip-detector.md`, section 11).

# The screen packages of the GPUI app: rules for each of them

Read `docs/workplan/COMMON.md`, then `docs/workplan/GPUI.md`, then this file, then `docs/workplan/GPUI-KIT.md` (the contract of the base), then your own brief (`docs/workplan/WP-GP<n>.md`).

## 1. The owner's direction

The owner said (2026-12-19): "need to swarm a refactor to get rid of html to zed's rust ui framework which is fully in rust". The fn8 window moves from a web page (Svelte, in `ui/`) to GPUI (`crates/fn8-app`). 9 packages build the screens at the same time, each in its own files, and they never talk to each other. You are one of them.

The owner's words for the look: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)". And: "Make it more minimalist ... it's way too verboses, and also explanation can be solved with little symbols or helps symbols or whatever :) -> need to make it much more concise". So: gray only, radius 0, monospace type, labels of 1 to 3 words, no sentence on the screen, an explanation behind a `?` glyph.

The owner's words about an earlier native window are the bar for yours: "i couldn't click the settings button, and i dont seem to experience the same speed". Each control of your screen reacts to the mouse and to the keys, and the screen is fast at 2560 x 1440. fn8 runs beside a game: a screen that shows and does not change draws 0 frames.

## 2. What you build

You port. You do not design again, and you do not improve.

1. **The behavior and each text** are those of the Svelte app at the commit that you start from: each state, each control, each key, each tooltip, each snackbar, each name for a screen reader. A text is the same text, to the character.
2. **The look** is `design/v2`: `tokens.css`, `components.css`, `spec.md` (the sections that your brief names) and the mockups in `design/v2/screens`. Where the Svelte app and the spec differ, the Svelte app wins, because the owner uses it; name each difference that you see in your report.
3. **The logic with no window** is in `crates/fn8-view` (the Rust form of `ui/src/lib/*.ts`, with its tests) and in `fn8-types`, `fn8-export`, `fn8-ui`. Use it. A rule that exists only in a `.svelte` file and that only your screen needs goes into your files. A rule that another package also needs is a contract change request (section 4).
4. **The controls** come from the kit (`crates/fn8-app/src/kit`). A screen draws no button, switch, menu, select, slider, input or scroll bar of its own.

## 3. How to work

1. **Read first:** your Svelte files line by line, the spec sections of your brief, the kit document, and 1 finished part as the pattern (`screens/settings/capture.rs`, and `gallery.rs` for each control in use).
2. **Make the inventory before you build:** a list of each state of your screen, each control, each key, each text, each call of the backend and each event that it follows, from the Svelte source. This list is the table of your report: each row ends as done (with its test), or not done (with the reason). An item that is not in your list is an item that you did not port.
3. **Build in your files only** (your row of the table in `GPUI-KIT.md` section 8). Your slot exists: a file with a doc comment and a view that draws nothing.
4. **Test as you build** (section 5).

## 4. The base is closed

You never edit a file outside your row. This holds also when 1 line would solve your problem.

If you need a change in a base file (the model, the shell, the editor state, a kit control, the test helpers, `GPUI-KIT.md`): write it in your report as a contract change request (the file, the exact change, the reason, and which of your tests waits for it), and build your part with a local solution in your own files until the integrator adds it. Mark each local solution with the comment `// CCR <n>:` and the number of the request, so the integrator finds it.

Do not copy a rule or a control that another package also needs "for now" with no request: 2 copies that differ are worse than a gap.

## 5. Tests and pictures

Your tests go into your test module (`crates/fn8-app/tests/screens/<your module>.rs`), on the test platform of GPUI: no GPU, no window.

1. Each row of your inventory has a test, or the reason why the test platform cannot show it.
2. Each control: the click, its keys, its disabled state, its name for a screen reader.
3. Each text: compared with the function of `fn8-view` or with the text of the Svelte file.
4. Each state of the mockups of your screen, built from mock data.
5. Idle: your screen open, no input: 0 frames in 10 s of the test clock (the pattern is in `tests/model.rs`). With a motion or a meter of yours: 0 frames after it ends or hides.
6. Motion is on in your tests, as it is for the owner (`design/v2/spec.md` section 23, `kit/motion.rs`).
7. The look checks of the base (`tests/look.rs`) run over your screen with no edit: no hue, no radius, no sentence, each control named.
8. Pictures: a GPU test in your own module (ignored by default, name `gpu_...`; the pattern is the GPU test of `tests/kit_shared.rs`) draws each state that your brief names, in a hidden window, dark and light at 1280 x 800, and 1 state at 2560 x 1440. A picture area with color (a thumbnail, the video) is declared with `kit::picture_area()`. The rule for GPU runs is in your task text. Put the pictures in your report.

## 6. The demo and the real PC

The owner looks at your screen in `fn8-app.exe --demo`, which runs on sample data. So:

1. Your screen works on the mock backend: it shows data, each control reacts, and nothing in it is dead. If the mock has no data for a state of yours, say which data in your report (a change of the mock is a contract change request).
2. No call of yours reaches the real PC in the demo, in a test or in a picture: no file of the user, no recorder, no microphone, no updater, no sound, no file picker, no drag, no folder window. Each such call goes through the gate of the model (`GPUI-KIT.md` section 2.1). You never open a microphone and never start `fn8-app.exe`.
3. What only the real app can do (a drag to another program, a file picker, the updater) you build through the calls of the model and test through their seam. Write "not run" for the real call in your report.

## 7. Your report

The whole report in your LAST message (the integrator reads only that one), in the format of `COMMON.md` section 5, with:

1. The inventory table (section 3.2) with the state of each row.
2. Each check with its counts, after your last edit.
3. The contract change requests, numbered, each with the exact change.
4. Each difference between the Svelte app and the spec that you saw, and each thing that GPUI 0.3.0 could not do.
5. The pictures, as Markdown images with absolute paths.
6. What only the owner can test in the real window.

## 8. Notes from the last review of the base

1. Pictures with color (section 5.8): a picture run records the picture areas only after `kit::record_picture_areas(cx)`, and it checks them with `kit::picture_areas` and `shot::area_failures`. The GPU test of `tests/kit_shared.rs` has no color and does not call them; `tests/gpu_shot.rs` and `GPUI-KIT.md` section 6 show the calls. A screen with a thumbnail, the video or the color wheel adds them in its own GPU test.
2. Motion (section 5.6): the motion of the kit is `kit::motion_on` and the helpers that `GPUI-KIT.md` section 4 names; `kit/motion.rs` itself is not public.
3. Where a brief names a section number of `GPUI-KIT.md` that does not exist, find the item by its name in that document: the document is the newer text.
4. Build a cell of a segmented control with `Segment::new(..)`, never with a struct literal: the struct has fields that a later change of the kit adds.

# WP-GP0K: the shared kit controls of the GPUI app

Lane: Opus 5.5, thinking medium (omp). Depends on: WP-GP0G (branch `t3/gpui-base-second-fix-round`, not merged). The screen packages of phase 1 depend on you. WP-GP0H (the third fix round of the base) runs beside you in the other files of `crates/fn8-app`.

## Goal

`docs/workplan/GPUI.md` has the owner's direction and the rules. The fn8 window moves from a web page to GPUI. 10 screen packages will build the screens in parallel, each in its own files. 8 controls are used by 2 or more of these packages. If a screen package owned such a control, another package would wait for it or build a second copy. So you build these 8 controls now, in the kit, with one look and one behavior.

The look is the owner's: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)". Gray only, radius 0, monospace type, labels of 1 to 3 words, no sentence on the screen. You port; you do not design again. The source of each control is its Svelte component and its rules in `design/v2/components.css` and `design/v2/spec.md`; its text is the same text, to the character.

Read first, on your branch after the merge of your task text: `docs/workplan/GPUI-KIT.md` (the contract of the kit: how a control gets its ID, its name for a screen reader, its states, its keys, its motion, and the rules of what a control must never do), then 3 kit controls as the pattern (`kit/switch.rs`, `kit/slider.rs`, `kit/info.rs`) and the gallery (`gallery.rs`).

## Your controls

Each is one file that exists as an empty slot with a doc comment that names its users.

| File | Control | Source |
|---|---|---|
| `kit/hatch.rs` | The hatch fill: diagonal lines in a box (GPUI 0.3.0 has no repeating gradient: a `canvas`). The part over the limit of the size meter, the range of Quick cut, the cells of the mic meter | `components.css` (`.size-meter-over` and each other rule with a hatch), `design/v2/tokens.css` |
| `kit/bars.rs` | The disk bar, the cap meter, the progress bar | `DiskBar.svelte`, `CapMeter.svelte`, `.progress` of `components.css`; the texts and states of `fn8_view::disk` and `fn8_view::highlights` |
| `kit/keycap.rs` | The look of a key: normal and hero size, the states rest, listening and pressed. Not the recorder that listens for a key (WP-GP9 builds it on your keycap) | `KeyRecorder.svelte` (the look only), `.keycap` and `.keycap--hero`, `FirstRun.svelte` |
| `kit/number.rs` | The number field with a unit: the custom limit, the bitrate, the cap. Digits only, its limits, the arrow keys, what happens with an empty or a too large value | each number input of `Settings.svelte`, `Editor.svelte` and `HighlightsSection.svelte`; build it on `kit::TextInput` |
| `kit/findings.rs` | The list of the findings of the PC check, worst first, with the level mark, the name, the detail, the fix and its button | `PcFindings.svelte`, `fn8_view::pc_check`, spec section 21 |
| `kit/update_bar.rs` | The update bar: `Update ready`, `Install`, the download with its progress and `Cancel`, the notes behind `?` | `UpdateBar.svelte`, `fn8_view::update_check`; the state is the part `PartKind::Update` of the model |
| `kit/lost_bar.rs` | The lost bar: a clip folder or a game folder that is gone | `LostBar.svelte`, `fn8_view::format` (`lost_bar`) |
| `kit/speaker_name.rs` | The name of a speaker: the number cell and the name that the user types, with its limit and its keys | `SpeakerName.svelte`, `fn8_view::speakers` (`MAX_SPEAKER_NAME`), spec section 22 |

## Rules

1. A control draws what it gets and tells its change through a callback. It never calls the backend, never reads a file, and never starts a timer that runs while nothing changes. The values come from the screen (or from the part of the model that the table names).
2. The states of each control are those of its Svelte component and its CSS: rest, hover, press, focus, disabled, and its own states (over the limit, listening, a download that runs). A state differs by a symbol, a fill or an inversion, never by a hue.
3. Mouse and keyboard: each control that takes input works with a click, with Tab and with its keys, shows the focus ring after keyboard input, and has a name for a screen reader. A control that takes keys sets the key context `Control` (the string; WP-GP0H adds the constant `kit::CONTROL` in the same round, and the integrator joins them at the merge), so that a plain key of a screen never takes its keys.
4. Motion: only what `design/v2/spec.md` section 23 gives the control (the progress fill), through `kit/motion.rs`. A motion that ended draws no frame. With motion off, the end state shows at once.
5. Each text and each number format comes from `fn8-view`. If a rule is missing there, write the small function in your file, private, and name it in your report.
6. The gallery: each control gets a group in `gallery/shared.rs` with live controls first (they keep their value and react: the number field takes digits, the speaker name takes text, `Install` starts a progress that you fake with a timer of the gallery, a finding button shows a snackbar with its name) and then its state rows. The owner clicks through this tab in the demo: nothing in a live row is dead.
7. No real call: the demo, the tests and the pictures reach nothing on the PC. Your controls call nothing, so this holds when you follow rule 1.

## Acceptance (each is a test that fails when the limit is exceeded)

1. For each control: its states on the test platform of GPUI (no GPU), its keys, its disabled state, and its name for a screen reader. The number field: a letter is refused, a value above its limit is handled as the Svelte field does, Up and Down change it by its step.
2. Texts: for each text that a control shows, a test compares it with the function of `fn8-view` or with the text of the Svelte component.
3. The live rows of your gallery groups react: a test clicks or types into each live control and sees the change, with motion on.
4. Look (hidden GPU runs, the rule of your task text): the picture of the tab `Kit` with your groups passes the look checks (no hue, square corners, no sentence, each control has a name), dark and light, at 1280 x 800 and 2560 x 1440. Add the pictures of your groups to your report.
5. Idle: with your groups on the screen and no input, the window draws 0 frames in 10 s (the test of the base for this, with the tab `Kit` open).

## Your files

- `crates/fn8-app/src/kit/hatch.rs`, `bars.rs`, `keycap.rs`, `number.rs`, `findings.rs`, `update_bar.rs`, `lost_bar.rs`, `speaker_name.rs`
- `crates/fn8-app/src/gallery/shared.rs`
- `crates/fn8-app/tests/kit_shared.rs` (a new test file for your tests; use `mod common;` as `tests/kit.rs` does)

Read-only: everything else, also the other files of `crates/fn8-app` (WP-GP0H changes them in the same hours: `kit/mod.rs`, `gallery.rs`, `tests/kit.rs`, `tests/common/mod.rs`, `GPUI-KIT.md`). If you need a line in one of them (a `pub use`, a helper of the tests), do not edit it: write the exact line in your report, and work around it in your own files until the merge. If the slot files are not yet declared where you need them, say so in the first lines of your report.

## Checks

Through `scripts/low.cmd`: `cargo fmt -p fn8-app --check`, `cargo clippy -p fn8-app --all-targets -- -D warnings`, `cargo test -p fn8-app`, the hidden GPU picture run, and the idle test. After each GPU run, read the driver log before the next one.

## Final message

The whole report in your LAST message (the integrator reads only that one): the format of `COMMON.md` section 5, a table of the 8 controls (states built, tests, what differs from the Svelte component and why), the lines that you need in read-only files, the pictures of your gallery groups, dark and light, as Markdown images with absolute paths, and what GPUI 0.3.0 could not do.

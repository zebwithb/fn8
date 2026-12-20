# WP-GP13: the export queue in GPUI

Lane: Gemini 4 Neon, thought level high (agy). Depends on: the base of the GPUI app (merged). Beside you: 8 other screen packages, each in its own files.

## Goal

`docs/workplan/GPUI-SCREENS.md` has the rules of each screen package. You build the popup of the export queue: the list that the `Queue` button of the status bar and the key `Q` open. The owner asked for "an export queue", and decided: `Wait for game` (default off: the queue starts no job while a game records), and a close of the window with exports hides the window, finishes the queue, then exits.

The popup shows while exports run, so its cost matters: a percent step of a job draws its row, and a queue with no change draws nothing.

## Sources

- `ui/src/lib/components/Queue.svelte` (292 lines), the queue part of `ui/src/lib/components/StatusBar.svelte`, `ui/src/lib/exports.ts`.
- `design/v2/spec.md`: section 15 (the export queue: read its rules of the list, the states of a job, `Wait for game`, the copy rule and section 15.12 for the names and states), the parts of section 18 about the subtitles jobs in the queue (`subtitles`, `auto_subtitles`, `split_voices`, the 2 steps of a job, `No speech`, `Not split`), section 23 (the motion of a row).
- Mockups: the mockups of `design/v2/screens` with `queue` in their name.
- Logic: `fn8_view::{exports, format, subtitles, motion}`, the jobs part of the model (`PartKind::Jobs`), the types `QueuedExport`, `ExportState`, `JobKind` of `fn8-ui`.
- The rules of the web checks: `ui/scripts/queue-check.ts` and the rules `queue` of `design-check.ts`.

## Your files

`crates/fn8-app/src/shell/queue.rs`, `crates/fn8-app/tests/screens/queue.rs`.

## What to build

1. The popup: its head with the count and its buttons (`Run now` for the jobs that wait for the game, `Clear` for the finished ones), the switch `Wait for game`, the list of the jobs in the order of the queue, the empty state. It keeps what it has now: Esc and a press outside close it, and a press on the status bar leaves it to the `Queue` button.
2. A row for each kind and each state of a job: queued, waits for the game, runs with its progress bar (`kit::bars`) and its step for a subtitles job, done with its size badge and `Copied`, transcribed with its line count or `No speech`, failed with its reason and `Retry`, cancelled; `Cancel` for a job that runs or waits. Each text from `fn8_view::exports` and `fn8_view::format`.
3. The motion of a row that comes and goes (spec section 23), through `kit/motion.rs`.
4. The keys of the popup (the arrows over the rows, Del or its Svelte key for cancel, Enter) and the focus: the first row or the first button when it opens, and back to the opener when it closes.
5. The names and states for a screen reader (spec section 15.12): a job names its clip and its state, a progress bar its value, `Cancel` its clip.

## Acceptance (beside `GPUI-SCREENS.md` section 5)

1. Each kind and state of a job from mock jobs, with its text compared with `fn8_view`.
2. 10 percent steps of 1 job in a queue of 20: count the draws of a row that does not change (the limit is what GPUI 0.3.0 permits: a changed view draws its ancestors; state the number and why).
3. An open queue with no change draws 0 frames in 10 s.
4. `Cancel`, `Retry`, `Run now`, `Clear` and `Wait for game` call the model and the list follows the event.
5. The focus goes to the popup when it opens and back to its opener when it closes; Esc and a press outside still close it.
6. Pictures: the queue empty, with 1 job in each state, with a subtitles job in each of its 2 steps, with `Wait for game` on and jobs that wait.

## Not your work

The `Queue` button of the status bar and its count (the shell), the snackbar of a job that ended (the model), the export queue itself (`fn8-ui`).

## Notes from the last review of the base

1. The contract of the popup is in the doc comment of `shell/queue.rs` and in `GPUI-KIT.md` section 1: it gets the app view (a done job opens the editor), and it hears that it opens and closes (`shown`: take the focus at each open; `shown` and `new` run inside an update of the app view, so do not read or update `app` there). The shell keeps the popup for its close motion: while `!is_open()`, draw no click handler and no Tab stop.
2. The rows of the popup move with the arrows, so they set the key context of a control with arrows (`kit::CONTROL`). The popup never takes the keys of the shell: `Q`, `?`, Esc, Ctrl+1 and Ctrl+, still act.
3. The focus at a close belongs to the shell, not to you (this replaces "back to the opener" in item 4 and in acceptance 5): it goes to the `Queue` button when the button had the focus at the open and a key closed the queue, else to the open screen. Your test of acceptance 5 checks that the popup has the focus after each open, that Esc and a press outside close it, and that a key of the screen acts after the close.

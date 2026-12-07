# WP-AC10: the cap of the list `Highlights` does not hold the index while a file moves to the Recycle Bin

Lane: Opus 5.5, thinking medium (omp). Depends on: WP-AC6 (`fn8-library`, merge `15604ec`). Runs at the same time as WP-AC8 (the screens) and WP-AC9 (the region tap). They do not touch your files, and they do not change the API that you keep.

## Goal

The owner about fn8: "I always press the f8 key to clip". The list `Highlights` (`design/v2/spec.md` section 20.5) has a cap: over it, the oldest clips of the list go to the Recycle Bin ("It goes to the Recycle Bin. You can get it back, and the Recycle Bin grows with each match.").

`Library::enforce_highlights_cap` (`crates/fn8-library/src/highlights.rs`) holds the lock of the connection and an `IMMEDIATE` transaction while the recycler moves each file. A move to the Recycle Bin is a call of the Windows shell: nobody measured its time, and an antivirus or a slow disk can make it long. During it, each other write of the index waits: the index row of an F8 save in the recorder, and `Keep` and `touch` of the app. An F8 save must never wait for an automatic clean-up.

Change the cap so that no lock of the index is held while a file moves.

## What to build

1. For each clip that the cap takes: the move of the clip file (and of its tracks file and edited version) runs with no lock of the connection and no open transaction. The row goes in one short `IMMEDIATE` transaction after the move, with the memory of the label and the marks as today.
2. The file system is the judge between the cap and a `Keep` of the app at the same moment:
   - `Keep` moved the file first: the recycler finds no file. The clip is a kept clip of `Clips`, its row stays, and the clip is not in the result.
   - The cap moved the file first: `Library::keep` gives an error that says that the clip is gone, it moves nothing, and the row goes.
   - In no order a file is lost, moved 2 times, or left with a row that points to no file after the call returns.
3. A clip whose file does not move (the editor or a job has it open) stays with its row, and the next oldest clip goes, as today.
4. The rules of the list stay: the oldest first, only clips of the list, the result holds the clips that went, a row whose file was already gone before the call goes and is not in the result, and the memory keeps the label and the marks for a restore.
5. The API does not change: the same signature and the same meaning of the result. Update the doc comment of the function and rule 6 or 7 of the section "The list Highlights" in `lib.rs` if their text names the transaction.
6. `Library::replace_highlights`, `keep` and `unkeep` stay as they are: a delete and a rename on one drive are short.

## Tests (each rule is a test that fails when the rule breaks)

Temp folders and fake recyclers only. Never the real Recycle Bin, the real clip folder or the real index.

1. **No wait.** A fake recycler that sleeps 2 s for each file, and 3 clips over the cap. While the cap runs: `Library::add` on the same `Library` from another thread, and `Library::touch` on a second `Library` of the same index, each return in 200 ms or less. Run each 5 times in the test.
2. **`Keep` first.** A recycler that calls `Library::keep` for its clip (through a second `Library`) before it tries the move: the clip is kept, its row is in `Clips` with its label and marks, and the result of the cap does not have it.
3. **The cap first.** `Library::keep` right after the recycler moved the file and before the row went (a recycler that signals, and a test that waits for the signal): `keep` gives an error, no file is in the game folder, and after the cap returns the index has no row for the clip.
4. **The old tests** of the cap, the restore, the memory and the 2 programs on one index pass with no change of their meaning. If you must change one, say which and why.
5. `cargo fmt -p fn8-library`, `cargo clippy -p fn8-library --all-targets -- -D warnings`, `cargo test -p fn8-library`, the cost test (`cargo test -p fn8-library --release --test highlights_tests -- --ignored cost_`: 20 ms or less for the cap with 600 clips), and `cargo check -p fn8 -p fn8-ui --all-targets`.

## Deliver

1. The change, the tests, the doc lines.
2. Your final message: what holds which lock now (in 5 lines or fewer), each test count, the numbers of the cost test, and each race that you found and did not close.

## Your files

- `crates/fn8-library/src/highlights.rs`, `crates/fn8-library/tests/highlights_tests.rs`, and the doc lines of `crates/fn8-library/src/lib.rs` that name the cap.

Read-only: everything else.

## Rules

1. COMMON.md applies. The crate has no `unsafe` and no Windows call.
2. Run each build and each test through `scripts/low.cmd`: the owner may play.
3. Give counts in your report, not time estimates.

## Not in this package

The time of the real Recycle Bin (COMMON.md 2.5 permits it only to one live test). The storage cap of the list `Clips` (`Library::enforce_cap`). The recorder and the screens.

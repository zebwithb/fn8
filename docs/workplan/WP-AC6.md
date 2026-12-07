# WP-AC6: the list `Highlights` in the clip library (`fn8-library`)

Lane: Opus 5.5, thinking high (omp). Depends on: `fn8-library` (schema 5 on master), `fn8_types::highlight`, and the design `design/v2/spec.md` section 20. Runs at the same time as WP-AC5 (GPU read) and WP-AC4 (measurement). They do not touch your files.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" The feature is `Highlights`: fn8 saves a clip by itself at a kill, a multi-kill or a death of the player. The design is approved (spec section 20). The owner chose in forms (2026-12-07):

1. "An \"Auto\" list with a size cap. The oldest automatic clips expire. One key keeps a clip for good." The list is called `Highlights`: "Call it Highlights."
2. The cap at the start: "10 GB: about 500 clips".
3. A clip over the cap: "It goes to the Recycle Bin. You can get it back, and the Recycle Bin grows with each match."
4. Two kills with 9 s between them: "1 clip, label 2 KILLS. The second clip shows both kills, so it replaces the first clip."

You build the part of the library: where an automatic clip lives, its label and its marks, `Keep`, the cap, and the replace. A later package calls it from the recorder (which saves the clips during a match, also while the app is closed). Another later package builds the screens on it.

Read first: `design/v2/spec.md` sections 20.3 (rules 5 to 8), 20.5 (all of it) and 20.15 (needs 4, 5, 6 and 9, decisions 3, 5, 10 and 16), and the doc comment of `crates/fn8-library/src/lib.rs`.

## Rules of the data (decided by the integrator)

1. **The folder.** A clip of the list `Highlights` is a file in `<clip folder>\Highlights\`, with the name of each clip: `<Game> YYYY-MM-DD HH-MM-SS.mp4`. Its tracks file and its edited version are next to it, as for each clip. The folder name `Highlights` is not a game: the scan never gives a clip the game `Highlights`. A game that has this name gets another folder name (propose it, and test it).
2. **The index (schema 6).** For each clip: whether it is in the list `Highlights`, its label (`fn8_types::highlight::HighlightLabel`, or none), its marks (`HighlightMark`: the kind and the time in the clip), and whether the user touched it.
3. **Label and marks also live outside the list.** A kept clip keeps them. An F8 clip can get them (spec 20.3, "F8 and a highlight", rule 3).
4. **Touched** (spec 20.3, rule 7): the user opened, copied, renamed or selected the clip, or a job reads it. The app calls one function for it. A write of the user through the library (a new title, a new file name, edits, an edited version) also sets it. It never goes back.
5. **Keep** (spec 20.5): the clip, its tracks file and its edited version move from `Highlights\` to `<clip folder>\<Game>\`, with the same name (a name that is taken gets ` (2)`, as `clip_path` does). The clip leaves the list. It keeps its label, its marks, its edits, its transcript and its title. `Keep` does not set the favorite. The reverse (`Undo`) moves it back, into the list, at its old place in the order.
6. **The cap** (spec 20.5, "The cap", rules 1 to 11):
   - It counts only the clips of the list `Highlights`, with their tracks files and edited versions.
   - `Library::total_bytes` and `Library::enforce_cap` are the storage of the list `Clips`. They count and take only clips that are not in the list `Highlights`.
   - Over the cap, the oldest clips of the list go to the `Recycler`, until the list is at the cap or below it.
   - A clip whose file cannot move (the editor or a job has it open) stays, and the next oldest clip goes.
   - The function gives the paths of the clips that went.
7. **Expires next** (rule 6): a function gives the oldest clips that the cap takes when a given count of bytes arrives. The caller gives the bytes (5 times the clip limit).
8. **Restore** (rule 5, and need 4 of 20.15): a clip that the user restores from the Recycle Bin of Windows is a file in `Highlights\` again. The next scan puts it into the list again, with its label and its marks. So the index must keep the label and the marks of a clip that went to the recycler. Give a limit for what it keeps (for example the newest 2,000), and test it.
9. **A file with no stored label.** A scan can find a file in `Highlights\` that the index never had (the index was deleted, or the user copied the file there). It is a clip of the list with no label and no marks. Its game comes from its file name (the name without the date and the time). A name that does not fit gives `Unknown`.
10. **Replace** (spec 20.3, rules 6 to 8, and decision 16 of 20.15). The recorder decides which clips a new clip replaces (`fn8_highlights::replaced`). The library does it, and it is the guard:
    - It deletes a replaced clip for good, with no recycler. This is the one exception to the rule "fn8 never deletes a file permanently". Write the exception and its reason into the doc comment of `lib.rs`: the new clip shows each highlight of the replaced clip, and no user touched the replaced clip.
    - The function takes the new clip and the clips to replace. It deletes a clip only if all of this is true: the clip is in the list `Highlights`, it is not touched, its file is inside the folder `Highlights`, and the new clip is in the index and its file is on the disk with the size of its index row (more than 0 bytes).
    - A clip that fails a guard stays. The function gives the paths that it deleted.
    - It reads the touched flag in the same transaction that removes the row, so that a `Keep` or a touch of the app at the same moment wins.
11. **Two programs.** The recorder adds, replaces and applies the cap. The app reads, keeps and touches at the same time. Use the pattern of the crate (WAL, the busy timeout, `IMMEDIATE` write transactions). No function scans the folder except `scan`.

## The API

Additive only. Do not change the signature of an existing public function, and do not add a field to `ClipRecord` or to `fn8_types::clip::ClipMeta`: the recorder and `fn8-ui` build on them, and other packages change those crates now. Existing callers must compile with no change.

A proposal (keep the meaning, choose better names if you find them). Write the final API and its rules into the doc comment of `crates/fn8-library/src/lib.rs`: it is the contract for the recorder package and for the screens package.

```
highlight_path(clip_root, game, stamp) -> PathBuf                       // in `Highlights\`, with the collision rule of clip_path
ClipHighlights { label: Option<HighlightLabel>, marks: Vec<HighlightMark>, listed: bool, touched: bool }
Library::add_highlight(&ClipMeta, label, &[HighlightMark])              // a new clip of the list
Library::set_highlights(path, label, &[HighlightMark])                  // label and marks of a clip of the list Clips
Library::highlights(path) -> Option<ClipHighlights>
Library::all_highlights() -> Vec<(PathBuf, ClipHighlights)>             // each clip with highlight data, both lists
Library::touch(path)
Library::keep(path) -> PathBuf            Library::unkeep(path) -> PathBuf
Library::highlights_bytes() -> u64
Library::enforce_highlights_cap(cap_bytes, &dyn Recycler) -> Vec<PathBuf>
Library::expiring_highlights(cap_bytes, room_bytes) -> Vec<PathBuf>
Library::replace_highlights(new: &Path, old: &[PathBuf]) -> Vec<PathBuf>
```

`Library::list`, `Library::records` and `Library::get` give each clip of both lists, as today. The caller reads the list of a clip from `ClipHighlights::listed`.

## Tests (each rule is a test that fails when the rule breaks)

Temp folders and a fake recycler only (COMMON.md 2.5). Never the real Recycle Bin, and never the real clip folder or the real index.

1. Each rule 1 to 11 above, with the cases of spec 20.5: keep and undo (with a tracks file and an edited version, and with a name that is taken), the cap (the oldest first, a kept clip never, a clip in use is skipped, the storage cap of `Clips` does not take a clip of the list and does not count it), expires next, restore after the cap and after `remove`, a file with no stored label, a game with the name `Highlights`.
2. Replace: each guard alone (kept, touched, outside the folder, the new clip not in the index, the new file missing or empty), the good case (the files and the row are gone, and nothing went to the recycler), and a touch from a second `Library` on the same index right before the replace.
3. Migration: an index of schema 5 with values that are not the default (favorite, title, edits, an edited version, a transcript, tracks, `auto_subtitles`) opens as schema 6, and each old value is the same. No clip is in the list after the migration.
4. Two `Library` values on one index: one adds 50 clips to the list and applies the cap, the other keeps and touches clips at the same time. No error, no lost clip, and the sizes agree with the files at the end.
5. Cost: with 600 clips in the list, `enforce_highlights_cap` (2 clips over the cap) and `replace_highlights` (2 clips) each take 20 ms or less as the median of 20 runs, with the fake recycler, in a release build (`#[ignore]`, name starts with `cost_`). Print the numbers.
6. `cargo fmt -p fn8-library`, `cargo clippy -p fn8-library --all-targets -- -D warnings`, `cargo test -p fn8-library`, and `cargo check -p fn8 -p fn8-ui --all-targets` (the callers compile with no change).

## Deliver

1. The code, the tests, and the API with its rules in the doc comment of `lib.rs`.
2. Your final message: the API in 15 lines or fewer, each test count, the numbers of the cost test, each place where you changed a rule of this brief (with the reason), and the open points for the recorder package and for the screens package.

## Your files

- `crates/fn8-library/**`, `Cargo.lock`.

Read-only: everything else. This includes `crates/fn8-types` (the types of `fn8_types::highlight` are on master), `crates/fn8`, `crates/fn8-ui` and `ui/`.

## Rules

1. COMMON.md applies. The crate has no `unsafe` and no Windows call.
2. The examples in tests and comments use invented data (the user `Sam`, games that everybody knows).
3. Run each build and each test through `scripts/low.cmd`: the owner may play.
4. Give counts in your report, not time estimates.

## Not in this package

The save of an automatic clip in the recorder, the decision which clip replaces a clip, the settings, the commands of the app, the screens. `Save` in the editor that keeps a clip (the screens package calls `keep`). The question whether a drive has a Recycle Bin (decision 15 of spec 20.15).

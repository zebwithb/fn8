# WP-AC8: build the screens of Highlights in the window

Lane: Opus 5.5, thinking high (omp). Depends on: WP-D15 and WP-AC2 (design, `design/v2/spec.md` section 20, approved, merge `a51758c`, review fix `9f4447e`), the contract `98d968b` (`[highlights]`, `Status.highlights`, the event `highlight_saved`), WP-AC6 (`fn8-library`: the list `Highlights`, merge `15604ec`), WP-AC3 (`fn8-highlights`: the games with a detector). Runs at the same time as WP-AC7 (the recorder: `crates/fn8/**`). It does not touch your files.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" The feature is `Highlights`: fn8 saves a clip by itself at a kill, a multi-kill or a death of the player. The recorder package saves the clips. You build the window side of section 20: the section of the settings, the 2 lists of the library, `Keep`, the cap meter, the signs of the detection state, and the highlights lane of the editor.

## The owner's choices (binding)

1. Section 20 is approved: "Yes to the look. Call it Highlights."
2. The list: "An \"Auto\" list with a size cap. The oldest automatic clips expire. One key keeps a clip for good."
3. Two kills with 9 s between them: "1 clip, label 2 KILLS. The second clip shows both kills, so it replaces the first clip."
4. On at first use: "Multi-kill, Ace, Clutch. Kill and Death stay off until you turn them on (2 clicks)."
5. The cap: "10 GB: about 500 clips". Over the cap: "It goes to the Recycle Bin. You can get it back, and the Recycle Bin grows with each match."
6. Step 1: "Step 1 now: Kill, Multi-kill and Death. Ace and Clutch come in step 2, after one more measurement. Until then, an ace in 30 s has the label 5 KILLS."

## The look (the owner's words, binding)

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols".
- Grayscale only, monospace, `border-radius: 0`, labels of 1 to 3 words, no visible non-data text over 6 words, help glyphs with tooltips, each action a button with words. States differ by symbol, fill or inversion, not by hue.

## Step 1 and the design (decisions of the integrator, binding)

1. **The kinds follow the data.** A row of a kind shows only if the detector of a game gives that kind: a kill gives the rows `Kill` and `Multi-kill`, a death gives `Death`, an ace gives `Ace`, a clutch gives `Clutch`. The real backend has Valorant with kills and deaths, so the app shows 3 rows. The mock has the games and the kinds of the mockups (5 rows), so the design check compares the whole design. A kind with no row keeps its value in the settings.
2. **`No detection` in step 1.** fn8 has 2 tests (`status.highlights.lost.reason`), and neither is a game update. So the info bar has the button `Turn off` only (no `Check update`), and its tooltip follows the reason:
   - `picture_shape`: `fn8 reads the kill feed only in a 16:9 picture, so it saves no highlights now, but F8 works.`
   - `black_bars`: `The picture has black bars, so fn8 cannot read the kill feed and saves no highlights, but F8 works.`
   Update sections 20.6 and 20.10 of the spec and the 2 mockups `settings-highlights-lost.html` and `library-highlights-lost.html` to this.
3. The info bar `No detection` shows while `status.highlights.lost` is not null. That is also after the game closed (spec 20.6, info bar, rule 4).
4. A text that names the games (the empty list, spec 20.10) has the names of the games with a detector from the backend, not fixed names.
5. An automatic save shows no snackbar and plays no sound in the window. The new card is the sign (spec 20.8, 20.5 "The cap" rule 4).
6. `Expires next` with no size limit (Advanced): the room is 5 times the size of the newest clip of the list.

## The engine API (the doc comment of each crate is the truth)

- Settings: `config.highlights` (`enabled`, `kill`, `multi_kill`, `ace`, `clutch`, `death`, `cap_bytes`, `sound`, `games_off`). 1 GB = 1,000,000,000 bytes. The field `Cap` takes whole numbers from 1 to 100.
- State: `status.highlights.state` (`off`, `idle`, `unsupported`, `game_off`, `watching`, `lost`) and `status.highlights.lost` (`{ game, since_ms, reason }` or null). `idle` with a game that records shows as `Ready`.
- Event: `{"type":"highlight_saved","path":…,"bytes":…,"replaced":[…],"expired":N}`. The recorder sends no `clip_saved` for an automatic clip.
- Games: `fn8_highlights::games()` gives each game with a detector and its kinds (add the crate to `fn8-ui`).
- Library (WP-AC6, the section "The list Highlights" of the doc comment of `crates/fn8-library/src/lib.rs`): for each clip `Library::highlights(path)` gives `ClipHighlights { label, marks, listed, kept, touched }` (`fn8_types::highlight::{HighlightLabel, HighlightMark}`, `HighlightLabel::text()`), and `Library::all_highlights()` gives each clip with highlight data. `Library::keep(path)` and `Library::unkeep(path)` give the new path (`NotListed`, `NotKept`). `Library::touch(path)`. `Library::highlights_bytes()`, `Library::expiring_highlights(cap_bytes, room_bytes)`, `Library::highlights_folder()`. `Library::list`, `records` and `get` give the clips of both lists, and `Library::total_bytes` counts only the list `Clips`. The `Undo` of `Keep` is `unkeep`. The `Undo` of a delete is `Library::add`, as today: it gives the label and the marks back.

## What to build

1. **Settings > Highlights** (spec 20.4): the section between `Games` and `Subtitles`, the 2 rows while `Save highlights` is off, the rows of the kinds (decision 1), `Cap` with the info bar `Clips expire` and `Undo`, `Sound`, the list `Games` with the 5 states of a row, the first use (the tooltip of `Reads` opens by itself one time). Each change writes the settings and reloads the recorder, as each other row.
2. **The library** (spec 20.5): the 2 tabs and when they show, the counts, the game list of the list that shows, the cap meter, `Expires next`, the card of the list (label, no star, `Keep`, the `More` menu), `Keep` with the snackbar `Kept` and `Undo`, the selection toolbar, the search in the label, the empty list, the path of the status bar. A clip of `Clips` with a highlight shows its label too.
3. **Touched** (spec 20.3, rule 7): the app tells the library when the user opens a clip of the list in the editor, copies it, renames it or selects it. It calls `Library::touch` before it opens or reads the file: the recorder deletes a replaced clip in another program, and a touch that comes first stops it. A touch of a clip that is gone gives `NotFound`: then the card goes away.

   **In use** (spec 20.5, "The cap", rule 9): the cap of the recorder skips a clip only if its file does not move. A file that a program reads with delete sharing does move. So while the editor shows a clip of the list, and while an export job or a subtitles job reads one, the app holds a handle of the file that does not share delete access. `Keep`, `Rename` and `Delete` of the app itself must still work for that clip.
4. **The event `highlight_saved`**: the lists, the counts and the meter follow it, and a replaced card goes away. No full reload of the window.
5. **The detection state** (spec 20.6): the tag `HIGHLIGHTS` or `NO DETECTION` in the recorder status with its full text, the rows of the games, and the info bar `No detection` in the library (both lists) and below the list `Games`. `Turn off` adds the game to `games_off`.
6. **The editor** (spec 20.7): the highlights lane with the marks and their lines, N and Shift+N, the label and `Keep` in the header, `Kept` after it. `Save` keeps the clip, `Save as new` does not (spec 20.5).
7. **Keys and names** (spec 20.10 to 20.12): K, H, N, Shift+N, the Keys lists, each tooltip, each name for a screen reader.
8. `ui/scripts/design-check.ts` gets the rules of the check "mockups: highlights" (spec 20.14).

The component `ui/src/lib/components/Highlight.svelte` marks search hits, and the subtitle panel has a row `Highlight`: both stay. Give the new parts names that a reader can tell apart (for example `HighlightsSection.svelte`, `HighlightTag.svelte`, `ListTabs.svelte`, `CapMeter.svelte`). Put the new screens into files of their own, so that the changes of `Settings.svelte`, `Library.svelte`, `Editor.svelte` and the top bar stay small: another work lane changed those files a short time ago.

## Your files

- `ui/**`, `crates/fn8-ui/**`, `Cargo.lock`.
- `design/v2/spec.md` section 20, and the 2 mockups of decision 2 with their screenshots (`design/v2/build.py`, `design/v2/screens/`, `design/v2/screenshots/`, `design/v2/check.py` only if needed). `python design/v2/check.py` must end with 6 PASS.

Read-only: everything else. This includes `crates/fn8-types`, `crates/fn8-library`, `crates/fn8-highlights` and `crates/fn8`. If a part on master has a fault, report it and do not change it.

## Acceptance (each item is a check that fails when the limit is exceeded)

1. `cd ui && bun run check && bun test` pass. Rust fixtures parse with exact keys in `contract.test.ts`: clips with each label, with marks, in each list, with `Expires next`; the games with their kinds; each state of `status.highlights` with each reason.
2. The mock has each state of the 13 mockups of the window of section 20 (all but `tray-highlights.html` and `components-highlights.html`). `bun run design-check` renders each next to its mockup, dark and light, 0 problems. `bun run timeline-check` passes with the highlights lane.
3. A test for each rule of the screens that repeats an engine rule uses a Rust fixture with the answers of the engine: the kinds that show (the real list gives 3 rows, the list of the mock gives 5), the label text, `Expires next` and the meter (`expiring_highlights`, `highlights_bytes`), the state of each row of a game.
4. `Keep` and `Undo` in a Rust test with a real `Library` in a temp folder: the files move, the counts of the 2 lists change, and the label and the marks stay. Each of the 4 actions of "Touched" sets the flag (a test). "In use" as a test: with the handle of the editor open, `Library::enforce_highlights_cap` with a recycler that moves the file (a rename into a temp folder) skips that clip and takes the next oldest clip, and after the editor closes, the clip can go. `Keep` works while the editor shows the clip.
5. `highlight_saved` in a test of the mock: a new card, a replaced card that goes away, the count of the tab and the meter. No snackbar.
6. `Save highlights` off and an empty list: the library has no tab and no new word (a test).
7. `cargo fmt`, `cargo clippy -p fn8-ui --all-targets -- -D warnings`, `cargo test -p fn8-ui`. Each command that the UI calls is in `generate_handler!` with matching names and arguments (grep in your report).
8. No check opens the real window, the tray, Explorer or the real Recycle Bin, and none reads the real settings, the real index or the real clip folder: say so in your report.

## Rules

1. COMMON.md applies. No window, no tray, no sound, no clipboard write. Run each build and each test through `scripts/low.cmd`: the owner may play. Never start or stop the owner's fn8. No `gpu_` test.
2. After a fresh checkout run `scripts/dev-setup.ps1` one time.
3. The repository is public: mock data is invented (the user `Sam`, games that everybody knows).
4. Before your final checks, merge `master` into your branch: other packages change the window at the same time.
5. Give counts in your report, not time estimates.

## Not in this package

The recorder and the tray (WP-AC7). The detector. A second text for a folder with no Recycle Bin (spec 20.15, decision 15). The stricter variant of spec 20.15, decision 9.

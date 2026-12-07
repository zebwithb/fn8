# WP-AC2: design of automatic clips, revision after the owner's answers (`Highlights`)

Lane: Fable 5.2, thinking high (omp). Depends on: WP-D15 (branch `t3/1b0b4e74`, spec section 20). WP-AC1 measures the detector at the same time.

## Goal

The owner saw the screens of WP-D15 and answered in a form (2026-12-07). The look is approved. 4 answers change the design. Change the design so that the mockups, the spec and the checks say what the owner chose. The integrator merges the design after this package. No UI package builds the screens before that.

## The owner's answers (form, 2026-12-07, binding)

| # | Question | Answer of the owner |
|---|---|---|
| 1 | The look and the word | "Yes to the look. Call it Highlights." |
| 2 | Two kills with 9 s between them | "B: 1 clip, label 2 KILLS. The second clip shows both kills, so it replaces the first clip." |
| 3 | The moments that are on when a user turns the feature on | "Multi-kill, Ace, Clutch. Kill and Death stay off until you turn them on (2 clicks)." This is the design of WP-D15. |
| 4 | The cap of the list at the start | "10 GB: about 500 clips" |
| 5 | A clip that goes over the cap | "It goes to the Recycle Bin. You can get it back, and the Recycle Bin grows with each match." |

## Start

Your worktree starts at master. Master does not have WP-D15. First run `git merge t3/1b0b4e74` in your worktree. This brief permits this one merge (COMMON.md 3.1 forbids each other merge). The branch holds WP-D15 and a merge of master with section 19, so the merge has no conflict. If it has one, stop and report `BLOCKED`.

## Change 1: the word

The feature, its list, its section of the settings and its lane are `Highlights`. One event is "a highlight". The 5 kinds keep their names: `Kill`, `Multi-kill`, `Ace`, `Clutch`, `Death`.

| Was | Is |
|---|---|
| `Moments`: the section of the settings, the tab of the library, the lane of the editor, the heads of the sheets | `Highlights` |
| `Save moments` | `Save highlights` |
| The tag `MOMENTS` of the top bar | `HIGHLIGHTS` |
| `No moments yet` | `No highlights yet` |
| `Next moment`, `Previous moment` | `Next highlight`, `Previous highlight` |
| The tray lines: `Moments: on`, `Moments: watching Valorant` and the 3 others | `Highlights: on`, `Highlights: watching Valorant` and so on |
| The end of the status name: `, moments on` and `, no moment detection` | `, highlights on` and `, no highlight detection` |
| The folder `Moments` | The folder `Highlights` |
| The key M for the 2 lists | H. The integrator found no use of H in the spec. Check it. |
| The proposal `moments.*` for the config | `highlights.*` |

Rules:

1. No "moment" stays: not in a visible text, a tooltip, an `aria` name, a file name, a class, a `data-` attribute, the name of a check or of a self-test case, or the text of section 20. At the end, `rg -i moment design/v2` prints nothing. If a hit must stay, name it in the report with the reason.
2. Rename the 15 pages and their 30 screenshots (`settings-highlights.html` and so on). Remove the old files with `git rm`.
3. Classes use the stem `highlight`, for example `.highlight-tag` and `.highlight-mark`.
4. Section 18 has the row `Highlight` of the subtitles (the color of the current word in `Word pop`) and the custom property `--sub-highlight`. Do not change them. The table of new words says the difference in one line: `Highlight` is a color of the subtitles, `Highlights` are the clips that fn8 saves by itself. If one screen shows both words (the editor with the tab `Subtitles` and the lane), say so in the report. The owner decides later if the subtitle row gets a different word.
5. `Highlights` has 3 more letters than `Moments`. Check each place where the word must fit: the 2 tabs of the library in the sidebar of 208 px with counts of 3 and 4 digits, the tag of the top bar next to a long game name, the tray lines (127 characters), the head of the lane. `check.py` must fail on a tab or a tag that cuts off its text.

## Change 2: the rule that puts highlights into one clip

Old (section 20.3): the label counts the kills of the group, and each group makes its own clip. 2 kills with 9 s between them make 2 clips that share 21 s.

New, the choice of the owner:

1. A highlight that can make a clip starts a wait of 4 s. A highlight in the wait starts the wait again. A lone kill starts a wait also when `Kill` is off and `Multi-kill` is on.
2. At the end of the wait, fn8 looks at the last 30 s (`clip.seconds`).
3. The label says what the clip shows. N of `<N> kills` is the count of the kills of the player in the 30 s of the clip, not in the group. The order of the labels stays: `Ace`, `Clutch`, `<N> kills`, `Kill`, `Death`. The label is the strongest one whose switch is on. If no label has its switch on, fn8 saves no clip.
4. `Kill` is the label of a clip that shows 1 kill. `Multi-kill` is the switch of the labels `2 kills` and higher. Thus each label still has 1 switch.
5. Replace: after the save, fn8 looks at the older clips of the list `Highlights`. If the new clip shows each highlight of an older clip, and the first of them is at 0:05 of the new clip or later, the new clip replaces the older clip. fn8 deletes the older clip for good, because the new clip shows the same highlights. The lead of 5 s is a number of the integrator: say so if a different number is better.
6. fn8 never replaces a clip that the user kept, opened in the editor, copied, renamed or selected, or that a job reads.
7. The rules for F8 stay (section 20.3, "F8 and a moment").

Show the rule on the sheet with pictures, as WP-D15 did. Show these cases, each with its result under the new rule:

| Case | Highlights | Result |
|---|---|---|
| A | 3 kills in 6.5 s | 1 clip `3 KILLS` |
| B | 2 kills with 9 s between them | 1 clip `2 KILLS`. The first clip is replaced: show it with a dashed frame. |
| C | A kill, and the death of the player 2 s later | 1 clip `KILL` with 2 marks |
| D | A slow ace: kills at 0:26, 0:33, 0:40, 0:59 and 1:02 | 2 clips: `3 KILLS` and `ACE` |
| E | 2 kills with 28 s between them | 2 clips `KILL` |
| F | `Kill` is off, `Multi-kill` is on, 2 kills with 9 s between them | No clip after kill 1. 1 clip `2 KILLS` after kill 2. |

Find the weak results of the new rule and show them, as WP-D15 did for the old rule. Write the new tooltips of `Kill` and `Multi-kill`: 1 sentence of 20 words or fewer for each.

## Change 3: the cap is 10 GB at the start

The mockups show `5`, `3.0/5 GB` and `5.0/5 GB`. Change each number, the examples of section 20.1 and the reason in section 20.13 (about 500 clips of 20 MB).

## Change 4: a clip over the cap goes to the Recycle Bin

1. Change the tooltip of `Cap`, the info bar `Clips expire`, the rules of the cap in section 20.5, decision 5 of section 20.15 and the examples.
2. One tooltip says that the disk space is free only after the user empties the Recycle Bin.
3. The mark `EXPIRES NEXT` stays.
4. A replaced clip (change 2, rule 5) does not go to the Recycle Bin.

## Also

1. Section 20.16: write the 5 answers of the owner above the table, as section 19.15 does. The Status line of section 20 says: approved by the owner, 2026-12-07, with the answers of section 20.16. Not built.
2. Decisions of the integrator on section 20.15. Write them into the section:
   - Confirmed: an automatic save does not copy to the clipboard, starts no subtitles job, plays no sound and does not change the tray icon.
   - Confirmed: an F8 clip that holds each highlight of a group stops the automatic clip of that group.
   - Confirmed: `Save` in the editor keeps the clip. `Keep` does not set the star. The main button of a card of the list is `Keep`. The keys K and N stay.
   - The wait stays 4 s. It is not a setting.
3. The numbers of the checks in the text: with section 19 on master, `check.py` has more pages and more self-test cases than section 20.14 says. Write the numbers that `check.py` prints.
4. 2 parts of the design do not change: the 3 kinds that are on by default, and the clip length of the settings.

## Deliver

- The changed mockups in dark and light with new screenshots. `python design/v2/check.py --screenshots` passes (through `scripts/low.cmd`). The worktree is clean at the end: if `git status` shows generated pages with an empty diff, the cause is the line ends (`build.py` writes LF, the checkout has CRLF).
- Section 20 of `design/v2/spec.md` agrees with the mockups in each word.
- In your report: 4 screenshots as Markdown images with absolute paths (the section of the settings, the list with the 2 tabs and the cap meter, the editor with the lane, the part of the sheet with the rule pictures), the output of `rg -i -c moment design/v2`, the weak results of the new rule, and the open choices for the owner as a short list of options.

## Your files

- `design/v2/screens/` and `design/v2/screenshots/` (the pages of WP-D15 and `index`), `design/v2/spec.md` (section 20, and the lines of sections 4 to 10 that WP-D15 changed), `design/v2/components.css` (the section of WP-D15), `design/v2/build.py`, `design/v2/check.py`.

Read-only: everything else. This includes sections 1 to 19 of the spec and the pages of the other packages.

## Rules

1. COMMON.md applies. Section 3.7: synthetic data only (the user `Sam`, invented clips, games that everybody knows).
2. Open no window: browsers run headless. Run long jobs through `scripts/low.cmd`: the owner may play.
3. Give counts in your report, not time estimates.

## Not in this package

Code in `ui/` or `crates/`. The detector (WP-AC1). The row `Highlight` of the subtitles.

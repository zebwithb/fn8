# WP-D15: design of automatic clips

Lane: Fable 5.2, thinking high (omp). Depends on: design v2 with sections 17 and 18 (on master). WP-D14 (log export, section 19, one row in Settings > App) runs at the same time: your section is 20. Keep your changes to the shared design files small and additive.

## Goal

The owner asked (2026-12-07): "new feature: auto-clipping, how do existing  software implement it and how can we make it better?" fn8 will save a clip by itself when a moment happens in the game. It finds the moment in its own recording. The research is in `docs/research/auto-clipping.md`: read it first. WP-AC1 measures the detector at the same time. You design the screens. The owner sees them before a UI package builds them.

## The owner's choices (form, 2026-12-07, binding)

1. Moments: `Kill` (each kill of the player), `Multi-kill` (2 or more kills in one fight), `Ace`, `Clutch`, `Death` (the player's own death). No clip for a round win or a match win.
2. Games: Valorant first, Overwatch 2 after it.
3. Automatic clips go into their own list with a size cap. The oldest automatic clips expire. One key keeps a clip for good.
4. An automatic clip always has the clip length from Settings (30 s now).
5. "No build before you see the screens."

## Rules from the research (binding)

1. Off by default. Off means off: no automatic clip, no label, no detector work.
2. Nothing during the match: no overlay, no pop-up, no counter. An automatic save plays no sound by default.
3. fn8 reads only its own recording. Players fear a ban from client programs that run beside the game. Say what fn8 reads, in 6 words or fewer, with a help glyph for the rest.
4. Detection can stop (a game update moves the screen elements). Other recorders then miss clips without a warning: this is the top complaint of players. Show for each game whether detection works. F8 always works.
5. The cap never deletes a clip that the user kept. Players lost clips to automatic deletion in other recorders ("It deleted over 100gigs of footage.").
6. Kills in the same seconds make one clip, not one clip for each kill. The clip ends 4 s after the last kill of the group, and its label counts the kills (for example `3 kills`). This rule is the integrator's: show it clearly, so that the owner can judge it.
7. One term for one thing. Section 17 uses `Auto` for the buffer mode. Pick another word for automatic clips and for their list, and give it in the table of new words.

## The look (the owner's words, binding)

- "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)" and "Make it more minimalist ... explanation can be solved with little symbols or helps symbols".
- Grayscale only, monospace, `border-radius: 0`, labels of 1 to 3 words, no visible non-data text over 6 words, explanations in help-glyph tooltips, secondary actions in the `...` menu. Each action is a button with words.

## What to design

1. **Settings:** where automatic clips live, the main switch (default off), one row for each game with its detection state, a game without support, a switch for each moment, the size cap of the list and what expires, the sound on an automatic save (default off).
2. **Library:** the list of automatic clips. For each clip: its label (`Kill`, `2 kills`, `Ace`, `Clutch`, `Death`), the game, the time. The key that keeps a clip, delete, multi-select, the cap meter, the clips that expire next, the empty state. How the user moves between this list and the kept clips.
3. **Editor:** markers on the timeline at each detected moment inside the clip.
4. **Tray:** the state in one line. No notification.
5. **States:** off. On, no game. On, game without support. On and watching. Detection lost. List full (the oldest clips expire). First use: what fn8 reads.
6. **Defaults:** propose the default cap and say why. Propose the keys.

## Deliver

- Mockups in `design/v2/screens/` (new files, dark and light, with screenshots), in the way of the existing mockups. Invented clips only.
- A new section 20 in `design/v2/spec.md`: each control, its key, its text, its `aria` name, the states, the data each control changes, and a table of new words at the top for the owner.
- `python design/v2/check.py` passes with the new pages (through `scripts/low.cmd`).
- In your report: 4 screenshots as Markdown images with absolute paths (the Settings group, the list with labels and the cap meter, a clip in the editor with markers, the detection-lost state).

## Your files

- New files in `design/v2/screens/` and their screenshots, `design/v2/spec.md` (section 20, and the lines of sections 4, 5, 6, 7 and 10 that it changes), `design/v2/components.css`, `design/v2/build.py`, `design/v2/check.py` only if your pages need it.

Read-only: everything else.

## Rules

1. COMMON.md applies. Section 3.7: synthetic data only (the user `Sam`, invented clips, games that everybody knows).
2. Open no window: browsers run headless. Run long jobs through `scripts/low.cmd`: the owner may play.
3. Give counts in your report, not time estimates.

## Not in this package

Code in `ui/` or `crates/`. The detector (WP-AC1). Screens that only Overwatch 2 needs.

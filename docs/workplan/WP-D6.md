# WP-D6: app icon, terminal-style spin-off of variant B

Lane: Fable 5.2, thinking high (omp). Wave 2. Depends on: WP-D5 (branch `t3/f8-app-icon`, head `673473c`, finished, not merged).

## Goal

WP-D5 drew 3 app icons: A (white tile, black F8), B (black key cap, white F8), C (letters only). The owner looked at the preview sheet and said (2026-12-05):

"icon B seems p good, but it looks like too much like 7zip, how about we have a more modern terminal esque spinoff?"

So: keep what the owner liked in B (the key-cap idea, a dark shape with light "F8"), and make it look like a modern terminal, clearly not like the 7-Zip icon (a solid black square with bold white letters that fill it).

The owner's earlier words that still apply:

- "also the icon should be a clean looking F8". The name fn8 comes from "I always press the f8 key to clip".
- The look of design v2, which the owner approved: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)", and "Make it more minimalist". Modern, not retro: no scanlines, no CRT glow, no green phosphor.
- Rejected: the first design (pink and blue accents, rounded cards). Black, white and grays only. Square corners only. No gradients.

Ideas to try (you may find better ones): a prompt chevron before the letters (`>F8`, `›F8`); a block or underscore cursor after them (`F8▌`, `F8_`); a terminal window frame with a thin title bar and the letters inside; brackets (`[F8]`); monospace pixel letters like a terminal font; an outline instead of a solid fill, so it does not read as a solid tile with letters. At 16 px some details must go: decide per size what stays, so "F8" stays readable.

## Your files

- `design/v2/icons/app/**`, `assets/app/**`, `crates/fn8-ui/icons/**`

Read-only: everything else. `fn8.exe`, `fn8-update.exe` (through `embed-resource`) and `fn8-ui.exe` (through Tauri) embed `crates/fn8-ui/icons/icon.ico`: keep that path and file name.

## Start

1. In your worktree, run `git merge --no-ff t3/f8-app-icon -m "Bring in WP-D5"`. This one merge of that branch is allowed. It brings the generator, the checks, the pixel drawings and the preview script.
2. Read `design/v2/icons/app/README.md`, `references.md`, `make_app_icon.py`, `check.py`, `preview.py`, and look at `preview.png`.

## Deliver

1. References first, added to `design/v2/icons/app/references.md`: the 7-Zip icon (what to avoid, and why B looks like it), and the icons of modern terminals (for example Windows Terminal, Warp, Ghostty, WezTerm, Alacritty, kitty): what makes them read as "terminal". URL, what you took, what you rejected. Copy no assets.
2. Four new variants, named D, E, F, G, each a terminal-style spin-off of B, with hand-drawn pixels at 16, 20, 24 and 32 px and a vector master for 40 to 256 px, through the same generator (`--variant D` and so on). Keep A, B and C in the generator.
3. A preview sheet with B and the 4 new variants side by side, at every size, on a dark and a light background, in context (title bar 16 px, taskbar 24 and 32 px next to the tray icons, desktop 48 and 256 px). Put B first, labeled `B (now)`.
4. A recommendation among D to G, written to the real files (`crates/fn8-ui/icons/**`, `assets/app/fn8.svg`). The owner picks the final one; the generator switches with one flag.

## Acceptance (fail when a limit is exceeded)

`python design/v2/icons/app/check.py` exits 0 with the new variants included, and each rule still fails on its bad input:

1. Grayscale only, the 8 ICO sizes at 32-bit, no rounded corners or arcs in the masters, the same bytes on a second run.
2. Letters readable: at 16 px, the "F" and the "8" are separate shapes on a dark and a light background (extend the rule to the new variants; a cursor or chevron must not touch the letters).
3. New rule: at 32 px, the dark fill of the icon tile is at most 60% of its area, or the variant uses an outline or a frame. This keeps the new variants from being a solid tile with letters, like 7-Zip. Show that B fails this rule and the new variants pass it.

In your final report, show the preview sheet as a Markdown image with an absolute path, and name your recommended variant.

## Rules

COMMON.md applies: nothing visible or audible (headless renders only), start no sub-agents, commit only on your branch.

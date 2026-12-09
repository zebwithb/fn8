# WP-MO1: design of motion in the fn8 window

Lane: design, Opus 5.5 thinking high. Depends on: design v2 on master (sections up to 22). Your section is 23. It replaces section 3.11 when the owner approves it. Package WP-MO2 builds it in `ui/` after the owner's yes.

## Goal

The owner said (2026-12-10): "what i want to do is add clean, responsive and fast animations to the app".

Today the app has almost no motion (section 3.11: every state changes at once, only a progress fill moves for 100 ms). The owner wants motion that feels clean, responsive and fast. Design it, show it so the owner can judge it by eye, and write the rules that a check can enforce.

## The owner's direction (binding)

- The look: "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)". Modern, not retro: no scanlines, no CRT effects. Grayscale only, monospace, `border-radius: 0`.
- "Make it more minimalist": motion must not add decoration.
- The owner asked in the same talk which animation libraries avoid the "AI slop" look. The answer that the owner read, and that this package follows:
  1. Animate only a response to the user or a change of state. No fade-in of every element on load or on scroll (`opacity: 0; translateY(20px)` on each section is the "AI slop" look).
  2. No floaty springs, no bounce, no overshoot. Use `linear` or a sharp ease-out such as `cubic-bezier(0.2, 0, 0, 1)`.
  3. Short: UI motion 150 to 300 ms at most, a terminal feel can be shorter.
  4. Animate only `transform`, `opacity` and `clip-path`. No glow, no blur, no shadow loops, no animated gradients.
  5. `prefers-reduced-motion: reduce` turns all motion off.

## Hard limits (fn8 runs beside a game)

1. Zero work while idle: no infinite animation, no keyframe loop, no `requestAnimationFrame` loop for decoration. An idle window repaints nothing (today it repaints nothing: `docs/research/perf-audit-ui.md`, finding about idle repaints).
2. Compositor only: `transform`, `opacity`, `clip-path`. Never animate `width`, `height`, `left`, `top`, `margin` or `padding` (layout work). The 2 progress fills that use `width` today move to `transform: scaleX()`.
3. Responsive: input never waits for an animation. A click, a key or a hover reacts in the same frame. Each animation can be interrupted, and a new input starts from the current state. Hover and press stay instant (0 ms) unless you show a reason.
4. No new npm dependency. Use CSS transitions, Svelte 5 built-ins (`svelte/transition`, `svelte/animate` with `flip`, `crossfade`) and the View Transitions API (`document.startViewTransition`, same-document: WebView2 is Chromium, so it works there). If a place truly needs a library, write why, and the integrator decides.
5. `prefers-reduced-motion: reduce` gives 0 ms for all of it.

## What to design

1. Pick the places that move. Candidates (pick 8 or fewer, the most useful first, and say why each one helps the user):
   - The screen change Library to Editor (the clip card opens into the player: a shared element with View Transitions).
   - A new clip card after F8 (today: a frame for 2 s).
   - Rows of the export queue: add, finish, remove, reorder (`flip`).
   - Menus (`...`), popovers, tooltips, the `Wheel` popover: open and close.
   - Snackbar in and out.
   - The selected cell of a segmented control or switch (`Off`/`Auto`/`On`): the inverse fill moves to the new cell.
   - Timeline: fold and unfold of lanes, the `Subtitles` workspace.
   - Progress fills, `Copied`.
2. Give 2 or 3 variants of the whole motion system that the owner can compare by eye. For example: `Snap` (60 to 100 ms, `linear` or `steps()`, the most terminal), `Quick` (120 to 180 ms, sharp ease-out), and the current state (`Off`, 0 ms) as the reference. Each variant is a small set of tokens (durations and curves), not new rules for each place.
3. Name the motion tokens (for example `--dur-move`, `--ease-out`) and say which old tokens of `tokens.css` they replace or keep.
4. Write the check rules that WP-MO2 adds to the design check, each one able to fail: a transition or animation of a layout property, a duration above the largest token, `infinite` iteration, a missing reduced-motion override, a hue in an animated value.

## Deliver

- `design/v2/motion/demo.html`: ONE self-contained page (inline CSS and JS, no network, no external file, under 300 KB) that shows each chosen place with real fn8 parts (use the classes and tokens of `design/v2/components.css` and `tokens.css`, copied inline). The owner picks the variant with a control at the top (`Off` / variant A / variant B ...) and replays each place with a button or a key. Dark theme first, a light toggle. Synthetic data only. The integrator shows this page inline in the owner's chat, so it must work in a sandboxed frame of about 1000 px width with no server.
- A new section 23 in `design/v2/spec.md`: the places, the variants and their tokens, the check rules, a table of new tokens at the top, the change to section 3.11 (proposal, marked as waiting for the owner), and questions for the owner as multiple choice at the end (the variant, and any place where you are not sure). Ask also: a `Motion` setting in Settings > App (`Off` / on), yes or no.
- `python design/v2/check.py --screenshots` passes (through `scripts/low.cmd`).
- In your report: the path of `demo.html`, 2 or 3 PNG frames taken in the middle of a motion (headless browser) as Markdown images with absolute paths, the token table, and the counts (places, variants, check rules).

## Your files

- New: `design/v2/motion/**`.
- `design/v2/spec.md`: section 23, and only a pointer line in section 3.11.
- `design/v2/check.py` only if your demo page needs an exception there (say why).

Read-only: everything else, including `ui/` and `design/v2/tokens.css` (WP-MO2 changes the tokens after the owner's yes).

## Rules

1. COMMON.md applies. Section 3.7: synthetic data only (the user `Sam`, invented clips and games).
2. Open no window: browsers run headless. Play no sound. Run long jobs through `scripts/low.cmd`: the owner may play a game.
3. Give counts in your report, not time estimates.

## Not in this package

Code in `ui/` or `crates/`. Changes to `tokens.css`. Performance work of the WP-PF packages (another thread owns `ui/` changes for performance: the playhead `left` to `transform` change belongs there, not here).

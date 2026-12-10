"""Builds the self-contained motion showcase page: design/v2/motion/demo.html.

Reads design/v2/tokens.css, design/v2/components.css, the fake game footage
rules from design/v2/screens/mock.css, and the straight-line icon/wheel/wave
generators from design/v2/build.py. Writes one self-contained HTML file with
inline CSS and JS, zero network requests, and size well under 300 KB.

Usage:
    python design/v2/motion/build_demo.py
"""

from __future__ import annotations

import importlib.util
import re
import sys
from pathlib import Path

sys.dont_write_bytecode = True

HERE = Path(__file__).resolve().parent
V2 = HERE.parent
OUT = HERE / "demo.html"


def load_v2_build():
    spec = importlib.util.spec_from_file_location("fn8_v2_build", V2 / "build.py")
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def extract_footage_css(mock_css: str) -> str:
    """Extracts only the fake game footage classes from screens/mock.css."""
    marker = "/* ---------- Fixed positions of things that the product places with script ---------- */"
    head = mock_css.split(marker, 1)[0]
    return head.strip()


def upgrade_components_css(components_css: str) -> str:
    """Replaces the 2 legacy width transitions with compositor-only scaleX rules."""
    out = components_css.replace(
        "  transition: width var(--dur-progress) linear;",
        "  width: 100%;\n  transform-origin: left center;\n  transform: scaleX(var(--progress, 0));\n  transition: transform var(--dur-fast) var(--ease-linear);",
    )
    assert "transition: width" not in out, "expected all width transitions to be replaced"
    return out


def build_wave_svg(b, seed: str, spans: list[tuple[float, float]], label: str) -> str:
    levels = b.speech_levels(spans, 30.0, seed)
    peak = b.wave_path([p for p, _ in levels])
    rms = b.wave_path([r for _, r in levels])
    return (
        f'<svg class="spk-wave" viewBox="0 0 {b.WAVE_COLUMNS} 100" preserveAspectRatio="none" '
        f'role="img" aria-label="{label}">'
        f'<path class="wave-peak" d="{peak}"/>'
        f'<path class="wave-rms" d="{rms}"/></svg>'
    )


def build_wheel_svg(b, value: str) -> str:
    cell = next((c for c in b.WHEEL_CELLS if b.wheel_color(*c) == value), (13, 1))
    paths = "".join(
        f'<path class="wheel-cell" data-hex="{b.wheel_color(h, r)}" data-label="{"White" if r < 0 else f"Hue {h * 15} · {b.WHEEL_RINGS[r]}%"}" '
        f'd="{b.wheel_path(h, r)}" style="fill: {b.wheel_color(h, r)}"/>'
        for h, r in b.WHEEL_CELLS
    )
    now = f'<path class="wheel-now" id="wheel-now" d="{b.wheel_path(*cell)}"/>'
    text = f"Hue {cell[0] * 15} · {b.WHEEL_RINGS[cell[1]]}%"
    return (
        f'<svg class="wheel-face" viewBox="0 0 100 100" role="slider" tabindex="0" '
        f'aria-label="Hue and lightness" aria-valuemin="0" aria-valuemax="345" '
        f'aria-valuenow="{cell[0] * 15}" aria-valuetext="{text}">{paths}{now}</svg>'
    )


def main() -> int:
    b = load_v2_build()

    tokens_css = (V2 / "tokens.css").read_text(encoding="utf-8")
    # Remove the old --dur-progress comment block and add the proposed section 23 motion tokens.
    old_motion_block = re.search(
        r"/\* ---- Motion:.*?--dur-tray-flash: 1000ms;[^\n]*\n",
        tokens_css,
        flags=re.S,
    )
    assert old_motion_block, "could not locate motion block in tokens.css"

    proposed_motion_tokens = """/* ---- Motion (section 23 proposal): Quick is the default variant ---- */
  --dur-instant: 0ms; /* hover, press, focus, selection, drag, initial load, scroll */
  --dur-fast: 100ms; /* progress scaleX, fold chevron, Copied check, tooltip */
  --dur-enter: 130ms; /* menus, popovers, snackbar in, new card & queue row in */
  --dur-exit: 100ms; /* menus, popovers, snackbar out, removed queue rows out */
  --dur-move: 150ms; /* segmented/switch indicator, queue/grid/lane FLIP, workspace swap */
  --dur-screen: 180ms; /* Library to Editor View Transition (and back) */
  --ease-out: cubic-bezier(0.2, 0, 0, 1); /* sharp deceleration, zero overshoot */
  --ease-in: cubic-bezier(0.4, 0, 1, 1); /* sharp exit */
  --ease-linear: linear; /* progress fills and opacity cross-fades */

  /* State lifetimes (not animation durations; unchanged under reduced motion) */
  --dur-confirm: 2000ms; /* "Copied" state of a Copy button, frame of a new card */
  --dur-snackbar: 4000ms; /* snackbar lifetime */
  --dur-undo: 8000ms; /* lifetime of a snackbar with Undo */
  --dur-tray-flash: 1000ms; /* tray "saving" flash */
"""
    tokens_css = tokens_css[: old_motion_block.start()] + proposed_motion_tokens + tokens_css[old_motion_block.end() :]

    # Replace the old reduced-motion block with all 5 duration tokens + variant presets.
    old_rm = re.search(r"@media \(prefers-reduced-motion: reduce\)\s*\{.*?\}\s*\}", tokens_css, flags=re.S)
    assert old_rm, "could not locate reduced-motion block in tokens.css"
    variant_and_rm_css = """:root[data-motion="off"] {
  --dur-fast: 0ms;
  --dur-enter: 0ms;
  --dur-exit: 0ms;
  --dur-move: 0ms;
  --dur-screen: 0ms;
  --ease-out: linear;
  --ease-in: linear;
  --ease-linear: linear;
}

:root[data-motion="snap"] {
  --dur-fast: 60ms;
  --dur-enter: 80ms;
  --dur-exit: 60ms;
  --dur-move: 90ms;
  --dur-screen: 110ms;
  --ease-out: linear;
  --ease-in: linear;
  --ease-linear: linear;
}

:root[data-motion="quick"] {
  --dur-fast: 100ms;
  --dur-enter: 130ms;
  --dur-exit: 100ms;
  --dur-move: 150ms;
  --dur-screen: 180ms;
  --ease-out: cubic-bezier(0.2, 0, 0, 1);
  --ease-in: cubic-bezier(0.4, 0, 1, 1);
  --ease-linear: linear;
}

:root[data-motion="calm"] {
  --dur-fast: 140ms;
  --dur-enter: 180ms;
  --dur-exit: 130ms;
  --dur-move: 200ms;
  --dur-screen: 240ms;
  --ease-out: cubic-bezier(0.16, 1, 0.3, 1);
  --ease-in: cubic-bezier(0.4, 0, 1, 1);
  --ease-linear: linear;
}

@media (prefers-reduced-motion: reduce) {
  :root,
  :root[data-motion] {
    --dur-fast: 0ms;
    --dur-enter: 0ms;
    --dur-exit: 0ms;
    --dur-move: 0ms;
    --dur-screen: 0ms;
  }
}"""
    tokens_css = tokens_css[: old_rm.start()] + variant_and_rm_css

    components_css = upgrade_components_css((V2 / "components.css").read_text(encoding="utf-8"))
    footage_css = extract_footage_css((V2 / "screens" / "mock.css").read_text(encoding="utf-8"))

    # Icons dictionary serialized for JS use (exact straight-line paths from build.py).
    icon_names = [
        "check", "cross", "bang", "info", "more", "star", "star-off", "play",
        "back", "down", "plus", "bin", "volume", "mute",
        "state-off", "state-buffering", "state-saving", "state-auto",
        "minus", "edit", "fold", "unfold", "voice", "subs", "subs-off",
    ]
    ico = {name: b.ico(name) for name in icon_names}

    wave_you = build_wave_svg(b, "fn8 demo speaker 1 You", [(2.0, 6.2), (14.5, 19.8)], "Voice of You")
    wave_mira = build_wave_svg(b, "fn8 demo speaker 2 Mira", [(7.0, 13.4), (21.0, 26.8)], "Voice of Mira")
    wave_toby = build_wave_svg(b, "fn8 demo speaker 3 Toby", [(11.5, 16.0), (24.0, 28.5)], "Voice of Toby")
    wave_game = build_wave_svg(b, "fn8 demo game track", [(0.5, 29.5)], "Game audio")

    wheel_color_init = b.SPEAKER_COLORS[1][1]  # Cyan #33E0FF
    wheel_svg = build_wheel_svg(b, wheel_color_init)
    swatches_html = "".join(
        f'<button class="sub-swatch" type="button" role="radio" aria-checked="{"true" if hexv == wheel_color_init else "false"}" '
        f'aria-label="{name}" title="{name} · {hexv}" data-hex="{hexv}"><i style="background: {hexv}"></i></button>'
        for name, hexv in b.SPEAKER_COLORS
    )

    demo_css = r"""
/* ---------- Demo shell & section 23 motion styles ---------- */

html,
body {
  height: auto;
  min-height: 100%;
  overflow-x: hidden;
  overflow-y: auto;
}

body.motion-demo {
  background: var(--bg);
  color: var(--text);
  font: var(--font-body);
  padding-bottom: var(--space-12);
}

/* Sticky workbench header (fits cleanly inside 1000 px frame) */
.demo-bar {
  position: sticky;
  top: 0;
  z-index: 50;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
  min-height: 44px;
  padding: var(--space-2) var(--space-4);
  border-bottom: var(--line) solid var(--stroke-control);
  background: var(--surface);
}

.demo-bar-title {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  font: var(--font-body-strong);
  white-space: nowrap;
}

.demo-bar-controls {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
  margin-left: auto;
}

.demo-bar-group {
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
}

.demo-bar-group > .label {
  color: var(--text-tertiary);
  font: var(--font-caption-strong);
  letter-spacing: var(--label-spacing);
  text-transform: uppercase;
}

.demo-readout {
  padding: 0 var(--space-2);
  height: var(--control-height);
  display: inline-flex;
  align-items: center;
  border: var(--line) solid var(--stroke);
  background: var(--bg);
  color: var(--text-secondary);
  font: var(--font-caption);
  white-space: nowrap;
}

.demo-wrap {
  max-width: 980px;
  margin: 0 auto;
  padding: var(--space-5) var(--space-4) 0;
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.demo-intro {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  padding: var(--space-3);
  border: var(--line) solid var(--stroke);
  background: var(--surface);
  color: var(--text-secondary);
  font: var(--font-caption);
}

.demo-intro strong {
  color: var(--text);
}

.demo-card {
  border: var(--line) solid var(--stroke);
  background: var(--surface);
}

.demo-card-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
  padding: var(--space-2) var(--space-3);
  border-bottom: var(--line) solid var(--stroke);
  background: var(--surface);
}

.demo-num {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  background: var(--inv);
  color: var(--on-inv);
  font: var(--font-caption-strong);
  flex: none;
}

.demo-card-title {
  font: var(--font-body-strong);
  color: var(--text);
}

.demo-card-why {
  color: var(--text-secondary);
  font: var(--font-caption);
}

.demo-card-actions {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  margin-left: auto;
}

.demo-token-tag {
  display: inline-flex;
  align-items: center;
  height: 22px;
  padding: 0 6px;
  border: var(--line) solid var(--stroke);
  background: var(--bg);
  color: var(--text-tertiary);
  font: var(--font-caption);
  white-space: nowrap;
}

.demo-stage {
  position: relative;
  padding: var(--space-4);
  background: var(--bg);
  min-width: 0;
}

/* ---------- Motion primitives (compositor-only: transform, opacity, clip-path) ---------- */

/* 1. Shared-element View Transition (Library <-> Editor) */
::view-transition-group(clip-picture) {
  animation-duration: var(--dur-screen);
  animation-timing-function: var(--ease-out);
}

::view-transition-old(clip-picture),
::view-transition-new(clip-picture) {
  animation-duration: var(--dur-fast);
  animation-timing-function: var(--ease-linear);
}

::view-transition-old(root),
::view-transition-new(root) {
  animation-duration: var(--dur-fast);
  animation-timing-function: var(--ease-linear);
}

.vt-active-picture {
  view-transition-name: clip-picture;
}

/* 2. Sliding inverse indicator for segmented controls & switches (transform only) */
.segmented.is-motion,
.switch-cells.is-motion {
  position: relative;
  background: var(--control);
}

.segmented.is-motion .motion-pill,
.switch-cells.is-motion .motion-pill {
  position: absolute;
  top: 0;
  left: 0;
  width: 1px;
  height: 100%;
  background: var(--inv);
  transform-origin: left center;
  pointer-events: none;
  z-index: 1;
  transition: transform var(--dur-move) var(--ease-out);
}

.segmented.is-motion .segment,
.switch-cells.is-motion .switch-cell {
  position: relative;
  z-index: 2;
  background: transparent;
  gap: 6px;
}

button.switch {
  padding: 0;
  border: 0;
  background: transparent;
}

.segmented.is-motion .segment:hover:not([aria-checked="true"]) {
  background: var(--control-hover);
}

.segmented.is-motion .segment[aria-checked="true"] {
  background: transparent;
  border-color: var(--inv);
  color: var(--on-inv);
  font-weight: 700;
}

.switch-cells.is-motion .switch-cell.is-on-cell {
  background: transparent;
  color: var(--on-inv);
  font-weight: 700;
}

.switch-cells.is-motion .switch-cell:not(.is-on-cell) {
  background: transparent;
  color: var(--text-tertiary);
}

/* Active tab indicator (transform only) */
.panel-tabs.is-motion {
  position: relative;
}

.panel-tabs.is-motion .panel-tab[aria-selected="true"] {
  border-bottom-color: transparent;
}

.panel-tabs.is-motion .tab-underline {
  position: absolute;
  bottom: 0;
  left: 0;
  width: 1px;
  height: 2px;
  background: var(--text);
  transform-origin: left center;
  pointer-events: none;
  transition: transform var(--dur-move) var(--ease-out);
}

/* 3. Menus, popovers, tooltips, wheel: sharp directional clip-path wipe + opacity */
.pop-down {
  clip-path: inset(0 0 100% 0);
  opacity: 0;
  pointer-events: none;
  transition:
    clip-path var(--dur-exit) var(--ease-in),
    opacity var(--dur-exit) var(--ease-linear);
}

.pop-down.is-shown {
  clip-path: inset(0 0 0 0);
  opacity: 1;
  pointer-events: auto;
  transition:
    clip-path var(--dur-enter) var(--ease-out),
    opacity var(--dur-enter) var(--ease-linear);
}

.pop-up {
  clip-path: inset(100% 0 0 0);
  opacity: 0;
  pointer-events: none;
  transition:
    clip-path var(--dur-exit) var(--ease-in),
    opacity var(--dur-exit) var(--ease-linear);
}

.pop-up.is-shown {
  clip-path: inset(0 0 0 0);
  opacity: 1;
  pointer-events: auto;
  transition:
    clip-path var(--dur-enter) var(--ease-out),
    opacity var(--dur-enter) var(--ease-linear);
}

.tip-motion {
  display: block;
  clip-path: inset(0 0 100% 0);
  opacity: 0;
  pointer-events: none;
  transition:
    clip-path var(--dur-fast) var(--ease-out),
    opacity var(--dur-fast) var(--ease-linear);
}

.help.is-open .tip-motion,
.help:hover .tip-motion,
.help:focus-within .tip-motion {
  clip-path: inset(0 0 0 0);
  opacity: 1;
}

/* 4. Snackbar: crisp bottom-edge reveal (6 px + clip-path + opacity) */
.snack-motion {
  transform: translateX(-50%) translateY(6px);
  clip-path: inset(100% 0 0 0);
  opacity: 0;
  pointer-events: none;
  transition:
    transform var(--dur-exit) var(--ease-in),
    clip-path var(--dur-exit) var(--ease-in),
    opacity var(--dur-exit) var(--ease-linear);
}

.snack-motion.is-shown {
  transform: translateX(-50%) translateY(0);
  clip-path: inset(0 0 0 0);
  opacity: 1;
  pointer-events: auto;
  transition:
    transform var(--dur-enter) var(--ease-out),
    clip-path var(--dur-enter) var(--ease-out),
    opacity var(--dur-enter) var(--ease-linear);
}

/* 7. Fold chevron turn (transform only) */
.fold-btn.is-motion .ico {
  transform: rotate(0deg);
  transition: transform var(--dur-fast) var(--ease-out);
}

.fold-btn.is-motion[aria-expanded="true"] .ico {
  transform: rotate(90deg);
}

/* 8. Copied check wipe (clip-path only) */
.copied-ico {
  display: inline-flex;
  align-items: center;
  clip-path: inset(0 0 0 0);
}

@keyframes check-wipe {
  from {
    clip-path: inset(0 100% 0 0);
  }
  to {
    clip-path: inset(0 0 0 0);
  }
}

.copied-ico.is-entering {
  animation: check-wipe var(--dur-fast) var(--ease-out) 1 both;
}

/* ---------- Individual stage layouts ---------- */

/* Stage 1: Mini fn8 window (Library <-> Editor) */
.mini-win {
  border: var(--line) solid var(--stroke-control);
  background: var(--bg);
  overflow: hidden;
}

.mini-lib-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: var(--space-3);
  padding: var(--space-3);
}

.mini-ed-body {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 268px;
  min-height: 264px;
}

.mini-ed-left {
  display: flex;
  flex-direction: column;
  background: var(--video-bg);
  border-right: var(--line) solid var(--stroke);
}

.mini-ed-player {
  flex: 1;
  min-height: 224px;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--space-3);
  background: var(--video-bg);
}

.mini-ed-picture {
  position: relative;
  width: 100%;
  max-width: 380px;
  aspect-ratio: 16 / 9;
  overflow: hidden;
}

.mini-ed-picture .footage {
  position: absolute;
  inset: 0;
}

.mini-ed-panel {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  padding: var(--space-3);
  background: var(--surface);
}

.mini-ed-size {
  font: var(--font-title);
  color: var(--text);
}

/* Stage 2: Segmented & Switch strip */
.seg-strip {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.seg-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  padding: var(--space-2) var(--space-3);
  border: var(--line) solid var(--stroke);
  background: var(--surface);
}

/* Stage 3: Anchored surfaces (Menu, Keys popover, Tooltip, Wheel) */
.surfaces-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--space-3);
}

.surface-box {
  position: relative;
  min-height: 276px;
  padding: var(--space-3);
  border: var(--line) solid var(--stroke);
  background: var(--surface);
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.surface-box--bottom {
  justify-content: space-between;
}

.surface-box-label {
  color: var(--text-tertiary);
  font: var(--font-caption-strong);
  letter-spacing: var(--label-spacing);
  text-transform: uppercase;
}

.demo-menu-wrap {
  position: relative;
  display: inline-flex;
  align-self: flex-start;
}

.demo-menu-wrap > .menu {
  position: absolute;
  top: calc(100% + var(--space-1));
  left: 0;
  z-index: 10;
}

.demo-keys-wrap {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: var(--statusbar-height);
  padding: 0 var(--space-2);
  border: var(--line) solid var(--stroke);
  background: var(--bg);
}

.demo-keys-pop {
  position: absolute;
  right: 0;
  bottom: calc(100% + var(--space-2));
  z-index: 10;
  width: 260px;
  padding: var(--space-2) var(--space-3);
  border: var(--line) solid var(--text);
  background: var(--surface-raised);
}

.demo-keys-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 3px 0;
  font: var(--font-caption);
}

.demo-wheel-anchor {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: var(--space-2);
  align-self: flex-start;
}

.demo-wheel-anchor .wheel-pop {
  top: calc(100% + var(--space-1));
  left: 0;
  right: auto;
  z-index: 10;
}

/* Stage 4: Snackbar stage */
.snack-stage {
  position: relative;
  min-height: 118px;
  border: var(--line) solid var(--stroke);
  background: var(--bg);
  display: flex;
  flex-direction: column;
  justify-content: space-between;
}

.snack-triggers {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
  padding: var(--space-3);
}

/* Stage 5: Queue stage */
.demo-queue-box {
  position: static;
  width: 100%;
  max-height: none;
}

.demo-queue-box .job {
  position: relative;
  background: var(--surface-raised);
  grid-template-columns: 20px minmax(0, 1fr) 110px 236px;
}

/* Stage 6: F8 new card grid */
.demo-f8-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: var(--space-3);
}

.demo-f8-grid .clip-card {
  cursor: default;
}

.demo-f8-grid .card-title {
  font: var(--font-caption-strong);
}

/* Stage 7: Timeline fold & workspace */
.demo-tl-wrap {
  border: var(--line) solid var(--stroke);
  background: var(--surface);
}

.demo-tl-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  border-bottom: var(--line) solid var(--stroke);
  padding-right: var(--space-2);
}

.demo-tl-top .panel-tabs {
  width: 220px;
  border-bottom: 0;
}

.demo-tl-rows {
  background: var(--bg);
}

.demo-tl-rows .tl-head {
  width: 196px;
}

.demo-tl-rows .tl-row {
  position: relative;
  display: flex;
  align-items: stretch;
}

.demo-tl-rows .tl-body {
  position: relative;
  flex: 1;
  min-width: 0;
}

.demo-tl-rows .spk-row {
  height: 23px;
}

.demo-tl-rows .tl-row--speaker .spk-row--data {
  display: none;
}

.demo-tl-rows .tl-row--speaker.is-unfolded .spk-row--data {
  display: flex;
}

.demo-tl-rows .tl-row--speaker .spk-wave {
  display: none;
}

.demo-tl-rows .tl-row--speaker.is-unfolded .spk-wave {
  display: block;
}

.demo-clip-lanes {
  display: flex;
  flex-direction: column;
}

.demo-film-row {
  height: 20px;
  display: flex;
  border-bottom: var(--line) solid var(--stroke);
}

.demo-film-row.is-unfolded {
  height: 44px;
}

.demo-film-strip {
  flex: 1;
  display: grid;
  grid-template-columns: repeat(6, 1fr);
  gap: 1px;
  background: var(--stroke);
}

.demo-film-cell {
  position: relative;
  overflow: hidden;
  background: var(--video-bg);
}

.demo-film-cell .footage {
  position: absolute;
  inset: 0;
}

.demo-audio-row {
  height: 36px;
  display: flex;
  border-bottom: var(--line) solid var(--stroke);
}

.demo-audio-row[hidden] {
  display: none;
}

/* Stage 8: Progress & Copied */
.prog-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 260px;
  gap: var(--space-4);
  align-items: center;
}

.prog-col {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.prog-row {
  display: flex;
  align-items: center;
  gap: var(--space-3);
}

.prog-row .progress {
  flex: 1;
}

.prog-pct {
  width: 40px;
  text-align: right;
  font: var(--font-caption-strong);
}

.copy-demo-box {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  padding: var(--space-3);
  border: var(--line) solid var(--stroke);
  background: var(--surface);
}

.copy-demo-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
}

.copy-demo-btn {
  min-width: 88px;
}

/* Token comparison table at bottom */
.token-table-wrap {
  overflow-x: auto;
}

.token-table {
  width: 100%;
  border-collapse: collapse;
  font: var(--font-caption);
}

.token-table th,
.token-table td {
  padding: var(--space-2) var(--space-3);
  border-bottom: var(--line) solid var(--stroke);
  text-align: left;
  white-space: nowrap;
}

.token-table th {
  color: var(--text-secondary);
  font: var(--font-caption-strong);
  letter-spacing: var(--label-spacing);
  text-transform: uppercase;
}

.token-table td.is-active-col,
.token-table th.is-active-col {
  background: var(--selected);
  color: var(--text);
  font-weight: 700;
}

.token-table td:last-child {
  white-space: normal;
  color: var(--text-secondary);
}

.is-hidden-view {
  display: none !important;
}

@media (max-width: 820px) {
  .mini-lib-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .demo-f8-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .surfaces-grid,
  .prog-grid,
  .mini-ed-body {
    grid-template-columns: minmax(0, 1fr);
  }
}
"""

    demo_html = f"""<!doctype html>
<html lang="en" data-theme="dark" data-motion="quick">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>fn8 Motion Design — Section 23 Interactive Demo</title>
<style>
{tokens_css}

{components_css}

{footage_css}

{demo_css}
</style>
</head>
<body class="motion-demo">

<header class="demo-bar" role="banner">
  <div class="demo-bar-title">
    <span class="brand">fn8</span>
    <span>Motion</span>
  </div>
  <div class="demo-bar-controls">
    <div class="demo-bar-group">
      <span class="label">Variant</span>
      <div class="segmented is-motion" id="variant-seg" role="radiogroup" aria-label="Motion variant">
        <span class="motion-pill" aria-hidden="true"></span>
        <button class="segment" type="button" role="radio" aria-checked="false" data-variant="off" title="0 ms reference (Key 1)">Off<span class="hint">1</span></button>
        <button class="segment" type="button" role="radio" aria-checked="false" data-variant="snap" title="60 to 110 ms, linear (Key 2)">Snap<span class="hint">2</span></button>
        <button class="segment" type="button" role="radio" aria-checked="true" data-variant="quick" title="100 to 180 ms, sharp ease-out (Key 3)">Quick<span class="hint">3</span></button>
        <button class="segment" type="button" role="radio" aria-checked="false" data-variant="calm" title="140 to 240 ms, deep ease-out (Key 4)">Calm<span class="hint">4</span></button>
      </div>
      <span class="demo-readout" id="variant-readout" data-content>100 / 130 / 150 / 180 ms · ease-out</span>
    </div>
    <div class="demo-bar-group">
      <button class="btn" type="button" id="speed-btn" aria-pressed="false" title="Toggle 0.25x slow inspection (Key S)">1x<span class="hint">S</span></button>
      <button class="btn" type="button" id="theme-btn" title="Switch Dark and Light theme (Key T)">Light<span class="hint">T</span></button>
    </div>
  </div>
</header>

<main class="demo-wrap">
  <div class="demo-intro">
    <span><strong>Compare by eye:</strong> pick <strong>Off</strong>, <strong>Snap</strong>, <strong>Quick</strong> or <strong>Calm</strong> above, then click any control or press its key hint. Hover and press stay <strong>0 ms</strong>.</span>
    <span id="rm-status" data-content>prefers-reduced-motion: no-preference</span>
  </div>

  <!-- 1. Screen change: Library <-> Editor -->
  <section class="demo-card" id="place-1" aria-labelledby="h-p1">
    <div class="demo-card-head">
      <span class="demo-num">1</span>
      <h2 class="demo-card-title" id="h-p1">Library to Editor</h2>
      <span class="demo-card-why">Shared-element View Transition morphs the clicked clip into the player.</span>
      <div class="demo-card-actions">
        <span class="demo-token-tag">--dur-screen · --ease-out</span>
        <button class="btn btn--primary" type="button" id="btn-p1">Toggle view<span class="hint">E</span></button>
      </div>
    </div>
    <div class="demo-stage">
      <div class="mini-win" id="mini-win">
        <div id="mini-library">
          <div class="topbar">
            <span class="brand">fn8</span>
            <nav class="tabs" aria-label="Mini screens">
              <span class="tab" aria-current="page">Library</span>
              <span class="tab">Settings</span>
            </nav>
            <div class="status">{ico["state-buffering"]}<span data-content>Valorant · 30 s · 20 MB</span></div>
          </div>
          <div class="mini-lib-grid">
            <div class="clip-card" tabindex="0" role="button" data-clip="valorant" aria-label="Open Clutch on Ascent">
              <div class="thumb" data-vt-thumb="valorant">
                <div class="footage footage--valorant footage--hud"></div>
                <span class="thumb-cell thumb-length" data-content>0:30</span>
              </div>
              <div class="card-body">
                <h3 class="card-title" data-content>Clutch on Ascent</h3>
                <p class="card-meta" data-content>Valorant · 21:42</p>
              </div>
              <div class="card-foot">
                <span class="badge-size"><span class="badge-mark">{ico["check"]}</span><span class="badge-text" data-content>18.4/20 MB</span></span>
                <span class="btn">Copy</span>
              </div>
            </div>
            <div class="clip-card" tabindex="0" role="button" data-clip="eldenring" aria-label="Open Malenia phase two">
              <div class="thumb" data-vt-thumb="eldenring">
                <div class="footage footage--eldenring footage--bars"></div>
                <span class="thumb-cell thumb-length" data-content>1:00</span>
              </div>
              <div class="card-body">
                <h3 class="card-title" data-content>Malenia phase two</h3>
                <p class="card-meta" data-content>Elden Ring · 21:18</p>
              </div>
              <div class="card-foot">
                <span class="badge-size badge-size--over"><span class="badge-mark">{ico["cross"]}</span><span class="badge-text" data-content>23.1/20 MB</span></span>
                <span class="btn btn--primary">Fit</span>
              </div>
            </div>
            <div class="clip-card" tabindex="0" role="button" data-clip="cs2" aria-label="Open AWP triple on Mirage">
              <div class="thumb" data-vt-thumb="cs2">
                <div class="footage footage--cs2 footage--hud"></div>
                <span class="thumb-cell thumb-length" data-content>0:24</span>
              </div>
              <div class="card-body">
                <h3 class="card-title" data-content>AWP triple on Mirage</h3>
                <p class="card-meta" data-content>Counter-Strike 2 · 20:55</p>
              </div>
              <div class="card-foot">
                <span class="badge-size"><span class="badge-mark">{ico["check"]}</span><span class="badge-text" data-content>14.9/20 MB</span></span>
                <span class="btn">Copy</span>
              </div>
            </div>
          </div>
        </div>

        <div id="mini-editor" class="is-hidden-view">
          <div class="editor-header">
            <button class="btn" type="button" id="btn-p1-back">{ico["back"]}Back<span class="hint">Esc</span></button>
            <div class="editor-heading">
              <span class="editor-title" id="mini-ed-title" data-content>Clutch on Ascent</span>
              <span class="editor-meta" id="mini-ed-meta" data-content>Valorant · 0:30 · 1600 x 900 · 60 fps</span>
            </div>
            <span class="badge-size" id="mini-ed-badge"><span class="badge-mark">{ico["check"]}</span><span class="badge-text" data-content>18.4/20 MB</span></span>
            <button class="btn" type="button">Copy<span class="hint">Ctrl+C</span></button>
          </div>
          <div class="mini-ed-body">
            <div class="mini-ed-left">
              <div class="mini-ed-player">
                <div class="mini-ed-picture" id="mini-ed-picture">
                  <div class="footage footage--valorant footage--hud" id="mini-ed-footage"></div>
                </div>
              </div>
              <div class="transport">
                <button class="icon-btn" type="button" aria-label="Play">{ico["play"]}</button>
                <span class="time" data-content>0:08.4 / 0:30.0</span>
              </div>
            </div>
            <div class="mini-ed-panel">
              <div class="label">Export</div>
              <div class="mini-ed-size" id="mini-ed-size" data-content>18.4 MB</div>
              <div class="size-meter">
                <div class="progress"><div class="progress-fill" style="--progress: 0.92;"></div></div>
              </div>
              <button class="btn btn--primary" type="button" id="btn-p1-back2">Back to Library</button>
            </div>
          </div>
        </div>
      </div>
    </div>
  </section>

  <!-- 2. Segmented control & switch -->
  <section class="demo-card" id="place-2" aria-labelledby="h-p2">
    <div class="demo-card-head">
      <span class="demo-num">2</span>
      <h2 class="demo-card-title" id="h-p2">Segmented control &amp; switch</h2>
      <span class="demo-card-why">The inverse fill slides to the new cell with transform only; interruptible mid-glide.</span>
      <div class="demo-card-actions">
        <span class="demo-token-tag">--dur-move · --ease-out</span>
        <button class="btn" type="button" id="btn-p2">Cycle<span class="hint">B</span></button>
      </div>
    </div>
    <div class="demo-stage">
      <div class="seg-strip">
        <div class="seg-row">
          <div class="status" id="demo-buf-status">{ico["state-auto"]}<span>Auto · waits for game</span></div>
          <div class="inline-control">
            <span>Buffer</span>
            <div class="segmented is-motion" id="buf-seg" role="radiogroup" aria-label="Buffer mode">
              <span class="motion-pill" aria-hidden="true"></span>
              <button class="segment" type="button" role="radio" aria-checked="false" data-mode="off">Off</button>
              <button class="segment" type="button" role="radio" aria-checked="true" data-mode="auto">Auto</button>
              <button class="segment" type="button" role="radio" aria-checked="false" data-mode="on">On</button>
            </div>
          </div>
        </div>
        <div class="seg-row">
          <span class="setting-name">Wait for game</span>
          <button class="switch" type="button" id="demo-switch" role="switch" aria-checked="true" aria-label="Wait for game">
            <span class="switch-cells is-motion" id="demo-switch-cells" aria-hidden="true">
              <span class="motion-pill" aria-hidden="true"></span>
              <span class="switch-cell switch-cell--off">Off</span>
              <span class="switch-cell switch-cell--on is-on-cell">On</span>
            </span>
          </button>
        </div>
        <div class="seg-row">
          <span class="setting-name">Speaker key</span>
          <div class="segmented segmented--keys is-motion" id="spk-seg" role="radiogroup" aria-label="Speaker key">
            <span class="motion-pill" aria-hidden="true"></span>
            <button class="segment" type="button" role="radio" aria-checked="true" data-spk="1">1</button>
            <button class="segment" type="button" role="radio" aria-checked="false" data-spk="2">2</button>
            <button class="segment" type="button" role="radio" aria-checked="false" data-spk="3">3</button>
            <button class="segment" type="button" role="radio" aria-checked="false" data-spk="4">4</button>
          </div>
        </div>
      </div>
    </div>
  </section>

  <!-- 3. Menus, popovers, tooltips, Wheel -->
  <section class="demo-card" id="place-3" aria-labelledby="h-p3">
    <div class="demo-card-head">
      <span class="demo-num">3</span>
      <h2 class="demo-card-title" id="h-p3">Menus, popovers, tooltips &amp; Wheel</h2>
      <span class="demo-card-why">Sharp clip-path shutter anchors each floating surface to its trigger edge.</span>
      <div class="demo-card-actions">
        <span class="demo-token-tag">--dur-enter / --dur-exit</span>
        <button class="btn" type="button" id="btn-p3">Toggle all<span class="hint">M</span></button>
      </div>
    </div>
    <div class="demo-stage">
      <div class="surfaces-grid">
        <div class="surface-box">
          <span class="surface-box-label">Card menu (...)</span>
          <div class="demo-menu-wrap">
            <button class="icon-btn" type="button" id="menu-trigger" aria-label="More" aria-haspopup="menu" aria-expanded="false">{ico["more"]}</button>
            <div class="menu pop-down" id="demo-menu" role="menu" aria-label="Clip">
              <button class="menu-item" type="button" role="menuitem"><span>Copy</span><span class="hint">Ctrl+C</span></button>
              <button class="menu-item" type="button" role="menuitem"><span>Edit</span><span class="hint">Enter</span></button>
              <button class="menu-item" type="button" role="menuitem"><span>Favorite</span><span class="hint">F</span></button>
              <button class="menu-item" type="button" role="menuitem"><span>Rename</span><span class="hint">F2</span></button>
              <div class="menu-separator" role="separator"></div>
              <button class="menu-item" type="button" role="menuitem"><span>Delete</span><span class="hint">Del</span></button>
            </div>
          </div>
        </div>

        <div class="surface-box">
          <span class="surface-box-label">Wheel popover</span>
          <div class="demo-wheel-anchor">
            <div class="sub-colors" role="radiogroup" aria-label="Speaker color">{swatches_html}</div>
            <button class="btn wheel-btn" type="button" id="wheel-trigger" aria-haspopup="dialog" aria-expanded="false">Wheel</button>
            <div class="wheel-pop pop-down" id="demo-wheel-pop" role="dialog" aria-label="Wheel: Speaker 2">
              {wheel_svg}
              <div class="wheel-side">
                <span class="wheel-preview" id="wheel-preview" role="img" aria-label="Preview" style="background-color: {wheel_color_init}"></span>
                <span class="wheel-value" id="wheel-hex" data-content>{wheel_color_init}</span>
                <button class="btn" type="button" id="wheel-done">Done</button>
              </div>
            </div>
          </div>
        </div>

        <div class="surface-box">
          <span class="surface-box-label">Help tooltip (?)</span>
          <div class="inline-control">
            <span class="setting-name">Wait for game</span>
            <span class="help" id="demo-help">
              <button class="help-glyph" type="button" id="tip-trigger" aria-label="Help: Wait for game" aria-describedby="demo-tip-1">?</button>
              <span class="tip tip-motion" role="tooltip" id="demo-tip-1">The queue waits while a game records, so an export never lowers the FPS.</span>
            </span>
          </div>
        </div>

        <div class="surface-box surface-box--bottom">
          <span class="surface-box-label">Upward popover (Keys)</span>
          <div class="demo-keys-wrap">
            <span class="statusbar-mode">LIBRARY</span>
            <button class="btn" type="button" id="keys-trigger" aria-expanded="false">Keys<span class="hint">?</span></button>
            <div class="demo-keys-pop pop-up" id="demo-keys-pop" role="dialog" aria-label="Keys">
              <div class="demo-keys-row"><span>Save clip</span><span class="kbd">F8</span></div>
              <div class="demo-keys-row"><span>Copy clip</span><span><span class="kbd">Ctrl</span>+<span class="kbd">C</span></span></div>
              <div class="demo-keys-row"><span>Export queue</span><span class="kbd">Q</span></div>
              <div class="demo-keys-row"><span>Search</span><span class="kbd">/</span></div>
            </div>
          </div>
        </div>
      </div>
    </div>
  </section>

  <!-- 4. Snackbar in & out -->
  <section class="demo-card" id="place-4" aria-labelledby="h-p4">
    <div class="demo-card-head">
      <span class="demo-num">4</span>
      <h2 class="demo-card-title" id="h-p4">Snackbar in &amp; out</h2>
      <span class="demo-card-why">Crisp 6 px edge reveal above the status bar; never steals focus.</span>
      <div class="demo-card-actions">
        <span class="demo-token-tag">--dur-enter / --dur-exit</span>
        <button class="btn" type="button" id="btn-p4">Replay<span class="hint">N</span></button>
      </div>
    </div>
    <div class="demo-stage">
      <div class="snack-stage">
        <div class="snack-triggers">
          <button class="btn" type="button" data-snack="copied">Copied</button>
          <button class="btn" type="button" data-snack="deleted">Deleted + Undo</button>
          <button class="btn" type="button" data-snack="saved">Saved</button>
          <button class="btn" type="button" id="snack-hide-btn">Dismiss</button>
        </div>
        <div class="snackbar snack-motion" id="demo-snackbar" role="status">
          <span id="snack-icon">{ico["check"]}</span>
          <span id="snack-text">Copied</span>
          <span class="snackbar-keys" id="snack-extra"><span class="kbd">Ctrl</span>+<span class="kbd">V</span></span>
          <button class="btn is-hidden-view" type="button" id="snack-action">Undo<span class="hint">Ctrl+Z</span></button>
          <button class="icon-btn icon-btn--quiet" type="button" id="snack-close" aria-label="Close">{ico["cross"]}</button>
        </div>
        <div class="statusbar">
          <span class="statusbar-mode">LIBRARY</span>
          <span data-content>C:\\Users\\Sam\\Videos\\fn8</span>
        </div>
      </div>
    </div>
  </section>

  <!-- 5. Export queue rows: add, finish, reorder, clear -->
  <section class="demo-card" id="place-5" aria-labelledby="h-p5">
    <div class="demo-card-head">
      <span class="demo-num">5</span>
      <h2 class="demo-card-title" id="h-p5">Export queue rows (FLIP)</h2>
      <span class="demo-card-why">Finished jobs slide below the divider while the next queued job promotes cleanly.</span>
      <div class="demo-card-actions">
        <span class="demo-token-tag">--dur-move · flip</span>
        <button class="btn" type="button" id="btn-q-add">Add job</button>
        <button class="btn btn--primary" type="button" id="btn-p5">Finish top<span class="hint">Q</span></button>
        <button class="btn" type="button" id="btn-q-clear">Clear</button>
      </div>
    </div>
    <div class="demo-stage">
      <div class="queue demo-queue-box" role="region" aria-label="Queue demo">
        <div class="queue-head">
          <span class="label">Queue</span>
          <span class="queue-total" id="q-total" data-content>4</span>
          <div class="queue-head-end">
            <button class="btn" type="button" id="btn-q-reset">Reset</button>
          </div>
        </div>
        <ul class="job-list" id="q-list" aria-label="Exports"></ul>
      </div>
    </div>
  </section>

  <!-- 6. New clip card after F8 -->
  <section class="demo-card" id="place-6" aria-labelledby="h-p6">
    <div class="demo-card-head">
      <span class="demo-num">6</span>
      <h2 class="demo-card-title" id="h-p6">New clip card after F8</h2>
      <span class="demo-card-why">Sibling cards FLIP-shift into their new grid slots; the new card wipes in with its 2 s frame.</span>
      <div class="demo-card-actions">
        <span class="demo-token-tag">--dur-enter + --dur-move</span>
        <button class="btn btn--primary" type="button" id="btn-p6">Save F8<span class="hint">F</span></button>
        <button class="btn" type="button" id="btn-f8-reset">Reset</button>
      </div>
    </div>
    <div class="demo-stage">
      <div class="day-head"><span id="f8-day-count" data-content>TODAY 3</span></div>
      <div class="demo-f8-grid" id="f8-grid"></div>
    </div>
  </section>

  <!-- 7. Timeline fold/unfold & Subtitles workspace -->
  <section class="demo-card" id="place-7" aria-labelledby="h-p7">
    <div class="demo-card-head">
      <span class="demo-num">7</span>
      <h2 class="demo-card-title" id="h-p7">Timeline fold &amp; Subtitles workspace</h2>
      <span class="demo-card-why">Zero height animation: triangle rotates, waveform wipes in, and lower lanes FLIP-shift.</span>
      <div class="demo-card-actions">
        <span class="demo-token-tag">--dur-fast + --dur-move</span>
        <button class="btn" type="button" id="btn-p7">Fold lane<span class="hint">L</span></button>
        <button class="btn" type="button" id="btn-p7-clip">Fold video</button>
      </div>
    </div>
    <div class="demo-stage">
      <div class="demo-tl-wrap">
        <div class="demo-tl-top">
          <div class="panel-tabs is-motion" id="tl-tabs" role="tablist" aria-label="Editor panel">
            <span class="tab-underline" aria-hidden="true"></span>
            <button class="panel-tab" type="button" role="tab" aria-selected="false" data-tab="export">Export</button>
            <button class="panel-tab" type="button" role="tab" aria-selected="true" data-tab="subtitles">Subtitles</button>
          </div>
          <span class="demo-token-tag" id="tl-mode-label">SUBTITLES</span>
        </div>

        <div class="timeline timeline--workspace demo-tl-rows" id="demo-tl" data-clip-lanes="folded">
          <div id="tl-speakers-group">
            <div class="tl-row tl-row--speaker is-current" data-tl-item="spk-1" data-speaker="1">
              <div class="tl-head spk-head">
                <div class="spk-row">
                  <button class="fold-btn is-motion" type="button" aria-expanded="false" aria-label="Unfold You" data-fold-spk="spk-1">{ico["fold"]}</button>
                  <span class="spk-cell">1</span>
                  <span class="spk-name" data-content>You</span>
                  <span class="voice-mark" aria-hidden="true">{ico["voice"]}</span>
                </div>
                <div class="spk-row spk-row--data"><span data-content>2 lines</span><span data-content>Mic</span></div>
              </div>
              <div class="tl-body">
                <div class="text-bar sub-bar is-selected" style="left: 7%; width: 15%;"></div>
                <div class="text-bar sub-bar" style="left: 48%; width: 18%;"></div>
                {wave_you}
              </div>
            </div>

            <div class="tl-row tl-row--speaker" data-tl-item="spk-2" data-speaker="2">
              <div class="tl-head spk-head">
                <div class="spk-row">
                  <button class="fold-btn is-motion" type="button" aria-expanded="false" aria-label="Unfold Mira" data-fold-spk="spk-2">{ico["fold"]}</button>
                  <span class="spk-cell">2</span>
                  <span class="spk-name" data-content>Mira</span>
                  <span class="voice-mark" aria-hidden="true">{ico["voice"]}</span>
                </div>
                <div class="spk-row spk-row--data"><span data-content>2 lines</span><span data-content>Discord</span></div>
              </div>
              <div class="tl-body">
                <div class="text-bar sub-bar" style="left: 23%; width: 21%;"></div>
                <div class="text-bar sub-bar" style="left: 70%; width: 19%;"></div>
                {wave_mira}
              </div>
            </div>

            <div class="tl-row tl-row--speaker" data-tl-item="spk-3" data-speaker="3">
              <div class="tl-head spk-head">
                <div class="spk-row">
                  <button class="fold-btn is-motion" type="button" aria-expanded="false" aria-label="Unfold Toby" data-fold-spk="spk-3">{ico["fold"]}</button>
                  <span class="spk-cell">3</span>
                  <span class="spk-name" data-content>Toby</span>
                </div>
                <div class="spk-row spk-row--data"><span data-content>2 lines</span><span data-content>Discord</span></div>
              </div>
              <div class="tl-body">
                <div class="text-bar sub-bar" style="left: 38%; width: 15%;"></div>
                <div class="text-bar sub-bar" style="left: 80%; width: 14%;"></div>
                {wave_toby}
              </div>
            </div>
          </div>

          <div id="tl-single-sub" class="is-hidden-view">
            <div class="tl-row tl-row--speaker" data-tl-item="sub-all">
              <div class="tl-head spk-head">
                <div class="spk-row"><span class="label">Subtitles</span><span class="dim" data-content>6</span></div>
              </div>
              <div class="tl-body">
                <div class="text-bar sub-bar" style="left: 7%; width: 15%;"></div>
                <div class="text-bar sub-bar" style="left: 23%; width: 21%;"></div>
                <div class="text-bar sub-bar" style="left: 48%; width: 18%;"></div>
                <div class="text-bar sub-bar" style="left: 70%; width: 19%;"></div>
              </div>
            </div>
          </div>

          <div class="demo-clip-lanes">
            <div class="demo-film-row" id="tl-film-row" data-tl-item="film">
              <div class="tl-head">
                <button class="fold-btn is-motion" type="button" id="tl-fold-clip" aria-expanded="false" aria-label="Unfold video and sound">{ico["fold"]}</button>
                <span class="label">Video</span>
                <span class="dim" data-content>3 tracks</span>
              </div>
              <div class="demo-film-strip">
                <div class="demo-film-cell"><div class="footage footage--valorant"></div></div>
                <div class="demo-film-cell"><div class="footage footage--valorant"></div></div>
                <div class="demo-film-cell"><div class="footage footage--valorant"></div></div>
                <div class="demo-film-cell"><div class="footage footage--valorant"></div></div>
                <div class="demo-film-cell"><div class="footage footage--valorant"></div></div>
                <div class="demo-film-cell"><div class="footage footage--valorant"></div></div>
              </div>
            </div>
            <div class="demo-audio-row" id="tl-audio-row" data-tl-item="audio" hidden>
              <div class="tl-head"><span class="lane-name">Game</span><span class="dim" data-content>0 dB</span></div>
              <div class="tl-body">{wave_game}</div>
            </div>
          </div>
        </div>
      </div>
    </div>
  </section>

  <!-- 8. Progress fills (scaleX) & Copied -->
  <section class="demo-card" id="place-8" aria-labelledby="h-p8">
    <div class="demo-card-head">
      <span class="demo-num">8</span>
      <h2 class="demo-card-title" id="h-p8">Progress fills (scaleX) &amp; Copied</h2>
      <span class="demo-card-why">Replaces width transitions with GPU scaleX; Copied check wipes in left-to-right.</span>
      <div class="demo-card-actions">
        <span class="demo-token-tag">--dur-fast · --ease-linear</span>
        <button class="btn btn--primary" type="button" id="btn-p8">Run progress<span class="hint">P</span></button>
      </div>
    </div>
    <div class="demo-stage">
      <div class="prog-grid">
        <div class="prog-col">
          <div class="prog-row">
            <span class="label">Export</span>
            <div class="progress" role="progressbar" aria-label="Export progress" aria-valuenow="64" aria-valuemin="0" aria-valuemax="100">
              <div class="progress-fill" id="demo-prog-fill" style="--progress: 0.64;"></div>
            </div>
            <span class="prog-pct" id="demo-prog-pct" data-content>64%</span>
          </div>
          <div class="prog-row">
            <span class="label">Status bar</span>
            <span class="btn" aria-label="Queue status">
              <span>Queue</span>
              <span data-content>1</span>
              <span class="queue-meter"><span class="queue-meter-fill" id="demo-q-fill" style="--progress: 0.64;"></span></span>
            </span>
          </div>
        </div>
        <div class="copy-demo-box">
          <span class="label">Clip copy confirmation</span>
          <div class="copy-demo-foot">
            <span class="badge-size"><span class="badge-mark">{ico["check"]}</span><span class="badge-text" data-content>18.4/20 MB</span></span>
            <button class="btn copy-demo-btn" type="button" id="demo-copy-btn">Copy</button>
          </div>
        </div>
      </div>
    </div>
  </section>

  <!-- Live token table -->
  <section class="demo-card" aria-labelledby="h-tokens">
    <div class="demo-card-head">
      <h2 class="demo-card-title" id="h-tokens">Motion tokens (section 23)</h2>
      <span class="demo-card-why">Every variant changes only these 8 tokens. State lifetimes (--dur-confirm, --dur-snackbar, --dur-undo) stay unchanged.</span>
    </div>
    <div class="token-table-wrap">
      <table class="token-table" id="token-table">
        <thead>
          <tr>
            <th>Token</th>
            <th data-col="off">Off</th>
            <th data-col="snap">Snap</th>
            <th data-col="quick" class="is-active-col">Quick</th>
            <th data-col="calm">Calm</th>
            <th>Use</th>
          </tr>
        </thead>
        <tbody>
          <tr><td>--dur-fast</td><td data-col="off">0ms</td><td data-col="snap">60ms</td><td data-col="quick" class="is-active-col">100ms</td><td data-col="calm">140ms</td><td>Progress scaleX, fold chevron, Copied check, tooltip</td></tr>
          <tr><td>--dur-enter</td><td data-col="off">0ms</td><td data-col="snap">80ms</td><td data-col="quick" class="is-active-col">130ms</td><td data-col="calm">180ms</td><td>Menus, popovers, Wheel, snackbar in, new card &amp; row in</td></tr>
          <tr><td>--dur-exit</td><td data-col="off">0ms</td><td data-col="snap">60ms</td><td data-col="quick" class="is-active-col">100ms</td><td data-col="calm">130ms</td><td>Menus, popovers, Wheel, snackbar out, cleared rows out</td></tr>
          <tr><td>--dur-move</td><td data-col="off">0ms</td><td data-col="snap">90ms</td><td data-col="quick" class="is-active-col">150ms</td><td data-col="calm">200ms</td><td>Segmented/switch slide, queue/grid/lane FLIP, workspace swap</td></tr>
          <tr><td>--dur-screen</td><td data-col="off">0ms</td><td data-col="snap">110ms</td><td data-col="quick" class="is-active-col">180ms</td><td data-col="calm">240ms</td><td>Library to Editor View Transition (and back)</td></tr>
          <tr><td>--ease-out</td><td data-col="off">linear</td><td data-col="snap">linear</td><td data-col="quick" class="is-active-col">cubic-bezier(0.2, 0, 0, 1)</td><td data-col="calm">cubic-bezier(0.16, 1, 0.3, 1)</td><td>Entrances, FLIP moves, indicator glides, screen morph</td></tr>
          <tr><td>--ease-in</td><td data-col="off">linear</td><td data-col="snap">linear</td><td data-col="quick" class="is-active-col">cubic-bezier(0.4, 0, 1, 1)</td><td data-col="calm">cubic-bezier(0.4, 0, 1, 1)</td><td>Exits (menus, popovers, snackbar, removed rows)</td></tr>
          <tr><td>--ease-linear</td><td data-col="off">linear</td><td data-col="snap">linear</td><td data-col="quick" class="is-active-col">linear</td><td data-col="calm">linear</td><td>Progress scaleX fills and opacity cross-fades</td></tr>
        </tbody>
      </table>
    </div>
  </section>
</main>

<script>
(() => {{
  const root = document.documentElement;
  const ICONS = {{
    check: {ico["check"]!r},
    cross: {ico["cross"]!r},
    info: {ico["info"]!r},
    more: {ico["more"]!r},
    stateOff: {ico["state-off"]!r},
    stateAuto: {ico["state-auto"]!r},
    stateBuf: {ico["state-buffering"]!r},
  }};

  const VARIANTS = {{
    off:   {{ fast: 0,   enter: 0,   exit: 0,   move: 0,   screen: 0,   easeOut: "linear", easeIn: "linear", label: "0 ms · instant (reference)" }},
    snap:  {{ fast: 60,  enter: 80,  exit: 60,  move: 90,  screen: 110, easeOut: "linear", easeIn: "linear", label: "60 / 80 / 90 / 110 ms · linear" }},
    quick: {{ fast: 100, enter: 130, exit: 100, move: 150, screen: 180, easeOut: "cubic-bezier(0.2, 0, 0, 1)", easeIn: "cubic-bezier(0.4, 0, 1, 1)", label: "100 / 130 / 150 / 180 ms · ease-out" }},
    calm:  {{ fast: 140, enter: 180, exit: 130, move: 200, screen: 240, easeOut: "cubic-bezier(0.16, 1, 0.3, 1)", easeIn: "cubic-bezier(0.4, 0, 1, 1)", label: "140 / 180 / 200 / 240 ms · deep ease-out" }},
  }};

  const rmQuery = window.matchMedia("(prefers-reduced-motion: reduce)");
  let currentVariant = "quick";
  let slowMode = false;

  const isReduced = () => rmQuery.matches || currentVariant === "off";
  const mult = () => (slowMode && !isReduced() ? 4 : 1);
  const dur = (kind) => (isReduced() ? 0 : VARIANTS[currentVariant][kind] * mult());
  const easeOut = () => (isReduced() ? "linear" : VARIANTS[currentVariant].easeOut);
  const easeIn = () => (isReduced() ? "linear" : VARIANTS[currentVariant].easeIn);

  function applySpeedVars() {{
    const keys = ["fast", "enter", "exit", "move", "screen"];
    if (!slowMode || isReduced()) {{
      for (const k of keys) root.style.removeProperty("--dur-" + k);
    }} else {{
      for (const k of keys) root.style.setProperty("--dur-" + k, dur(k) + "ms");
    }}
  }}

  function updateReducedStatus() {{
    const el = document.getElementById("rm-status");
    if (el) el.textContent = "prefers-reduced-motion: " + (rmQuery.matches ? "reduce (all motion 0 ms)" : "no-preference");
    applySpeedVars();
  }}
  rmQuery.addEventListener("change", updateReducedStatus);
  updateReducedStatus();

  // ---- Helper: sliding inverse pill / tab underline (transform only) ----
  function syncPill(container, activeSelector, instant = false) {{
    const pill = container.querySelector(".motion-pill, .tab-underline");
    const active = container.querySelector(activeSelector);
    if (!pill || !active) return;
    const x = active.offsetLeft;
    const w = active.offsetWidth;
    if (instant || isReduced()) {{
      const prev = pill.style.transition;
      pill.style.transition = "none";
      pill.style.transform = `translateX(${{x}}px) scaleX(${{w}})`;
      pill.getBoundingClientRect();
      pill.style.transition = prev;
    }} else {{
      pill.style.transform = `translateX(${{x}}px) scaleX(${{w}})`;
    }}
  }}

  // ---- Variant selector ----
  const variantSeg = document.getElementById("variant-seg");
  const variantReadout = document.getElementById("variant-readout");

  function setVariant(name, instant = false) {{
    if (!VARIANTS[name]) return;
    currentVariant = name;
    root.dataset.motion = name;
    for (const btn of variantSeg.querySelectorAll(".segment")) {{
      btn.setAttribute("aria-checked", btn.dataset.variant === name ? "true" : "false");
    }}
    syncPill(variantSeg, '[aria-checked="true"]', instant);
    applySpeedVars();
    variantReadout.textContent = VARIANTS[name].label + (slowMode && name !== "off" ? " (0.25x)" : "");
    for (const cell of document.querySelectorAll("#token-table [data-col]")) {{
      cell.classList.toggle("is-active-col", cell.dataset.col === name);
    }}
  }}

  variantSeg.addEventListener("click", (e) => {{
    const btn = e.target.closest(".segment");
    if (btn && btn.dataset.variant) setVariant(btn.dataset.variant);
  }});

  // ---- Speed & Theme toggles ----
  const speedBtn = document.getElementById("speed-btn");
  function toggleSpeed() {{
    slowMode = !slowMode;
    speedBtn.setAttribute("aria-pressed", slowMode ? "true" : "false");
    speedBtn.innerHTML = (slowMode ? "0.25x" : "1x") + '<span class="hint">S</span>';
    applySpeedVars();
    variantReadout.textContent = VARIANTS[currentVariant].label + (slowMode && currentVariant !== "off" ? " (0.25x)" : "");
  }}
  speedBtn.addEventListener("click", toggleSpeed);

  const themeBtn = document.getElementById("theme-btn");
  function toggleTheme() {{
    const next = root.dataset.theme === "dark" ? "light" : "dark";
    root.dataset.theme = next;
    themeBtn.innerHTML = (next === "dark" ? "Light" : "Dark") + '<span class="hint">T</span>';
  }}
  themeBtn.addEventListener("click", toggleTheme);

  // =========================================================================
  // Place 1: Library <-> Editor (Shared-element View Transition)
  // =========================================================================
  const CLIPS = {{
    valorant:  {{ title: "Clutch on Ascent", meta: "Valorant · 0:30 · 1600 x 900 · 60 fps", size: "18.4 MB", badge: "18.4/20 MB", over: false, ratio: 0.92, cls: "footage footage--valorant footage--hud" }},
    eldenring: {{ title: "Malenia phase two", meta: "Elden Ring · 1:00 · 1600 x 900 · 60 fps", size: "23.1 MB", badge: "23.1/20 MB", over: true, ratio: 1.0, cls: "footage footage--eldenring footage--bars" }},
    cs2:       {{ title: "AWP triple on Mirage", meta: "Counter-Strike 2 · 0:24 · 1600 x 900 · 60 fps", size: "14.9 MB", badge: "14.9/20 MB", over: false, ratio: 0.745, cls: "footage footage--cs2 footage--hud" }},
  }};

  const miniLib = document.getElementById("mini-library");
  const miniEd = document.getElementById("mini-editor");
  const miniEdPic = document.getElementById("mini-ed-picture");
  const miniEdFootage = document.getElementById("mini-ed-footage");
  const btnP1 = document.getElementById("btn-p1");
  let activeClip = "valorant";
  let inEditor = false;
  let activeVT = null;

  function applyEditorClip(key) {{
    const c = CLIPS[key];
    document.getElementById("mini-ed-title").textContent = c.title;
    document.getElementById("mini-ed-meta").textContent = c.meta;
    document.getElementById("mini-ed-size").textContent = c.size;
    miniEdFootage.className = c.cls;
    const badge = document.getElementById("mini-ed-badge");
    badge.className = "badge-size" + (c.over ? " badge-size--over" : "");
    badge.innerHTML = `<span class="badge-mark">${{c.over ? ICONS.cross : ICONS.check}}</span><span class="badge-text" data-content>${{c.badge}}</span>`;
    miniEd.querySelector(".progress-fill").style.setProperty("--progress", String(c.ratio));
  }}

  function clearVtNames() {{
    for (const el of document.querySelectorAll(".vt-active-picture")) el.classList.remove("vt-active-picture");
  }}

  function flipMorphFallback(fromRect, targetEl, panelEl) {{
    const toRect = targetEl.getBoundingClientRect();
    if (!fromRect.width || !toRect.width) return;
    const dx = fromRect.left - toRect.left;
    const dy = fromRect.top - toRect.top;
    const sx = fromRect.width / toRect.width;
    const sy = fromRect.height / toRect.height;
    targetEl.style.transformOrigin = "top left";
    targetEl.animate(
      [
        {{ transform: `translate(${{dx}}px, ${{dy}}px) scale(${{sx}}, ${{sy}})` }},
        {{ transform: "translate(0, 0) scale(1, 1)" }},
      ],
      {{ duration: dur("screen"), easing: easeOut() }}
    );
    if (panelEl) {{
      panelEl.animate([{{ opacity: 0 }}, {{ opacity: 1 }}], {{ duration: dur("fast"), easing: "linear" }});
    }}
  }}

  function toggleScreen(clipKey) {{
    if (clipKey) activeClip = clipKey;
    if (activeVT && typeof activeVT.skipTransition === "function") {{
      activeVT.skipTransition();
      activeVT = null;
    }}
    const goingToEditor = !inEditor;
    const thumb = miniLib.querySelector(`[data-vt-thumb="${{activeClip}}"]`);
    const fromEl = goingToEditor ? thumb : miniEdPic;
    const fromRect = fromEl ? fromEl.getBoundingClientRect() : null;

    const doSwap = () => {{
      inEditor = goingToEditor;
      if (inEditor) applyEditorClip(activeClip);
      miniLib.classList.toggle("is-hidden-view", inEditor);
      miniEd.classList.toggle("is-hidden-view", !inEditor);
    }};

    if (isReduced()) {{
      clearVtNames();
      doSwap();
      return;
    }}

    if (typeof document.startViewTransition === "function") {{
      clearVtNames();
      if (fromEl) fromEl.classList.add("vt-active-picture");
      try {{
        activeVT = document.startViewTransition(() => {{
          clearVtNames();
          doSwap();
          const toEl = inEditor ? miniEdPic : thumb;
          if (toEl) toEl.classList.add("vt-active-picture");
        }});
        activeVT.finished.finally(() => {{
          clearVtNames();
          activeVT = null;
        }});
        return;
      }} catch {{
        clearVtNames();
      }}
    }}

    // Fallback compositor-only FLIP morph (for environments without View Transitions)
    doSwap();
    const toEl = inEditor ? miniEdPic : thumb;
    if (fromRect && toEl) flipMorphFallback(fromRect, toEl, inEditor ? miniEd.querySelector(".mini-ed-panel") : null);
  }}

  miniLib.addEventListener("click", (e) => {{
    const card = e.target.closest("[data-clip]");
    if (card) toggleScreen(card.dataset.clip);
  }});
  btnP1.addEventListener("click", () => toggleScreen());
  document.getElementById("btn-p1-back").addEventListener("click", () => {{ if (inEditor) toggleScreen(); }});
  document.getElementById("btn-p1-back2").addEventListener("click", () => {{ if (inEditor) toggleScreen(); }});

  // =========================================================================
  // Place 2: Segmented control & switch (sliding inverse indicator)
  // =========================================================================
  const bufSeg = document.getElementById("buf-seg");
  const bufStatus = document.getElementById("demo-buf-status");
  const spkSeg = document.getElementById("spk-seg");
  const demoSwitch = document.getElementById("demo-switch");
  const demoSwitchCells = document.getElementById("demo-switch-cells");
  const BUF_MODES = ["off", "auto", "on"];
  let bufIndex = 1;
  let spkIndex = 0;

  const BUF_VIEW = {{
    off:  () => `${{ICONS.stateOff}}<span>Off</span>`,
    auto: () => `${{ICONS.stateAuto}}<span>Auto · waits for game</span>`,
    on:   () => `${{ICONS.stateBuf}}<span data-content>Valorant · 30 s · 20 MB</span>`,
  }};

  function setBufferMode(mode, instant = false) {{
    bufIndex = BUF_MODES.indexOf(mode);
    for (const btn of bufSeg.querySelectorAll(".segment")) {{
      btn.setAttribute("aria-checked", btn.dataset.mode === mode ? "true" : "false");
    }}
    bufStatus.innerHTML = BUF_VIEW[mode]();
    syncPill(bufSeg, '[aria-checked="true"]', instant);
  }}

  function setSwitchState(on, instant = false) {{
    demoSwitch.setAttribute("aria-checked", on ? "true" : "false");
    const offCell = demoSwitchCells.querySelector(".switch-cell--off");
    const onCell = demoSwitchCells.querySelector(".switch-cell--on");
    offCell.classList.toggle("is-on-cell", !on);
    onCell.classList.toggle("is-on-cell", on);
    syncPill(demoSwitchCells, ".is-on-cell", instant);
  }}

  function setSpeakerKey(idx, instant = false) {{
    spkIndex = idx;
    const btns = [...spkSeg.querySelectorAll(".segment")];
    btns.forEach((b, i) => b.setAttribute("aria-checked", i === idx ? "true" : "false"));
    syncPill(spkSeg, '[aria-checked="true"]', instant);
  }}

  bufSeg.addEventListener("click", (e) => {{
    const btn = e.target.closest(".segment");
    if (btn) setBufferMode(btn.dataset.mode);
  }});
  demoSwitch.addEventListener("click", () => {{
    setSwitchState(demoSwitch.getAttribute("aria-checked") !== "true");
  }});
  spkSeg.addEventListener("click", (e) => {{
    const btns = [...spkSeg.querySelectorAll(".segment")];
    const btn = e.target.closest(".segment");
    if (btn) setSpeakerKey(btns.indexOf(btn));
  }});

  function cyclePlace2() {{
    setBufferMode(BUF_MODES[(bufIndex + 1) % BUF_MODES.length]);
    setSwitchState(demoSwitch.getAttribute("aria-checked") !== "true");
    setSpeakerKey((spkIndex + 1) % 4);
  }}
  document.getElementById("btn-p2").addEventListener("click", cyclePlace2);

  // =========================================================================
  // Place 3: Menus, popovers, tooltips, Wheel
  // =========================================================================
  const menuTrigger = document.getElementById("menu-trigger");
  const demoMenu = document.getElementById("demo-menu");
  const wheelTrigger = document.getElementById("wheel-trigger");
  const demoWheelPop = document.getElementById("demo-wheel-pop");
  const keysTrigger = document.getElementById("keys-trigger");
  const demoKeysPop = document.getElementById("demo-keys-pop");
  const demoHelp = document.getElementById("demo-help");
  const tipTrigger = document.getElementById("tip-trigger");

  function setPop(trigger, pop, open) {{
    pop.classList.toggle("is-shown", open);
    trigger.setAttribute("aria-expanded", open ? "true" : "false");
  }}

  menuTrigger.addEventListener("click", () => setPop(menuTrigger, demoMenu, !demoMenu.classList.contains("is-shown")));
  demoMenu.addEventListener("click", () => setPop(menuTrigger, demoMenu, false));

  wheelTrigger.addEventListener("click", () => setPop(wheelTrigger, demoWheelPop, !demoWheelPop.classList.contains("is-shown")));
  document.getElementById("wheel-done").addEventListener("click", () => setPop(wheelTrigger, demoWheelPop, false));

  // Allow clicking wheel cells or swatches to update preview
  function setWheelColor(hex, pathD) {{
    document.getElementById("wheel-preview").style.backgroundColor = hex;
    document.getElementById("wheel-hex").textContent = hex;
    for (const s of document.querySelectorAll("#place-3 .sub-swatch")) {{
      s.setAttribute("aria-checked", s.dataset.hex === hex ? "true" : "false");
    }}
    if (pathD) {{
      const now = document.getElementById("wheel-now");
      if (now) now.setAttribute("d", pathD);
    }}
  }}
  demoWheelPop.addEventListener("click", (e) => {{
    const cell = e.target.closest(".wheel-cell");
    if (cell) setWheelColor(cell.dataset.hex, cell.getAttribute("d"));
  }});
  document.querySelector("#place-3 .sub-colors").addEventListener("click", (e) => {{
    const sw = e.target.closest(".sub-swatch");
    if (sw) setWheelColor(sw.dataset.hex, null);
  }});

  keysTrigger.addEventListener("click", () => setPop(keysTrigger, demoKeysPop, !demoKeysPop.classList.contains("is-shown")));
  tipTrigger.addEventListener("click", () => demoHelp.classList.toggle("is-open"));

  function toggleAllPlace3() {{
    const anyClosed =
      !demoMenu.classList.contains("is-shown") ||
      !demoWheelPop.classList.contains("is-shown") ||
      !demoKeysPop.classList.contains("is-shown") ||
      !demoHelp.classList.contains("is-open");
    setPop(menuTrigger, demoMenu, anyClosed);
    setPop(wheelTrigger, demoWheelPop, anyClosed);
    setPop(keysTrigger, demoKeysPop, anyClosed);
    demoHelp.classList.toggle("is-open", anyClosed);
  }}
  document.getElementById("btn-p3").addEventListener("click", toggleAllPlace3);

  // =========================================================================
  // Place 4: Snackbar in & out
  // =========================================================================
  const snackEl = document.getElementById("demo-snackbar");
  const snackIcon = document.getElementById("snack-icon");
  const snackText = document.getElementById("snack-text");
  const snackExtra = document.getElementById("snack-extra");
  const snackAction = document.getElementById("snack-action");
  let snackTimer = 0;
  let snackCycle = 0;

  const SNACKS = {{
    copied:  {{ icon: ICONS.check, text: "Copied", extra: '<span class="kbd">Ctrl</span>+<span class="kbd">V</span>', action: false }},
    deleted: {{ icon: ICONS.info,  text: "Deleted", extra: "", action: true }},
    saved:   {{ icon: ICONS.check, text: "Saved", extra: '<span class="badge-size"><span class="badge-mark">' + ICONS.check + '</span><span class="badge-text" data-content>16.2/20 MB</span></span>', action: false }},
  }};

  function showDemoSnack(kind) {{
    clearTimeout(snackTimer);
    const s = SNACKS[kind] || SNACKS.copied;
    snackIcon.innerHTML = s.icon;
    snackText.textContent = s.text;
    snackExtra.innerHTML = s.extra;
    snackAction.classList.toggle("is-hidden-view", !s.action);
    snackEl.classList.remove("is-shown");
    snackEl.getBoundingClientRect();
    snackEl.classList.add("is-shown");
    snackTimer = setTimeout(() => snackEl.classList.remove("is-shown"), 4000);
  }}

  function hideDemoSnack() {{
    clearTimeout(snackTimer);
    snackEl.classList.remove("is-shown");
  }}

  for (const btn of document.querySelectorAll("[data-snack]")) {{
    btn.addEventListener("click", () => showDemoSnack(btn.dataset.snack));
  }}
  document.getElementById("snack-hide-btn").addEventListener("click", hideDemoSnack);
  document.getElementById("snack-close").addEventListener("click", hideDemoSnack);
  snackAction.addEventListener("click", hideDemoSnack);
  document.getElementById("btn-p4").addEventListener("click", () => {{
    const kinds = ["copied", "deleted", "saved"];
    showDemoSnack(kinds[snackCycle++ % kinds.length]);
  }});

  // =========================================================================
  // Place 5: Export queue rows (FLIP reorder + enter/exit)
  // =========================================================================
  const qList = document.getElementById("q-list");
  const qTotal = document.getElementById("q-total");
  let qSeq = 5;
  const EXTRA_CLIPS = [
    ["Helldivers 2 · Orbital", "Discord 20 MB"],
    ["Rocket League · Aerial", "Discord 50 MB"],
    ["Overwatch 2 · Team kill", "Discord 20 MB"],
  ];

  function initialJobs() {{
    return [
      {{ id: 1, name: "Clutch on Ascent", target: "Discord 20 MB", state: "running", pct: 72 }},
      {{ id: 2, name: "Malenia phase two", target: "Discord 20 MB", state: "queued", pct: 0 }},
      {{ id: 3, name: "AWP triple on Mirage", target: "Subtitles", state: "queued", pct: 0 }},
      {{ id: 4, name: "Apex · Final ring", target: "Discord 50 MB", state: "done", size: "38.2/50 MB" }},
    ];
  }}
  let jobs = initialJobs();

  function jobHtml(job, isLastOpen) {{
    const mark =
      job.state === "running" ? '<span class="mark mark--run" aria-hidden="true"></span>' :
      job.state === "queued"  ? '<span class="mark mark--wait" aria-hidden="true">' + ICONS.more + '</span>' :
      '<span class="mark mark--ok" aria-hidden="true">' + ICONS.check + '</span>';
    let end = "";
    if (job.state === "running") {{
      end = `<div class="progress"><div class="progress-fill" style="--progress: ${{job.pct / 100}};"></div></div><span class="job-percent" data-content>${{job.pct}}%</span>`;
    }} else if (job.state === "queued") {{
      end = `<span class="job-state">Queued</span>`;
    }} else {{
      end = `<span class="badge-size"><span class="badge-mark">${{ICONS.check}}</span><span class="badge-text" data-content>${{job.size || "17.8/20 MB"}}</span></span><button class="btn" type="button">Copy</button>`;
    }}
    return `<li class="job${{isLastOpen ? " job--last" : ""}}" data-job-id="${{job.id}}" data-state="${{job.state}}">${{mark}}<span class="job-name" data-content>${{job.name}}</span><span class="job-target" data-content>${{job.target}}</span><div class="job-end">${{end}}</div></li>`;
  }}

  function orderedJobs() {{
    const running = jobs.filter((j) => j.state === "running");
    const queued = jobs.filter((j) => j.state === "queued");
    const done = jobs.filter((j) => j.state === "done");
    return {{ open: [...running, ...queued], done }};
  }}

  function renderQueue(animate = true, addedId = null) {{
    const prevTops = new Map();
    if (animate && !isReduced()) {{
      for (const el of qList.querySelectorAll(".job")) {{
        prevTops.set(el.dataset.jobId, el.getBoundingClientRect().top);
      }}
    }}
    const {{ open, done }} = orderedJobs();
    const all = [...open, ...done];
    qList.innerHTML = all.map((j, i) => jobHtml(j, i === open.length - 1)).join("");
    qTotal.textContent = String(all.length);

    if (!animate || isReduced()) return;

    for (const el of qList.querySelectorAll(".job")) {{
      const id = el.dataset.jobId;
      if (addedId !== null && Number(id) === addedId) {{
        el.animate(
          [
            {{ clipPath: "inset(0 0 100% 0)", opacity: 0 }},
            {{ clipPath: "inset(0 0 0 0)", opacity: 1 }},
          ],
          {{ duration: dur("enter"), easing: easeOut() }}
        );
      }} else if (prevTops.has(id)) {{
        const dy = prevTops.get(id) - el.getBoundingClientRect().top;
        if (Math.abs(dy) > 0.5) {{
          el.style.zIndex = dy < 0 ? "3" : "1";
          const anim = el.animate(
            [{{ transform: `translateY(${{dy}}px)` }}, {{ transform: "translateY(0)" }}],
            {{ duration: dur("move"), easing: easeOut() }}
          );
          anim.finished.finally(() => {{ el.style.zIndex = ""; }});
        }}
      }}
    }}
  }}

  function finishTopJob() {{
    const {{ open }} = orderedJobs();
    if (open.length === 0) {{
      jobs = initialJobs();
      renderQueue(true);
      return;
    }}
    const top = open[0];
    top.state = "done";
    top.size = top.target === "Subtitles" ? "14 lines" : "17.4/20 MB";
    // Move finished job to the front of done list
    jobs = [...jobs.filter((j) => j.state !== "done"), top, ...jobs.filter((j) => j.state === "done" && j.id !== top.id)];
    const nextQueued = jobs.find((j) => j.state === "queued");
    if (nextQueued) {{
      nextQueued.state = "running";
      nextQueued.pct = 28;
    }}
    renderQueue(true);
  }}

  function addDemoJob() {{
    const sample = EXTRA_CLIPS[(qSeq - 5) % EXTRA_CLIPS.length];
    const id = qSeq++;
    const hasRunning = jobs.some((j) => j.state === "running");
    jobs.push({{ id, name: sample[0], target: sample[1], state: hasRunning ? "queued" : "running", pct: hasRunning ? 0 : 18 }});
    renderQueue(true, id);
  }}

  function clearDoneJobs() {{
    const doneEls = [...qList.querySelectorAll('.job[data-state="done"]')];
    if (doneEls.length === 0) return;
    const d = dur("exit");
    if (d === 0) {{
      jobs = jobs.filter((j) => j.state !== "done");
      renderQueue(false);
      return;
    }}
    Promise.all(
      doneEls.map((el) =>
        el.animate(
          [
            {{ opacity: 1, transform: "translateX(0)" }},
            {{ opacity: 0, transform: "translateX(8px)" }},
          ],
          {{ duration: d, easing: easeIn(), fill: "forwards" }}
        ).finished
      )
    ).then(() => {{
      jobs = jobs.filter((j) => j.state !== "done");
      renderQueue(true);
    }});
  }}

  document.getElementById("btn-p5").addEventListener("click", finishTopJob);
  document.getElementById("btn-q-add").addEventListener("click", addDemoJob);
  document.getElementById("btn-q-clear").addEventListener("click", clearDoneJobs);
  document.getElementById("btn-q-reset").addEventListener("click", () => {{ jobs = initialJobs(); renderQueue(true); }});

  // =========================================================================
  // Place 6: New clip card after F8 (Grid FLIP + shutter + 2 s new frame)
  // =========================================================================
  const f8Grid = document.getElementById("f8-grid");
  const f8DayCount = document.getElementById("f8-day-count");
  let f8Seq = 10;
  let f8FrameTimer = 0;

  const NEW_CLIPS = [
    {{ title: "Overwatch 2", time: "21:58", len: "0:30", size: "17.6/20 MB", footage: "footage--overwatch footage--hud" }},
    {{ title: "Helldivers 2", time: "21:59", len: "0:30", size: "19.1/20 MB", footage: "footage--helldivers footage--hud" }},
    {{ title: "Rocket League", time: "22:01", len: "0:25", size: "15.2/20 MB", footage: "footage--rocketleague" }},
  ];

  function initialF8Cards() {{
    return [
      {{ id: 1, title: "Valorant", time: "21:42", len: "0:30", size: "18.4/20 MB", footage: "footage--valorant footage--hud", isNew: false }},
      {{ id: 2, title: "Counter-Strike 2", time: "21:29", len: "0:24", size: "14.9/20 MB", footage: "footage--cs2 footage--hud", isNew: false }},
      {{ id: 3, title: "Elden Ring", time: "21:18", len: "0:45", size: "19.4/20 MB", footage: "footage--eldenring footage--bars", isNew: false }},
    ];
  }}
  let f8Cards = initialF8Cards();

  function renderF8(animate = true, addedId = null) {{
    const prev = new Map();
    if (animate && !isReduced()) {{
      for (const el of f8Grid.querySelectorAll(".clip-card")) {{
        const r = el.getBoundingClientRect();
        prev.set(el.dataset.cardId, {{ left: r.left, top: r.top }});
      }}
    }}
    f8Grid.innerHTML = f8Cards
      .map(
        (c) => `<div class="clip-card${{c.isNew ? " is-new" : ""}}" data-card-id="${{c.id}}">
          <div class="thumb"><div class="footage ${{c.footage}}"></div><span class="thumb-cell thumb-length" data-content>${{c.len}}</span></div>
          <div class="card-body"><h3 class="card-title" data-content>${{c.title}}</h3><p class="card-meta" data-content>${{c.time}}</p></div>
          <div class="card-foot"><span class="badge-size"><span class="badge-mark">${{ICONS.check}}</span><span class="badge-text" data-content>${{c.size}}</span></span><span class="btn">Copy</span></div>
        </div>`
      )
      .join("");
    f8DayCount.textContent = "TODAY " + f8Cards.length;

    if (!animate || isReduced()) return;

    for (const el of f8Grid.querySelectorAll(".clip-card")) {{
      const id = el.dataset.cardId;
      if (addedId !== null && Number(id) === addedId) {{
        el.animate(
          [
            {{ clipPath: "inset(0 0 100% 0)", opacity: 0 }},
            {{ clipPath: "inset(0 0 0 0)", opacity: 1 }},
          ],
          {{ duration: dur("enter"), easing: easeOut() }}
        );
      }} else if (prev.has(id)) {{
        const old = prev.get(id);
        const now = el.getBoundingClientRect();
        const dx = old.left - now.left;
        const dy = old.top - now.top;
        if (Math.abs(dx) > 0.5 || Math.abs(dy) > 0.5) {{
          el.animate(
            [{{ transform: `translate(${{dx}}px, ${{dy}}px)` }}, {{ transform: "translate(0, 0)" }}],
            {{ duration: dur("move"), easing: easeOut() }}
          );
        }}
      }}
    }}
  }}

  function simulateF8() {{
    clearTimeout(f8FrameTimer);
    for (const c of f8Cards) c.isNew = false;
    const sample = NEW_CLIPS[(f8Seq - 10) % NEW_CLIPS.length];
    const id = f8Seq++;
    if (f8Cards.length >= 4) f8Cards = f8Cards.slice(0, 3);
    f8Cards.unshift({{ id, ...sample, isNew: true }});
    renderF8(true, id);
    f8FrameTimer = setTimeout(() => {{
      const cardEl = f8Grid.querySelector(`[data-card-id="${{id}}"]`);
      if (cardEl) cardEl.classList.remove("is-new");
      const obj = f8Cards.find((c) => c.id === id);
      if (obj) obj.isNew = false;
    }}, 2000);
  }}

  document.getElementById("btn-p6").addEventListener("click", simulateF8);
  document.getElementById("btn-f8-reset").addEventListener("click", () => {{
    clearTimeout(f8FrameTimer);
    f8Cards = initialF8Cards();
    renderF8(true);
  }});

  // =========================================================================
  // Place 7: Timeline fold/unfold & Subtitles workspace (zero height animation)
  // =========================================================================
  const demoTl = document.getElementById("demo-tl");
  const tlTabs = document.getElementById("tl-tabs");
  const tlSpeakersGroup = document.getElementById("tl-speakers-group");
  const tlSingleSub = document.getElementById("tl-single-sub");
  const tlFilmRow = document.getElementById("tl-film-row");
  const tlAudioRow = document.getElementById("tl-audio-row");
  const tlFoldClip = document.getElementById("tl-fold-clip");
  const tlModeLabel = document.getElementById("tl-mode-label");

  function withTimelineFlip(mutate, revealEl) {{
    const items = [...demoTl.querySelectorAll("[data-tl-item]")];
    const prevTops = new Map();
    if (!isReduced()) {{
      for (const el of items) {{
        if (el.offsetHeight > 0) prevTops.set(el.dataset.tlItem, el.getBoundingClientRect().top);
      }}
    }}
    mutate();
    if (isReduced()) return;
    for (const el of items) {{
      if (el.offsetHeight === 0) continue;
      const oldTop = prevTops.get(el.dataset.tlItem);
      if (oldTop !== undefined) {{
        const dy = oldTop - el.getBoundingClientRect().top;
        if (Math.abs(dy) > 0.5) {{
          el.animate(
            [{{ transform: `translateY(${{dy}}px)` }}, {{ transform: "translateY(0)" }}],
            {{ duration: dur("move"), easing: easeOut() }}
          );
        }}
      }}
    }}
    if (revealEl) {{
      revealEl.animate(
        [
          {{ clipPath: "inset(0 0 100% 0)", opacity: 0 }},
          {{ clipPath: "inset(0 0 0 0)", opacity: 1 }},
        ],
        {{ duration: dur("move"), easing: easeOut() }}
      );
    }}
  }}

  function toggleSpeakerFold(spkKey) {{
    const row = demoTl.querySelector(`[data-tl-item="${{spkKey}}"]`);
    const btn = row.querySelector(".fold-btn");
    const wave = row.querySelector(".spk-wave");
    const unfolding = !row.classList.contains("is-unfolded");
    withTimelineFlip(() => {{
      row.classList.toggle("is-unfolded", unfolding);
      btn.setAttribute("aria-expanded", unfolding ? "true" : "false");
    }}, unfolding ? wave : null);
  }}

  function toggleClipFold() {{
    const unfolding = tlAudioRow.hidden;
    withTimelineFlip(() => {{
      tlFilmRow.classList.toggle("is-unfolded", unfolding);
      tlAudioRow.hidden = !unfolding;
      tlFoldClip.setAttribute("aria-expanded", unfolding ? "true" : "false");
      demoTl.dataset.clipLanes = unfolding ? "unfolded" : "folded";
    }}, unfolding ? tlAudioRow : null);
  }}

  function setTimelineTab(tab, instant = false) {{
    for (const btn of tlTabs.querySelectorAll(".panel-tab")) {{
      btn.setAttribute("aria-selected", btn.dataset.tab === tab ? "true" : "false");
    }}
    syncPill(tlTabs, '[aria-selected="true"]', instant);
    const isSubs = tab === "subtitles";
    tlModeLabel.textContent = isSubs ? "SUBTITLES" : "EXPORT";
    withTimelineFlip(() => {{
      tlSpeakersGroup.classList.toggle("is-hidden-view", !isSubs);
      tlSingleSub.classList.toggle("is-hidden-view", isSubs);
    }}, isSubs ? tlSpeakersGroup : tlSingleSub);
  }}

  demoTl.addEventListener("click", (e) => {{
    const btn = e.target.closest("[data-fold-spk]");
    if (btn) toggleSpeakerFold(btn.dataset.foldSpk);
  }});
  tlFoldClip.addEventListener("click", toggleClipFold);
  document.getElementById("btn-p7").addEventListener("click", () => toggleSpeakerFold("spk-1"));
  document.getElementById("btn-p7-clip").addEventListener("click", toggleClipFold);
  tlTabs.addEventListener("click", (e) => {{
    const btn = e.target.closest(".panel-tab");
    if (btn) setTimelineTab(btn.dataset.tab);
  }});

  // =========================================================================
  // Place 8: Progress fills (scaleX) & Copied confirmation
  // =========================================================================
  const progFill = document.getElementById("demo-prog-fill");
  const qFill = document.getElementById("demo-q-fill");
  const progPct = document.getElementById("demo-prog-pct");
  const copyBtn = document.getElementById("demo-copy-btn");
  let progTimers = [];
  let copyTimer = 0;

  function setProgressValue(pct) {{
    const frac = pct / 100;
    progFill.style.setProperty("--progress", String(frac));
    qFill.style.setProperty("--progress", String(frac));
    progPct.textContent = pct + "%";
    progFill.parentElement.setAttribute("aria-valuenow", String(pct));
  }}

  function triggerCopied() {{
    clearTimeout(copyTimer);
    copyBtn.innerHTML = `<span class="copied-ico${{isReduced() ? "" : " is-entering"}}">${{ICONS.check}}</span>Copied`;
    copyTimer = setTimeout(() => {{
      copyBtn.textContent = "Copy";
    }}, 2000);
  }}

  function runProgressDemo() {{
    for (const t of progTimers) clearTimeout(t);
    progTimers = [];
    const steps = [0, 18, 46, 74, 100];
    const stepGap = slowMode ? 480 : 220;
    setProgressValue(0);
    steps.slice(1).forEach((val, idx) => {{
      progTimers.push(setTimeout(() => {{
        setProgressValue(val);
        if (val === 100) triggerCopied();
      }}, (idx + 1) * stepGap));
    }});
  }}

  document.getElementById("btn-p8").addEventListener("click", runProgressDemo);
  copyBtn.addEventListener("click", triggerCopied);

  // =========================================================================
  // Keyboard shortcuts
  // =========================================================================
  window.addEventListener("keydown", (e) => {{
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const tag = e.target && e.target.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
    const k = e.key.toLowerCase();
    if (k === "1") setVariant("off");
    else if (k === "2") setVariant("snap");
    else if (k === "3") setVariant("quick");
    else if (k === "4") setVariant("calm");
    else if (k === "s") toggleSpeed();
    else if (k === "t") toggleTheme();
    else if (k === "e") toggleScreen();
    else if (k === "escape" && inEditor) toggleScreen();
    else if (k === "b") cyclePlace2();
    else if (k === "m") toggleAllPlace3();
    else if (k === "n") document.getElementById("btn-p4").click();
    else if (k === "q") finishTopJob();
    else if (k === "f") simulateF8();
    else if (k === "l") toggleSpeakerFold("spk-1");
    else if (k === "p") runProgressDemo();
    else return;
    e.preventDefault();
  }});

  // Initial static render (zero load animation!)
  renderQueue(false);
  renderF8(false);
  setVariant("quick", true);
  setBufferMode("auto", true);
  setSwitchState(true, true);
  setSpeakerKey(0, true);
  syncPill(tlTabs, '[aria-selected="true"]', true);

  window.addEventListener("resize", () => {{
    syncPill(variantSeg, '[aria-checked="true"]', true);
    syncPill(bufSeg, '[aria-checked="true"]', true);
    syncPill(demoSwitchCells, ".is-on-cell", true);
    syncPill(spkSeg, '[aria-checked="true"]', true);
    syncPill(tlTabs, '[aria-selected="true"]', true);
  }});
}})();
</script>
</body>
</html>
"""

    OUT.write_text(demo_html, encoding="utf-8")
    size = OUT.stat().st_size
    print(f"Wrote {OUT.relative_to(V2.parent.parent)} ({size:,} bytes / {size / 1024:.1f} KB)")
    if size >= 300 * 1024:
        print("FAIL: demo.html exceeds 300 KB limit")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

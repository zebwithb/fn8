"""Contrast check for the fn8 color tokens.

Reads design/tokens.css, computes the WCAG 2.x contrast ratio of each permitted
foreground and background token pair in the dark and the light theme, and exits
with code 1 if a pair is below its limit.

Limits: 4.5:1 for text, 3:1 for shapes that identify a control or a state
(WCAG 1.4.11). The script also fails if a text token is in no pair, so a new
text token cannot skip the check.

Usage: python design/contrast.py
Only the Python standard library is necessary.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

TOKENS = Path(__file__).with_name("tokens.css")

TEXT_LIMIT = 4.5
SHAPE_LIMIT = 3.0

# Backgrounds that can be behind ordinary text.
SURFACES = ["--bg", "--surface", "--surface-raised", "--surface-hover", "--control", "--control-hover", "--control-press"]

# Semantic fills (badges, info bars, selected rows) that carry primary text.
FILLS = ["--size-ok-bg", "--size-over-bg", "--error-bg", "--warning-bg", "--info-bg", "--accent-subtle"]

# (foreground, backgrounds, limit, where it is used)
PAIRS: list[tuple[str, list[str], float, str]] = [
    ("--text", SURFACES + FILLS + ["--sunken"], TEXT_LIMIT, "primary text"),
    ("--text-secondary", SURFACES + FILLS + ["--sunken"], TEXT_LIMIT, "secondary text"),
    ("--text-tertiary", SURFACES, TEXT_LIMIT, "captions and placeholders"),
    ("--accent", ["--bg", "--surface", "--surface-raised", "--surface-hover", "--accent-subtle"], TEXT_LIMIT, "links, selected tab"),
    ("--on-accent", ["--accent", "--accent-hover", "--accent-press"], TEXT_LIMIT, "primary button label"),
    ("--size-ok", ["--size-ok-bg", "--bg", "--surface", "--surface-raised", "--surface-hover"], TEXT_LIMIT, "size badge, fits"),
    ("--size-over", ["--size-over-bg", "--bg", "--surface", "--surface-raised", "--surface-hover"], TEXT_LIMIT, "size badge, over"),
    ("--buffering", ["--bg", "--surface", "--surface-raised"], TEXT_LIMIT, "status text, buffer on"),
    ("--saving", ["--bg", "--surface", "--surface-raised"], TEXT_LIMIT, "status text, saving"),
    ("--off", ["--bg", "--surface", "--surface-raised"], TEXT_LIMIT, "status text, buffer off"),
    ("--error", ["--error-bg", "--bg", "--surface", "--surface-raised"], TEXT_LIMIT, "error text and icon"),
    ("--warning", ["--warning-bg", "--bg", "--surface", "--surface-raised"], TEXT_LIMIT, "warning text and icon"),
    ("--on-scrim", ["--scrim"], TEXT_LIMIT, "length label on a thumbnail"),
    ("--on-handle", ["--handle"], SHAPE_LIMIT, "grip marks on a trim handle"),
    ("--favorite", ["--bg", "--surface", "--surface-hover"], SHAPE_LIMIT, "filled favorite star"),
    ("--stroke-control", ["--bg", "--surface", "--surface-raised", "--control"], SHAPE_LIMIT, "input and switch borders"),
    ("--focus", ["--bg", "--surface", "--surface-raised", "--control", "--accent-subtle"], SHAPE_LIMIT, "focus ring"),
    ("--accent", ["--control", "--sunken"], SHAPE_LIMIT, "switch, radio, slider and progress fill"),
]

# Text tokens that the check leaves out on purpose.
EXEMPT = {
    "--text-disabled": "disabled controls have no contrast requirement (WCAG 1.4.3)",
}

# Translucent tokens are checked over the lightest backdrop they can have.
WORST_BACKDROP = {"--scrim": "#ffffff"}

HEX = re.compile(r"^#([0-9a-fA-F]{6})$")
RGBA = re.compile(r"^rgba\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*,\s*([0-9.]+)\s*\)$")
DECL = re.compile(r"(--[a-z0-9-]+)\s*:\s*([^;]+);")


def parse_block(css: str, selector: str) -> dict[str, str]:
    """Returns the custom properties of the first rule with exactly this selector."""
    match = re.search(re.escape(selector) + r"\s*\{(.*?)\n\}", css, re.S)
    if match is None:
        raise SystemExit(f"FAIL: no rule '{selector}' in {TOKENS.name}")
    body = re.sub(r"/\*.*?\*/", "", match.group(1), flags=re.S)
    return {name: value.strip() for name, value in DECL.findall(body)}


def to_rgb(value: str, backdrop: str | None) -> tuple[float, float, float]:
    """Converts a hex or rgba() value to RGB in 0..255. rgba() needs a backdrop."""
    hex_match = HEX.match(value)
    if hex_match:
        number = int(hex_match.group(1), 16)
        return float(number >> 16), float((number >> 8) & 255), float(number & 255)
    rgba_match = RGBA.match(value)
    if rgba_match and backdrop is not None:
        red, green, blue = (float(rgba_match.group(i)) for i in (1, 2, 3))
        alpha = float(rgba_match.group(4))
        base = to_rgb(backdrop, None)
        return tuple(alpha * top + (1.0 - alpha) * under for top, under in zip((red, green, blue), base))  # type: ignore[return-value]
    raise ValueError(f"'{value}' is not a solid hex color")


def luminance(rgb: tuple[float, float, float]) -> float:
    """Relative luminance (WCAG 2.x)."""

    def channel(value: float) -> float:
        srgb = value / 255.0
        return srgb / 12.92 if srgb <= 0.04045 else ((srgb + 0.055) / 1.055) ** 2.4

    red, green, blue = (channel(v) for v in rgb)
    return 0.2126 * red + 0.7152 * green + 0.0722 * blue


def contrast(first: tuple[float, float, float], second: tuple[float, float, float]) -> float:
    """Contrast ratio of two colors (WCAG 2.x)."""
    lighter, darker = sorted((luminance(first), luminance(second)), reverse=True)
    return (lighter + 0.05) / (darker + 0.05)


def resolve(theme: dict[str, str], token: str) -> tuple[float, float, float]:
    if token not in theme:
        raise ValueError(f"token {token} is not defined")
    return to_rgb(theme[token], WORST_BACKDROP.get(token))


def check_theme(name: str, theme: dict[str, str]) -> tuple[int, int, float, str]:
    """Checks every pair. Returns (pairs checked, failures, lowest ratio, its label)."""
    checked = 0
    failures = 0
    lowest = (99.0, "")
    for foreground, backgrounds, limit, use in PAIRS:
        for background in backgrounds:
            checked += 1
            label = f"{name:5} {foreground} on {background} ({use})"
            try:
                ratio = contrast(resolve(theme, foreground), resolve(theme, background))
            except ValueError as error:
                failures += 1
                print(f"FAIL {label}: {error}")
                continue
            # Compare the ratio as it is reported (2 decimals, rounded down).
            shown = int(ratio * 100) / 100
            if limit == TEXT_LIMIT and shown < lowest[0]:
                lowest = (shown, label)
            if shown < limit:
                failures += 1
                print(f"FAIL {label}: {shown:.2f}:1, limit {limit}:1")
    return checked, failures, lowest[0], lowest[1]


def uncovered_text_tokens(theme: dict[str, str]) -> list[str]:
    covered = {foreground for foreground, _, _, _ in PAIRS}
    text_like = [t for t in theme if t.startswith(("--text", "--on-")) or t in ("--accent", "--size-ok", "--size-over", "--buffering", "--saving", "--off", "--error", "--warning")]
    return [t for t in text_like if t not in covered and t not in EXEMPT]


def main() -> int:
    css = TOKENS.read_text(encoding="utf-8")
    dark = parse_block(css, ":root")
    light = {**dark, **parse_block(css, ':root[data-theme="light"]')}

    total_failures = 0
    for name, theme in (("dark", dark), ("light", light)):
        missing = uncovered_text_tokens(theme)
        for token in missing:
            print(f"FAIL {name:5} {token}: text token is in no contrast pair")
        checked, failures, lowest, label = check_theme(name, theme)
        total_failures += failures + len(missing)
        print(f"{name}: {checked} pairs checked, {failures} below the limit, lowest text contrast {lowest:.2f}:1 [{label.strip()}]")

    for token, reason in EXEMPT.items():
        print(f"exempt {token}: {reason}")
    if total_failures:
        print(f"FAIL: {total_failures} problem(s)")
        return 1
    print("PASS: every text pair is 4.5:1 or more, every shape pair is 3:1 or more")
    return 0


if __name__ == "__main__":
    sys.exit(main())

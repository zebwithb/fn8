"""Generate the README banner: assets/banner/fn8-dark.svg and fn8-light.svg.

    python design/banner/make_banner.py            # write both banners
    python design/banner/make_banner.py --frame 4.3 --out scratch/banner
                                                   # paused at 4.3 s, for a review picture

Needs fontTools and Cascadia Mono (ships with Windows 11). The text is stored
as outlines, so the banner looks the same on every system. Colors come from
design/v2/tokens.css. The key cap comes from assets/app/fn8.svg.

The picture: the key cap, the name, the tagline, and the sound of the last
seconds. The part between the brackets is the 30 s that fn8 keeps. Every 8 s
the key goes down and the state changes from `Buffering` to `Saved`.
Without animation (or with reduced motion) the banner shows the `Saved` state.
"""

from __future__ import annotations

import argparse
import math
import random
import xml.etree.ElementTree as ET
from pathlib import Path

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parents[2]
FONT = Path("C:/Windows/Fonts/CascadiaMono.ttf")
ICON = ROOT / "assets/app/fn8.svg"

W, H = 1280, 400
LEFT, RIGHT = 64, 1216

# Waveform strip. One bar is a third of a second, so the window is 30 s.
PITCH, BAR, BARS = 8, 5, 144
MID, HALF = 300, 36
WINDOW = LEFT + 54 * PITCH  # x of the oldest kept bar
LOOP = BARS * PITCH
TOP, BOTTOM = MID - HALF - 8, MID + HALF + 8

PALETTES = {
    "dark": {
        "bg": "#000000", "text": "#f2f2f2", "text2": "#bdbdbd", "text3": "#9e9e9e",
        "stroke": "#333333", "ctrl": "#8c8c8c", "inv": "#ffffff", "on_inv": "#000000",
        "mark": "#616161", "dot": "#1f1f1f",
    },
    "light": {
        "bg": "#ffffff", "text": "#0a0a0a", "text2": "#404040", "text3": "#575757",
        "stroke": "#cccccc", "ctrl": "#6b6b6b", "inv": "#000000", "on_inv": "#ffffff",
        "mark": "#a3a3a3", "dot": "#e0e0e0",
    },
}


def num(v: float) -> str:
    return f"{v:.2f}".rstrip("0").rstrip(".")


class Type:
    def __init__(self) -> None:
        self.font = TTFont(FONT)
        self.cmap = self.font.getBestCmap()
        self.upm = self.font["head"].unitsPerEm
        self.cap = self.font["OS/2"].sCapHeight / self.upm
        self.advance = self.font["hmtx"]["n"][0] / self.upm
        self.sets = {w: self.font.getGlyphSet(location={"wght": w}) for w in (400, 700)}

    def width(self, s: str, size: float) -> float:
        return len(s) * self.advance * size

    def path(self, s: str, x: float, y: float, size: float, weight: int, fill: str, end: bool = False) -> str:
        """Outlines of `s`, baseline at y, from x (or up to x when `end`)."""
        if end:
            x -= self.width(s, size)
        glyphs = self.sets[weight]
        pen = SVGPathPen(glyphs, ntos=num)
        k = size / self.upm
        for i, ch in enumerate(s):
            if ch != " ":
                glyphs[self.cmap[ord(ch)]].draw(TransformPen(pen, (k, 0, 0, -k, x + i * self.advance * size, y)))
        return f'<path fill="{fill}" d="{pen.getCommands()}"/>'


def icon_parts() -> tuple[str, str]:
    """The key cap as (fixed parts, parts that move when the key goes down)."""
    paths = [f'<path fill="{p.get("fill")}" d="{p.get("d")}"/>' for p in ET.parse(ICON).getroot().iter("{http://www.w3.org/2000/svg}path")]
    assert len(paths) == 6, "assets/app/fn8.svg: expected frame, depth, ring, face, F, 8"
    return "".join(paths[:2]), "".join(paths[2:])


def bars() -> str:
    rng = random.Random(8)
    bursts = [(14, 5, 1.0), (40, 3, 0.7), (66, 7, 1.0), (92, 3, 0.6), (112, 6, 0.95), (134, 4, 0.8)]
    heights = []
    for i in range(BARS):
        env = 0.08
        for center, spread, amp in bursts:
            d = min(abs(i - center), BARS - abs(i - center))
            env += amp * math.exp(-d * d / (2 * spread * spread))
        heights.append(max(2, round(HALF * min(1.0, env) * (0.35 + 0.65 * rng.random()))))
    # Two periods, so the strip can move one period to the left and repeat.
    return "".join(f"M{LEFT + PITCH * i} {MID - h}h{BAR}v{2 * h}h-{BAR}z" for i, h in enumerate(heights * 2))


def chip(t: Type, mark: str | None, label: str, right: float, fill: str | None, stroke: str | None, ink: str) -> tuple[str, float]:
    """A 40 px label box that ends at `right`, with a drawn mark before the label. Returns (svg, left edge)."""
    size, pad, y, h = 20, 14, 56, 40
    lead = 2 * t.advance * size if mark else 0
    w = math.ceil(t.width(label, size) + lead + 2 * pad)
    x = right - w
    base = y + h / 2 + t.cap * size / 2
    box = (
        f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{fill}"/>'
        if fill
        else f'<rect x="{x + 1}" y="{y + 1}" width="{w - 2}" height="{h - 2}" fill="none" stroke="{stroke}" stroke-width="2"/>'
    )
    if mark == "check":
        box += f'<path fill="none" stroke="{ink}" stroke-width="2.5" d="M{x + pad} {num(base - 6)}l4 5 7.5-11"/>'
    elif mark == "square":
        box += f'<rect x="{x + pad}" y="{num(base - 12)}" width="10" height="10" fill="{ink}"/>'
    return box + t.path(label, x + pad + lead, base, size, 700, ink), x


def banner(theme: str, t: Type, frame: float | None) -> str:
    c = PALETTES[theme]
    fixed, cap = icon_parts()
    k = 0.625  # key cap: 140 px, its frame starts at LEFT
    size_badge, x = chip(t, None, "18.4/20 MB", RIGHT, None, c["ctrl"], c["text"])
    saved, _ = chip(t, "check", "Saved", x, c["inv"], None, c["on_inv"])
    idle, _ = chip(t, "square", "Buffering", RIGHT, None, c["ctrl"], c["text"])
    m, n = 16, 16  # corner marks: inset, length
    corners = "".join(
        f"M{x} {y}h{sx * n}v{sy * 2}h{-sx * (n - 2)}v{sy * (n - 2)}h{-sx * 2}z"
        for x, y, sx, sy in ((m, m, 1, 1), (W - m, m, -1, 1), (m, H - m, 1, -1), (W - m, H - m, -1, -1))
    )
    brackets = (
        f"M{WINDOW - 8} {TOP}h12v3h-9v{BOTTOM - TOP - 6}h9v3h-12z"
        f"M{RIGHT} {TOP}h-12v3h9v{BOTTOM - TOP - 6}h-9v3h12z"
    )
    paused = f"*{{animation-play-state:paused!important;animation-delay:-{num(frame)}s!important}}" if frame is not None else ""
    return f"""<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 {W} {H}" width="{W}" height="{H}" role="img" aria-label="fn8. Press F8. Keep the last 30 seconds.">
<title>fn8. Press F8. Keep the last 30 seconds.</title>
<style>
.scroll{{animation:scroll 48s steps({BARS}) infinite}}
@keyframes scroll{{to{{transform:translateX(-{LOOP}px)}}}}
.cap{{animation:press 8s infinite}}
@keyframes press{{0%,50%{{transform:translateY(0)}}51%,53.5%{{transform:translateY(20px)}}55.5%,100%{{transform:translateY(0)}}}}
.flash{{opacity:0;animation:flash 8s linear infinite}}
@keyframes flash{{0%,50.8%{{opacity:0}}51.6%{{opacity:.3}}58%,100%{{opacity:0}}}}
.idle{{opacity:0;animation:idle 8s step-end infinite}}
@keyframes idle{{0%{{opacity:1}}51.3%{{opacity:0}}95%{{opacity:1}}}}
.saved{{animation:saved 8s step-end infinite}}
@keyframes saved{{0%{{opacity:0}}51.3%{{opacity:1}}95%{{opacity:0}}}}
@media (prefers-reduced-motion:reduce){{.scroll,.cap,.flash,.idle,.saved{{animation:none}}}}
{paused}</style>
<defs>
<pattern id="dots" width="32" height="32" patternUnits="userSpaceOnUse"><rect x="31" y="31" width="2" height="2" fill="{c["dot"]}"/></pattern>
<linearGradient id="fade"><stop offset="0" stop-color="{c["bg"]}"/><stop offset="1" stop-color="{c["bg"]}" stop-opacity="0"/></linearGradient>
<clipPath id="old"><rect x="{LEFT}" y="{TOP}" width="{WINDOW - 12 - LEFT}" height="{BOTTOM - TOP}"/></clipPath>
<clipPath id="kept"><rect x="{WINDOW}" y="{TOP}" width="{RIGHT - 8 - WINDOW}" height="{BOTTOM - TOP}"/></clipPath>
<path id="wave" d="{bars()}"/>
</defs>
<rect width="{W}" height="{H}" fill="{c["bg"]}"/>
<rect width="{W}" height="{H}" fill="url(#dots)"/>
<path fill="{c["mark"]}" d="{corners}"/>
<g transform="translate({LEFT - 16 * k} {56 - 16 * k}) scale({k})">{fixed}<g class="cap">{cap}</g></g>
{t.path("fn8", 236, 132, 96, 700, c["text"])}
{t.path("Press F8. Keep the last 30 seconds.", 236, 184, 28, 400, c["text2"])}
<g class="idle">{idle}</g>
<g class="saved">{saved}{size_badge}</g>
{t.path("\u221230 s", WINDOW - 8, TOP - 12, 18, 400, c["text3"])}
{t.path("now", RIGHT, TOP - 12, 18, 400, c["text3"], end=True)}
<g clip-path="url(#old)"><g class="scroll"><use xlink:href="#wave" fill="{c["stroke"]}"/></g></g>
<rect x="{LEFT}" y="{TOP}" width="{WINDOW - 12 - LEFT}" height="{BOTTOM - TOP}" fill="url(#fade)"/>
<g clip-path="url(#kept)"><g class="scroll"><use xlink:href="#wave" fill="{c["text"]}"/></g></g>
<rect class="flash" x="{WINDOW}" y="{TOP}" width="{RIGHT - 8 - WINDOW}" height="{BOTTOM - TOP}" fill="{c["inv"]}"/>
<path fill="{c["inv"]}" d="{brackets}"/>
</svg>
"""


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--frame", type=float, help="pause every animation at this second")
    ap.add_argument("--out", type=Path, default=ROOT / "assets/banner", help="output folder")
    args = ap.parse_args()
    t = Type()
    args.out.mkdir(parents=True, exist_ok=True)
    for theme in PALETTES:
        path = args.out / f"fn8-{theme}.svg"
        path.write_text(banner(theme, t, args.frame), encoding="utf-8", newline="\n")
        print(path, path.stat().st_size, "bytes")


if __name__ == "__main__":
    main()

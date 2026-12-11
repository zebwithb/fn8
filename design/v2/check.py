"""Runs every check of fn8 design version 2. Exit code 1 if a check fails.

Checks:
1. contrast   Each text and background token pair in tokens.css is 4.5:1 or more, in the
              dark and in the light theme. Each shape pair is 3:1 or more.
2. css        No CSS file of the design has a border radius other than 0. components.css
              has no color literal. Each color in tokens.css and mock.css has R = G = B.
              (The fake game pictures of mock.css are content: they can have a hue.)
3. build      Each file in screens/ is equal to the output of build.py.
4. icons      Each tray ICO has 16, 20, 24 and 32 px images, the 4 states are visible and
              different at 16 px without color on a dark and a light taskbar (the WP-D1
              check, design/icons/check_icons.py), and no icon pixel has a hue.
5. mockups    Each page in screens/ loads in a headless browser, in both themes, with:
              - no console message, no script error, no missing file, no network request
              - no horizontal overflow at 1280 x 800, no container that cuts off content
              - a computed border radius of 0 px on each element (all 4 corners)
              - inline SVG with straight edges only: no rx or ry, no circle, no ellipse,
                no curve in a path, no round line join
              - computed colors with R = G = B (text, background, border, outline, SVG fill
                and stroke, gradient, shadow), also in rules for states that the page does
                not show (hover, focus, selection, scroll bar)
              - a screenshot in which each pixel outside a game picture has R = G = B
              - the monospace font stack on each element, and only characters that
                Cascadia Mono and Consolas both contain
              - few words: text on a screen has 6 words or fewer for each element, a
                label has 3 words or fewer, a button has 2 words or fewer (and the 1 name
                of 3 words that the owner used: "Save as new"). Data (the attribute
                data-content) and tooltips are not counted. On a sheet, text about the
                design (the attribute data-doc) is not counted.
              - each help glyph has an aria-label, takes the keyboard focus, and has a
                tooltip (aria-describedby, role="tooltip") of 1 sentence that is hidden
                by default and shows inside the window on keyboard focus
              - each button with no word has an aria-label
              - each sound lane of the editor is a group with a name, its waveform is an
                image with a name, and its mute toggle is a button with a pressed state
                (aria-pressed). A muted lane must look different: an outline with no fill.
              - each game of the index in Settings > Games has an accessible name, and
                its switch is a button that names the game and has a state (aria-checked
                or aria-pressed). The look of the switch must give the same state. The
                list scrolls, the page does not: a list of 40 games must not make the
                page or a container higher. One mockup must show 40 games or more.
              - each job of the export queue has a state, an accessible name with its
                clip and its state, and the mark of that state. Only a job that runs has
                a progress bar, and the bar must show its value. A job that runs or waits
                has 1 Cancel button that names the clip. The queue is inside the window,
                and the Queue button of the status bar agrees with it (open or closed,
                and the count of the jobs that run or wait).
              - clip versions (spec section 16): a size badge has the pencil cell only
                with the hidden word "Edited", and a card says "edited" only with that
                pencil. The Save button has a state, and only Save with edits that are
                not saved is the primary button. Original is on only for a clip with an
                edited version. The Copy button of the editor says what it copies, and
                it waits only for a Save job. A job of Save as new has the tag New, and
                the size badge of a done Save has the pencil.
              - the buffer mode (spec sections 17 and 21): in a top bar, the recorder
                status has a state, and the Buffer cells are a group of the 3 cells Off,
                Auto and On with exactly 1 selected cell: the mode of the group. The
                selected cell looks different from the other cells. A status that says
                Auto has Auto selected, a status that says Off has no Auto selected, and
                a buffer that records has no Off selected. A status that records has a
                source, and only a buffer that records the desktop has the tag Desktop.
                The cells point to the status (aria-describedby), and each cell says what
                its mode does (title).
              - subtitles (spec section 18): the colors of the subtitles are content of the
                video. One element outside a game picture can have a hue: the fill of a
                color swatch (`.sub-colors > .sub-swatch > i`, 24 x 24 px at most, in a
                button with a name and a state). Each other part of a swatch is gray.
                The subtitle lane has a name and a count, its lines do not overlap in time,
                and only the selected line has 2 ends. The list, the lane and the tabs of
                the panel agree. On a picture, Word pop shows 1 to 3 words with 1 current
                word, Line shows 2 rows at most, and the block is inside the picture (or
                the crop frame) and agrees with the style of the panel. A model or job
                state has a progress bar only while it moves, and the bar, its value and
                the figure agree. In the settings, the row Model has the button of its
                state, and Auto subtitles is off and disabled until the model is ready. A
                subtitles job of the queue names its target and has no size badge.
              - log export (spec section 19): the row Logs of Settings > App has a state.
                It shows 1 path of 48 characters or fewer: a longer path keeps its first
                15 and its last 32 characters around "…", its title has the whole path, a
                screen reader gets the whole path, and the row never cuts it off. The row
                has the 2 buttons Open and Export with their names. Export reads Exporting
                and is busy only while the export runs: it then looks different, and it
                keeps the focus (aria-disabled, not disabled). The tooltip of the row says
                that fn8 replaces the user name and the PC name. The row of the last press
                has a state, the word and the mark of that state, and a time only for a
                press.
              - highlights (spec section 20): the library has the 2 tabs Clips and Highlights,
                1 of them is selected, the list that shows agrees, and each tab shows its
                whole text. A label of a clip is Kill, <2 or more> kills, Ace, Clutch or
                Death, and the accessible name of its card has it. A card of the list
                Highlights has a label, 1 Keep button and no star. The cell Expires next, the
                dashed frame and the accessible name of a card agree, and the button Expires
                next agrees with the cards while it is pressed. The bar, the value and the
                figure of the cap meter agree. In the settings, a game has a state, the mark
                of that state, the symbol of Buffering only while it records, and a switch
                that is off and disabled if it has no detector. With Save highlights off, the
                section shows no kind of highlight and no game. The sign of the highlights in
                the recorder status shows only while a game records, and the name of the
                status says it. A tag of the highlights is whole: the status never cuts it
                off. A tooltip of the tray has 127 characters or fewer. The highlights lane
                has a name and a count, and each mark is a button with its kind, its name and
                its word, at its time, with 1 line to the video.
              - speakers (spec section 22): in the workspace Subtitles, the timeline has
                1 to 7 speaker lanes in the order of their numbers, each with its number,
                a name, a fold button and a hide toggle with a state. A lane has a line,
                the lines of one speaker do not overlap in time, a folded lane is 24 px
                high, and the folded workspace is 252 px high at most (the timeline of
                section 6 with 3 sound lanes and the subtitle lane). The player keeps
                160 px. The list, the lanes, the filter, the cells of the tools row, the
                speaker of the panel and the status bar agree. The picture shows the
                lines at the playhead: 2 at most, of 2 speakers, in 2 slots that do not
                lie on each other, each with 1 row, and no line of a hidden speaker. In
                the one subtitle lane of the tab Export, 2 bars at the same time have
                half the height. In the settings, the row Voice model has the button of
                its state, and the count of the voices is the count of the rows.
              - mic level (spec section 25): the row Mic level of Settings > Audio is right
                below Mic device and has a state. The bar is a meter (not a control, no
                keyboard focus) with the name Mic level, the range -60 to 0 dB, and 30
                cells of 2 dB. Only the last 3 cells are near the limit, and they look
                different (a hatch). While the bar moves, the lit cells start at the left
                and agree with the level, the peak mark is 1 cell above them, 1 readout
                (hidden from a screen reader) gives the peak, and Loud is an inverse cell
                that shows only while the peak mark is in the top cell. A bar with no sound
                has a dashed frame, no lit cell, and the word and the mark of its state in
                1 element with role="status". In way 1 the bar moves only while the buffer
                records, and the state Off shows exactly while Microphone is off.
              The colors of the speakers (check 1): 7 colors, each 4.5:1 or more against
              the black edge of the text, each 2 different by 40 or more (CIE76), and each
              different from the default highlight color by 40 or more.
6. self-test  Each check above gets a bad input (for example a 2 px radius, a blue text
              color, a sentence of 9 words, a tooltip that is always visible, a symbol
              button with no aria-label) and must report it. A check that cannot fail is
              a failure.

Usage:
    python design/v2/check.py                 run the checks
    python design/v2/check.py --screenshots   run the checks and write screenshots/*.png

Checks 1 to 4 use only the Python standard library. Checks 5 and 6 need the Python
packages "playwright" (with its Chromium browser) and "Pillow". The browser is
headless: no window opens.
"""

from __future__ import annotations

import contextlib
import importlib.util
import io
import math
import re
import shutil
import struct
import sys
import tempfile
from pathlib import Path
from typing import Callable

V2 = Path(__file__).resolve().parent
DESIGN = V2.parent
SCREENS = V2 / "screens"
SHOTS = V2 / "screenshots"
WIDTH, HEIGHT = 1280, 800
THEMES = ("dark", "light")

# The check loads build.py, make_icons.py and the WP-D1 icon check as modules.
# It must leave no __pycache__ folder next to them.
sys.dont_write_bytecode = True

# ---------------------------------------------------------------- 1. contrast

TEXT_LIMIT = 4.5
SHAPE_LIMIT = 3.0

# Backgrounds that can be behind ordinary text.
SURFACES = ["--bg", "--surface", "--surface-raised", "--surface-hover", "--selected", "--control", "--control-hover", "--control-press"]

# (foreground, backgrounds, limit, where it is used)
PAIRS: list[tuple[str, list[str], float, str]] = [
    ("--text", SURFACES + ["--sunken"], TEXT_LIMIT, "primary text"),
    ("--text-secondary", SURFACES, TEXT_LIMIT, "secondary text"),
    ("--text-tertiary", SURFACES, TEXT_LIMIT, "captions, key hints, config keys"),
    ("--on-inv", ["--inv", "--inv-hover", "--inv-press"], TEXT_LIMIT, "text on an inverse fill"),
    ("--on-mid", ["--mid"], TEXT_LIMIT, "text on the warning tag"),
    ("--on-scrim", ["--scrim"], TEXT_LIMIT, "text in a cell on a picture"),
    ("--stroke-control", SURFACES, SHAPE_LIMIT, "border of a control"),
    ("--focus", ["--bg", "--surface", "--surface-raised", "--selected"], SHAPE_LIMIT, "focus ring"),
    ("--inv", ["--bg", "--surface", "--surface-raised", "--surface-hover", "--selected"], SHAPE_LIMIT, "inverse fill next to a surface"),
    ("--mid", ["--bg", "--surface", "--surface-raised"], SHAPE_LIMIT, "warning tag next to a surface"),
    ("--on-handle", ["--handle"], TEXT_LIMIT, "grip mark and edge of a trim handle, text of a speed band"),
    ("--video-text", ["--video-text-edge"], TEXT_LIMIT, "text on the video against its edge"),
]

# Text tokens that the check leaves out on purpose.
EXEMPT = {"--text-disabled": "disabled controls have no contrast requirement (WCAG 1.4.3)"}

# A translucent token is checked over the lightest backdrop that it can have.
WORST_BACKDROP = {"--scrim": (255.0, 255.0, 255.0)}

HEX6 = re.compile(r"^#([0-9a-fA-F]{6})$")
RGBA = re.compile(r"^rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*(?:,\s*([0-9.]+)\s*)?\)$")
DECLARATION = re.compile(r"(--[a-z0-9-]+)\s*:\s*([^;]+);")


def strip_comments(css: str) -> str:
    return re.sub(r"/\*.*?\*/", "", css, flags=re.S)


def parse_block(css: str, selector: str) -> dict[str, str]:
    """Returns the custom properties of the first rule with exactly this selector."""
    match = re.search(r"(?:^|\})\s*" + re.escape(selector) + r"\s*\{(.*?)\}", strip_comments(css), flags=re.S)
    if not match:
        raise ValueError(f"no rule '{selector}' in tokens.css")
    return {name: value.strip() for name, value in DECLARATION.findall(match.group(1))}


def to_rgb(value: str, backdrop: tuple[float, float, float] | None) -> tuple[float, float, float]:
    """Converts a hex or rgba() value to RGB in 0..255. A translucent value needs a backdrop."""
    match = HEX6.match(value)
    if match:
        number = int(match.group(1), 16)
        return float(number >> 16), float((number >> 8) & 255), float(number & 255)
    match = RGBA.match(value)
    if match:
        red, green, blue = (float(match.group(index)) for index in (1, 2, 3))
        alpha = float(match.group(4) or 1)
        if alpha < 1 and backdrop is None:
            raise ValueError(f"'{value}' is translucent and has no backdrop in WORST_BACKDROP")
        under = backdrop or (0.0, 0.0, 0.0)
        return tuple(alpha * top + (1 - alpha) * low for top, low in zip((red, green, blue), under))  # type: ignore[return-value]
    raise ValueError(f"'{value}' is not a hex or rgba() color")


def luminance(rgb: tuple[float, float, float]) -> float:
    """Relative luminance (WCAG 2.x)."""

    def channel(value: float) -> float:
        srgb = value / 255.0
        return srgb / 12.92 if srgb <= 0.04045 else ((srgb + 0.055) / 1.055) ** 2.4

    return 0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2])


def contrast(first: tuple[float, float, float], second: tuple[float, float, float]) -> float:
    lighter, darker = sorted((luminance(first), luminance(second)), reverse=True)
    return (lighter + 0.05) / (darker + 0.05)


def contrast_problems(tokens_css: str, report: list[str] | None = None) -> list[str]:
    """Checks each pair in both themes. Adds one summary line for each theme to `report`."""
    problems: list[str] = []
    dark = parse_block(tokens_css, ":root")
    themes = {"dark": dark, "light": {**dark, **parse_block(tokens_css, ':root[data-theme="light"]')}}
    for name, theme in themes.items():
        checked = 0
        lowest: tuple[float, str] = (99.0, "")
        for foreground, backgrounds, limit, use in PAIRS:
            for background in backgrounds:
                try:
                    ratio = contrast(
                        to_rgb(theme[foreground], WORST_BACKDROP.get(foreground)),
                        to_rgb(theme[background], WORST_BACKDROP.get(background)),
                    )
                except (KeyError, ValueError) as problem:
                    problems.append(f"contrast, {name}: {foreground} on {background}: {problem}")
                    continue
                checked += 1
                if limit == TEXT_LIMIT and ratio < lowest[0]:
                    lowest = (ratio, f"{foreground} on {background}")
                if ratio < limit:
                    problems.append(f"contrast, {name}: {foreground} on {background} is {ratio:.2f}:1, the limit is {limit}:1 ({use})")
        covered = {foreground for foreground, _, _, _ in PAIRS}
        for token in theme:
            if token.startswith(("--text", "--on-")) and token not in covered and token not in EXEMPT:
                problems.append(f"contrast, {name}: the text token {token} is in no pair of PAIRS")
        if report is not None:
            report.append(f"{name}: {checked} pairs, lowest text contrast {lowest[0]:.2f}:1 ({lowest[1]})")
    return problems


# The colors of the speakers (spec section 22.9). They are content of the video, so they are not tokens.
SPEAKER_COLOR_COUNT = 7
SPEAKER_CONTRAST = 4.5  # against the black edge of the text
SPEAKER_DIFFERENCE = 40.0  # CIE76, between 2 colors and between a color and the default highlight color


def to_lab(rgb: tuple[float, float, float]) -> tuple[float, float, float]:
    """CIE L*a*b* (D65) of an sRGB color."""

    def channel(value: float) -> float:
        srgb = value / 255.0
        return srgb / 12.92 if srgb <= 0.04045 else ((srgb + 0.055) / 1.055) ** 2.4

    def curve(value: float) -> float:
        return value ** (1 / 3) if value > 0.008856 else 7.787 * value + 16 / 116

    red, green, blue = (channel(value) for value in rgb)
    x = curve((0.4124564 * red + 0.3575761 * green + 0.1804375 * blue) / 0.95047)
    y = curve(0.2126729 * red + 0.7151522 * green + 0.0721750 * blue)
    z = curve((0.0193339 * red + 0.1191920 * green + 0.9503041 * blue) / 1.08883)
    return 116 * y - 16, 500 * (x - y), 200 * (y - z)


def speaker_color_problems(colors: list[tuple[str, str]], highlight: str, report: list[str] | None = None) -> list[str]:
    """Checks the colors of the speakers at the start: `colors` gives each name and its hex value."""
    problems: list[str] = []
    if len(colors) != SPEAKER_COLOR_COUNT:
        problems.append(f"speaker colors: {len(colors)} colors, a clip has {SPEAKER_COLOR_COUNT} speakers at most and each has its color")
    values = {name: to_rgb(value, None) for name, value in colors}
    edge = (0.0, 0.0, 0.0)
    lowest = min((contrast(value, edge) for value in values.values()), default=0.0)
    for name, value in values.items():
        ratio = contrast(value, edge)
        if ratio < SPEAKER_CONTRAST:
            problems.append(f"speaker colors: {name} is {ratio:.2f}:1 against the black edge, the limit is {SPEAKER_CONTRAST}:1")
        distance = math.dist(to_lab(value), to_lab(to_rgb(highlight, None)))
        if distance < SPEAKER_DIFFERENCE:
            problems.append(f"speaker colors: {name} and the highlight color {highlight} differ by {distance:.1f}, the limit is {SPEAKER_DIFFERENCE:g}")
    names = list(values)
    nearest = 999.0
    for index, first in enumerate(names):
        for second in names[index + 1 :]:
            distance = math.dist(to_lab(values[first]), to_lab(values[second]))
            nearest = min(nearest, distance)
            if distance < SPEAKER_DIFFERENCE:
                problems.append(f"speaker colors: {first} and {second} differ by {distance:.1f}, the limit is {SPEAKER_DIFFERENCE:g}")
    if report is not None:
        report.append(f"speaker colors: {len(colors)} colors, lowest contrast {lowest:.2f}:1 against the black edge, smallest difference {nearest:.1f}")
    return problems


# ---------------------------------------------------------------- 2. css

RADIUS_DECLARATION = re.compile(r"(border(?:-[a-z]+)*-radius)\s*:\s*([^;}]+)")
COLOR_LITERAL = re.compile(r"#[0-9a-fA-F]{3,8}\b|\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color|color-mix)\(")
HEX_ANY = re.compile(r"#([0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})\b")
RGB_ANY = re.compile(r"rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)")
OTHER_COLOR = re.compile(r"\b(?:hsla?|hwb|lab|lch|oklab|oklch|color|color-mix)\(")
RULE = re.compile(r"([^{}]+)\{([^{}]*)\}")


def hue_literals(text: str) -> list[str]:
    """Returns the color literals in `text` that do not have R = G = B, or that the check cannot read."""
    found = []
    for match in HEX_ANY.finditer(text):
        digits = match.group(1)
        if len(digits) in (3, 4):
            red, green, blue = digits[0], digits[1], digits[2]
        else:
            red, green, blue = digits[0:2], digits[2:4], digits[4:6]
        if not red.lower() == green.lower() == blue.lower():
            found.append(match.group(0))
    for match in RGB_ANY.finditer(text):
        if not match.group(1) == match.group(2) == match.group(3):
            found.append(match.group(0) + ")")
    found += [match.group(0) + "...)" for match in OTHER_COLOR.finditer(text)]
    return found


# Files with product styles: no color literal, each color comes from a token.
COMPONENT_FILES = ("components.css",)


def css_problems(files: dict[str, str]) -> list[str]:
    """`files` gives the text of tokens.css, mock.css and the files of COMPONENT_FILES by name."""
    problems = []
    for name, raw in files.items():
        text = strip_comments(raw)
        for prop, value in RADIUS_DECLARATION.findall(text):
            if any(float(number) != 0 for number in re.findall(r"\d*\.?\d+", value)) or not re.search(r"\d", value):
                problems.append(f"css: {name}: '{prop}: {value.strip()}' is a radius other than 0")
        if re.search(r"--[a-z0-9-]*radius[a-z0-9-]*\s*:", text):
            problems.append(f"css: {name}: a radius token exists. The design has no radius.")
        if name in COMPONENT_FILES:
            for number, line in enumerate(text.splitlines(), 1):
                if COLOR_LITERAL.search(line):
                    problems.append(f"css: {name} line {number}: color literal '{line.strip()}'. Use a token.")
            continue
        for selector, body in RULE.findall(text):
            if name == "mock.css" and "footage" in selector:
                continue  # a fake game picture is content
            for literal in hue_literals(body):
                problems.append(f"css: {name}: '{selector.strip().splitlines()[-1].strip()}' has the color {literal}, which has a hue")
    return problems


# ---------------------------------------------------------------- 2b. motion (spec section 23.7 + 23.10 answer 4)

MOTION_ALLOWED_PROPS = {"transform", "opacity", "clip-path", "none"}
MOTION_DURATION_TOKENS = ("--dur-fast", "--dur-enter", "--dur-exit", "--dur-move", "--dur-screen")
MOTION_STATE_LIFETIMES = {"--dur-instant", "--dur-confirm", "--dur-snackbar", "--dur-undo", "--dur-tray-flash"}
MOTION_MAX_MS = 300.0
TIMELINE_SELECTOR_RE = re.compile(
    r"(?:^|[\s,>+~(])(?:\.timeline\b|\.tl-|\.lane(?:[\s.,:>+~[]|$)|\.spk-|\.sub-bar|\.sub-end|\.fold-btn|\.panel-tab|\.filmstrip|\.playhead|\.handle\b|\.ruler\b|\.wave\b|\.cut-|\.speed\b|\.text-bar|\.highlight-mark|\.highlight-line)"
)
HOVER_ACTIVE_RE = re.compile(r":hover\b|:active\b|\.is-hover\b")
LITERAL_TIME_RE = re.compile(r"(?<![a-zA-Z0-9_-])(\d*\.?\d+)(ms|s)\b", re.I)
RAW_TIMING_RE = re.compile(r"\b(?:cubic-bezier\s*\(|steps\s*\(|ease-in-out|ease-in|ease-out|ease)\b")
KEYFRAMES_RE = re.compile(r"@keyframes\s+([a-zA-Z0-9_-]+)\s*\{((?:[^{}]|\{[^{}]*\})*)\}", re.S)


def parse_ms(value: str) -> float | None:
    match = re.fullmatch(r"\s*(\d*\.?\d+)(ms|s)\s*", value, re.I)
    if not match:
        return None
    amount = float(match.group(1))
    return amount * 1000.0 if match.group(2).lower() == "s" else amount


def iter_css_rules(css: str) -> list[tuple[str, str]]:
    """Returns top-level and nested (selector, body) pairs, excluding @keyframes inner frames."""
    no_kf = KEYFRAMES_RE.sub("", css)
    return [(sel.strip(), body) for sel, body in RULE.findall(no_kf)]


def motion_problems(files: dict[str, str]) -> list[str]:
    """Checks the static motion rules of spec section 23.7 and 23.10 answer 4 across CSS files.

    `files` maps file name (e.g. 'tokens.css', 'components.css', 'app.css', 'Timeline.svelte') to CSS text.
    """
    problems: list[str] = []

    for name, raw in files.items():
        text = strip_comments(raw)
        is_tokens = name.endswith("tokens.css")
        is_timeline_file = name in ("Timeline.svelte", "SubtitlesPanel.svelte")

        # Rule 5 (motion-reduced) & Rule 2 (motion-duration token bounds) on tokens.css
        if is_tokens:
            root_tokens = parse_block(text, ":root") if ":root" in text else {}
            screen_ms = parse_ms(root_tokens.get("--dur-screen", ""))
            for tok, val in root_tokens.items():
                if not tok.startswith("--dur-") or tok in MOTION_STATE_LIFETIMES:
                    continue
                ms = parse_ms(val)
                if ms is None:
                    problems.append(f"motion-duration: {name}: {tok} has non-time value '{val}'")
                    continue
                if ms > MOTION_MAX_MS:
                    problems.append(f"motion-duration: {name}: {tok} is {val}, above {int(MOTION_MAX_MS)}ms")
                if screen_ms is not None and ms > screen_ms:
                    problems.append(f"motion-duration: {name}: {tok} ({val}) exceeds --dur-screen ({root_tokens['--dur-screen']})")

            rm_match = re.search(r"@media\s*\(\s*prefers-reduced-motion\s*:\s*reduce\s*\)\s*\{((?:[^{}]|\{[^{}]*\})*)\}", text, flags=re.S)
            if not rm_match:
                problems.append(f"motion-reduced: {name}: missing @media (prefers-reduced-motion: reduce) block")
            else:
                rm_body = rm_match.group(1)
                for tok in MOTION_DURATION_TOKENS:
                    if not re.search(rf"{re.escape(tok)}\s*:\s*0m?s\b", rm_body):
                        problems.append(f"motion-reduced: {name}: {tok} is not set to 0ms in @media (prefers-reduced-motion: reduce)")

            off_match = re.search(r':root\[data-motion="off"\]\s*\{([^}]*)\}', text, flags=re.S)
            if not off_match:
                problems.append(f"motion-reduced: {name}: missing :root[data-motion=\"off\"] block")
            else:
                off_body = off_match.group(1)
                for tok in MOTION_DURATION_TOKENS:
                    if not re.search(rf"{re.escape(tok)}\s*:\s*0m?s\b", off_body):
                        problems.append(f"motion-reduced: {name}: {tok} is not set to 0ms in :root[data-motion=\"off\"]")

        # Rule 4 (motion-curve): check every cubic-bezier for overshoot (0 <= y1, y2 <= 1)
        for bm in re.finditer(r"cubic-bezier\(\s*([-\d.]+)\s*,\s*([-\d.]+)\s*,\s*([-\d.]+)\s*,\s*([-\d.]+)\s*\)", text):
            y1, y2 = float(bm.group(2)), float(bm.group(4))
            if not (0.0 <= y1 <= 1.0 and 0.0 <= y2 <= 1.0):
                problems.append(f"motion-curve: {name}: overshoot curve {bm.group(0)} (y1={y1}, y2={y2})")

        # Rule 3 (motion-idle): no `infinite` anywhere in animation rules
        for decl in re.finditer(r"\b(animation(?:-iteration-count)?)\s*:\s*([^;{}]+)", text):
            if re.search(r"\binfinite\b", decl.group(2)):
                problems.append(f"motion-idle: {name}: '{decl.group(1)}: {decl.group(2).strip()}' uses infinite")

        # Inspect @keyframes blocks: Rule 1 (motion-property) and Rule 6 (motion-grayscale)
        for km in KEYFRAMES_RE.finditer(text):
            kname, kbody = km.group(1), km.group(2)
            for decl in re.finditer(r"([a-z-]+)\s*:\s*([^;{}]+)", kbody):
                prop, val = decl.group(1).strip(), decl.group(2).strip()
                if prop not in MOTION_ALLOWED_PROPS:
                    problems.append(f"motion-property: {name}: @keyframes {kname} animates '{prop}'")
                if prop in ("box-shadow", "filter", "backdrop-filter") and val != "none":
                    problems.append(f"motion-grayscale: {name}: @keyframes {kname} introduces '{prop}: {val}'")
                for lit in hue_literals(val):
                    problems.append(f"motion-grayscale: {name}: @keyframes {kname} introduces hue {lit}")
            if is_timeline_file:
                problems.append(f"motion-timeline-instant: {name}: @keyframes {kname} is not allowed in timeline styles")

        # Inspect regular rules
        for selector, body in iter_css_rules(text):
            decls = [(m.group(1).strip(), m.group(2).strip()) for m in re.finditer(r"([a-z-]+)\s*:\s*([^;{}]+)", body)]
            is_vt = "::view-transition" in selector
            is_hover_active = bool(HOVER_ACTIVE_RE.search(selector))
            is_timeline_sel = is_timeline_file or bool(TIMELINE_SELECTOR_RE.search(selector))

            for prop, val in decls:
                if is_vt:
                    if prop in ("box-shadow", "filter", "backdrop-filter") and val != "none":
                        problems.append(f"motion-grayscale: {name}: '{selector}' introduces '{prop}: {val}'")
                    for lit in hue_literals(val):
                        problems.append(f"motion-grayscale: {name}: '{selector}' introduces hue {lit}")

                if prop in ("transition", "transition-property"):
                    if val != "none":
                        if is_timeline_sel:
                            problems.append(f"motion-timeline-instant: {name}: '{selector}' declares '{prop}: {val}'")
                        for part in val.split(","):
                            toks = part.strip().split()
                            if not toks:
                                continue
                            target = toks[0]
                            if target not in MOTION_ALLOWED_PROPS:
                                problems.append(f"motion-property: {name}: '{selector}' transitions '{target}' in '{val}'")

                if prop in ("transition", "transition-duration", "animation", "animation-duration"):
                    if is_timeline_sel and val != "none":
                        if not (prop.endswith("-duration") and parse_ms(val) == 0.0):
                            problems.append(f"motion-timeline-instant: {name}: '{selector}' declares '{prop}: {val}'")
                    if is_hover_active and val != "none":
                        has_nonzero = bool(re.search(r"var\(--dur-(?!instant\b)[a-z-]+\)", val)) or any(
                            float(tm.group(1)) > 0 for tm in LITERAL_TIME_RE.finditer(val)
                        )
                        if has_nonzero or (prop == "animation" and val != "none"):
                            problems.append(f"motion-instant-input: {name}: '{selector}' declares '{prop}: {val}'")
                    if not is_tokens:
                        for tm in LITERAL_TIME_RE.finditer(val):
                            if float(tm.group(1)) > 0:
                                problems.append(f"motion-duration: {name}: '{selector}' uses literal duration '{tm.group(0)}' instead of a --dur-* token")
                        stripped = re.sub(r"var\(--[a-z0-9-]+\)", "", val)
                        if RAW_TIMING_RE.search(stripped):
                            problems.append(f"motion-curve: {name}: '{selector}' uses raw timing curve in '{prop}: {val}' instead of a --ease-* token")

                if prop in ("transition-timing-function", "animation-timing-function") and not is_tokens:
                    stripped = re.sub(r"var\(--[a-z0-9-]+\)", "", val)
                    if RAW_TIMING_RE.search(stripped):
                        problems.append(f"motion-curve: {name}: '{selector}' uses raw timing curve '{val}' instead of a --ease-* token")

    return problems


def load_ui_style_files() -> dict[str, str]:
    """Loads the app's CSS files and timeline component <style> blocks for motion checks."""
    repo = DESIGN.parent
    styles = repo / "ui" / "src" / "styles"
    out: dict[str, str] = {}
    for fname in ("tokens.css", "components.css", "app.css"):
        path = styles / fname
        if path.exists():
            out[fname] = path.read_text(encoding="utf-8")
    for svelte_name in ("Timeline.svelte", "SubtitlesPanel.svelte"):
        path = repo / "ui" / "src" / "lib" / "components" / svelte_name
        if path.exists():
            raw = path.read_text(encoding="utf-8")
            style_blocks = "\n".join(re.findall(r"<style[^>]*>(.*?)</style>", raw, flags=re.S))
            if style_blocks.strip():
                out[svelte_name] = style_blocks
    return out


# ---------------------------------------------------------------- 3. build


def load_module(path: Path, name: str):
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        raise ImportError(str(path))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def build_problems(folder: Path) -> list[str]:
    """Compares each file that build.py makes with the file in `folder`."""
    expected = load_module(V2 / "build.py", "fn8_v2_build").build()
    problems = []
    for name, text in expected.items():
        path = folder / name
        if not path.exists():
            problems.append(f"build: {name} is missing. Run design/v2/build.py.")
        elif path.read_text(encoding="utf-8") != text:
            problems.append(f"build: {name} is not equal to the output of build.py. Run design/v2/build.py.")
    for path in sorted(folder.glob("*.html")):
        if path.name not in expected:
            problems.append(f"build: {path.name} is not a page of build.py")
    return problems


# ---------------------------------------------------------------- 4. icons


def icon_problems(ico_dir: Path, report: list[str] | None = None) -> list[str]:
    """Runs the WP-D1 icon check on `ico_dir`, then looks for a pixel with a hue."""
    checker = load_module(DESIGN / "icons" / "check_icons.py", "fn8_check_icons")
    checker.ICO_DIR = ico_dir
    output = io.StringIO()
    with contextlib.redirect_stdout(output):
        code = checker.main()
    lines = output.getvalue().splitlines()
    problems = [f"icons: {line}" for line in lines if line.startswith("FAIL ")] if code else []
    if code and not problems:
        problems.append("icons: design/icons/check_icons.py failed")
    if report is not None and lines:
        report.append(lines[-1])
    for state in checker.STATES:
        try:
            images = checker.read_ico(ico_dir / f"{state}.ico")
        except (OSError, ValueError, struct.error):
            continue  # the WP-D1 check reported this file
        hue = sum(1 for rows in images.values() for row in rows for red, green, blue, alpha in row if alpha and not red == green == blue)
        if hue:
            problems.append(f"icons: {state}.ico has {hue} pixels with a hue. A tray icon is black, white and gray only.")
    return problems


# ---------------------------------------------------------------- 5. mockups

# Characters outside ASCII that Cascadia Mono and Consolas both contain (measured in
# Chromium, 2026-12-04). A character that is not in the font comes from a different
# font, with a different width and possibly a color.
ALLOWED_CHARACTERS = "·…"

# Containers whose content must not be wider than the container.
NO_OVERFLOW_X = (
    ".topbar, .tab, .status, .toolbar, .statusbar, .sidebar, .nav-item, .card-foot, .card-progress, .editor-header, "
    ".transport, .tools, .tool-group, .panel, .target, .size-meter, .size-meter-format, .export-actions, .action-row, .result, .result-row, "
    ".tl-head, .lane-row, .speed, .cut-tag, .video-text-tools, "
    ".setting, .setting-control, .firstrun-body, .firstrun-foot, .choices, .choice, .stepper, .check, .infobar, .snackbar, "
    ".menu-item, .custom-fields, .keys-list, .badge-size, .btn, .icon-btn, .segmented, .switch, .tip, "
    ".game-head, .game-head-end, .game, .exe, "
    ".clip-output, .panel-row, .size-meter-none, .statusbar-end, .queue, .queue-head, .queue-head-end, .job, .job-end, .job-target, "
    ".panel-tabs, .sub-style, .sub-control, .sub-head, .sub-row, .sub-tools, "
    ".spk-row, .spk-block, .spk-voice, .voice-head, .voice, "
    ".pc-finding, .pc-name, .pc-detail, .pc-levels, .pc-empty"
)
# Containers whose content must not be higher than the container.
NO_OVERFLOW_Y = ".topbar, .statusbar, .toolbar, .panel, .sidebar, .settings-pane, .firstrun-body, .editor-header, .transport, .tools, .tl-head, .game, .queue-head, .job"

# The word limits of the design. A word is a group of characters with a letter or a digit.
WORD_LIMITS = {
    "text": 6,  # the own text of one element on a screen
    "label": 3,
    "button": 2,
    "buttonNames": ["Save as new"],  # the names of 3 words that the owner used. No other button has 3 words.
    "tip": 20,  # a tooltip is 1 sentence
    "labelSelector": ".label, .setting-name, .infobar-title, .target-name, .check-name, .nav-item, .tab, .step, .statusbar-mode, .topbar-title, .lane-name, .game-source",
    "buttonSelector": "button, .btn, .icon-btn, [role=button], [role=menuitem]",
}

PAGE_TEST = r"""([allowedCharacters, noOverflowX, noOverflowY, isSheet, width, height, fontStack, limits]) => {
  const problems = [];
  const seen = new Set();
  const add = (text) => { if (!seen.has(text)) { seen.add(text); problems.push(text); } };
  const describe = (element, pseudo) => {
    const name = typeof element.className === "string" ? element.className : (element.getAttribute("class") || "");
    return `<${element.tagName.toLowerCase()}${name ? ` class="${name}"` : ""}>${pseudo || ""}`;
  };
  // Subtitles (spec section 18): the one element outside a game picture that can have a hue, and its size limit in px.
  const SWATCH_FILL = ".sub-colors > .sub-swatch > i";
  const SWATCH_LIMIT = 24;
  // The color wheel (spec section 22.19, question 3): its cells and its preview square are content of the video too, but
  // only in the popover of the wheel. Its frame, its words and its button are gray.
  const WHEEL_CELL = ".wheel-pop[role=dialog] .wheel-face > .wheel-cell";
  const WHEEL_PREVIEW = ".wheel-pop[role=dialog] .wheel-preview";

  const COLOR_PROPERTIES = ["color", "background-color", "border-top-color", "border-right-color", "border-bottom-color",
    "border-left-color", "outline-color", "text-decoration-color", "caret-color", "column-rule-color", "fill", "stroke",
    "-webkit-text-fill-color", "-webkit-text-stroke-color", "stop-color", "flood-color", "lighting-color",
    "background-image", "border-image-source", "box-shadow", "text-shadow", "filter", "backdrop-filter", "mask-image"];
  const RADIUS_PROPERTIES = ["border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"];
  const RGB = /rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)(?:\s*[,/]\s*([\d.]+))?\s*\)/g;
  const OTHER = /\b(?:hsla?|hwb|lab|lch|oklab|oklch|color|color-mix)\(/;

  // Reports each color of a computed value that does not have R = G = B.
  const checkColor = (value, where, property) => {
    if (!value || value === "none" || value === "auto" || value === "normal") return;
    if (OTHER.test(value)) { add(`color: ${where}: ${property} is '${value}'. The check reads rgb() only.`); return; }
    for (const match of value.matchAll(RGB)) {
      if (match[4] !== undefined && Number(match[4]) === 0) continue;
      if (!(match[1] === match[2] && match[2] === match[3])) add(`color: ${where}: ${property} ${match[0]} has a hue`);
    }
  };
  const isZero = (value) => (value.match(/-?\d*\.?\d+/g) || ["x"]).every((number) => Number(number) === 0);

  // ---- Each element and its ::before and ::after: radius, color, font.
  const inFootage = (element) => element.closest(".footage") !== null;
  for (const element of document.body.querySelectorAll("*")) {
    if (element.tagName === "SCRIPT" || element.tagName === "STYLE") continue;
    for (const pseudo of [null, "::before", "::after"]) {
      const style = getComputedStyle(element, pseudo);
      if (pseudo && (style.content === "none" || style.content === "normal")) continue;
      const where = describe(element, pseudo);
      for (const property of RADIUS_PROPERTIES) {
        const value = style.getPropertyValue(property);
        if (!isZero(value)) add(`radius: ${where}: ${property} is ${value}`);
      }
      if (inFootage(element)) continue;
      for (const property of COLOR_PROPERTIES) {
        // The fill of a color swatch shows a color of the video (spec section 18): the one exemption, and the wheel of section 22.
        if (property === "background-color" && !pseudo && element.matches(SWATCH_FILL)) continue;
        if (property === "fill" && !pseudo && element.matches(WHEEL_CELL)) continue;
        if (property === "background-color" && !pseudo && element.matches(WHEEL_PREVIEW)) continue;
        checkColor(style.getPropertyValue(property), where, property);
      }
      if (!pseudo && element.closest("svg") === null && style.fontFamily !== fontStack) {
        add(`font: ${where}: font-family is ${style.fontFamily}, not the monospace stack`);
      }
    }
  }

  // ---- Each style rule, also for a state that the page does not show (hover, focus, selection, scroll bar).
  const probe = document.createElement("div");
  document.body.appendChild(probe);
  const resolve = (property, value) => {
    probe.style.cssText = "";
    probe.style.setProperty(property, value);
    return getComputedStyle(probe).getPropertyValue(property);
  };
  const isColor = (value) => {
    probe.style.cssText = "";
    probe.style.color = value;
    return probe.style.color !== "";
  };
  const checkRules = (rules, sheetName) => {
    for (const rule of rules) {
      if (rule.cssRules && !rule.selectorText) { checkRules(rule.cssRules, sheetName); continue; }
      if (!rule.style) continue;
      const selector = rule.selectorText || "";
      const footage = sheetName.endsWith("mock.css") && selector.includes("footage");
      for (const property of rule.style) {
        const value = rule.style.getPropertyValue(property);
        const where = `rule '${selector}' in ${sheetName}`;
        if (property.startsWith("--")) {
          if (!footage && isColor(value.trim())) checkColor(resolve("color", value.trim()), where, property);
          continue;
        }
        if (property.includes("radius") && !isZero(resolve(property, value))) add(`radius: ${where}: ${property} is ${value}`);
        if (!footage && COLOR_PROPERTIES.includes(property)) checkColor(resolve(property, value), where, property);
      }
    }
  };
  for (const sheet of document.styleSheets) {
    const sheetName = sheet.href ? sheet.href.split("/").pop() : "a style element";
    try { checkRules(sheet.cssRules, sheetName); } catch (problem) { add(`css: the check cannot read ${sheetName}: ${problem}`); }
  }
  probe.remove();

  // ---- Inline SVG: straight edges only.
  for (const shape of document.body.querySelectorAll("svg *")) {
    const where = describe(shape.closest("svg")) + " " + describe(shape);
    for (const attribute of ["rx", "ry"]) {
      if (shape.hasAttribute(attribute) && Number.parseFloat(shape.getAttribute(attribute)) !== 0) {
        add(`radius: ${where}: ${attribute}="${shape.getAttribute(attribute)}"`);
      }
      const computed = getComputedStyle(shape).getPropertyValue(attribute);
      if (computed && computed !== "auto" && !isZero(computed)) add(`radius: ${where}: computed ${attribute} is ${computed}`);
    }
    if (shape.tagName === "circle" || shape.tagName === "ellipse") add(`radius: ${where}: a ${shape.tagName} element is a round shape`);
    if (shape.tagName === "path" && /[^MLHVZmlhvz\d\s.,-]/.test(shape.getAttribute("d") || "")) {
      add(`radius: ${where}: the path has a curve. Use M, L, H, V and Z only.`);
    }
    const style = getComputedStyle(shape);
    if (style.stroke !== "none" && (style.strokeLinejoin === "round" || style.strokeLinecap === "round")) {
      add(`radius: ${where}: the stroke has a round join or a round cap`);
    }
  }

  // ---- A game picture is permitted only where the product shows a picture or a video.
  for (const footage of document.querySelectorAll(".footage")) {
    if (footage.parentElement.closest(".thumb, .player, .frame") === null) {
      add(`color: ${describe(footage)}: a game picture is permitted only in .thumb, .player and .frame`);
    }
  }

  // ---- Overflow.
  const root = document.documentElement;
  if (root.scrollWidth > width) add(`overflow: the page is ${root.scrollWidth} px wide, the window is ${width} px`);
  if (!isSheet && root.scrollHeight > height) add(`overflow: the page is ${root.scrollHeight} px high, the window is ${height} px`);
  for (const element of document.querySelectorAll(noOverflowX)) {
    if (element.scrollWidth > element.clientWidth + 1) {
      add(`overflow: ${describe(element)}: content ${element.scrollWidth} px, box ${element.clientWidth} px wide`);
    }
  }
  for (const element of document.querySelectorAll(noOverflowY)) {
    if (element.scrollHeight > element.clientHeight + 1) {
      add(`overflow: ${describe(element)}: content ${element.scrollHeight} px, box ${element.clientHeight} px high`);
    }
  }
  for (const image of document.images) {
    if (!image.complete || image.naturalWidth === 0) add(`missing file: the image ${image.getAttribute("src")} did not load`);
  }

  // ---- Characters.
  let text = document.body.innerText;
  for (const element of document.body.querySelectorAll("[title], [aria-label], [placeholder], [alt], input[value]")) {
    for (const attribute of ["title", "aria-label", "placeholder", "alt", "value"]) text += element.getAttribute(attribute) || "";
  }
  for (const character of new Set(text)) {
    const code = character.codePointAt(0);
    if (code > 126 && !allowedCharacters.includes(character)) {
      add(`character: '${character}' (U+${code.toString(16).toUpperCase().padStart(4, "0")}) is not in the list of characters that both fonts contain`);
    }
  }

  // ---- Words. Data and tooltips are not counted. On a sheet, text about the design is not counted.
  const countWords = (text) => (text.match(/\S+/g) || []).filter((word) => /[\p{L}\p{N}]/u.test(word)).length;
  const visible = (element) => {
    if (element.closest(".visually-hidden") !== null) return false;
    const style = getComputedStyle(element);
    if (style.display === "none" || style.visibility !== "visible") return false;
    const box = element.getBoundingClientRect();
    return box.width > 0 && box.height > 0;
  };
  const notCounted = (element) => element.closest("[data-content], [role=tooltip]") !== null || (isSheet && element.closest("[data-doc]") !== null);
  // The text of an element with its children, without data, key hints, tooltips and hidden text.
  const ownWords = (element) => {
    const copy = element.cloneNode(true);
    for (const part of copy.querySelectorAll("[data-content], [role=tooltip], .hint, .kbd, .visually-hidden, svg")) part.remove();
    return copy.textContent;
  };
  if (!isSheet && document.querySelector("[data-doc]") !== null) add("words: the attribute data-doc is permitted on a sheet only");
  for (const element of document.body.querySelectorAll("*")) {
    if (element.tagName === "SCRIPT" || element.tagName === "STYLE" || notCounted(element) || !visible(element)) continue;
    let direct = "";
    for (const node of element.childNodes) if (node.nodeType === Node.TEXT_NODE) direct += " " + node.textContent;
    const sample = (text) => text.trim().replace(/\s+/g, " ").slice(0, 60);
    if (countWords(direct) > limits.text) {
      add(`words: ${describe(element)}: '${sample(direct)}' has ${countWords(direct)} words, the limit is ${limits.text}`);
    }
    if (element.matches(limits.labelSelector) && countWords(ownWords(element)) > limits.label) {
      add(`words: ${describe(element)}: the label '${sample(ownWords(element))}' has ${countWords(ownWords(element))} words, the limit is ${limits.label}`);
    }
    if (element.matches(limits.buttonSelector) && countWords(ownWords(element)) > limits.button && !limits.buttonNames.includes(sample(ownWords(element)))) {
      add(`words: ${describe(element)}: the button '${sample(ownWords(element))}' has ${countWords(ownWords(element))} words, the limit is ${limits.button}`);
    }
  }
  for (const input of document.body.querySelectorAll("input[placeholder]")) {
    if (countWords(input.placeholder) > limits.label) add(`words: ${describe(input)}: the placeholder '${input.placeholder}' has more than ${limits.label} words`);
  }

  // ---- Help glyphs: a name, keyboard focus, and a tooltip that is hidden until hover or focus.
  for (const glyph of document.body.querySelectorAll(".help-glyph")) {
    const name = (glyph.getAttribute("aria-label") || "").trim();
    const where = `${describe(glyph)} '${name}'`;
    if (name === "") add(`help: ${where}: the help glyph has no aria-label`);
    if (glyph.tabIndex < 0 || glyph.disabled) add(`help: ${where}: the help glyph is not reachable by keyboard`);
    const id = glyph.getAttribute("aria-describedby");
    const tip = id ? document.getElementById(id) : null;
    if (tip === null || tip.getAttribute("role") !== "tooltip") {
      add(`help: ${where}: aria-describedby does not give an element with role="tooltip"`);
      continue;
    }
    if (document.querySelectorAll(`[id="${id}"]`).length > 1) add(`help: ${where}: the id ${id} is on more than one element`);
    const text = tip.textContent.trim();
    const sentences = (text.match(/[.!?](?=\s|$)/g) || []).length;
    if (text === "") add(`help: ${where}: the tooltip has no text`);
    if (countWords(text) > limits.tip || sentences > 1) {
      add(`help: ${where}: the tooltip has ${countWords(text)} words in ${sentences} sentences, the limit is ${limits.tip} words in 1 sentence`);
    }
    // A mockup can show a tooltip with the class is-open. The check removes the class for the test.
    const shown = glyph.closest(".is-open");
    if (shown !== null) shown.classList.remove("is-open");
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    if (visible(tip)) add(`help: ${where}: the tooltip is visible by default`);
    glyph.focus();
    if (document.activeElement !== glyph || !visible(tip)) {
      add(`help: ${where}: the tooltip does not show on keyboard focus`);
    } else {
      const box = tip.getBoundingClientRect();
      let cut = box.left < 0 || box.top < 0 || box.right > width || (!isSheet && box.bottom > height);
      for (let parent = tip.parentElement; parent !== null && parent !== document.body; parent = parent.parentElement) {
        const style = getComputedStyle(parent);
        if (style.overflowX === "visible" && style.overflowY === "visible") continue;
        const frame = parent.getBoundingClientRect();
        if (box.left < frame.left || box.top < frame.top || box.right > frame.right || box.bottom > frame.bottom) cut = true;
      }
      if (cut) add(`help: ${where}: the open tooltip is cut off (window or a container with overflow)`);
    }
    glyph.blur();
    if (shown !== null) shown.classList.add("is-open");
  }

  // ---- A button with no word must have an aria-label.
  for (const control of document.body.querySelectorAll("button, a[href], [role=button], [role=menuitem]")) {
    const copy = control.cloneNode(true);
    for (const part of copy.querySelectorAll(".hint, svg")) part.remove();
    if (countWords(copy.textContent) > 0) continue;
    const labelledBy = control.getAttribute("aria-labelledby");
    if ((control.getAttribute("aria-label") || "").trim() === "" && !(labelledBy && document.getElementById(labelledBy))) {
      add(`name: ${describe(control)}: a button with no word has no aria-label`);
    }
  }

  // ---- Sound lanes: a name for the lane and for its waveform, and a mute toggle with a pressed state.
  const named = (element) => {
    if ((element.getAttribute("aria-label") || "").trim() !== "") return true;
    const label = document.getElementById(element.getAttribute("aria-labelledby") || "");
    return label !== null && label.textContent.trim() !== "";
  };
  for (const lane of document.body.querySelectorAll(".lane")) {
    const where = describe(lane);
    if (lane.getAttribute("role") !== "group" || !named(lane)) {
      add(`lane: ${where}: a waveform lane has no accessible name (role="group" with an aria-label)`);
    }
    const wave = lane.querySelector("svg.wave");
    if (wave === null) {
      add(`lane: ${where}: the lane has no waveform (svg.wave)`);
    } else if (wave.getAttribute("role") !== "img" || !named(wave)) {
      add(`lane: ${where}: the waveform has no accessible name (role="img" with an aria-label)`);
    }
    const toggles = lane.querySelectorAll(".lane-mute").length;
    if (toggles !== 1) add(`lane: ${where}: a lane must have 1 mute toggle, this lane has ${toggles}`);
  }
  for (const wave of document.body.querySelectorAll("svg.wave")) {
    if (wave.closest(".lane") === null) add(`lane: ${describe(wave)}: a waveform is outside a lane`);
  }
  for (const toggle of document.body.querySelectorAll(".lane-mute")) {
    const where = `${describe(toggle)} '${toggle.getAttribute("aria-label") || ""}'`;
    const pressed = toggle.getAttribute("aria-pressed");
    if (toggle.tagName !== "BUTTON") add(`lane: ${where}: the mute toggle is not a button`);
    if (pressed !== "true" && pressed !== "false") {
      add(`lane: ${where}: the mute toggle has no pressed state (aria-pressed="true" or "false")`);
      continue;
    }
    const lane = toggle.closest(".lane");
    const peak = lane === null ? null : lane.querySelector(".wave-peak");
    const average = lane === null ? null : lane.querySelector(".wave-rms");
    if (lane === null) add(`lane: ${where}: the mute toggle is outside a lane`);
    if (peak === null || average === null) continue;
    // A muted lane shows the outline of the peak level only.
    const outline = getComputedStyle(peak).fill === "none" && getComputedStyle(average).display === "none";
    if (outline !== (pressed === "true")) {
      add(`lane: ${where}: the waveform does not show the mute state (muted: an outline with no fill, not muted: solid)`);
    }
  }

  // ---- The index of Settings > Games: a name for each game, a switch that names the game and has a state, and a list that scrolls.
  const nameOf = (element) => {
    const label = (element.getAttribute("aria-label") || "").trim();
    if (label !== "") return label;
    const labelledBy = document.getElementById(element.getAttribute("aria-labelledby") || "");
    return labelledBy === null ? "" : labelledBy.textContent.trim();
  };
  for (const game of document.body.querySelectorAll(".game")) {
    const nameElement = game.querySelector(".game-name");
    const name = nameElement === null ? "" : nameElement.textContent.trim();
    const where = `${describe(game)} '${name}'`;
    if (name === "") add(`games: ${where}: the game shows no name (.game-name)`);
    if (nameOf(game) === "") {
      add(`games: ${where}: the game has no accessible name (aria-label)`);
    } else if (name !== "" && !nameOf(game).includes(name)) {
      add(`games: ${where}: the accessible name '${nameOf(game)}' does not contain the name of the game`);
    }
    const toggles = game.querySelectorAll(".game-toggle");
    if (toggles.length !== 1) {
      add(`games: ${where}: a game must have 1 switch, this game has ${toggles.length}`);
      continue;
    }
    const toggle = toggles[0];
    if (toggle.tagName !== "BUTTON") add(`games: ${where}: the switch is not a button`);
    if (name === "" || !nameOf(toggle).includes(name)) add(`games: ${where}: the switch '${nameOf(toggle)}' does not name the game`);
    const state = toggle.getAttribute("aria-checked") || toggle.getAttribute("aria-pressed");
    if (state !== "true" && state !== "false") {
      add(`games: ${where}: the switch has no state (aria-checked or aria-pressed, "true" or "false")`);
      continue;
    }
    // The bold cell of the switch is its state for the eye. It must agree with the state for a screen reader.
    const on = toggle.querySelector(".switch-cell--on");
    const off = toggle.querySelector(".switch-cell--off");
    if (on === null || off === null) {
      add(`games: ${where}: the switch does not have the 2 cells Off and On`);
      continue;
    }
    const weight = (cell) => Number(getComputedStyle(cell).fontWeight);
    const shown = weight(on) > weight(off) ? "true" : weight(off) > weight(on) ? "false" : "";
    if (shown !== state) add(`games: ${where}: the look of the switch does not show its state (${state === "true" ? "on" : "off"})`);
  }
  for (const toggle of document.body.querySelectorAll(".game-toggle")) {
    if (toggle.closest(".game") === null) add(`games: ${describe(toggle)}: a game switch is outside a game`);
  }
  for (const list of document.body.querySelectorAll(".game-list")) {
    const where = describe(list);
    const count = list.querySelectorAll(".game").length;
    if (nameOf(list) === "") add(`games: ${where}: the game list has no accessible name (aria-label)`);
    const overflow = getComputedStyle(list).overflowY;
    if (overflow !== "auto" && overflow !== "scroll") add(`games: ${where}: the game list does not scroll (overflow-y is ${overflow})`);
    if (isSheet) continue;
    const bottom = Math.round(list.getBoundingClientRect().bottom);
    if (bottom > height) add(`games: ${where}: ${count} games end at ${bottom} px in a window of ${height} px: the list must scroll, not the page`);
    for (let parent = list.parentElement; parent !== null; parent = parent.parentElement) {
      if (parent.scrollHeight > parent.clientHeight + 1) {
        add(`games: ${where}: ${count} games make ${describe(parent)} ${parent.scrollHeight} px high in a box of ${parent.clientHeight} px: the list must scroll, not the page`);
        break;
      }
    }
  }

  // ---- The export queue: a state, a name and a mark for each job, the controls of its state, and a Queue button that agrees.
  const JOB_MARKS = { running: "Running", queued: "Waiting", done: "OK", failed: "Failed", cancelled: "Cancelled" };
  for (const job of document.body.querySelectorAll(".job")) {
    const nameElement = job.querySelector(".job-name");
    const name = nameElement === null ? "" : nameElement.textContent.trim();
    const where = `${describe(job)} '${name}'`;
    const state = job.getAttribute("data-state") || "";
    if (name === "") add(`queue: ${where}: the job shows no name (.job-name)`);
    if (!(state in JOB_MARKS)) {
      add(`queue: ${where}: the job has no state (data-state: running, queued, done, failed or cancelled)`);
      continue;
    }
    const label = nameOf(job);
    if (name === "" || !label.includes(name) || !label.includes(state)) {
      add(`queue: ${where}: the accessible name '${label}' does not contain the name and the state of the job (${state})`);
    }
    const marks = [...job.querySelectorAll(".mark")];
    if (marks.length !== 1 || marks[0].getAttribute("aria-label") !== JOB_MARKS[state]) add(`queue: ${where}: the mark does not show the state (${state})`);
    const bars = [...job.querySelectorAll("[role=progressbar]")];
    if ((state === "running") !== (bars.length === 1)) add(`queue: ${where}: only a job that runs has a progress bar, and it has 1 (${state}, ${bars.length})`);
    for (const bar of bars) {
      const value = bar.getAttribute("aria-valuenow");
      const fill = bar.querySelector(".progress-fill");
      const shown = fill === null || bar.clientWidth === 0 ? NaN : (fill.getBoundingClientRect().width / bar.clientWidth) * 100;
      if (value === null || !(Number(value) >= 0 && Number(value) <= 100) || !(Math.abs(shown - Number(value)) <= 2)) {
        add(`queue: ${where}: the progress bar shows ${Math.round(shown)}% and its value is ${value}`);
      }
    }
    const cancels = [...job.querySelectorAll(".job-cancel")];
    const open = state === "running" || state === "queued";
    if (open !== (cancels.length === 1)) add(`queue: ${where}: a job that runs or waits has 1 Cancel button, a finished job has none (${state}, ${cancels.length})`);
    for (const cancel of cancels) {
      if (cancel.tagName !== "BUTTON" || name === "" || !nameOf(cancel).includes(name)) {
        add(`queue: ${where}: the Cancel button '${nameOf(cancel)}' is not a button that names the clip`);
      }
    }
  }
  const queues = [...document.body.querySelectorAll(".queue")];
  for (const queue of queues) {
    const where = describe(queue);
    if (queue.getAttribute("role") !== "dialog" || nameOf(queue) === "") add(`queue: ${where}: the queue has no accessible name (role="dialog" with an aria-label)`);
    const list = queue.querySelector(".job-list");
    if (list !== null && nameOf(list) === "") add(`queue: ${where}: the list of the jobs has no accessible name (aria-label)`);
    if (isSheet) continue;
    const box = queue.getBoundingClientRect();
    if (box.left < 0 || box.top < 0 || box.right > width || box.bottom > height) add(`queue: ${where}: the queue is not inside the window`);
  }
  for (const button of document.body.querySelectorAll(".queue-btn")) {
    const where = describe(button);
    const expanded = button.getAttribute("aria-expanded");
    if (button.tagName !== "BUTTON" || nameOf(button) === "") add(`queue: ${where}: the Queue button is not a button with an accessible name`);
    if (isSheet) continue;
    if (expanded !== (queues.length > 0 ? "true" : "false")) {
      add(`queue: ${where}: aria-expanded is ${expanded}, and the queue is ${queues.length > 0 ? "open" : "closed"}`);
    }
    const count = button.querySelector(".queue-count");
    if (queues.length > 0) {
      const todo = document.body.querySelectorAll('.job[data-state="running"], .job[data-state="queued"]').length;
      const shown = count === null ? 0 : Number(count.textContent);
      if (shown !== todo) add(`queue: ${where}: the Queue button shows ${shown} jobs, and ${todo} jobs run or wait`);
    }
  }

  // ---- Clip versions (spec section 16): the pencil of an edited version, the states of Save and Copy, the kind of a job.
  for (const badge of document.body.querySelectorAll(".badge-size")) {
    const pencil = badge.querySelector(".badge-edit") !== null;
    const hidden = badge.querySelector(".visually-hidden");
    const says = hidden !== null && /\bEdited\b/.test(hidden.textContent);
    if (pencil !== says) {
      add(`versions: ${describe(badge)} '${badge.textContent.trim()}': the pencil cell and the hidden word 'Edited' do not agree (${pencil ? "a pencil" : "no pencil"})`);
    }
  }
  for (const card of document.body.querySelectorAll(".clip-card")) {
    const badge = card.querySelector(".badge-size");
    if (badge === null) continue;
    const pencil = badge.querySelector(".badge-edit") !== null;
    if (pencil !== /, edited\b/.test(nameOf(card))) {
      add(`versions: ${describe(card)}: the accessible name '${nameOf(card)}' and the pencil of the size badge do not agree (${pencil ? "a pencil" : "no pencil"})`);
    }
  }
  const SAVE_STATES = ["save", "none", "saved", "queued", "running"];
  for (const save of document.body.querySelectorAll(".save-btn")) {
    const state = save.getAttribute("data-state") || "";
    const where = `${describe(save)} '${nameOf(save)}'`;
    if (!SAVE_STATES.includes(state)) {
      add(`versions: ${where}: the Save button has no state (data-state: save, none, saved, queued or running)`);
      continue;
    }
    const primary = save.classList.contains("btn--primary") && !save.disabled && save.getAttribute("aria-disabled") !== "true";
    if ((state === "save") !== primary) {
      add(`versions: ${where}: only Save with edits that are not saved is the primary button and takes a click (${state})`);
    }
    if (state === "running") {
      const meter = save.querySelector(".queue-meter");
      const fill = save.querySelector(".queue-meter-fill");
      const percent = Number((nameOf(save).match(/(\d+)%/) || [])[1]);
      const shown = meter === null || fill === null || meter.clientWidth === 0 ? NaN : (fill.getBoundingClientRect().width / meter.clientWidth) * 100;
      if (!(Math.abs(shown - percent) <= 2)) add(`versions: ${where}: the meter of Save shows ${Math.round(shown)}% and its name says ${percent}%`);
    }
    const editor = save.closest(".editor");
    if (editor === null) continue; // a specimen on a sheet
    const edited = editor.querySelector(".editor-header .badge-edit") !== null;
    const original = editor.querySelector("button.original-btn");
    if (original === null) {
      add(`versions: ${where}: the panel has no Original button (button.original-btn)`);
    } else if (original.disabled === edited) {
      add(`versions: ${where}: Original is ${original.disabled ? "off" : "on"}, and the clip has ${edited ? "an" : "no"} edited version`);
    }
    if (state === "saved" && !edited) add(`versions: ${where}: the button says Saved, and the size badge of the header has no pencil`);
    if (state === "none" && edited) add(`versions: ${where}: the button has nothing to save, and the clip has an edited version`);
    const copy = editor.querySelector(".editor-header button.copy-btn");
    if (copy === null) {
      add(`versions: ${where}: the header has no Copy button (button.copy-btn)`);
      continue;
    }
    const copies = copy.getAttribute("data-copies");
    const want = state === "saved" ? "edited" : state === "none" ? "original" : "save";
    if (copies !== want) add(`versions: ${where}: Copy says '${copies}', and the state of Save (${state}) needs '${want}' (data-copies)`);
    const busy = copy.getAttribute("aria-busy") === "true";
    if (busy && state !== "queued" && state !== "running") add(`versions: ${where}: Copy waits for a Save job, and Save is not queued or running (${state})`);
    if (!busy && (copy.querySelector("svg") !== null) !== (copies !== "original")) {
      add(`versions: ${where}: the pencil of Copy shows only when Copy gives the edited clip ('${copies}')`);
    }
  }
  for (const job of document.body.querySelectorAll(".job[data-kind]")) {
    const kind = job.getAttribute("data-kind");
    const label = nameOf(job);
    const where = `${describe(job)} '${label}'`;
    if (kind === "subtitles") {
      // A subtitles job (spec section 18) makes no clip: it has its target in its name, no tag New and no size badge.
      const target = job.querySelector(".job-target");
      const text = target === null ? "" : target.textContent.trim();
      if (!/subtitles$/i.test(text) || !label.includes(text)) add(`subtitles: ${where}: the target '${text}' of a subtitles job is not 'Subtitles' or 'Auto subtitles', or it is not in the accessible name`);
      if (job.querySelector(".kind-tag, .badge-size") !== null) add(`subtitles: ${where}: a subtitles job makes no clip, so it has no tag New and no size badge`);
      continue;
    }
    if (kind !== "save" && kind !== "new") {
      add(`versions: ${where}: the kind of the job is '${kind}' (data-kind: save, new or subtitles)`);
      continue;
    }
    if ((kind === "new") !== (job.querySelector(".kind-tag") !== null)) add(`versions: ${where}: only a Save as new job has the tag New (${kind})`);
    if (!label.includes("Save") || label.includes("Save as new") !== (kind === "new")) {
      add(`versions: ${where}: the accessible name does not say ${kind === "new" ? "Save as new" : "Save"}`);
    }
    const badge = job.querySelector(".badge-size");
    if (badge !== null && (badge.querySelector(".badge-edit") !== null) !== (kind === "save")) {
      add(`versions: ${where}: the size badge of a done Save has the pencil, and the badge of a new clip has none (${kind})`);
    }
  }

  // ---- The buffer mode (spec sections 17 and 21): the recorder status and the 3 cells Off, Auto, On of a top bar agree.
  const BUFFER_STATES = ["off", "auto", "buffering", "saving", "error"];
  const BUFFER_MODES = ["Off", "Auto", "On"];
  for (const bar of document.body.querySelectorAll(".topbar")) {
    const status = bar.querySelector(".status");
    const cells = bar.querySelector(".buffer-mode");
    if (status === null || cells === null) continue; // the top bar of the first run, or of version 2
    const state = status.getAttribute("data-state");
    const mode = cells.getAttribute("data-mode");
    if (state === null && mode === null) continue; // no recorder runs: Not running, and no cell is selected
    const full = nameOf(status);
    const where = `${describe(status)} '${full}'`;
    if (!BUFFER_STATES.includes(state)) {
      add(`buffer: ${where}: the status has no state (data-state: off, auto, buffering, saving or error)`);
      continue;
    }
    const group = cells.querySelector('[role="radiogroup"]');
    const radios = group === null ? [] : [...group.querySelectorAll('[role="radio"]')];
    if (group === null || radios.map((radio) => radio.textContent.trim()).join() !== BUFFER_MODES.join()) {
      add(`buffer: ${where}: the Buffer cells are not a group of the 3 cells Off, Auto and On`);
      continue;
    }
    const checked = radios.filter((radio) => radio.getAttribute("aria-checked") === "true");
    if (checked.length !== 1 || checked[0].textContent.trim().toLowerCase() !== mode) {
      add(`buffer: ${where}: 1 cell is selected, and it is the mode of the group (data-mode: ${mode})`);
      continue;
    }
    // The selected cell is inverse: its look differs from each other cell.
    const look = (cell) => getComputedStyle(cell).backgroundColor;
    if (radios.some((radio) => radio !== checked[0] && look(radio) === look(checked[0]))) {
      add(`buffer: ${where}: the look of the cells does not show the selected cell (${mode})`);
    }
    const records = state === "buffering" || state === "saving";
    if (state === "auto" && mode !== "auto") add(`buffer: ${where}: the status says Auto, and the selected cell is ${mode}`);
    if (state === "off" && mode === "auto") add(`buffer: ${where}: the status says Off, and the selected cell is Auto`);
    if (records && mode === "off") add(`buffer: ${where}: the buffer records, and the selected cell is Off`);
    if (state === "auto" && !/^Auto\b/.test(full)) add(`buffer: ${where}: the name of the status does not say Auto`);
    if (state === "off" && !/^Off\b/.test(full)) add(`buffer: ${where}: the name of the status does not say Off`);
    const source = status.getAttribute("data-source");
    if (records !== (source === "game" || source === "desktop")) {
      add(`buffer: ${where}: a status that records has a source (data-source: game or desktop), and each other status has none (${state}, ${source})`);
    }
    const tag = status.querySelector(".kind-tag") !== null;
    if (tag !== (state === "buffering" && source === "desktop")) {
      add(`buffer: ${where}: only a buffer that records the desktop has the tag Desktop (${source}, ${tag ? "a tag" : "no tag"})`);
    }
    if (source === "desktop" && !/desktop/i.test(full)) add(`buffer: ${where}: the name of the status does not say that the desktop records`);
    if (status.querySelector("svg") === null) add(`buffer: ${where}: the status has no symbol`);
    if (status.id === "" || group.getAttribute("aria-describedby") !== status.id) {
      add(`buffer: ${where}: the Buffer cells do not point to the status (aria-describedby)`);
    }
    if (radios.some((radio) => (radio.getAttribute("title") || "").trim() === "")) add(`buffer: ${where}: a cell does not say what its mode does (title)`);
  }

  // ---- Subtitles (spec section 18).
  // A palette: each swatch is a small radio button with a name. Only the fill of a swatch can have a hue.
  for (const palette of document.body.querySelectorAll(".sub-colors")) {
    const where = `${describe(palette)} '${nameOf(palette)}'`;
    if (palette.getAttribute("role") !== "radiogroup" || nameOf(palette) === "") {
      add(`subtitles: ${where}: a palette has no accessible name (role="radiogroup" with an aria-label)`);
    }
    const swatches = [...palette.querySelectorAll(".sub-swatch")];
    const checked = swatches.filter((swatch) => swatch.getAttribute("aria-checked") === "true").length;
    if (checked > 1) add(`subtitles: ${where}: ${checked} swatches are checked, the limit is 1`);
    const off = palette.getAttribute("aria-disabled") === "true";
    for (const swatch of swatches) {
      const name = nameOf(swatch);
      const state = swatch.getAttribute("aria-checked");
      const box = swatch.getBoundingClientRect();
      if (swatch.tagName !== "BUTTON" || swatch.getAttribute("role") !== "radio" || name === "" || (state !== "true" && state !== "false")) {
        add(`subtitles: ${where}: the swatch '${name}' is not a button with role="radio", a name and a state (aria-checked)`);
      }
      if (box.width > SWATCH_LIMIT || box.height > SWATCH_LIMIT) {
        add(`subtitles: ${where}: the swatch '${name}' is ${Math.round(box.width)} x ${Math.round(box.height)} px, the limit is ${SWATCH_LIMIT} x ${SWATCH_LIMIT} px`);
      }
      if (off !== swatch.disabled) add(`subtitles: ${where}: the palette is ${off ? "off" : "on"}, and the swatch '${name}' is ${swatch.disabled ? "disabled" : "not disabled"}`);
    }
  }
  for (const swatch of document.body.querySelectorAll(".sub-swatch")) {
    if (swatch.parentElement === null || !swatch.parentElement.matches(".sub-colors")) add(`subtitles: ${describe(swatch)}: a swatch is outside a palette (.sub-colors)`);
  }

  // The subtitle lane: a name, a count, lines that do not overlap in time, and 2 ends for the selected line only.
  for (const lane of document.body.querySelectorAll(".tl-row--subs")) {
    const where = describe(lane);
    if (lane.getAttribute("role") !== "group" || !named(lane)) add(`subtitles: ${where}: the subtitle lane has no accessible name (role="group" with an aria-label)`);
    const bars = [...lane.querySelectorAll(".sub-bar")];
    const count = lane.querySelector(".tl-head [data-content]");
    if (count === null || Number(count.textContent) !== bars.length) {
      add(`subtitles: ${where}: the head shows ${count === null ? "no count" : count.textContent.trim()}, and the lane has ${bars.length} lines`);
    }
    // 2 lines of 2 speakers can show at the same time (spec section 22): their bars have half the height, so
    // they do not lie on each other. 2 bars that lie on each other are 2 lines that overlap.
    const boxesOf = bars.map((bar) => bar.getBoundingClientRect());
    bars.forEach((bar, index) => {
      if (bar.tagName !== "BUTTON" || nameOf(bar) === "") add(`subtitles: ${where}: a line is not a button with an accessible name (aria-label)`);
      for (let other = 0; other < index; other += 1) {
        const across = Math.min(boxesOf[index].right, boxesOf[other].right) - Math.max(boxesOf[index].left, boxesOf[other].left);
        const down = Math.min(boxesOf[index].bottom, boxesOf[other].bottom) - Math.max(boxesOf[index].top, boxesOf[other].top);
        if (across > 1 && down > 0) add(`subtitles: ${where}: 2 lines overlap in time ('${nameOf(bar)}')`);
      }
    });
    const chosen = bars.filter((bar) => bar.classList.contains("is-selected")).length;
    if (chosen > 1) add(`subtitles: ${where}: ${chosen} lines are selected, the limit is 1`);
    const ends = [...lane.querySelectorAll(".sub-end")];
    if (ends.length !== (chosen === 1 ? 2 : 0) || ends.some((part) => part.getAttribute("role") !== "slider" || !named(part))) {
      add(`subtitles: ${where}: the selected line must have 2 ends (role="slider" with an aria-label), and no other line has ends (${ends.length})`);
    }
  }

  // The right panel of an editor: its tabs, and the list, the lane, the style and the picture agree.
  for (const editor of document.body.querySelectorAll(".editor")) {
    const tabs = editor.querySelector(".panel-tabs");
    const panel = editor.querySelector(".panel");
    if (tabs !== null) {
      const selected = [...tabs.querySelectorAll('[role="tab"][aria-selected="true"]')];
      const shows = selected.length === 1 ? selected[0].textContent.trim() : "";
      if (tabs.getAttribute("role") !== "tablist" || selected.length !== 1) {
        add(`subtitles: ${describe(tabs)}: the tabs of the panel must be a tablist with 1 selected tab (${selected.length})`);
      } else if (panel === null || panel.getAttribute("aria-label") !== shows) {
        add(`subtitles: ${describe(tabs)}: the panel has the name '${panel === null ? "" : panel.getAttribute("aria-label")}', and the selected tab is '${shows}'`);
      }
    }
    const lane = editor.querySelector(".tl-row--subs");
    const list = editor.querySelector(".sub-list");
    // In the workspace Subtitles, the speaker lanes have the lines: the rule of section 22 below checks them.
    if (list !== null && editor.querySelector(".timeline--workspace") === null) {
      const rows = [...list.querySelectorAll(".sub-row")];
      const bars = lane === null ? [] : [...lane.querySelectorAll(".sub-bar")];
      if (nameOf(list) === "") add(`subtitles: ${describe(list)}: the list of the lines has no accessible name (aria-label)`);
      if (rows.length !== bars.length) add(`subtitles: ${describe(list)}: the list has ${rows.length} lines, and the lane has ${bars.length}`);
      const row = rows.findIndex((item) => item.getAttribute("aria-selected") === "true");
      const bar = bars.findIndex((item) => item.classList.contains("is-selected"));
      if (row !== bar) add(`subtitles: ${describe(list)}: line ${row + 1} is selected in the list, and line ${bar + 1} in the lane`);
    }
    const style = editor.querySelector(".sub-style");
    const shown = editor.querySelector(".video-subs");
    if (style !== null) {
      const value = (name) => {
        const cell = style.querySelector(`[role="radiogroup"][aria-label="${name}"] [aria-checked="true"]`);
        return cell === null ? "" : cell.textContent.trim();
      };
      const pop = value("Style") === "Word pop";
      if (value("Style") !== "Line" && !pop) add(`subtitles: ${describe(style)}: the style is not Line or Word pop ('${value("Style")}')`);
      const highlight = style.querySelector('.sub-colors[aria-label="Highlight"]');
      if (highlight === null || (highlight.getAttribute("aria-disabled") === "true") === pop) {
        add(`subtitles: ${describe(style)}: the palette Highlight is on only for Word pop (${pop ? "Word pop" : "Line"})`);
      }
      if (shown !== null && (shown.getAttribute("data-style") !== (pop ? "pop" : "line") || shown.getAttribute("data-size") !== value("Size"))) {
        add(`subtitles: ${describe(style)}: the panel says ${value("Style")} ${value("Size")}, and the picture shows ${shown.getAttribute("data-style")} ${shown.getAttribute("data-size")}`);
      }
    }
  }

  // The subtitles on a picture: Word pop shows 1 to 3 words with 1 current word, Line shows 2 rows at most.
  for (const subs of document.body.querySelectorAll(".video-subs")) {
    const where = `${describe(subs)} '${subs.textContent.trim().slice(0, 30)}'`;
    const footage = subs.closest(".footage");
    if (footage === null) {
      add(`subtitles: ${where}: the subtitles are outside a picture (.footage)`);
      continue;
    }
    const style = subs.getAttribute("data-style");
    const words = subs.querySelectorAll("span").length;
    const now = subs.querySelectorAll(".is-now").length;
    if (style === "pop") {
      if (words < 1 || words > 3 || now !== 1) add(`subtitles: ${where}: Word pop shows 1 to 3 words with 1 current word (${words} words, ${now} current)`);
    } else if (style === "line") {
      const computed = getComputedStyle(subs);
      const rows = Math.round((subs.clientHeight - parseFloat(computed.paddingTop) - parseFloat(computed.paddingBottom)) / parseFloat(computed.lineHeight));
      if (rows > 2) add(`subtitles: ${where}: the style Line shows ${rows} rows, the limit is 2`);
      if (now !== 0) add(`subtitles: ${where}: the style Line has no current word`);
    } else {
      add(`subtitles: ${where}: the subtitles have no style (data-style: line or pop)`);
    }
    const crop = footage.querySelector(".crop-frame");
    const limit = (crop || footage).getBoundingClientRect();
    const box = subs.getBoundingClientRect();
    if (box.left < limit.left - 1 || box.right > limit.right + 1 || box.top < limit.top - 1 || box.bottom > limit.bottom + 1) {
      add(`subtitles: ${where}: the subtitles are not inside ${crop === null ? "the picture" : "the crop frame"}`);
    }
  }

  // The model or the job in the panel: a progress bar only while it moves, and the bar, its value and the figure agree.
  for (const block of document.body.querySelectorAll(".sub-job")) {
    const state = block.getAttribute("data-state") || "";
    const where = `${describe(block)} '${state}'`;
    if (!["none", "downloading", "queued", "running"].includes(state)) {
      add(`subtitles: ${where}: no state (data-state: none, downloading, queued or running)`);
      continue;
    }
    const bars = [...block.querySelectorAll("[role=progressbar]")];
    if ((state === "downloading" || state === "running") !== (bars.length === 1)) {
      add(`subtitles: ${where}: only a download or a job that runs has a progress bar, and it has 1 (${bars.length})`);
    }
    for (const bar of bars) {
      const value = Number(bar.getAttribute("aria-valuenow"));
      const fill = bar.querySelector(".progress-fill");
      const shown = fill === null || bar.clientWidth === 0 ? NaN : (fill.getBoundingClientRect().width / bar.clientWidth) * 100;
      const figure = Number((block.textContent.match(/(\d+)%/) || [])[1]);
      if (!(Math.abs(shown - value) <= 2) || figure !== value) {
        add(`subtitles: ${where}: the progress bar shows ${Math.round(shown)}%, its value is ${value}, and the figure says ${figure}%`);
      }
    }
  }

  // Settings > Subtitles: the row Model has the button of its state, and Auto subtitles needs the model.
  const MODEL_BUTTONS = { none: "Download", failed: "Download", downloading: "Cancel", ready: "Remove" };
  for (const row of document.body.querySelectorAll("[data-model]")) {
    const state = row.getAttribute("data-model");
    const where = `${describe(row)} '${state}'`;
    if (!(state in MODEL_BUTTONS)) {
      add(`subtitles: ${where}: the row Model has no state (data-model: none, downloading, failed or ready)`);
      continue;
    }
    const buttons = [...row.querySelectorAll("button.btn")].map((button) => button.textContent.trim());
    if (buttons.length !== 1 || buttons[0] !== MODEL_BUTTONS[state]) {
      add(`subtitles: ${where}: the row Model must have the 1 button ${MODEL_BUTTONS[state]} ('${buttons.join("', '")}')`);
    }
    const bars = [...row.querySelectorAll("[role=progressbar]")];
    if ((state === "downloading") !== (bars.length === 1)) add(`subtitles: ${where}: only a download that runs has a progress bar (${bars.length})`);
    for (const bar of bars) {
      const fill = bar.querySelector(".progress-fill");
      const shown = fill === null || bar.clientWidth === 0 ? NaN : (fill.getBoundingClientRect().width / bar.clientWidth) * 100;
      if (!(Math.abs(shown - Number(bar.getAttribute("aria-valuenow"))) <= 2)) add(`subtitles: ${where}: the progress bar shows ${Math.round(shown)}% and its value is ${bar.getAttribute("aria-valuenow")}`);
    }
    const auto = row.parentElement === null ? null : row.parentElement.querySelector('[data-auto-subtitles] input[role="switch"]');
    if (auto === null) {
      add(`subtitles: ${where}: the row Model has no row Auto subtitles next to it`);
    } else if (state !== "ready" && (!auto.disabled || auto.checked)) {
      add(`subtitles: ${where}: Auto subtitles must be off and disabled until the model is ready`);
    } else if (state === "ready" && auto.disabled) {
      add(`subtitles: ${where}: Auto subtitles is disabled, and the model is ready`);
    }
  }

  // ---- Log export (spec section 19): the rows Logs and Last F8 of Settings > App.
  const PATH_LIMIT = 48;
  const PATH_HEAD = 15;
  for (const row of document.body.querySelectorAll("[data-logs]")) {
    const state = row.getAttribute("data-logs");
    const where = `${describe(row)} '${state}'`;
    if (state !== "idle" && state !== "running") {
      add(`logs: ${where}: the row Logs has no state (data-logs: idle or running)`);
      continue;
    }
    const paths = [...row.querySelectorAll(".path")];
    if (paths.length !== 1) {
      add(`logs: ${where}: the row Logs shows 1 path (${paths.length})`);
    } else {
      const path = paths[0];
      const full = path.getAttribute("title") || "";
      const shown = (path.querySelector('[aria-hidden="true"]') || path).textContent;
      const spoken = path.querySelector(".visually-hidden");
      const expected = full.length <= PATH_LIMIT ? full : full.slice(0, PATH_HEAD) + "…" + full.slice(full.length - (PATH_LIMIT - PATH_HEAD - 1));
      if (full === "") add(`logs: ${where}: the path has no title with the whole path`);
      if (shown.length > PATH_LIMIT) add(`logs: ${where}: the path shows ${shown.length} characters, the limit is ${PATH_LIMIT}`);
      else if (full !== "" && shown !== expected) add(`logs: ${where}: the path shows '${shown}', and the rule gives '${expected}'`);
      if (full !== "" && shown !== full && (spoken === null || spoken.textContent !== full)) add(`logs: ${where}: a short path has no whole path for a screen reader`);
      if (path.clientWidth > 0 && path.scrollWidth > path.clientWidth) add(`logs: ${where}: the row cuts off the path at its end (${path.scrollWidth} px in ${path.clientWidth} px)`);
    }
    const buttons = [...row.querySelectorAll("button.btn")];
    const open = buttons.filter((button) => button.textContent.trim() === "Open");
    const exports = buttons.filter((button) => button.classList.contains("log-export"));
    if (buttons.length !== 2 || open.length !== 1 || exports.length !== 1) {
      add(`logs: ${where}: the row has the 2 buttons Open and Export (${buttons.length} buttons)`);
      continue;
    }
    if (open[0].getAttribute("aria-label") !== "Open log folder") add(`logs: ${where}: the button Open has the name 'Open log folder' ('${open[0].getAttribute("aria-label") || ""}')`);
    const button = exports[0];
    const word = button.textContent.trim();
    const busy = button.getAttribute("aria-busy") === "true";
    if (button.getAttribute("aria-label") !== "Export logs") add(`logs: ${where}: the button Export has the name 'Export logs' ('${button.getAttribute("aria-label") || ""}')`);
    if (busy !== (state === "running") || word !== (busy ? "Exporting" : "Export")) {
      add(`logs: ${where}: the button reads Exporting and is busy only while the export runs ('${word}', busy: ${busy})`);
    }
    if (busy && (button.disabled || button.getAttribute("aria-disabled") !== "true")) add(`logs: ${where}: a busy button keeps the focus: aria-disabled, not disabled`);
    if (busy && getComputedStyle(button).backgroundColor === getComputedStyle(open[0]).backgroundColor) add(`logs: ${where}: a busy button must look different from the button Open`);
    const tip = row.querySelector('.setting-name [role="tooltip"]');
    const text = tip === null ? "" : tip.textContent;
    if (!text.includes("user name") || !text.includes("PC name")) add(`logs: ${where}: the tooltip must say that fn8 replaces the user name and the PC name`);
  }

  // state: [the name of the mark, the word]. A state with a mark is a press: it has a time.
  const PRESSES = {
    "none": ["", "None"], "saving": ["Waiting", "Saving"], "saved": ["OK", "Saved"], "buffer-off": ["Failed", "Buffer off"],
    "save-failed": ["Failed", "Save failed"], "no-frames": ["Failed", "No frames"], "test": ["Info", "Test"], "not-running": ["", "Not running"],
  };
  const PRESS_TIME = /^(?:[A-Z][a-z]{2} \d{1,2} [A-Z][a-z]{2} · )?\d{1,2}:\d{2}:\d{2}$/;
  for (const row of document.body.querySelectorAll("[data-press]")) {
    const state = row.getAttribute("data-press") || "";
    const where = `${describe(row)} '${state}'`;
    const control = row.querySelector(".setting-control");
    if (!(state in PRESSES) || control === null) {
      add(`logs: ${where}: the row of the last press has no state (data-press: ${Object.keys(PRESSES).join(", ")})`);
      continue;
    }
    const [markName, word] = PRESSES[state];
    const marks = [...control.querySelectorAll(".mark")].map((mark) => mark.getAttribute("aria-label") || "");
    const words = [...control.children].filter((child) => !child.matches(".mark, [data-content]")).map((child) => child.textContent.trim());
    const times = [...control.querySelectorAll("[data-content]")].map((time) => time.textContent.trim());
    const label = row.querySelector(".setting-name > span");
    if (label === null || !/^Last \S.*$/.test(label.textContent.trim())) add(`logs: ${where}: the row has the name Last and the save key, for example 'Last F8'`);
    if (words.length !== 1 || words[0] !== word) add(`logs: ${where}: the result reads '${word}' ('${words.join("', '")}')`);
    if (marks.join() !== markName) add(`logs: ${where}: the mark of this result is '${markName || "none"}' ('${marks.join("', '") || "none"}')`);
    if ((markName !== "") !== (times.length === 1) || times.some((time) => !PRESS_TIME.test(time))) {
      add(`logs: ${where}: a press has 1 time of the form 21:28:41, and a state with no press has none ('${times.join("', '")}')`);
    }
  }

  // ---- Highlights (spec section 20).
  // The 2 lists of the library: the tabs Clips and Highlights, 1 selected tab, and the list that shows agrees.
  for (const tabs of document.body.querySelectorAll(".list-tabs")) {
    const all = [...tabs.querySelectorAll('[role="tab"]')];
    const selected = all.filter((tab) => tab.getAttribute("aria-selected") === "true");
    const names = all.map((tab) => ownWords(tab).trim()).join(", ");
    if (tabs.getAttribute("role") !== "tablist" || names !== "Clips, Highlights" || selected.length !== 1) {
      add(`highlights: ${describe(tabs)}: the lists must be a tablist with the tabs Clips and Highlights and 1 selected tab ('${names}', ${selected.length} selected)`);
      continue;
    }
    const shows = ownWords(selected[0]).trim();
    const main = document.body.querySelector(".library-main[data-list]");
    if (main !== null && main.getAttribute("data-list") !== shows.toLowerCase()) {
      add(`highlights: ${describe(tabs)}: the tab ${shows} is selected, and the list '${main.getAttribute("data-list")}' shows`);
    }
  }

  // A tab of the lists shows its whole text: the word and the count are inside the tab.
  for (const tab of document.body.querySelectorAll(".list-tab")) {
    const range = document.createRange();
    range.selectNodeContents(tab);
    const text = range.getBoundingClientRect();
    const box = tab.getBoundingClientRect();
    if (text.left < box.left - 0.5 || text.right > box.right + 0.5) {
      add(`highlights: ${describe(tab)} '${tab.textContent.trim()}': the tab cuts off its text (${Math.round(text.width)} px in ${Math.round(box.width)} px)`);
    }
  }

  // The label of a clip with a highlight: 1 of the 5 forms, and the accessible name of the card has it.
  const HIGHLIGHT_LABEL = /^(Kill|([2-9]|[1-9]\d) kills|Ace|Clutch|Death)$/;
  for (const cell of document.body.querySelectorAll(".thumb-highlight")) {
    const text = cell.textContent.trim();
    const card = cell.closest(".clip-card");
    if (!HIGHLIGHT_LABEL.test(text)) add(`highlights: ${describe(cell)}: the label '${text}' is not Kill, <2 or more> kills, Ace, Clutch or Death`);
    if (card === null || !nameOf(card).includes(`, ${text},`)) add(`highlights: ${describe(cell)}: the accessible name of the card does not have the label '${text}'`);
  }

  // A card of the list Highlights: a label, 1 Keep button, no star.
  for (const card of document.body.querySelectorAll('.library-main[data-list="highlights"] .clip-card')) {
    const where = `${describe(card)} '${nameOf(card)}'`;
    if (card.querySelector(".thumb-highlight") === null) add(`highlights: ${where}: a clip of the list Highlights has no label`);
    if (card.querySelectorAll(".card-foot .keep-btn").length !== 1) add(`highlights: ${where}: a clip of the list Highlights must have 1 Keep button`);
    if (card.querySelector(".thumb-fav") !== null) add(`highlights: ${where}: a clip of the list Highlights has a star`);
  }

  // A clip that expires next: the cell, the dashed frame and the accessible name agree.
  for (const card of document.body.querySelectorAll(".clip-card")) {
    const cell = card.querySelector(".thumb-expires") !== null;
    const frame = card.classList.contains("is-expiring") && getComputedStyle(card).borderTopStyle === "dashed";
    const says = /, expires next\b/.test(nameOf(card));
    if (cell !== frame || cell !== says) {
      add(`highlights: ${describe(card)} '${nameOf(card)}': the cell Expires next, the dashed frame and the accessible name do not agree`);
    }
  }
  for (const button of document.body.querySelectorAll(".expires-btn")) {
    const pressed = button.getAttribute("aria-pressed");
    const figure = button.querySelector("[data-content]");
    const count = figure === null ? NaN : Number(figure.textContent);
    if (button.tagName !== "BUTTON" || (pressed !== "true" && pressed !== "false") || !(count >= 1)) {
      add(`highlights: ${describe(button)}: Expires next must be a button with a pressed state and a count of 1 or more (${pressed}, ${count})`);
      continue;
    }
    const main = button.closest(".library-main");
    if (main === null || pressed !== "true") continue;
    const cards = [...main.querySelectorAll(".clip-card")];
    const expiring = cards.filter((card) => card.classList.contains("is-expiring")).length;
    if (cards.length !== count || expiring !== count) {
      add(`highlights: ${describe(button)}: Expires next is pressed with the count ${count}, and the list shows ${cards.length} clips, ${expiring} of them with the frame`);
    }
  }

  // The cap meter: the bar, its value and the figure agree.
  for (const meter of document.body.querySelectorAll(".cap-meter")) {
    const bar = meter.querySelector("[role=progressbar]");
    const fill = bar === null ? null : bar.querySelector(".progress-fill");
    const data = meter.querySelector(":scope > [data-content]");
    const figure = data === null ? null : data.textContent.trim().match(/^([\d.]+)\/([\d.]+) GB$/);
    if (bar === null || fill === null || figure === null || nameOf(bar) === "") {
      add(`highlights: ${describe(meter)}: the cap meter must have a figure as '3.0/10 GB' and a progress bar with a name`);
      continue;
    }
    const value = Number(bar.getAttribute("aria-valuenow"));
    const shown = bar.clientWidth === 0 ? NaN : (fill.getBoundingClientRect().width / bar.clientWidth) * 100;
    const used = (Number(figure[1]) / Number(figure[2])) * 100;
    if (!(Math.abs(shown - value) <= 2) || !(Math.abs(used - value) <= 2)) {
      add(`highlights: ${describe(meter)}: the bar shows ${Math.round(shown)}%, its value is ${value}, and the figure is ${Math.round(used)}% of the cap`);
    }
  }

  // Settings > Highlights: the state of each game, its mark, the symbol of the game that records now, and its switch.
  const DETECT_MARKS = { ready: "", watching: "OK", lost: "Warning", unsupported: "Info", off: "" };
  for (const list of document.body.querySelectorAll(".highlight-games")) {
    let now = 0;
    for (const game of list.querySelectorAll(".highlight-game")) {
      const detect = game.getAttribute("data-detect") || "";
      const where = `${describe(game)} '${nameOf(game)}'`;
      if (!(detect in DETECT_MARKS)) {
        add(`highlights: ${where}: the game has no state (data-detect: ready, watching, lost, unsupported or off)`);
        continue;
      }
      const marks = [...game.querySelectorAll(".highlight-state .mark")];
      const shown = marks.length === 1 ? marks[0].getAttribute("aria-label") : marks.length === 0 ? "" : "2 marks";
      if (shown !== DETECT_MARKS[detect]) add(`highlights: ${where}: the mark does not show the state (${detect}, '${shown}')`);
      const records = detect === "watching" || detect === "lost" || detect === "unsupported";
      if ((game.querySelector(".highlight-now svg") !== null) !== records) {
        add(`highlights: ${where}: only the game that records now has the symbol of Buffering (${detect})`);
      }
      if (records) now += 1;
      const toggle = game.querySelector(".game-toggle");
      if (toggle === null) continue; // the game check reports it
      const on = toggle.getAttribute("aria-checked") === "true";
      if (detect === "unsupported" && (on || !toggle.disabled)) add(`highlights: ${where}: a game with no detector must have a switch that is off and disabled`);
      if (detect !== "unsupported" && (on === (detect === "off") || toggle.disabled)) {
        add(`highlights: ${where}: the state is ${detect}, and the switch is ${toggle.disabled ? "disabled" : on ? "on" : "off"}`);
      }
    }
    if (!isSheet && now > 1) add(`highlights: ${describe(list)}: ${now} games record now, the limit is 1`);
  }
  for (const row of document.body.querySelectorAll(".setting[data-highlights]")) {
    const state = row.getAttribute("data-highlights");
    const input = row.querySelector('input[role="switch"]');
    const group = row.parentElement;
    const kinds = group === null ? 0 : group.querySelectorAll("[data-highlight-kind]").length;
    const games = group === null ? 0 : group.querySelectorAll(".highlight-game").length;
    if ((state !== "on" && state !== "off") || input === null || input.checked !== (state === "on")) {
      add(`highlights: ${describe(row)}: the row Save highlights must have a state (data-highlights: on or off) that agrees with its switch`);
    } else if (state === "off" && kinds + games > 0) {
      add(`highlights: ${describe(row)}: Save highlights is off, and the section shows ${kinds} highlights and ${games} games`);
    } else if (state === "on" && (kinds !== 5 || games === 0)) {
      add(`highlights: ${describe(row)}: Save highlights is on, and the section shows ${kinds} highlights (5 are necessary) and ${games} games`);
    }
  }

  // The recorder status: the sign of the highlights shows only while a game records, and the name of the status says it.
  for (const tag of document.body.querySelectorAll(".status .highlight-tag")) {
    const status = tag.closest(".status");
    const detect = tag.getAttribute("data-detect");
    const full = nameOf(status);
    const where = `${describe(status)} '${full}'`;
    const marks = [...status.querySelectorAll(".mark")].map((mark) => mark.getAttribute("aria-label")).join(", ");
    if (status.getAttribute("data-state") !== "buffering" || status.getAttribute("data-source") !== "game") {
      add(`highlights: ${where}: the sign of the highlights shows only while a game records`);
    }
    if (detect === "watching") {
      if (!/, highlights on$/.test(full) || marks !== "") add(`highlights: ${where}: the tag HIGHLIGHTS has no mark, and the name of the status ends with 'highlights on'`);
    } else if (detect === "lost") {
      if (!/, no highlight detection$/.test(full) || marks !== "Warning") {
        add(`highlights: ${where}: the tag NO DETECTION has the warning mark, and the name of the status ends with 'no highlight detection'`);
      }
    } else {
      add(`highlights: ${where}: the sign of the highlights has no state (data-detect: watching or lost)`);
    }
  }

  // A tag of the highlights (HIGHLIGHTS, NO DETECTION, 3 KILLS) is whole: its text is inside the tag, and the
  // tag is inside the recorder status. A long name of a game gets "…" (.status-game), the tag does not.
  for (const tag of document.body.querySelectorAll(".highlight-tag")) {
    const range = document.createRange();
    range.selectNodeContents(tag);
    const text = range.getBoundingClientRect();
    const box = tag.getBoundingClientRect();
    const status = tag.closest(".status");
    const frame = status === null ? box : status.getBoundingClientRect();
    if (text.left < box.left - 0.5 || text.right > box.right + 0.5 || box.left < frame.left - 0.5 || box.right > frame.right + 0.5) {
      add(`highlights: ${describe(tag)} '${tag.textContent.trim()}': the tag cuts off its text (${Math.round(text.width)} px in ${Math.round(box.width)} px)`);
    }
  }

  // A tooltip of the tray icon has 127 characters or fewer (design/spec.md section 4.1): Windows cuts a longer text.
  for (const cell of document.body.querySelectorAll("[data-tray-tip]")) {
    const length = cell.textContent.trim().length;
    if (length > 127) add(`highlights: ${describe(cell)}: the tooltip of the tray has ${length} characters, the limit is 127`);
  }

  // The highlights lane: a name, a count, and each mark is a button with its kind, its name and its word, at its time.
  const MARK_NAMES = { kill: "Kill", death: "Death", ace: "Ace", clutch: "Clutch" };
  for (const lane of document.body.querySelectorAll(".tl-row--highlights")) {
    const where = describe(lane);
    if (lane.getAttribute("role") !== "group" || !named(lane)) add(`highlights: ${where}: the highlights lane has no accessible name (role="group" with an aria-label)`);
    const marks = [...lane.querySelectorAll(".highlight-mark")];
    const count = lane.querySelector(".tl-head [data-content]");
    if (count === null || Number(count.textContent) !== marks.length) {
      add(`highlights: ${where}: the head shows ${count === null ? "no count" : count.textContent.trim()}, and the lane has ${marks.length} marks`);
    }
    const timeline = lane.closest(".timeline");
    const seconds = timeline === null ? NaN : Number(getComputedStyle(timeline).getPropertyValue("--seconds"));
    const body = lane.querySelector(".tl-body");
    const lines = timeline === null ? 0 : timeline.querySelectorAll(".tl-over .highlight-line").length;
    if (lines !== marks.length) add(`highlights: ${where}: the lane has ${marks.length} marks and ${lines} lines to the video`);
    for (const mark of marks) {
      const kind = mark.getAttribute("data-kind") || "";
      const name = nameOf(mark);
      const time = name.match(/^(\w+) at (\d+):(\d\d\.\d)$/);
      if (mark.tagName !== "BUTTON" || !(kind in MARK_NAMES) || time === null || time[1] !== MARK_NAMES[kind]) {
        add(`highlights: ${where}: the mark '${name}' is not a button with a kind (data-kind) and a name as 'Kill at 0:19.0'`);
        continue;
      }
      const word = ownWords(mark).trim();
      if (word !== (kind === "ace" || kind === "clutch" ? MARK_NAMES[kind] : "")) {
        add(`highlights: ${where}: the mark '${name}' shows the word '${word}': only an ace and a clutch have their word`);
      }
      const icon = mark.querySelector("svg");
      if (icon === null || body === null) {
        add(`highlights: ${where}: the mark '${name}' has no symbol`);
        continue;
      }
      const frame = body.getBoundingClientRect();
      const box = icon.getBoundingClientRect();
      const want = frame.left + ((Number(time[2]) * 60 + Number(time[3])) / seconds) * frame.width;
      const off = box.left + box.width / 2 - want;
      if (!(Math.abs(off) <= 2)) add(`highlights: ${where}: the mark '${name}' is not at its time (${Math.round(off)} px)`);
    }
  }

  // ---- PC check, buffer health and tray menu (spec section 21).
  // level: [the word and the name of the mark, the class of the mark]. The order is the order of a list.
  const PC_LEVELS = { "blocks": ["Blocks", "mark--inv"], "may-affect": ["May affect", "mark--mid"], "info": ["Info", ""] };
  const PC_ORDER = Object.keys(PC_LEVELS);
  const PC_LIMITS = { ".pc-name": 22, ".pc-detail": 30 };
  // A finding: a level and its mark, a name and a detail that follow the rule of the length, 1 help glyph with the fix, 1 button or none.
  for (const row of document.body.querySelectorAll(".pc-finding")) {
    const level = row.getAttribute("data-level") || "";
    const title = row.querySelector(":scope > .pc-name");
    const where = `${describe(row)} '${title === null ? "" : title.getAttribute("title") || title.textContent.trim()}'`;
    if (!(level in PC_LEVELS)) {
      add(`pc check: ${where}: the finding has no level (data-level: ${PC_ORDER.join(", ")})`);
      continue;
    }
    const [word, markClass] = PC_LEVELS[level];
    const marks = [...row.querySelectorAll(":scope > .mark")];
    if (marks.length !== 1 || marks[0].getAttribute("aria-label") !== word || ["mark--inv", "mark--mid"].some((name) => marks[0].classList.contains(name) !== (name === markClass))) {
      add(`pc check: ${where}: the mark does not show the level '${word}'`);
    }
    for (const [selector, limit] of Object.entries(PC_LIMITS)) {
      const cell = row.querySelector(`:scope > ${selector}`);
      if (cell === null) {
        add(`pc check: ${where}: the finding has no ${selector}`);
        continue;
      }
      const full = cell.getAttribute("title") || "";
      const shown = (cell.querySelector('[aria-hidden="true"]') || cell).textContent;
      const spoken = cell.querySelector(".visually-hidden");
      const expected = full.length <= limit ? full : full.slice(0, limit - 1) + "…";
      if (full === "") add(`pc check: ${where}: ${selector} has no title with the whole text`);
      else if (shown.length > limit) add(`pc check: ${where}: ${selector} shows ${shown.length} characters, the limit is ${limit}`);
      else if (shown !== expected) add(`pc check: ${where}: ${selector} shows '${shown}', and the rule gives '${expected}'`);
      if (full !== "" && shown !== full && (spoken === null || spoken.textContent !== full)) add(`pc check: ${where}: ${selector} has no whole text for a screen reader`);
    }
    const glyphs = row.querySelectorAll(":scope > .help > .help-glyph").length;
    if (glyphs !== 1) add(`pc check: ${where}: a finding has 1 help glyph with its fix (${glyphs})`);
    const buttons = [...row.querySelectorAll(":scope > .btn")];
    if (buttons.length > 1) add(`pc check: ${where}: a finding has 1 button or none (${buttons.length})`);
    for (const button of buttons) {
      if ((button.getAttribute("aria-label") || "").trim() === "") add(`pc check: ${where}: the button '${button.textContent.trim()}' has no name that says what it opens (aria-label)`);
    }
  }
  // A list: a name, 1 finding or more, and the most severe level first.
  for (const list of document.body.querySelectorAll(".pc-list")) {
    const levels = [...list.querySelectorAll(":scope > .pc-finding")].map((row) => PC_ORDER.indexOf(row.getAttribute("data-level")));
    if (!named(list)) add(`pc check: ${describe(list)}: the list of the findings has no accessible name`);
    if (levels.length === 0) add(`pc check: ${describe(list)}: a list with no finding does not show`);
    if (levels.some((level, index) => index > 0 && level < levels[index - 1])) add(`pc check: ${describe(list)}: the list does not have the most severe level first`);
  }
  // The row Found: 1 count for each level, equal to the list. With no finding the place of the list says so.
  for (const found of document.body.querySelectorAll("[data-pc-found]")) {
    const state = found.getAttribute("data-pc-found");
    const where = `${describe(found)} '${state}'`;
    const rows = [...found.querySelectorAll(".pc-finding")];
    const cells = [...found.querySelectorAll(".pc-level")];
    const empty = [...found.querySelectorAll(".pc-empty")].map((element) => ownWords(element).trim());
    if (state === "first") {
      if (cells.length !== 0 || rows.length !== 0 || empty.join() !== "Checking") add(`pc check: ${where}: before the first result, the row shows no count and no finding, and the list reads Checking`);
      continue;
    }
    if (state !== "done") {
      add(`pc check: ${where}: the row Found has no state (data-pc-found: done or first)`);
      continue;
    }
    if (cells.map((cell) => cell.getAttribute("data-level")).join() !== PC_ORDER.join()) {
      add(`pc check: ${where}: the row Found has 1 count for each level, in the order ${PC_ORDER.join(", ")}`);
      continue;
    }
    for (const cell of cells) {
      const [word] = PC_LEVELS[cell.getAttribute("data-level")];
      const count = rows.filter((row) => row.getAttribute("data-level") === cell.getAttribute("data-level")).length;
      const shown = cell.querySelector("[data-content]");
      if (shown === null || shown.textContent.trim() !== String(count) || cell.getAttribute("data-count") !== String(count)) {
        add(`pc check: ${where}: the count of ${word} is ${shown === null ? "missing" : shown.textContent.trim()}, and the list has ${count}`);
      }
      if (ownWords(cell).trim() !== word) add(`pc check: ${where}: the count of the level ${word} has the word '${ownWords(cell).trim()}'`);
    }
    if (empty.length > 1 || (rows.length === 0) !== (empty.join() === "Nothing found")) {
      add(`pc check: ${where}: the list reads Nothing found only when it has no finding (${rows.length} findings, '${empty.join("', '")}')`);
    }
  }
  // The row Last run: a state, the button Run that is busy only during a run, 1 time after the first result, and a tooltip that names the network.
  for (const row of document.body.querySelectorAll("[data-pc-run]")) {
    const state = row.getAttribute("data-pc-run") || "";
    const where = `${describe(row)} '${state}'`;
    const buttons = [...row.querySelectorAll("button.pc-run")];
    if (!["idle", "running", "first"].includes(state) || buttons.length !== 1) {
      add(`pc check: ${where}: the row Last run has a state (data-pc-run: idle, running or first) and 1 button Run`);
      continue;
    }
    const button = buttons[0];
    const word = button.textContent.trim();
    const busy = button.getAttribute("aria-busy") === "true";
    if (button.getAttribute("aria-label") !== "Run PC check") add(`pc check: ${where}: the button Run has the name 'Run PC check' ('${button.getAttribute("aria-label") || ""}')`);
    if (busy !== (state !== "idle") || word !== (busy ? "Running" : "Run")) {
      add(`pc check: ${where}: the button reads Running and is busy only while a run is in progress ('${word}', busy: ${busy})`);
    }
    if (busy && (button.disabled || button.getAttribute("aria-disabled") !== "true")) add(`pc check: ${where}: a busy button keeps the focus: aria-disabled, not disabled`);
    const times = [...row.querySelectorAll(".setting-control [data-content]")].map((time) => time.textContent.trim());
    if (times.length !== (state === "first" ? 0 : 1) || times.some((time) => !PRESS_TIME.test(time))) {
      add(`pc check: ${where}: the row shows 1 time of the form 21:30:04, and none before the first result ('${times.join("', '")}')`);
    }
    const tip = row.querySelector('.setting-name [role="tooltip"]');
    if (tip === null || !tip.textContent.includes("no network")) add(`pc check: ${where}: the tooltip must say that the check uses no network`);
  }
  // First run: the line PC check has the mark of its most severe finding, the count, no Info finding and no button in a finding. Next stays on.
  for (const line of document.body.querySelectorAll("[data-pc-line]")) {
    const state = line.getAttribute("data-pc-line");
    const where = `${describe(line)} '${state}'`;
    const next = line.nextElementSibling;
    const rows = next !== null && next.matches(".pc-sub") ? [...next.querySelectorAll(".pc-finding")] : [];
    const mark = line.querySelector(":scope > .mark");
    const name = mark === null ? "" : mark.getAttribute("aria-label") || "";
    if (rows.some((row) => row.getAttribute("data-level") === "info")) add(`pc check: ${where}: the first run shows no finding of the level Info`);
    if (rows.some((row) => row.querySelector(".btn") !== null)) add(`pc check: ${where}: a finding of the first run has no button`);
    const first = rows.length === 0 ? "" : rows[0].getAttribute("data-level");
    const want = state === "running" ? "Waiting" : rows.length === 0 ? "OK" : first in PC_LEVELS ? PC_LEVELS[first][0] : "";
    if (name !== want) add(`pc check: ${where}: the mark of the line PC check is '${want}' ('${name}')`);
    const count = line.querySelector("[data-content]");
    const number = count === null ? NaN : Number((count.textContent.trim().match(/^(\d+) found$/) || [])[1]);
    if (rows.length > 5) add(`pc check: ${where}: the first run shows 5 findings at most (${rows.length})`);
    if (rows.length > 0 && number !== rows.length && !(rows.length === 5 && number > 5)) add(`pc check: ${where}: the line shows the count of its findings (${rows.length} found)`);
    const failed = document.querySelector('.check > .mark[aria-label="Failed"]') !== null;
    if (!failed && [...document.querySelectorAll(".firstrun-foot .btn--primary")].some((button) => button.disabled)) {
      add(`pc check: ${where}: a finding does not stop the first run: Next stays on`);
    }
  }
  // Buffer health: the recorder status while the buffer is on and gets no video, and after a restart that did not help.
  for (const status of document.body.querySelectorAll(".status")) {
    const health = status.getAttribute("data-health");
    const word = ownWords(status).trim();
    const waits = status.querySelector(".mark--wait") !== null;
    const full = nameOf(status);
    const where = `${describe(status)} '${full}'`;
    if (health === null) {
      if (waits || word === "Restarting") add(`pc check: ${where}: a status that says Restarting has data-health="restarting"`);
    } else if (health === "restarting") {
      if (status.getAttribute("data-state") !== "buffering" || !waits || word !== "Restarting" || !/no video/i.test(full) || !/restart/i.test(full)) {
        add(`pc check: ${where}: a buffer that restarts has the state buffering, the waiting mark, the word Restarting, and a name that says no video and restarts`);
      }
    } else if (health === "stalled") {
      if (status.getAttribute("data-state") !== "error" || !status.classList.contains("status--error") || !/^Error: /.test(full)) {
        add(`pc check: ${where}: a buffer whose restart did not help has the state error and a name that starts with Error`);
      }
    } else {
      add(`pc check: ${where}: data-health is restarting or stalled ('${health}')`);
    }
  }
  // The tray menu: the items of section 21.8 in their order, the line of the highlights as line 2, and 1 bullet at the state of the menu.
  const TRAY_ITEMS = ["fn8", "Open fn8", "Buffer", "Off", "Auto", "On", "Settings", "Restart", "Exit"];
  for (const menu of document.body.querySelectorAll("[data-tray-menu]")) {
    const state = menu.getAttribute("data-tray-menu");
    const where = `${describe(menu)} '${state}'`;
    const texts = [...menu.querySelectorAll(".menu-item")].map((item) => item.textContent.trim());
    const fixed = texts.filter((text) => !text.startsWith("Highlights:"));
    if (fixed.join("|") !== TRAY_ITEMS.join("|")) add(`pc check: ${where}: the tray menu has the items ${TRAY_ITEMS.join(", ")} ('${fixed.join("', '")}')`);
    if (texts.some((text, index) => text.startsWith("Highlights:") && index !== 1)) add(`pc check: ${where}: the line of the highlights is line 2 of the tray menu`);
    const radios = [...menu.querySelectorAll('[role="menuitemradio"]')];
    const checked = radios.filter((radio) => radio.getAttribute("aria-checked") === "true");
    if (radios.length !== 3 || checked.length !== 1 || checked[0].textContent.trim().toLowerCase() !== state) {
      add(`pc check: ${where}: the group Buffer has 3 lines and 1 bullet, at the state of the menu (${checked.length} bullets)`);
    }
    if (checked.some((radio) => radio.getAttribute("aria-disabled") === "true")) add(`pc check: ${where}: the line with the bullet is not gray`);
  }

  // ---- Speakers (spec section 22).
  const SPEAKER_LIMIT = 7;
  const WORKSPACE_LIMIT = 252;  // px: the timeline of section 6 with 3 sound lanes and the subtitle lane
  const PLAYER_LIMIT = 160;  // px
  const laneOf = (bar) => bar.closest(".tl-row--speaker").getAttribute("data-speaker");
  // The timeline of the workspace: the speaker lanes, and the row of the video and the sound lanes.
  for (const timeline of document.body.querySelectorAll(".timeline--workspace")) {
    const where = describe(timeline);
    const lanes = [...timeline.querySelectorAll(".tl-row--speaker")];
    if (lanes.length < 1 || lanes.length > SPEAKER_LIMIT) add(`speakers: ${where}: the workspace has ${lanes.length} speaker lanes, it has 1 to ${SPEAKER_LIMIT}`);
    const count = timeline.querySelector(".tl-row--ruler .tl-head [data-content]");
    if (count === null || Number(count.textContent) !== lanes.length) {
      add(`speakers: ${where}: the head shows ${count === null ? "no count" : count.textContent.trim()}, and the workspace has ${lanes.length} speaker lanes`);
    }
    let last = 0;
    for (const lane of lanes) {
      const number = Number(lane.getAttribute("data-speaker"));
      const laneWhere = `${describe(lane)} '${nameOf(lane)}'`;
      if (lane.getAttribute("role") !== "group" || nameOf(lane) === "") add(`speakers: ${laneWhere}: a speaker lane has no accessible name (role="group" with an aria-label)`);
      if (!(number >= 1 && number <= SPEAKER_LIMIT) || number <= last) {
        add(`speakers: ${laneWhere}: the lanes are in the order of their numbers, from 1 to ${SPEAKER_LIMIT} ('${lane.getAttribute("data-speaker")}' after ${last})`);
      }
      last = Math.max(last, number);
      const cell = lane.querySelector(".tl-head .spk-cell");
      if (cell === null || Number(cell.textContent) !== number) add(`speakers: ${laneWhere}: the head does not show the number ${number} of the speaker`);
      const name = lane.querySelector(".tl-head .spk-name, .tl-head .spk-rename");
      if (name === null || (name.matches(".spk-name") && name.textContent.trim() === "")) add(`speakers: ${laneWhere}: the head shows no name`);
      const folds = [...lane.querySelectorAll(".tl-head .fold-btn")];
      const open = lane.classList.contains("is-unfolded");
      const high = lane.getBoundingClientRect().height;
      if (folds.length !== 1 || folds[0].tagName !== "BUTTON" || folds[0].getAttribute("aria-expanded") !== String(open)) {
        add(`speakers: ${laneWhere}: a lane has 1 fold button with the state of the lane (aria-expanded="${open}")`);
      }
      if (Math.abs(high - (open ? 44 : 24)) > 1) add(`speakers: ${laneWhere}: ${open ? "an unfolded" : "a folded"} lane is ${open ? 44 : 24} px high (${Math.round(high)} px)`);
      const bars = [...lane.querySelectorAll(".sub-bar")];
      const hides = [...lane.querySelectorAll(".tl-head .spk-hide")];
      const pressed = hides.length === 1 ? hides[0].getAttribute("aria-pressed") : null;
      if (hides.length !== 1 || hides[0].tagName !== "BUTTON" || nameOf(hides[0]) === "" || (pressed !== "true" && pressed !== "false")) {
        add(`speakers: ${laneWhere}: a lane has 1 hide toggle: a button with a name and a pressed state (aria-pressed)`);
      } else {
        // A hidden speaker must look different: each bar is a dashed outline with no fill.
        const outlines = bars.filter((bar) => {
          const style = getComputedStyle(bar);
          return bar.classList.contains("is-off") && style.borderTopStyle === "dashed" && /^rgba\(.*, 0\)$|^transparent$/.test(style.backgroundColor);
        }).length;
        if ((pressed === "true") !== lane.classList.contains("is-hidden") || outlines !== (pressed === "true" ? bars.length : 0)) {
          add(`speakers: ${laneWhere}: the bars do not show the state of the hide toggle (hidden: each bar is a dashed outline with no fill)`);
        }
      }
      if (bars.length === 0) add(`speakers: ${laneWhere}: a speaker with no line has no lane`);
      const boxesOf = bars.map((bar) => bar.getBoundingClientRect());
      bars.forEach((bar, index) => {
        if (bar.tagName !== "BUTTON" || nameOf(bar) === "" || !bar.hasAttribute("data-line")) add(`speakers: ${laneWhere}: a line is not a button with a name and its number (aria-label, data-line)`);
        for (let other = 0; other < index; other += 1) {
          if (Math.min(boxesOf[index].right, boxesOf[other].right) - Math.max(boxesOf[index].left, boxesOf[other].left) > 1) {
            add(`speakers: ${laneWhere}: 2 lines of one speaker overlap in time ('${nameOf(bar)}')`);
          }
        }
      });
    }
    const chosen = [...timeline.querySelectorAll(".tl-row--speaker .sub-bar.is-selected")];
    const ends = timeline.querySelectorAll(".sub-end").length;
    const moves = chosen.some((bar) => bar.classList.contains("is-moving"));
    if (chosen.length > 1 || ends !== (chosen.length === 1 && !moves ? 2 : 0)) {
      add(`speakers: ${where}: 1 line at most is selected, and only it has 2 ends (${chosen.length} selected, ${ends} ends)`);
    }
    const clip = timeline.querySelector(".tl-row--clip");
    const folded = timeline.getAttribute("data-clip-lanes") === "folded";
    const sound = timeline.querySelectorAll(".lane").length;
    const clipFold = clip === null ? null : clip.querySelector(".fold-btn");
    if (clip === null || clipFold === null || clipFold.getAttribute("aria-expanded") !== String(!folded)) {
      add(`speakers: ${where}: the row of the video has a fold button with the state of the video and the sound lanes (data-clip-lanes)`);
    } else if (folded ? sound !== 0 || clip.getBoundingClientRect().height > 24 : sound === 0) {
      add(`speakers: ${where}: folded, the video and the sound lanes are 1 row of 24 px at most, and unfolded, the sound lanes show (${sound} sound lanes, ${Math.round(clip.getBoundingClientRect().height)} px)`);
    }
    const editor = timeline.closest(".editor");
    if (editor !== null && !isSheet) {
      const high = timeline.getBoundingClientRect().height;
      if (folded && lanes.every((lane) => !lane.classList.contains("is-unfolded")) && high > WORKSPACE_LIMIT) {
        add(`speakers: ${where}: the folded workspace is ${Math.round(high)} px high, the limit is ${WORKSPACE_LIMIT} px`);
      }
      const player = editor.querySelector(".player");
      if (player !== null && player.getBoundingClientRect().height < PLAYER_LIMIT) {
        add(`speakers: ${where}: the player is ${Math.round(player.getBoundingClientRect().height)} px high, the limit is ${PLAYER_LIMIT} px`);
      }
    }
  }

  // An editor in the workspace: the tab, the list, the filter, the tools row, the speaker of the panel and the picture agree with the lanes.
  for (const editor of document.body.querySelectorAll(".editor")) {
    const timeline = editor.querySelector(".timeline--workspace");
    if (timeline === null) continue;
    const where = describe(timeline);
    const panel = editor.querySelector(".panel");
    if (panel === null || panel.getAttribute("aria-label") !== "Subtitles") add(`speakers: ${where}: the workspace shows only while the tab Subtitles shows`);
    const mode = document.querySelector(".statusbar-mode");
    if (mode !== null && mode.textContent.trim() !== "Subtitles") add(`speakers: ${where}: the status bar says '${mode.textContent.trim()}' in the workspace Subtitles`);
    const bars = [...timeline.querySelectorAll(".tl-row--speaker .sub-bar")];
    const byLine = new Map(bars.map((bar) => [bar.getAttribute("data-line"), bar]));
    const selectedBar = bars.find((bar) => bar.classList.contains("is-selected")) || null;
    const list = editor.querySelector(".sub-list");
    if (list !== null) {
      const rows = [...list.querySelectorAll(".sub-row")];
      const filter = editor.querySelector(".spk-filter");
      const by = filter === null ? "0" : filter.getAttribute("data-filter");
      for (const row of rows) {
        const line = row.getAttribute("data-line");
        const bar = byLine.get(line);
        const cell = row.querySelector(".spk-cell");
        const speaker = row.getAttribute("data-speaker");
        if (bar === undefined || laneOf(bar) !== speaker || cell === null || cell.textContent.trim() !== speaker) {
          add(`speakers: ${describe(list)}: the row of line ${line} shows the speaker '${cell === null ? "" : cell.textContent.trim()}', and its bar is in the lane '${bar === undefined ? "" : laneOf(bar)}'`);
        }
        if (Number(by) > 0 && speaker !== by) add(`speakers: ${describe(list)}: the list shows the lines of speaker ${by}, and it has a line of speaker ${speaker}`);
      }
      const expected = Number(by) > 0 ? bars.filter((bar) => laneOf(bar) === by).length : by === "0" ? bars.length : rows.length;
      if (rows.length !== expected) add(`speakers: ${describe(list)}: the list has ${rows.length} lines, and the lanes have ${expected}`);
      const row = rows.find((item) => item.getAttribute("aria-selected") === "true");
      const rowLine = row === undefined ? "" : row.getAttribute("data-line");
      const barLine = selectedBar === null ? "" : selectedBar.getAttribute("data-line");
      const listed = rows.some((item) => item.getAttribute("data-line") === barLine);
      if (rowLine !== (listed ? barLine : "")) add(`speakers: ${describe(list)}: line '${rowLine}' is selected in the list, and line '${barLine}' in the lanes`);
    }
    const group = editor.querySelector('.tools--lines [role="radiogroup"]');
    if (group === null) {
      add(`speakers: ${where}: the workspace has no tools row with the cells of the speakers (.tools--lines)`);
    } else {
      const cells = [...group.querySelectorAll('[role="radio"]')];
      const numbers = cells.map((cell) => cell.textContent.trim());
      for (const lane of timeline.querySelectorAll(".tl-row--speaker")) {
        if (!numbers.includes(lane.getAttribute("data-speaker"))) add(`speakers: ${describe(group)}: the tools row has no cell for speaker ${lane.getAttribute("data-speaker")}`);
      }
      if (cells.some((cell) => nameOf(cell) === "")) add(`speakers: ${describe(group)}: a cell does not name its speaker (aria-label)`);
      const checked = cells.filter((cell) => cell.getAttribute("aria-checked") === "true").map((cell) => cell.textContent.trim()).join();
      const want = selectedBar === null ? "" : laneOf(selectedBar);
      if (checked !== want) add(`speakers: ${describe(group)}: the checked cell is '${checked}', and the speaker of the selected line is '${want}'`);
      if (selectedBar === null && cells.some((cell) => !cell.disabled)) add(`speakers: ${describe(group)}: with no selected line, a cell takes no click`);
    }
    const current = [...timeline.querySelectorAll(".tl-row--speaker.is-current")].map((lane) => lane.getAttribute("data-speaker")).join();
    if (selectedBar !== null && current !== laneOf(selectedBar)) add(`speakers: ${where}: the current lane is '${current}', and the selected line is a line of speaker ${laneOf(selectedBar)}`);
    const block = editor.querySelector(".spk-block");
    const shows = block === null ? "" : block.getAttribute("data-speaker");
    if (shows !== current) add(`speakers: ${where}: the panel shows the speaker '${shows}', and the current lane is '${current}'`);
    if (block !== null) {
      const cell = block.querySelector(".spk-cell");
      const swatches = block.querySelectorAll("[data-speaker-colors] .sub-swatch").length;
      if (cell === null || cell.textContent.trim() !== shows) add(`speakers: ${describe(block)}: the speaker of the panel does not show its number ${shows}`);
      if (swatches !== SPEAKER_LIMIT) add(`speakers: ${describe(block)}: the palette of a speaker has ${swatches} colors, it has ${SPEAKER_LIMIT}`);
    }
    const playhead = timeline.querySelector(".playhead");
    const footage = editor.querySelector(".player .footage");
    if (playhead !== null && footage !== null) {
      const at = playhead.getBoundingClientRect().left + playhead.getBoundingClientRect().width / 2;
      const live = bars
        .filter((bar) => {
          const box = bar.getBoundingClientRect();
          return box.left <= at && at < box.right && !bar.closest(".tl-row--speaker").classList.contains("is-hidden");
        })
        .map((bar) => bar.getAttribute("data-line"))
        .sort();
      const shown = [...footage.querySelectorAll(".video-subs")].map((subs) => subs.getAttribute("data-line")).sort();
      if (live.length <= 2 && live.join() !== shown.join()) {
        add(`speakers: ${where}: the lines at the playhead that are not hidden are '${live.join()}', and the picture shows '${shown.join()}'`);
      }
    }
  }

  // A picture: 2 lines at most, of 2 speakers, in 2 slots that do not lie on each other, each with 1 row.
  for (const footage of document.body.querySelectorAll(".footage")) {
    const shown = [...footage.querySelectorAll(".video-subs")];
    const where = describe(footage);
    if (shown.length > 2) add(`speakers: ${where}: a picture shows ${shown.length} lines at the same time, the limit is 2`);
    if (shown.length !== 2) continue;
    const slots = shown.map((subs) => subs.getAttribute("data-slot")).sort().join();
    if (slots !== "lower,upper") add(`speakers: ${where}: 2 lines at the same time have the slots lower and upper ('${slots}')`);
    if (shown[0].getAttribute("data-speaker") === shown[1].getAttribute("data-speaker")) add(`speakers: ${where}: 2 lines at the same time are lines of 2 speakers`);
    const [first, second] = shown.map((subs) => subs.getBoundingClientRect());
    if (Math.min(first.bottom, second.bottom) - Math.max(first.top, second.top) > 1 && Math.min(first.right, second.right) - Math.max(first.left, second.left) > 1) {
      add(`speakers: ${where}: 2 lines at the same time lie on each other`);
    }
    for (const subs of shown) {
      const computed = getComputedStyle(subs);
      const rows = Math.round((subs.clientHeight - parseFloat(computed.paddingTop) - parseFloat(computed.paddingBottom)) / parseFloat(computed.lineHeight));
      if (rows > 1) add(`speakers: ${where}: a line that shows with a second line has 1 row (${rows} rows)`);
    }
  }

  // Settings > Subtitles: the row Voice model has the button of its state, and the count of the voices is the count of the rows.
  const VOICE_BUTTONS = { none: "Download", failed: "Download", downloading: "Cancel", ready: "Remove" };
  for (const row of document.body.querySelectorAll("[data-voice-model]")) {
    const state = row.getAttribute("data-voice-model");
    const where = `${describe(row)} '${state}'`;
    const buttons = [...row.querySelectorAll("button.btn")].map((button) => button.textContent.trim());
    const moving = row.querySelectorAll("[role=progressbar]").length;
    if (!(state in VOICE_BUTTONS) || buttons.length !== 1 || buttons[0] !== VOICE_BUTTONS[state] || (state === "downloading") !== (moving === 1)) {
      add(`speakers: ${where}: the row Voice model has the 1 button of its state, and a progress bar only while the download runs ('${buttons.join("', '")}', ${moving} bars)`);
    }
  }
  for (const head of document.body.querySelectorAll(".voice-head")) {
    const list = head.nextElementSibling;
    const voices = list !== null && list.matches(".voice-list") ? [...list.querySelectorAll(".voice")] : [];
    const count = head.querySelector("[data-content]");
    if (count === null || Number(count.textContent) !== voices.length || (voices.length === 0 && (list === null || !list.matches(".voice-empty")))) {
      add(`speakers: ${describe(head)}: the head shows ${count === null ? "no count" : count.textContent.trim()} voices, and the list has ${voices.length} (with no voice, the list reads No voices)`);
    }
    for (const voice of voices) {
      const name = (voice.querySelector(".voice-name") || { textContent: "" }).textContent.trim();
      const remove = voice.querySelector("button");
      if (name === "" || !nameOf(voice).includes(name) || remove === null || nameOf(remove) !== `Remove ${name}`) {
        add(`speakers: ${describe(voice)} '${name}': a voice has a name, an accessible name with it, and a button Remove that names it`);
      }
    }
  }

  // ---- The color wheel (spec section 22.19, question 3): only in its popover (a dialog with a name), a slider with a
  // name and a value, 1 preview square, and 1 cell of the color now at most. Its frame, words and button are gray (the
  // color rule above has no exemption for them).
  for (const face of document.body.querySelectorAll(".wheel-face")) {
    const pop = face.closest(".wheel-pop");
    if (pop === null || pop.getAttribute("role") !== "dialog" || nameOf(pop) === "") add(`wheel: ${describe(face)}: the wheel is outside a popover with role="dialog" and a name`);
    if (face.getAttribute("role") !== "slider" || nameOf(face) === "" || !face.hasAttribute("aria-valuetext")) add(`wheel: ${describe(face)}: the wheel is not a slider with a name and a value (aria-valuetext)`);
    if (face.querySelectorAll(".wheel-now").length > 1) add(`wheel: ${describe(face)}: 2 cells are the color now`);
    if (pop !== null && pop.querySelectorAll(".wheel-preview").length !== 1) add(`wheel: ${describe(pop)}: the popover of a wheel has 1 preview square`);
  }
  for (const preview of document.body.querySelectorAll(".wheel-preview")) {
    if (preview.closest(".wheel-pop[role=dialog]") === null) add(`wheel: ${describe(preview)}: a preview square is outside the popover of a wheel`);
  }

  // ---- Mic level (spec section 25): the row Mic level of Settings > Audio.
  const MIC_CELLS = 30;
  const MIC_FLOOR = -60;
  const MIC_HOT = 3;
  const micCells = (db) => (db <= MIC_FLOOR ? 0 : Math.min(MIC_CELLS, Math.ceil((db - MIC_FLOOR) / 2)));
  // state: [the name of the mark, the word]. In the state "live" the bar moves and the row has no state word.
  const MIC_STATES = {
    "live": ["", ""], "muted": ["Warning", "Muted"], "reconnecting": ["Waiting", "Reconnecting"], "failed": ["Failed", "Cannot open"],
    "buffer-off": ["", "Buffer off"], "off": ["", "Off"], "not-running": ["", "Not running"],
  };
  const recorderState = (document.querySelector(".topbar .status[data-state]") || { getAttribute: () => "" }).getAttribute("data-state");
  // The computed color of --inv, for the inverse cell Loud.
  const inverseFill = () => {
    const probe = document.createElement("span");
    probe.style.background = "var(--inv)";
    document.body.append(probe);
    const fill = getComputedStyle(probe).backgroundColor;
    probe.remove();
    return fill;
  };
  for (const row of document.body.querySelectorAll("[data-mic]")) {
    const state = row.getAttribute("data-mic") || "";
    const where = `${describe(row)} '${state}'`;
    if (!(state in MIC_STATES)) {
      add(`mic: ${where}: the row Mic level has no state (data-mic: ${Object.keys(MIC_STATES).join(", ")})`);
      continue;
    }
    const label = row.querySelector(".setting-name > span");
    if (label === null || label.textContent.trim() !== "Mic level") add(`mic: ${where}: the row has the name Mic level`);
    const meters = [...row.querySelectorAll(".mic-meter")];
    if (meters.length !== 1) {
      add(`mic: ${where}: the row has 1 bar (${meters.length})`);
      continue;
    }
    const meter = meters[0];
    const now = Number(meter.getAttribute("aria-valuenow"));
    const spoken = meter.getAttribute("aria-valuetext") || "";
    if (meter.getAttribute("role") !== "meter" || nameOf(meter) !== "Mic level" || meter.getAttribute("aria-valuemin") !== String(MIC_FLOOR)
      || meter.getAttribute("aria-valuemax") !== "0" || !Number.isInteger(now) || now < MIC_FLOOR || now > 0 || spoken === "") {
      add(`mic: ${where}: the bar is a meter with the name Mic level, the range -60 to 0 and a value with a text`);
    }
    if (meter.tabIndex >= 0) add(`mic: ${where}: the bar is not a control: it takes no keyboard focus`);
    const cells = [...meter.querySelectorAll(".mic-cell")];
    const lit = cells.filter((cell) => cell.classList.contains("is-lit"));
    const peaks = cells.filter((cell) => cell.classList.contains("is-peak"));
    if (cells.length !== MIC_CELLS) add(`mic: ${where}: the bar has ${MIC_CELLS} cells (${cells.length})`);
    if (lit.some((cell, index) => cells.indexOf(cell) !== index)) add(`mic: ${where}: the lit cells start at the left, with no gap`);
    if (cells.some((cell, index) => cell.classList.contains("mic-cell--hot") !== (index >= cells.length - MIC_HOT))) add(`mic: ${where}: only the last ${MIC_HOT} cells are near the limit (mic-cell--hot)`);
    const cold = cells.find((cell, index) => index < cells.length - MIC_HOT && !cell.matches(".is-lit, .is-peak"));
    const hot = cells.find((cell, index) => index >= cells.length - MIC_HOT && !cell.matches(".is-lit, .is-peak"));
    if (cold && hot && getComputedStyle(hot).backgroundImage === getComputedStyle(cold).backgroundImage) add(`mic: ${where}: a cell near the limit must look different (a hatch) while it is not lit`);
    if (cold && lit.length && getComputedStyle(lit[0]).backgroundColor === getComputedStyle(cold).backgroundColor) add(`mic: ${where}: a lit cell must look different from a cell that is not lit`);
    const status = [...row.querySelectorAll('.mic-state[role="status"]')];
    const readouts = [...row.querySelectorAll(".mic-readout")];
    const louds = [...row.querySelectorAll(".mic-loud")];
    const [markName, word] = MIC_STATES[state];
    if (status.length !== 1) {
      add(`mic: ${where}: the row has 1 state word in an element with role="status" (${status.length}), so a screen reader hears a change of the state once`);
    } else {
      const shown = [...status[0].childNodes].filter((node) => !(node.nodeType === 1 && node.matches(".mark"))).map((node) => node.textContent).join("").trim();
      const marks = [...status[0].querySelectorAll(".mark")].map((item) => item.getAttribute("aria-label") || "");
      if (shown !== word) add(`mic: ${where}: the state reads '${word}' ('${shown}')`);
      if (marks.join() !== markName) add(`mic: ${where}: the mark of this state is '${markName || "none"}' ('${marks.join("', '") || "none"}')`);
    }
    if (state === "live") {
      const level = Number(meter.getAttribute("data-level"));
      const top = micCells(now);
      const loud = top === MIC_CELLS;
      if (!meter.hasAttribute("data-level") || !Number.isInteger(level) || level > now) {
        add(`mic: ${where}: a bar that moves has its level (data-level) at or below the peak mark (aria-valuenow)`);
      } else if (lit.length !== micCells(level)) {
        add(`mic: ${where}: ${lit.length} lit cells, and the level ${level} dB gives ${micCells(level)}`);
      }
      const expected = top > lit.length ? 1 : 0;
      if (peaks.length !== expected || (expected === 1 && cells.indexOf(peaks[0]) !== top - 1)) add(`mic: ${where}: the peak mark is the cell of ${now} dB (cell ${top}), alone above the lit cells`);
      if (readouts.length !== 1 || readouts[0].textContent.trim() !== `${now} dB` || readouts[0].getAttribute("aria-hidden") !== "true") {
        add(`mic: ${where}: a bar that moves has 1 readout of the peak mark, '${now} dB', hidden from a screen reader`);
      }
      if (louds.length !== (loud ? 1 : 0)) add(`mic: ${where}: Loud shows only while the peak mark is in the top cell (peak ${now} dB, ${louds.length} Loud)`);
      for (const item of louds) {
        if (item.getAttribute("aria-hidden") !== "true" || getComputedStyle(item).backgroundColor !== inverseFill()) {
          add(`mic: ${where}: Loud is an inverse cell (--inv), hidden from a screen reader: the value of the meter says it`);
        }
      }
      const text = `${now} dB${loud ? ", loud" : ""}`;
      if (spoken !== text) add(`mic: ${where}: the text of the value is '${text}' ('${spoken}')`);
      if (meter.classList.contains("mic-meter--idle")) add(`mic: ${where}: a bar that moves has a solid frame`);
      if (row.getAttribute("data-mic-source") !== "app" && recorderState !== "" && recorderState !== "buffering") {
        add(`mic: ${where}: the recorder reads the microphone only while the buffer records (status '${recorderState}')`);
      }
    } else {
      if (lit.length || peaks.length || readouts.length || louds.length) add(`mic: ${where}: a bar with no sound has no lit cell, no peak mark, no readout and no Loud`);
      if (now !== MIC_FLOOR || spoken !== word) add(`mic: ${where}: a bar with no sound has the value -60 and the text '${word}' (${now}, '${spoken}')`);
      if (!meter.classList.contains("mic-meter--idle") || getComputedStyle(meter).borderTopStyle !== "dashed") add(`mic: ${where}: a bar with no sound has a dashed frame`);
      if (state === "buffer-off" && recorderState === "buffering") add(`mic: ${where}: the state Buffer off shows while the buffer records`);
    }
    const group = row.closest(".settings-group");
    if (group !== null) {
      const before = row.previousElementSibling;
      const beforeName = before === null ? null : before.querySelector(".setting-name > span");
      if (beforeName === null || beforeName.textContent.trim() !== "Mic device") add(`mic: ${where}: the row Mic level is right below Mic device`);
      const microphone = group.querySelector('input[role="switch"][aria-label="Microphone"]');
      if (microphone !== null && (state === "off") !== !microphone.checked) add(`mic: ${where}: the state Off shows exactly while the switch Microphone is off`);
    }
  }

  // ---- The boxes of the game pictures, of the swatch fills and of the wheel, for the pixel check.
  const boxes = [...document.querySelectorAll(".footage")].map((footage) => {
    const box = footage.getBoundingClientRect();
    return [Math.floor(box.left + scrollX) - 1, Math.floor(box.top + scrollY) - 1, Math.ceil(box.right + scrollX) + 1, Math.ceil(box.bottom + scrollY) + 1];
  });
  for (const fill of document.querySelectorAll(`${SWATCH_FILL}, .wheel-pop[role=dialog] .wheel-face, ${WHEEL_PREVIEW}`)) {
    const box = fill.getBoundingClientRect();
    boxes.push([Math.floor(box.left + scrollX), Math.floor(box.top + scrollY), Math.ceil(box.right + scrollX), Math.ceil(box.bottom + scrollY)]);
  }
  return [problems, boxes];
}"""


def hue_pixel_problem(png: bytes, boxes: list[list[int]]) -> str | None:
    """Looks for a pixel with a hue outside the boxes of the game pictures."""
    from PIL import Image, ImageChops

    image = Image.open(io.BytesIO(png)).convert("RGB")
    red, green, blue = image.split()
    difference = ImageChops.lighter(ImageChops.difference(red, green), ImageChops.difference(green, blue))
    for left, top, right, bottom in boxes:
        difference.paste(0, (max(left, 0), max(top, 0), min(right, image.width), min(bottom, image.height)))
    count = image.width * image.height - difference.histogram()[0]
    if count == 0:
        return None
    left, top, right, bottom = difference.getbbox()
    return f"color: the screenshot has {count} pixels with a hue outside the game pictures, in the box x {left} to {right}, y {top} to {bottom}"


def font_stack(tokens_css: str) -> str:
    """The value of --font-mono as the browser gives it for font-family."""
    return parse_block(tokens_css, ":root")["--font-mono"]


def inspect_page(browser, url: str, theme: str, stack: str, shot: Path | None = None) -> list[str]:
    """Loads one page in one theme and returns its problems."""
    problems: list[str] = []
    page = browser.new_page(viewport={"width": WIDTH, "height": HEIGHT}, device_scale_factor=1)
    page.set_default_timeout(15_000)
    page.on("console", lambda message: problems.append(f"console {message.type}: {message.text}") if message.type in ("error", "warning") else None)
    page.on("pageerror", lambda error: problems.append(f"script error: {error}"))
    page.on("requestfailed", lambda request: problems.append(f"missing file: {request.url.split('/')[-1]}"))
    page.on("request", lambda request: problems.append(f"network request: {request.url}") if not request.url.startswith(("file:", "data:")) else None)
    try:
        page.goto(url + ("#light" if theme == "light" else ""), wait_until="load")
        page.evaluate("() => document.fonts.ready.then(() => true)")
        if page.evaluate("() => document.documentElement.dataset.theme") != theme:
            problems.append(f"the page did not select the {theme} theme")
        is_sheet = page.evaluate("() => document.body.hasAttribute('data-sheet')")
        found, boxes = page.evaluate(PAGE_TEST, [ALLOWED_CHARACTERS, NO_OVERFLOW_X, NO_OVERFLOW_Y, is_sheet, WIDTH, HEIGHT, stack, WORD_LIMITS])
        problems += found
        mount_anims = page.evaluate("() => document.getAnimations().filter(a => a.playState === 'running').length")
        if mount_anims > 0:
            problems.append(f"motion-no-load-stagger: {mount_anims} running animation(s) on initial mount")
        png = page.screenshot(full_page=bool(is_sheet))
        pixel_problem = hue_pixel_problem(png, boxes)
        if pixel_problem:
            problems.append(pixel_problem)
        if shot is not None:
            shot.write_bytes(png)
    finally:
        page.close()
    return problems


def launch(playwright):
    # --allow-file-access-from-files lets the page test read the rules of the CSS files.
    # --disable-lcd-text gives gray text edges, so that the pixel check sees UI colors only.
    return playwright.chromium.launch(headless=True, args=["--allow-file-access-from-files", "--disable-lcd-text"])


# One mockup must show a long index, or the scroll check of the page test has no input.
GAME_ROW = re.compile(r'<li class="game[ "]')
MANY_GAMES = 40


def many_games_problems(pages: dict[str, str], report: list[str] | None = None) -> list[str]:
    """`pages` gives the HTML of each mockup by name. Fails if no index has MANY_GAMES rows or more."""
    counts = {name: len(GAME_ROW.findall(text)) for name, text in pages.items() if GAME_ROW.search(text)}
    most = max(counts.values(), default=0)
    if report is not None:
        report.append(f"index: {sum(counts.values())} games on {len(counts)} pages, the longest list has {most} games")
    if most >= MANY_GAMES:
        return []
    return [f"games: the longest index of the mockups has {most} games. One mockup must show {MANY_GAMES} or more."]


def mockup_problems(browser, write_screenshots: bool, report: list[str]) -> list[str]:
    pages = sorted(SCREENS.glob("*.html"))
    if not pages:
        return [f"mockups: no pages in {SCREENS}"]
    if write_screenshots:
        SHOTS.mkdir(exist_ok=True)
    stack = font_stack((V2 / "tokens.css").read_text(encoding="utf-8"))
    problems = []
    for path in pages:
        for theme in THEMES:
            shot = SHOTS / f"{path.stem}-{theme}.png" if write_screenshots else None
            problems += [f"{path.name} ({theme}): {problem}" for problem in inspect_page(browser, path.as_uri(), theme, stack, shot)]
    written = f", {len(pages) * len(THEMES)} screenshots written to {SHOTS.relative_to(DESIGN.parent).as_posix()}" if write_screenshots else ""
    report.append(f"{len(pages)} pages, {len(pages) * len(THEMES)} renders (dark and light){written}")
    problems += many_games_problems({path.name: path.read_text(encoding="utf-8") for path in pages}, report)
    return problems


# ---------------------------------------------------------------- 6. self-test

FIXTURE = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>fn8 check fixture</title>
<link rel="stylesheet" href="{v2}/tokens.css">
<link rel="stylesheet" href="{v2}/components.css">
<link rel="stylesheet" href="{v2}/screens/mock.css">
<script src="{v2}/screens/mock.js"></script>
</head>
<body class="app">
<main class="screen">{body}</main>
</body>
</html>
"""

RED_IMAGE = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='32' height='32'%3E%3Cpath fill='%23e00000' d='M0 0H32V32H0Z'/%3E%3C/svg%3E"

GOOD_HELP = (
    '<span class="help"><button class="help-glyph" type="button" aria-label="Help: Limit" aria-describedby="tip-good">?</button>'
    '<span class="tip" role="tooltip" id="tip-good">Discord free is 20 MB and Nitro Basic is 50 MB.</span></span>'
)
SYMBOL = '<svg class="ico" viewBox="0 0 16 16" aria-hidden="true"><path d="M2 2H14V14H2Z"/></svg>'

# One sound lane of the editor that passes the lane check. A case below changes one thing in it.
GOOD_LANE = (
    '<div class="timeline" style="--seconds: 60"><div class="tl-row lane" role="group" aria-label="Game track">'
    '<div class="tl-head lane-head"><div class="lane-row"><span class="lane-name">Game</span>'
    f'<button class="lane-mute" type="button" aria-pressed="false" aria-label="Mute Game">{SYMBOL}</button></div></div>'
    '<div class="tl-body lane-wave"><svg class="wave" viewBox="0 0 4 100" preserveAspectRatio="none" role="img" aria-label="Game waveform">'
    '<path class="wave-peak" d="M0 50V20H4V80H0Z"/><path class="wave-rms" d="M0 50V35H4V65H0Z"/></svg></div></div></div>'
)

# The index of Settings > Games with 2 games that pass the game check: one is on, one is off.
SWITCH_CELLS = (
    '<span class="switch-cells" aria-hidden="true"><span class="switch-cell switch-cell--off">Off</span>'
    '<span class="switch-cell switch-cell--on">On</span></span>'
)
GOOD_GAME = (
    '<li class="game" aria-label="Hades II, Steam"><span class="game-name" data-content>Hades II</span><span class="game-source">Steam</span>'
    f'<button class="game-toggle" type="button" role="switch" aria-checked="true" aria-label="Record Hades II">{SWITCH_CELLS}</button></li>'
)
OFF_GAME = GOOD_GAME.replace("Hades II", "Celeste").replace('aria-checked="true"', 'aria-checked="false"')


def game_list(first: str = GOOD_GAME, style: str = "", rows: int = 0) -> str:
    """An index with `first` as its first game. `rows`: this many games more. `style`: a style of the list."""
    more = "".join(GOOD_GAME.replace("Hades II", f"Game {number}") for number in range(rows))
    return f'<ul class="game-list" aria-label="Index"{style}>{first}{OFF_GAME}{more}</ul>'


# The export queue with a job that runs and a job that is done, and the Queue button of the status bar.
JOB_RUNNING = (
    '<li class="job" data-state="running" aria-label="Clip A, Fit 20 MB, running, 62%">'
    f'<span class="mark" role="img" aria-label="Running">{SYMBOL}</span><span class="job-name" data-content>Clip A</span>'
    '<span class="job-target" data-content>Fit 20 MB</span><div class="job-end">'
    '<div class="progress" role="progressbar" aria-label="Export progress" aria-valuenow="62" aria-valuemin="0" aria-valuemax="100">'
    '<div class="progress-fill" style="width: 62%"></div></div>'
    f'<button class="icon-btn job-cancel" type="button" aria-label="Cancel Clip A">{SYMBOL}</button></div></li>'
)
JOB_DONE = (
    '<li class="job" data-state="done" aria-label="Clip B, Fit 20 MB, done">'
    f'<span class="mark" role="img" aria-label="OK">{SYMBOL}</span><span class="job-name" data-content>Clip B</span>'
    '<span class="job-target" data-content>Fit 20 MB</span><div class="job-end"><button class="btn" type="button">Copy</button></div></li>'
)


def queue(first: str = JOB_RUNNING, second: str = JOB_DONE, expanded: str = "true", count: str = "1", style: str = "") -> str:
    """The open queue with 2 jobs, and the Queue button. `count`: the jobs that run or wait, as the button shows them."""
    return (
        f'<section class="queue" role="dialog" aria-label="Queue"{style}><ul class="job-list" aria-label="Exports">{first}{second}</ul></section>'
        f'<footer class="statusbar"><span class="statusbar-end"><button class="btn queue-btn" type="button" aria-expanded="{expanded}" '
        f'aria-label="Queue: 1 running, 0 queued, 62%">Queue<span class="queue-count" data-content>{count}</span></button></span></footer>'
    )


# Clip versions (spec section 16): the parts of an editor, a card and 2 jobs that pass the versions check.
BADGE_PLAIN = (
    f'<span class="badge-size badge-size--ok"><span class="badge-mark">{SYMBOL}</span>'
    '<span class="badge-text" data-content><span class="visually-hidden">Fits: </span>47.1/50 MB</span></span>'
)
BADGE_EDITED = (
    f'<span class="badge-size badge-size--ok"><span class="badge-edit">{SYMBOL}</span><span class="badge-mark">{SYMBOL}</span>'
    '<span class="badge-text" data-content><span class="visually-hidden">Edited, fits: </span>18.7/20 MB</span></span>'
)
SAVE_BUTTON = '<button class="btn btn--primary save-btn" type="button" data-state="save">Save</button>'
SAVE_SAVED = '<button class="btn save-btn" type="button" data-state="saved" aria-disabled="true">Saved</button>'
SAVE_RUNNING = (
    '<button class="btn save-btn" type="button" data-state="running" aria-disabled="true" aria-label="Save: running, 62%">'
    '<span class="queue-meter"><span class="queue-meter-fill" style="width: 62%"></span></span></button>'
)
COPY_BUTTON = f'<button class="btn copy-btn" type="button" data-copies="save">{SYMBOL}Copy</button>'
ORIGINAL_BUTTON = '<button class="btn original-btn" type="button" disabled>Original</button>'
EDITED_CARD = (
    '<article class="clip-card" tabindex="0" aria-label="Clip C, 34 seconds, 18.7 of 20 megabytes, edited" style="width: 250px">'
    f'<div class="card-foot">{BADGE_EDITED}<button class="btn" type="button">Copy</button></div></article>'
)
JOB_NEW_RUNNING = (
    JOB_RUNNING.replace('data-state="running"', 'data-state="running" data-kind="new"')
    .replace("Clip A, Fit 20 MB", "Clip A, Save as new, Fit 20 MB")
    .replace('<span class="job-target" data-content>Fit 20 MB</span>', '<span class="job-target"><span data-content>Fit 20 MB</span><span class="kind-tag">New</span></span>')
)
JOB_SAVE_DONE = (
    JOB_DONE.replace('data-state="done"', 'data-state="done" data-kind="save"')
    .replace("Clip B, Fit 20 MB", "Clip B, Save, Fit 20 MB")
    .replace('<div class="job-end">', f'<div class="job-end">{BADGE_EDITED}')
)


def versions(save: str = SAVE_BUTTON, badge: str = BADGE_PLAIN, copy: str = COPY_BUTTON, original: str = ORIGINAL_BUTTON) -> str:
    """An editor with the size badge and the Copy button in its header, and the 3 buttons of the export panel."""
    return (
        f'<div class="editor"><header class="editor-header">{badge}{copy}</header><aside class="panel" aria-label="Export">'
        f'<div class="export-actions">{save}<button class="btn" type="button">Save as new</button>{original}</div></aside></div>'
    )


def buffer_cells(mode: str = "Auto", describes: str = "status-a", words: tuple[str, ...] = ("Off", "Auto", "On"), selected: tuple[str, ...] = ()) -> str:
    """The 3 cells Off, Auto and On of a top bar of spec section 21.16. `selected`: the checked cells, else only `mode`."""
    checked = selected or (mode,)
    cells = "".join(
        f'<button class="segment" type="button" role="radio" aria-checked="{"true" if word in checked else "false"}" title="Select {word}">{word}</button>'
        for word in words
    )
    return (
        f'<div class="inline-control buffer-mode" data-mode="{mode.lower()}"><span>Buffer</span>'
        f'<div class="segmented" role="radiogroup" aria-label="Buffer" aria-describedby="{describes}">{cells}</div></div>'
    )


def buffer_bar(
    state: str = ' data-state="auto"',
    mode: str = "Auto",
    tag: bool = False,
    full: str = "Auto. The buffer starts when a game has focus.",
    describes: str = "status-a",
    status_id: str = "status-a",
    cells: str = "",
) -> str:
    """A top bar of spec sections 17 and 21 that passes the buffer check: fn8 waits for a game. `state`: the state attributes of the status."""
    tag_html = '<span class="kind-tag">Desktop</span>' if tag else ""
    return (
        f'<header class="topbar"><div class="status" id="{status_id}"{state} role="status" aria-label="{full}">{SYMBOL}{tag_html}'
        f'<span data-content>30 s</span></div>{cells or buffer_cells(mode, describes)}</header>'
    )


RECORDS_GAME = ' data-state="buffering" data-source="game"'
RECORDS_DESKTOP = ' data-state="buffering" data-source="desktop"'

# Subtitles (spec section 18): the parts that pass the subtitles check. A case below changes one thing in them.
SWATCH_YELLOW = '<button class="sub-swatch" type="button" role="radio" aria-checked="true" aria-label="Yellow"><i style="background: #ffe600"></i></button>'
SWATCH_WHITE = '<button class="sub-swatch" type="button" role="radio" aria-checked="false" aria-label="White"><i style="background: #ffffff"></i></button>'


def palette(name: str = "Color", first: str = SWATCH_YELLOW, second: str = SWATCH_WHITE, attrs: str = "") -> str:
    """A palette with 2 swatches. The fill of the first swatch has a hue: the one exemption of the color check."""
    return f'<div class="sub-colors" role="radiogroup" aria-label="{name}"{attrs}>{first}{second}</div>'


SUB_BARS = (
    '<button class="text-bar sub-bar" type="button" aria-label="Line 1: nice shot" style="left: 10%; width: 10%"></button>'
    '<button class="text-bar sub-bar is-selected" type="button" aria-label="Line 2: clip that" style="left: 30%; width: 10%"></button>'
)
SUB_ENDS = (
    '<div class="sub-end" role="slider" tabindex="0" aria-label="Line start" style="left: 30%"></div>'
    '<div class="sub-end" role="slider" tabindex="0" aria-label="Line end" style="left: 40%"></div>'
)


def sub_lane(bars: str = SUB_BARS, ends: str = SUB_ENDS, count: str = "2") -> str:
    """The subtitle lane with 2 lines. The second line is selected and has its 2 ends."""
    return (
        '<div class="timeline timeline--subs" style="--seconds: 30"><div class="tl-row tl-row--subs" role="group" aria-label="Subtitles">'
        f'<div class="tl-head"><span class="label">Subtitles</span><span class="tl-head-data" data-content>{count}</span></div>'
        f'<div class="tl-body">{bars}{ends}</div></div></div>'
    )


POP_WORDS = '<span>he</span> <span>is</span> <span class="is-now">one</span>'


def picture(words: str = POP_WORDS, style: str = "pop", top: str = "72%") -> str:
    """A small player with subtitles on its picture: Word pop with 3 words, size M."""
    return (
        '<div class="player" style="flex: none; width: 320px; height: 180px"><div class="footage footage--valorant">'
        f'<div class="video-subs" data-style="{style}" data-size="M" data-content style="left: 50%; top: {top}; font-size: 20px; '
        f'--sub-color: #ffffff; --sub-highlight: #ffe600">{words}</div></div></div>'
    )


SUB_ROWS = (
    '<li class="sub-row" role="option" aria-selected="false"><span data-content>0:03.0</span><span data-content>nice shot</span></li>'
    '<li class="sub-row" role="option" aria-selected="true"><span data-content>0:09.0</span><span data-content>clip that</span></li>'
)


def sub_editor(tab: str = "Subtitles", rows: str = SUB_ROWS, style: str = "Word pop", shown: str = "") -> str:
    """An editor with subtitles: the picture, the lane, and the Subtitles panel with its tabs, the style and the list."""

    def cells(names: tuple[str, ...], selected: str, cls: str, role: str, state: str) -> str:
        return "".join(f'<button class="{cls}" type="button" role="{role}" {state}="{"true" if name == selected else "false"}">{name}</button>' for name in names)

    return (
        f'<div class="editor"><section class="editor-main">{shown or picture()}{sub_lane()}</section><aside class="panel" aria-label="Subtitles">'
        f'<div class="panel-tabs" role="tablist" aria-label="Panel">{cells(("Export", "Subtitles"), tab, "panel-tab", "tab", "aria-selected")}</div>'
        f'<div class="sub-style"><div class="segmented" role="radiogroup" aria-label="Style">{cells(("Line", "Word pop"), style, "segment", "radio", "aria-checked")}</div>'
        f'<div class="segmented" role="radiogroup" aria-label="Size">{cells(("S", "M", "L"), "M", "segment", "radio", "aria-checked")}</div>'
        f'{palette()}{palette("Highlight")}</div><ul class="sub-list" role="listbox" aria-label="Lines">{rows}</ul></aside></div>'
    )


# The state of a subtitles job in the panel: it runs at 62%.
SUB_JOB = (
    '<div class="size-meter sub-job" data-state="running" role="status"><span class="label">Transcribing</span>'
    '<div class="size-meter-figure"><span data-content>62%</span></div>'
    '<div class="progress" role="progressbar" aria-label="Subtitles progress" aria-valuenow="62" aria-valuemin="0" aria-valuemax="100">'
    '<div class="progress-fill" style="width: 62%"></div></div></div>'
)


def model_rows(state: str = "ready", action: str = "Remove", auto: str = " checked") -> str:
    """The rows Auto subtitles and Model of the settings. The model is on the disk, and Auto subtitles is on."""
    return (
        '<div><div class="setting" data-auto-subtitles><div class="setting-name"><span>Auto subtitles</span></div><div class="setting-control">'
        f'<label class="switch"><input class="visually-hidden" type="checkbox" role="switch" aria-label="Auto subtitles"{auto}>{SWITCH_CELLS}</label></div></div>'
        f'<div class="setting" data-model="{state}"><div class="setting-name"><span>Model</span></div><div class="setting-control">'
        f'<span data-content>602 MB</span><button class="btn" type="button">{action}</button></div></div></div>'
    )


# A subtitles job of the queue that fn8 added after a save.
JOB_SUBTITLES = (
    JOB_RUNNING.replace('data-state="running"', 'data-state="running" data-kind="subtitles"')
    .replace("Clip A, Fit 20 MB", "Clip A, Auto subtitles")
    .replace('<span class="job-target" data-content>Fit 20 MB</span>', '<span class="job-target" data-content>Auto subtitles</span>')
)


# Log export (spec section 19): the 2 rows of Settings > App that pass the logs check. A case below changes one thing in them.
LOG_PATH = "C:\\Users\\Sam\\AppData\\Local\\fn8\\logs"
LOG_PATH_LONG = "E:\\Shared PCs\\Living room\\Sam\\AppData\\Local\\fn8\\logs"
LOG_PATH_SHORT = "E:\\Shared PCs\\L… room\\Sam\\AppData\\Local\\fn8\\logs"
LOG_SPOKEN = f'<span class="visually-hidden">{LOG_PATH_LONG}</span>'
LOG_TIP = "fn8 replaces your user name and PC name in the zip."
EXPORT_IDLE = '<button class="btn log-export" type="button" aria-label="Export logs">Export</button>'
EXPORT_BUSY = '<button class="btn log-export" type="button" aria-label="Export logs" aria-busy="true" aria-disabled="true">Exporting</button>'


def log_path(shown: str = LOG_PATH, title: str = LOG_PATH, spoken: str = "", style: str = "") -> str:
    """The path of the row Logs. A short path has a part for the eye and a part for a screen reader."""
    title_html = f' title="{title}"' if title else ""
    style_html = f' style="{style}"' if style else ""
    text = f'<span aria-hidden="true">{shown}</span>{spoken}' if spoken else shown
    return f'<span class="path"{title_html}{style_html} data-content>{text}</span>'


def logs_row(state: str = "idle", path: str = "", export: str = EXPORT_IDLE, tip: str = LOG_TIP, open_name: str = ' aria-label="Open log folder"') -> str:
    """The row Logs at rest, with a path that the row shows whole."""
    return (
        f'<div class="setting" style="width: 640px" data-logs="{state}"><div class="setting-name"><span>Logs</span><span class="help">'
        '<button class="help-glyph" type="button" aria-label="Help: Logs" aria-describedby="tip-logs">?</button>'
        f'<span class="tip" role="tooltip" id="tip-logs">{tip}</span></span></div>'
        f'<div class="setting-control">{path or log_path()}<button class="btn" type="button"{open_name}>Open</button>{export}</div></div>'
    )


MARK_OK = f'<span class="mark" role="img" aria-label="OK">{SYMBOL}</span>'


def press_row(state: str = "saved", mark: str = MARK_OK, word: str = "Saved", time: str = "21:28:41") -> str:
    """The row of the last press: fn8 saved a clip."""
    time_html = f"<span data-content>{time}</span>" if time else ""
    return (
        f'<div class="setting" style="width: 640px" data-press="{state}"><div class="setting-name"><span>Last F8</span></div>'
        f'<div class="setting-control">{mark}<span>{word}</span>{time_html}</div></div>'
    )


LOGS_LONG = log_path(LOG_PATH_SHORT, LOG_PATH_LONG, LOG_SPOKEN)

# (name, body of the page, text that the report must contain). The first page is good: it must have no problem.
PAGE_CASES: list[tuple[str, str, str | None]] = [
    (
        "a good page",
        '<p>Fits · 18.4/20 MB…</p><div class="thumb" style="width: 160px"><div class="footage footage--valorant"></div></div>'
        '<p data-content>A clip title of the user that has more than six words</p>'
        f'<p><span class="label">Size limit</span> {GOOD_HELP}</p>'
        f'<button class="icon-btn" type="button" aria-label="More">{SYMBOL}</button><button class="btn" type="button">Save copy<span class="hint">Ctrl+S</span></button>'
        + GOOD_LANE
        + GOOD_LANE.replace("Game", "Mic").replace('aria-pressed="false"', 'aria-pressed="true"')
        + game_list(),
        None,
    ),
    ("a sentence of 9 words on a screen", "<p>fn8 keeps this much of the game in memory.</p>", "has 9 words, the limit is 6"),
    ("a label of 4 words", '<span class="label">Size limit of clips</span>', "the label 'Size limit of clips' has 4 words"),
    ("a button of 3 words", '<button class="btn" type="button">Export and copy</button>', "the button 'Export and copy' has 3 words"),
    ("a sentence with data-doc on a screen", "<p data-doc>fn8 keeps this much of the game in memory.</p>", "data-doc is permitted on a sheet only"),
    (
        "a tooltip that is always visible",
        '<span class="help"><button class="help-glyph" type="button" aria-label="Help" aria-describedby="t1">?</button>'
        '<span class="tip" role="tooltip" id="t1" style="display: block">Short text.</span></span>',
        "the tooltip is visible by default",
    ),
    (
        "a tooltip that does not show on keyboard focus",
        '<span class="help"><span class="tip" role="tooltip" id="t1">Short text.</span>'
        '<button class="help-glyph" type="button" aria-label="Help" aria-describedby="t1" style="pointer-events: none">?</button></span>',
        "the tooltip does not show on keyboard focus",
    ),
    (
        "a help glyph that does not take the keyboard focus",
        '<span class="help"><span class="help-glyph" aria-label="Help" aria-describedby="t1">?</span>'
        '<span class="tip" role="tooltip" id="t1">Short text.</span></span>',
        "is not reachable by keyboard",
    ),
    ("a help glyph with no tooltip", '<span class="help"><button class="help-glyph" type="button" aria-label="Help">?</button></span>', "aria-describedby does not give"),
    (
        "a help glyph with no aria-label",
        '<span class="help"><button class="help-glyph" type="button" aria-describedby="t1">?</button><span class="tip" role="tooltip" id="t1">Short text.</span></span>',
        "the help glyph has no aria-label",
    ),
    (
        "a tooltip of 2 sentences",
        '<span class="help"><button class="help-glyph" type="button" aria-label="Help" aria-describedby="t1">?</button>'
        '<span class="tip" role="tooltip" id="t1">The first sentence. The second sentence.</span></span>',
        "in 2 sentences",
    ),
    (
        "a tooltip that a container cuts off",
        '<div style="width: 40px; height: 20px; overflow: hidden"><span class="help"><button class="help-glyph" type="button" aria-label="Help" aria-describedby="t1">?</button>'
        '<span class="tip" role="tooltip" id="t1">Short text.</span></span></div>',
        "the open tooltip is cut off",
    ),
    ("a symbol button with no aria-label", f'<button class="icon-btn" type="button">{SYMBOL}</button>', "a button with no word has no aria-label"),
    ("a symbol button with only a key hint", f'<button class="icon-btn" type="button">{SYMBOL}<span class="hint">Del</span></button>', "a button with no word has no aria-label"),
    ("a waveform lane with no accessible name", GOOD_LANE.replace(' aria-label="Game track"', ""), "a waveform lane has no accessible name"),
    ("a waveform with no accessible name", GOOD_LANE.replace(' aria-label="Game waveform"', ""), "the waveform has no accessible name"),
    ("a mute toggle with no pressed state", GOOD_LANE.replace(' aria-pressed="false"', ""), "the mute toggle has no pressed state"),
    ("a mute toggle that is not a button", GOOD_LANE.replace("<button", "<span").replace("</button>", "</span>").replace(' type="button"', ' role="button"'), "the mute toggle is not a button"),
    ("a lane with no mute toggle", GOOD_LANE.replace('class="lane-mute"', 'class="icon-btn"'), "a lane must have 1 mute toggle"),
    (
        "a muted lane that looks like a lane with sound",
        GOOD_LANE.replace('aria-pressed="false"', 'aria-pressed="true"').replace('class="wave-rms"', 'class="wave-rms" style="display: inline"'),
        "the waveform does not show the mute state",
    ),
    ("an index of 40 games that scrolls", game_list(rows=38), None),
    ("a game with no accessible name", game_list(GOOD_GAME.replace(' aria-label="Hades II, Steam"', "")), "the game has no accessible name"),
    (
        "a game with an accessible name that is not its name",
        game_list(GOOD_GAME.replace('aria-label="Hades II, Steam"', 'aria-label="Game 1"')),
        "does not contain the name of the game",
    ),
    ("a game switch with no state", game_list(GOOD_GAME.replace(' aria-checked="true"', "")), "the switch has no state"),
    ("a game switch that does not name the game", game_list(GOOD_GAME.replace('aria-label="Record Hades II"', 'aria-label="Record"')), "does not name the game"),
    (
        "a game switch that is not a button",
        game_list(GOOD_GAME.replace('<button class="game-toggle" type="button"', '<span class="game-toggle"').replace("</button>", "</span>")),
        "the switch is not a button",
    ),
    ("a game with no switch", game_list(GOOD_GAME.replace('class="game-toggle"', 'class="btn"')), "a game must have 1 switch, this game has 0"),
    (
        "a game that is off and looks on",
        "<style>.bad .switch-cell--off { font-weight: 400 !important; } .bad .switch-cell--on { font-weight: 700 !important; }</style>"
        + game_list(GOOD_GAME.replace('class="game-toggle"', 'class="game-toggle bad"').replace('aria-checked="true"', 'aria-checked="false"')),
        "the look of the switch does not show its state (off)",
    ),
    ("an index of 40 games that does not scroll", game_list(style=' style="overflow: visible"', rows=38), "the game list does not scroll"),
    ("an index of 40 games that makes the page higher", game_list(style=' style="flex: none"', rows=38), "the list must scroll, not the page"),
    ("an export queue with a job that runs and a job that is done", queue(), None),
    ("a job with no state", queue(JOB_RUNNING.replace(' data-state="running"', "")), "the job has no state"),
    (
        "a job with an accessible name that is not its clip",
        queue(JOB_RUNNING.replace('aria-label="Clip A, Fit 20 MB, running, 62%"', 'aria-label="Job 1, running"')),
        "does not contain the name and the state of the job",
    ),
    ("a job that runs and has the mark of a done job", queue(JOB_RUNNING.replace('aria-label="Running"', 'aria-label="OK"')), "the mark does not show the state (running)"),
    ("a job that runs and has no progress bar", queue(JOB_RUNNING.replace(' role="progressbar"', "")), "only a job that runs has a progress bar"),
    ("a progress bar that shows 20% for a value of 62", queue(JOB_RUNNING.replace("width: 62%", "width: 20%")), "the progress bar shows 20% and its value is 62"),
    ("a Cancel button that does not name the clip", queue(JOB_RUNNING.replace('aria-label="Cancel Clip A"', 'aria-label="Cancel"')), "is not a button that names the clip"),
    (
        "a done job with a Cancel button",
        queue(second=JOB_DONE.replace("</div></li>", f'<button class="icon-btn job-cancel" type="button" aria-label="Cancel Clip B">{SYMBOL}</button></div></li>')),
        "a finished job has none",
    ),
    ("a Queue button that says closed while the queue is open", queue(expanded="false"), "aria-expanded is false, and the queue is open"),
    ("a Queue button with a count of 3 for 1 job that runs", queue(count="3"), "the Queue button shows 3 jobs, and 1 jobs run or wait"),
    ("a queue that is not inside the window", queue(style=' style="right: -300px"'), "the queue is not inside the window"),
    ("an editor with edits that are not saved, an edited card, and the 2 kinds of a job", versions() + EDITED_CARD + queue(JOB_NEW_RUNNING, JOB_SAVE_DONE), None),
    (
        "a Saved button, the pencil on the header badge, and Original on",
        versions(SAVE_SAVED, BADGE_EDITED, COPY_BUTTON.replace('data-copies="save"', 'data-copies="edited"'), ORIGINAL_BUTTON.replace(" disabled", "")),
        None,
    ),
    ("a pencil on a size badge with no word for a screen reader", BADGE_EDITED.replace("Edited, fits: ", "Fits: "), "the hidden word 'Edited' do not agree (a pencil)"),
    ("a card that says edited and has no pencil", EDITED_CARD.replace(BADGE_EDITED, BADGE_PLAIN), "the pencil of the size badge do not agree (no pencil)"),
    ("a Save button with no state", versions(SAVE_BUTTON.replace(' data-state="save"', "")), "the Save button has no state"),
    (
        "a Saved button that is still the primary button",
        versions(SAVE_BUTTON.replace('data-state="save"', 'data-state="saved"'), BADGE_EDITED, COPY_BUTTON.replace('data-copies="save"', 'data-copies="edited"'), ORIGINAL_BUTTON.replace(" disabled", "")),
        "only Save with edits that are not saved is the primary button",
    ),
    ("an Original button that is on for a clip with no edited version", versions(original=ORIGINAL_BUTTON.replace(" disabled", "")), "Original is on, and the clip has no edited version"),
    ("an Original button that is off for a clip with an edited version", versions(badge=BADGE_EDITED), "Original is off, and the clip has an edited version"),
    ("a Saved button with no pencil on the header badge", versions(SAVE_SAVED, copy=COPY_BUTTON.replace('data-copies="save"', 'data-copies="edited"')), "the size badge of the header has no pencil"),
    (
        "a Save button with nothing to save for a clip with an edited version",
        versions(SAVE_BUTTON.replace('data-state="save"', 'data-state="none" disabled'), BADGE_EDITED, COPY_BUTTON.replace('data-copies="save"', 'data-copies="original"').replace(SYMBOL, ""), ORIGINAL_BUTTON.replace(" disabled", "")),
        "the button has nothing to save, and the clip has an edited version",
    ),
    (
        "a Copy button that says original while edits are not saved",
        versions(copy=COPY_BUTTON.replace('data-copies="save"', 'data-copies="original"').replace(SYMBOL, "")),
        "Copy says 'original', and the state of Save (save) needs 'save'",
    ),
    (
        "a Copy button with a pencil for the original",
        versions(SAVE_BUTTON.replace('data-state="save"', 'data-state="none" disabled'), copy=COPY_BUTTON.replace('data-copies="save"', 'data-copies="original"')),
        "the pencil of Copy shows only when Copy gives the edited clip",
    ),
    ("a Copy button that waits with no Save job", versions(copy=COPY_BUTTON.replace("<button", '<button aria-busy="true"')), "Copy waits for a Save job, and Save is not queued or running"),
    ("a Save meter that shows 20% for 62%", versions(SAVE_RUNNING.replace("width: 62%", "width: 20%")), "the meter of Save shows 20% and its name says 62%"),
    (
        "2 good top bars: fn8 waits for a game, and On records the desktop",
        buffer_bar() + buffer_bar(RECORDS_DESKTOP, "On", tag=True, full="Buffering: the desktop, 30 s, 20 MB", describes="status-b", status_id="status-b"),
        None,
    ),
    ("a status that says Auto next to the selected cell Off", buffer_bar(mode="Off"), "the status says Auto, and the selected cell is off"),
    (
        "a status that says Off next to the selected cell Auto",
        buffer_bar(' data-state="off"', full="Off. The buffer stays off until you select Auto or On."),
        "the status says Off, and the selected cell is Auto",
    ),
    ("a buffer that records with the cell Off selected", buffer_bar(RECORDS_GAME, "Off", full="Buffering: Valorant, 30 s, 20 MB"), "the buffer records, and the selected cell is Off"),
    ("2 selected cells", buffer_bar(cells=buffer_cells(selected=("Auto", "On"))), "1 cell is selected, and it is the mode of the group"),
    ("a selected cell that is not the mode of the group", buffer_bar(cells=buffer_cells("Auto", selected=("On",))), "1 cell is selected, and it is the mode of the group"),
    ("a Buffer group with 2 cells", buffer_bar(cells=buffer_cells(words=("Auto", "On"))), "the Buffer cells are not a group of the 3 cells Off, Auto and On"),
    ("a status with no state next to the Buffer cells", buffer_bar(""), "the status has no state"),
    ("a status that records with no source", buffer_bar(' data-state="buffering"', full="Buffering: 30 s, 20 MB"), "a status that records has a source"),
    (
        "a game status with the tag Desktop",
        buffer_bar(RECORDS_GAME, tag=True, full="Buffering: Valorant, 30 s, 20 MB"),
        "only a buffer that records the desktop has the tag Desktop (game, a tag)",
    ),
    (
        "a desktop status with no tag",
        buffer_bar(RECORDS_DESKTOP, full="Buffering: the desktop, 30 s, 20 MB"),
        "only a buffer that records the desktop has the tag Desktop (desktop, no tag)",
    ),
    ("an Auto status whose name says Off", buffer_bar(full="Off. Starts when a game has focus."), "the name of the status does not say Auto"),
    ("Buffer cells that do not point to the status", buffer_bar(describes="status-none"), "the Buffer cells do not point to the status"),
    ("a Buffer cell with no title", buffer_bar(cells=buffer_cells().replace(' title="Select Off"', "")), "a cell does not say what its mode does"),
    (
        "a selected cell that looks as the other cells",
        "<style>.bad .segment { background: transparent !important; }</style>"
        + buffer_bar(cells=buffer_cells().replace('class="inline-control buffer-mode"', 'class="inline-control buffer-mode bad"')),
        "the look of the cells does not show the selected cell",
    ),
    ("a Save as new job with no tag", queue(JOB_NEW_RUNNING.replace('<span class="kind-tag">New</span>', ""), JOB_SAVE_DONE), "only a Save as new job has the tag New (new)"),
    ("a done Save job with no pencil on its size badge", queue(JOB_NEW_RUNNING, JOB_SAVE_DONE.replace(BADGE_EDITED, BADGE_PLAIN)), "the size badge of a done Save has the pencil"),
    ("a Save job with a name that says Save as new", queue(JOB_NEW_RUNNING, JOB_SAVE_DONE.replace("Clip B, Save,", "Clip B, Save as new,")), "the accessible name does not say Save"),
    ("an editor with subtitles, a job state, the 2 rows of the settings and a subtitles job", sub_editor() + SUB_JOB + model_rows() + queue(JOB_SUBTITLES), None),
    ("a color swatch of 40 px", palette(first=SWATCH_YELLOW.replace('class="sub-swatch"', 'class="sub-swatch" style="width: 40px"')), "the limit is 24 x 24 px"),
    ("a color swatch with a hue outside a palette", f"<div>{SWATCH_YELLOW}</div>", "background-color rgb(255, 230, 0) has a hue"),
    (
        "a color swatch with a yellow frame",
        palette(first=SWATCH_YELLOW.replace('class="sub-swatch"', 'class="sub-swatch" style="border-color: #ffe600"')),
        "border-top-color rgb(255, 230, 0) has a hue",
    ),
    ("a color swatch with no name", palette(first=SWATCH_YELLOW.replace(' aria-label="Yellow"', "")), "is not a button with role"),
    ("a palette with 2 checked swatches", palette(second=SWATCH_WHITE.replace('aria-checked="false"', 'aria-checked="true"')), "2 swatches are checked"),
    ("a palette that is off with a swatch that takes a click", palette(attrs=' aria-disabled="true"'), "the palette is off"),
    ("2 subtitle lines that overlap in time", sub_lane(SUB_BARS.replace("left: 30%", "left: 15%")), "2 lines overlap in time"),
    ("a subtitle lane with a wrong count", sub_lane(count="3"), "the head shows 3, and the lane has 2 lines"),
    ("a selected subtitle line with no ends", sub_lane(ends=""), "the selected line must have 2 ends"),
    ("a subtitle lane with no accessible name", sub_lane().replace(' aria-label="Subtitles"', ""), "the subtitle lane has no accessible name"),
    ("Word pop with 4 words", picture(POP_WORDS + " <span>shot</span>"), "(4 words, 1 current)"),
    ("Word pop with no current word", picture(POP_WORDS.replace(' class="is-now"', "")), "(3 words, 0 current)"),
    ("the style Line with more than 2 rows", picture("he is low, he is one shot, " * 4, "line", "92%"), "rows, the limit is 2"),
    ("subtitles below the picture", picture(top="130%"), "the subtitles are not inside the picture"),
    ("subtitles with no style", picture(style=""), "the subtitles have no style"),
    ("a Subtitles panel while the tab Export is selected", sub_editor(tab="Export"), "and the selected tab is 'Export'"),
    (
        "a list with a selected line that the lane does not select",
        sub_editor(rows=SUB_ROWS.replace('aria-selected="true"', 'aria-selected="false"').replace('aria-selected="false"', 'aria-selected="true"', 1)),
        "line 1 is selected in the list, and line 2 in the lane",
    ),
    ("a list with 1 line for a lane with 2 lines", sub_editor(rows=SUB_ROWS.split("</li>")[0] + "</li>"), "the list has 1 lines, and the lane has 2"),
    (
        "a picture in the style Line while the panel says Word pop",
        sub_editor(shown=picture("he is low", "line", "92%")),
        "the panel says Word pop M, and the picture shows line M",
    ),
    (
        "the palette Highlight on for the style Line",
        sub_editor(style="Line", shown=picture("he is low", "line", "92%")),
        "the palette Highlight is on only for Word pop (Line)",
    ),
    ("a job state whose bar shows 20% for 62%", SUB_JOB.replace("width: 62%", "width: 20%"), "the progress bar shows 20%, its value is 62"),
    ("a job state whose figure says 50% for 62%", SUB_JOB.replace(">62%<", ">50%<"), "the figure says 50%"),
    ("a job state that waits and has a progress bar", SUB_JOB.replace('data-state="running"', 'data-state="queued"'), "only a download or a job that runs has a progress bar"),
    ("Auto subtitles on with no model", model_rows("none", "Download"), "Auto subtitles must be off and disabled until the model is ready"),
    ("a row Model with Remove and no model", model_rows("none", "Remove", " disabled"), "the row Model must have the 1 button Download"),
    (
        "a subtitles job with a size badge",
        queue(JOB_SUBTITLES.replace('<div class="job-end">', f'<div class="job-end">{BADGE_PLAIN}')),
        "a subtitles job makes no clip",
    ),
    ("a subtitles job whose name does not say its target", queue(JOB_SUBTITLES.replace("Clip A, Auto subtitles", "Clip A, Fit 20 MB")), "is not in the accessible name"),
    ("a job of an unknown kind", queue(JOB_SUBTITLES.replace('data-kind="subtitles"', 'data-kind="text"')), "the kind of the job is 'text'"),
    ("the rows Logs and Last F8 at rest", logs_row() + press_row(), None),
    ("the row Logs while the export runs, with a long path, and no press", logs_row("running", LOGS_LONG, EXPORT_BUSY) + press_row("none", "", "None", ""), None),
    ("a path of 52 characters in the row Logs", logs_row(path=log_path(LOG_PATH_LONG, LOG_PATH_LONG)), "the path shows 52 characters, the limit is 48"),
    (
        "a long path that is cut at its end",
        logs_row(path=log_path(LOG_PATH_LONG[:47] + "…", LOG_PATH_LONG, LOG_SPOKEN)),
        f"and the rule gives '{LOG_PATH_SHORT}'",
    ),
    ("a short path with no whole path for a screen reader", logs_row(path=log_path(LOG_PATH_SHORT, LOG_PATH_LONG)), "a short path has no whole path for a screen reader"),
    ("a path with no title", logs_row(path=log_path(title="")), "the path has no title with the whole path"),
    ("a path that the row cuts off", logs_row(path=log_path(style="max-width: 120px")), "the row cuts off the path at its end"),
    ("a row Logs with no Open button", logs_row().replace('<button class="btn" type="button" aria-label="Open log folder">Open</button>', ""), "the row has the 2 buttons Open and Export (1 buttons)"),
    ("an Open button of the row Logs with no name", logs_row(open_name=""), "the button Open has the name 'Open log folder'"),
    ("an export that runs with a button that reads Export", logs_row("running"), "is busy only while the export runs ('Export', busy: false)"),
    ("a busy Export button while no export runs", logs_row(export=EXPORT_BUSY), "is busy only while the export runs ('Exporting', busy: true)"),
    ("a busy Export button that is disabled", logs_row("running", export=EXPORT_BUSY.replace('aria-disabled="true"', "disabled")), "aria-disabled, not disabled"),
    (
        "a busy Export button with the look of a button at rest",
        logs_row("running", export=EXPORT_BUSY.replace('type="button"', 'type="button" style="background: var(--control)"')),
        "a busy button must look different",
    ),
    ("a tooltip of Logs that does not name the PC name", logs_row(tip="fn8 replaces your user name in the zip."), "replaces the user name and the PC name"),
    ("a row Logs with an unknown state", logs_row("done"), "the row Logs has no state"),
    ("a saved press with the mark of a failure", press_row(mark=MARK_OK.replace('aria-label="OK"', 'aria-label="Failed"')), "the mark of this result is 'OK' ('Failed')"),
    ("a press with no time", press_row(time=""), "a press has 1 time of the form 21:28:41"),
    ("a press with a time that has no seconds", press_row(time="21:28"), "a press has 1 time of the form 21:28:41"),
    ("no press with a time", press_row("none", "", "None"), "a state with no press has none ('21:28:41')"),
    ("a press with the word of a different result", press_row("no-frames", MARK_OK.replace('aria-label="OK"', 'aria-label="Failed"')), "the result reads 'No frames' ('Saved')"),
    ("a row of the last press with an unknown state", press_row("pressed"), "the row of the last press has no state"),
    ("a 2 px radius on an element", '<div style="width: 40px; height: 40px; border-radius: 2px"></div>', "radius:"),
    ("a 2 px radius in a hover rule", "<style>.bad:hover { border-top-left-radius: 2px; }</style><p class=\"bad\">text</p>", "radius: rule"),
    ("a 2 px radius on a scroll bar thumb", "<style>.bad::-webkit-scrollbar-thumb { border-radius: 2px; }</style><p class=\"bad\">text</p>", "radius: rule"),
    ("an SVG rectangle with rx", '<svg width="16" height="16" viewBox="0 0 16 16"><rect width="8" height="8" rx="2"/></svg>', 'rx="2"'),
    ("an SVG circle", '<svg width="16" height="16" viewBox="0 0 16 16"><circle cx="8" cy="8" r="4"/></svg>', "round shape"),
    ("an SVG path with a curve", '<svg width="16" height="16" viewBox="0 0 16 16"><path d="M2 2 C4 4 6 6 8 8 Z"/></svg>', "curve"),
    ("a blue text color", '<p style="color: #3b82f6">text</p>', "color rgb(59, 130, 246) has a hue"),
    ("a blue border", '<p style="border: 1px solid #3b82f6">text</p>', "border-top-color rgb(59, 130, 246) has a hue"),
    ("a blue outline", '<p style="outline: 2px solid #3b82f6">text</p>', "outline-color rgb(59, 130, 246) has a hue"),
    ("a blue background", '<p style="background: #3b82f6">text</p>', "background-color rgb(59, 130, 246) has a hue"),
    ("a blue gradient", '<p style="background-image: linear-gradient(#3b82f6, #000000)">text</p>', "background-image rgb(59, 130, 246) has a hue"),
    ("a blue SVG fill", '<svg width="16" height="16" viewBox="0 0 16 16"><path fill="#3b82f6" d="M0 0H8V8H0Z"/></svg>', "fill rgb(59, 130, 246) has a hue"),
    ("a blue SVG stroke", '<svg width="16" height="16" viewBox="0 0 16 16"><path fill="none" stroke="#3b82f6" d="M0 0H8V8H0Z"/></svg>', "stroke rgb(59, 130, 246) has a hue"),
    ("a blue color in a hover rule", "<style>.bad:hover { color: #3b82f6; }</style><p class=\"bad\">text</p>", "color: rule '.bad:hover'"),
    ("a named color in a focus rule", "<style>.bad:focus { outline-color: red; }</style><p class=\"bad\">text</p>", "color: rule '.bad:focus'"),
    ("a blue selection color", "<style>.bad::selection { background: #3b82f6; }</style><p class=\"bad\">text</p>", "color: rule '.bad::selection'"),
    ("an oklch color", '<p style="color: oklch(0.7 0.2 250)">text</p>', "The check reads rgb() only"),
    ("a picture with a hue outside a game picture", f'<img alt="" width="32" height="32" src="{RED_IMAGE}">', "pixels with a hue"),
    ("a game picture outside a thumbnail", '<div class="footage footage--valorant" style="width: 60px; height: 40px"></div>', "a game picture is permitted only"),
    ("content wider than the window", '<div style="width: 1400px; height: 10px"></div>', "overflow: the page is"),
    ("a status bar with too much content", f'<footer class="statusbar"><span>{"fn8 " * 400}</span></footer>', 'overflow: <footer class="statusbar">'),
    ("a console error", '<script>console.error("boom")</script>', "console error: boom"),
    ("a script error", "<script>missingFunction()</script>", "script error"),
    ("a missing file", '<img alt="" src="missing.png">', "missing file"),
    ("a character that the fonts do not contain", "<p>★ Favorite</p>", "character: '★'"),
    ("a font that is not monospace", '<p style="font-family: Arial">text</p>', "font:"),
]


# ---- Highlights (spec section 20): the parts that pass the highlights check. A case below changes one thing in them.

NO_OVERFLOW_X += ", .list-tabs, .list-tab, .thumb-end, .highlight-state, .highlight-game, .cap-meter"

KEEP_BUTTON = '<button class="btn keep-btn" type="button">Keep</button>'
STAR_CELL = f'<button class="thumb-cell thumb-fav" type="button" aria-label="Favorite" aria-pressed="false">{SYMBOL}</button>'
EXPIRES_CELL = '<span class="thumb-cell thumb-expires">Expires next</span>'


def highlight_card(label: str = "3 kills", name: str = "Valorant, 3 kills, 30 seconds, 18.6 of 20 megabytes", cls: str = "", cells: str = "", foot: str = KEEP_BUTTON) -> str:
    """A card of the list Highlights. `cells`: more cells on the picture. `foot`: the main button."""
    return (
        f'<article class="clip-card{cls}" tabindex="0" aria-label="{name}" style="width: 251px"><div class="thumb">'
        f'<div class="footage footage--valorant"></div>{cells}<span class="thumb-end"><span class="thumb-cell thumb-highlight">{label}</span>'
        f'<span class="thumb-cell thumb-length" data-content>0:30</span></span></div><div class="card-foot">{BADGE_PLAIN}{foot}</div></article>'
    )


EXPIRING_CARD = highlight_card(name="Valorant, 3 kills, 30 seconds, 18.6 of 20 megabytes, expires next", cls=" is-expiring", cells=EXPIRES_CELL)


def cap_meter(width: int = 30, value: int = 30, figure: str = "3.0/10 GB") -> str:
    return (
        f'<div class="storage cap-meter"><span class="label">Cap</span><span data-content>{figure}</span>'
        f'<div class="progress" role="progressbar" aria-label="Highlights" aria-valuenow="{value}" aria-valuemin="0" aria-valuemax="100">'
        f'<div class="progress-fill" style="width: {width}%"></div></div></div>'
    )


def highlight_library(cards: str = "", tabs: tuple[str, str] = ("false", "true"), tool: str = "", meter: str = "", count: str = "3") -> str:
    """The library with the list Highlights. `tabs`: aria-selected of the tabs Clips and Highlights. `tool`: a toolbar. `count`: the count of each tab."""
    cells = "".join(
        f'<button class="list-tab" type="button" role="tab" aria-selected="{state}">{name}<span class="nav-count" data-content>{count}</span></button>'
        for name, state in zip(("Clips", "Highlights"), tabs)
    )
    return (
        f'<div class="library-body" style="flex: none; height: 280px"><aside class="sidebar"><div class="list-tabs" role="tablist" aria-label="Lists">{cells}</div>'
        f'{meter or cap_meter()}</aside><section class="library-main" aria-label="Highlights" data-list="highlights">{tool}'
        f'<div class="clip-scroll"><div class="clip-grid">{cards or highlight_card()}</div></div></section></div>'
    )


def expires_toolbar(count: int = 1, pressed: str = "true") -> str:
    return (
        '<div class="toolbar" role="toolbar" aria-label="Highlights">'
        f'<button class="btn expires-btn" type="button" aria-pressed="{pressed}">Expires next<span data-content>{count}</span></button></div>'
    )


HIGHLIGHT_GAME = (
    f'<li class="game highlight-game" data-detect="watching" aria-label="Valorant, watching"><span class="highlight-now">{SYMBOL}</span>'
    f'<span class="game-name" data-content>Valorant</span><span class="highlight-state"><span class="mark" role="img" aria-label="OK">{SYMBOL}</span>'
    f'<span>Watching</span></span><button class="game-toggle" type="button" role="switch" aria-checked="true" aria-label="Highlights in Valorant">{SWITCH_CELLS}</button></li>'
)
HIGHLIGHT_GAME_READY = (
    '<li class="game highlight-game" data-detect="ready" aria-label="Overwatch 2, ready"><span class="highlight-now"></span>'
    '<span class="game-name" data-content>Overwatch 2</span><span class="highlight-state"><span>Ready</span></span>'
    f'<button class="game-toggle" type="button" role="switch" aria-checked="true" aria-label="Highlights in Overwatch 2">{SWITCH_CELLS}</button></li>'
)
HIGHLIGHT_KIND_ROWS = "".join(
    f'<div class="setting" data-highlight-kind><div class="setting-name"><span>{name}</span></div></div>' for name in ("Kill", "Multi-kill", "Ace", "Clutch", "Death")
)


def highlights_section(state: str = "on", checked: str = " checked", kinds: str = HIGHLIGHT_KIND_ROWS, games: str = HIGHLIGHT_GAME + HIGHLIGHT_GAME_READY) -> str:
    """Settings > Highlights: the row Save highlights, the rows of the highlights, the list of the games."""
    listing = f'<ul class="game-list highlight-games" aria-label="Games with highlights">{games}</ul>' if games else ""
    return (
        f'<section style="width: 640px"><div class="setting" data-highlights="{state}"><div class="setting-name"><span>Save highlights</span></div>'
        f'<div class="setting-control"><label class="switch"><input class="visually-hidden" type="checkbox" role="switch" aria-label="Save highlights"{checked}>'
        f"{SWITCH_CELLS}</label></div></div>{kinds}{listing}</section>"
    )


HIGHLIGHT_SIGN = '<span class="highlight-tag" data-detect="watching">Highlights</span>'
HIGHLIGHT_SIGN_LOST = f'<span class="mark mark--mid" role="img" aria-label="Warning">{SYMBOL}</span><span class="highlight-tag" data-detect="lost">No detection</span>'


def highlight_status(state: str = RECORDS_GAME, full: str = "Buffering: Valorant, 30 s, 20 MB, highlights on", sign: str = HIGHLIGHT_SIGN) -> str:
    """A top bar of spec section 17 with the sign of the highlights at the end of the recorder status."""
    return (
        f'<header class="topbar"><div class="status" id="status-m"{state} role="status" aria-label="{full}">{SYMBOL}<span data-content>30 s</span>{sign}</div>'
        f'{buffer_cells("Auto", "status-m")}</header>'
    )


HIGHLIGHT_LINE = '<div class="highlight-line" style="left: 50%"></div>'
MARK_KILL = f'<button class="highlight-mark" type="button" data-kind="kill" style="left: 50%" aria-label="Kill at 0:15.0">{SYMBOL}</button>'
MARK_ACE = f'<button class="highlight-mark" type="button" data-kind="ace" style="left: 80%" aria-label="Ace at 0:24.0">{SYMBOL}<span>Ace</span></button>'


def highlight_lane(marks: str = MARK_KILL + MARK_ACE, count: str = "2", lines: int = 2) -> str:
    """A timeline with the highlights lane only: a kill at 0:15.0 and an ace at 0:24.0 in a clip of 30 s."""
    return (
        '<div class="timeline timeline--highlights" style="--seconds: 30; width: 696px">'
        '<div class="tl-row tl-row--highlights" role="group" aria-label="Highlights"><div class="tl-head"><span class="label">Highlights</span>'
        f'<span class="tl-head-data" data-content>{count}</span></div><div class="tl-body">{marks}</div></div>'
        f'<div class="tl-over">{HIGHLIGHT_LINE * lines}</div></div>'
    )


PAGE_CASES += [
    (
        "a good page with highlights",
        highlight_library(highlight_card() + EXPIRING_CARD) + highlights_section() + highlight_status() + highlight_lane(),
        None,
    ),
    ("a good list in which Expires next is pressed", highlight_library(EXPIRING_CARD, tool=expires_toolbar()), None),
    ("a good top bar with the tag NO DETECTION", highlight_status(full="Buffering: Valorant, 30 s, 20 MB, no highlight detection", sign=HIGHLIGHT_SIGN_LOST), None),
    ("a good section Highlights that is off", highlights_section("off", "", "", ""), None),
    ("good tabs with counts of 4 digits", highlight_library(count="1204"), None),
    ("a label of 1 kills", highlight_library(highlight_card("1 kills", "Valorant, 1 kills, 30 seconds, 18.6 of 20 megabytes")), "the label '1 kills' is not Kill"),
    ("a card whose name does not have its label", highlight_library(highlight_card(name="Valorant, 30 seconds, 18.6 of 20 megabytes")), "does not have the label '3 kills'"),
    ("a card of the list Highlights with no Keep button", highlight_library(highlight_card(foot='<button class="btn" type="button">Copy</button>')), "must have 1 Keep button"),
    ("a card of the list Highlights with a star", highlight_library(highlight_card(cells=STAR_CELL)), "a clip of the list Highlights has a star"),
    ("the cell Expires next on a card with no dashed frame", highlight_library(highlight_card(cells=EXPIRES_CELL)), "the dashed frame and the accessible name do not agree"),
    ("Expires next pressed with the count 2 for 1 clip", highlight_library(EXPIRING_CARD, tool=expires_toolbar(2)), "Expires next is pressed with the count 2"),
    ("2 selected tabs of the library", highlight_library(tabs=("true", "true")), "2 selected"),
    ("the tab Clips selected while the list Highlights shows", highlight_library(tabs=("true", "false")), "the tab Clips is selected, and the list 'highlights' shows"),
    ("a cap meter whose bar shows 60% for 30%", highlight_library(meter=cap_meter(60)), "the bar shows 60%, its value is 30"),
    ("a cap meter whose figure is 60% for 30%", highlight_library(meter=cap_meter(figure="6.0/10 GB")), "the figure is 60% of the cap"),
    (
        "a game that fn8 watches with a warning mark",
        highlights_section(games=HIGHLIGHT_GAME.replace('aria-label="OK"', 'aria-label="Warning"')),
        "the mark does not show the state (watching",
    ),
    (
        "a game that does not record with the symbol of Buffering",
        highlights_section(games=HIGHLIGHT_GAME_READY.replace('<span class="highlight-now"></span>', f'<span class="highlight-now">{SYMBOL}</span>')),
        "only the game that records now has the symbol of Buffering (ready)",
    ),
    (
        "a game with no detector and a switch that takes a click",
        highlights_section(games=HIGHLIGHT_GAME.replace('data-detect="watching"', 'data-detect="unsupported"').replace('aria-label="OK"', 'aria-label="Info"')),
        "a game with no detector must have a switch that is off and disabled",
    ),
    ("2 games that record now", highlights_section(games=HIGHLIGHT_GAME + HIGHLIGHT_GAME.replace("Valorant", "Overwatch 2")), "2 games record now"),
    ("Save highlights off with the rows of the highlights", highlights_section("off", ""), "Save highlights is off, and the section shows 5 highlights and 2 games"),
    ("Save highlights on with 4 highlights", highlights_section(kinds=HIGHLIGHT_KIND_ROWS.split("</div></div>", 1)[1]), "the section shows 4 highlights"),
    ("Save highlights with a switch that disagrees", highlights_section("on", ""), "that agrees with its switch"),
    (
        "the tag HIGHLIGHTS while fn8 waits for a game",
        highlight_status(' data-state="auto"', "Auto. The buffer starts when a game has focus."),
        "the sign of the highlights shows only while a game records",
    ),
    ("the tag NO DETECTION with no warning mark", highlight_status(full="Buffering: Valorant, 30 s, 20 MB, no highlight detection", sign=HIGHLIGHT_SIGN.replace("watching", "lost")), "the tag NO DETECTION has the warning mark"),
    ("the tag HIGHLIGHTS with a status name that does not say it", highlight_status(full="Buffering: Valorant, 30 s, 20 MB"), "the name of the status ends with 'highlights on'"),
    ("a highlights lane with a wrong count", highlight_lane(count="3"), "the head shows 3, and the lane has 2 marks"),
    ("a highlights lane with no accessible name", highlight_lane().replace(' aria-label="Highlights"', ""), "the highlights lane has no accessible name"),
    ("a mark with no kind", highlight_lane(MARK_KILL.replace(' data-kind="kill"', "") + MARK_ACE), "is not a button with a kind"),
    ("a mark at the wrong time", highlight_lane(MARK_KILL.replace("left: 50%", "left: 20%") + MARK_ACE), "is not at its time"),
    ("a kill with a word", highlight_lane(MARK_KILL.replace("</button>", "<span>Kill</span></button>") + MARK_ACE), "only an ace and a clutch have their word"),
    ("a highlights lane with 1 line for 2 marks", highlight_lane(lines=1), "the lane has 2 marks and 1 lines to the video"),
    ("tabs with counts of 6 digits", highlight_library(count="120450"), "the tab cuts off its text"),
    (
        "a tag HIGHLIGHTS that cuts off its text",
        highlight_status(sign=HIGHLIGHT_SIGN.replace('data-detect="watching"', 'data-detect="watching" style="width: 40px; overflow: hidden"')),
        "the tag cuts off its text",
    ),
    (
        "a tooltip of the tray with 128 characters",
        f'<table><tr><td data-content data-tray-tip>fn8: buffering {"A" * 76}, 30 s, 20 MB, no highlight detection</td></tr></table>',
        "the tooltip of the tray has 128 characters",
    ),
]

# PC check, buffer health and tray menu (spec section 21): parts that pass the check. A case below changes one thing in them.
PC_MARKS = {"blocks": ("Blocks", " mark--inv"), "may-affect": ("May affect", " mark--mid"), "info": ("Info", "")}
PC_LONG_DETAIL = "Exclusive fullscreen on monitor 2, 2560 x 1440"
PC_CUT_DETAIL = PC_LONG_DETAIL[:29] + "…"  # the rule of section 21.4: the first 29 characters of a detail of more than 30
PC_BUSY = ' aria-busy="true" aria-disabled="true"'
PC_WAIT = f'<span class="mark mark--wait" role="img" aria-label="Waiting">{SYMBOL}</span>'
PC_OPEN = '<button class="btn" type="button" aria-label="Open Windows settings">Open</button>'


def pc_fix(key: str) -> str:
    """The help glyph of a finding. `key` makes the id of its tooltip."""
    return (
        f'<span class="help help--end"><button class="help-glyph" type="button" aria-label="Help: {key}" aria-describedby="tip-pc-{key}">?</button>'
        f'<span class="tip" role="tooltip" id="tip-pc-{key}">Turn it off in the settings of that program.</span></span>'
    )


def pc_text(cls: str, shown: str, title: str | None = None, spoken: bool = True) -> str:
    """The name or the detail of a finding. `title`: the whole text, if the row shows a shorter one."""
    title = shown if title is None else title
    if shown == title:
        return f'<span class="{cls}" title="{title}" data-content>{shown}</span>'
    hidden = f'<span class="visually-hidden">{title}</span>' if spoken else ""
    return f'<span class="{cls}" title="{title}" data-content><span aria-hidden="true">{shown}</span>{hidden}</span>'


def pc_row(key: str = "a", level: str = "blocks", mark: str = "", name: str = "", detail: str = "", fix: str | None = None, buttons: str = "") -> str:
    """One finding of the level Blocks that passes the check. `mark`: the level whose mark the row shows."""
    word, cls = PC_MARKS[mark or level]
    return (
        f'<li class="pc-finding" data-level="{level}"><span class="mark{cls}" role="img" aria-label="{word}">{SYMBOL}</span>'
        f'{name or pc_text("pc-name", "Valorant")}{detail or pc_text("pc-detail", "Runs as administrator")}{pc_fix(key) if fix is None else fix}{buttons}</li>'
    )


PC_ROW_INFO = pc_row("b", "info", name=pc_text("pc-name", "Vanguard"), detail=pc_text("pc-detail", "Anti-cheat"))


def pc_found(rows: str = "", counts: tuple[int, int, int] = (0, 0, 0), state: str = "done", empty: str = "") -> str:
    """The row Found with its list. `counts`: the counts that the row shows for Blocks, May affect and Info."""
    cells = ""
    if state == "done":
        for (level, (word, cls)), count in zip(PC_MARKS.items(), counts):
            cells += (
                f'<span class="pc-level" data-level="{level}" data-count="{count}"><span class="mark{cls}" aria-hidden="true">{SYMBOL}</span>'
                f"<span data-content>{count}</span><span>{word}</span></span>"
            )
    body = f'<ul class="pc-list" aria-label="Findings">{rows}</ul>' if rows else ""
    empty_html = f'<div class="pc-empty" role="status">{SYMBOL}<span>{empty}</span></div>' if empty else ""
    return (
        f'<div class="pc-found" style="width: 640px" data-pc-found="{state}"><div class="game-head"><div class="setting-name"><span>Found</span></div>'
        f'<div class="pc-levels">{cells}</div></div>{body}{empty_html}</div>'
    )


def pc_run(state: str = "idle", word: str = "Run", busy: str = "", time: str = "21:30:04", tip: str = "fn8 checks this PC with no network.") -> str:
    """The row Last run at rest."""
    time_html = f"<span data-content>{time}</span>" if time else ""
    return (
        f'<div class="setting" style="width: 640px" data-pc-run="{state}"><div class="setting-name"><span>Last run</span><span class="help">'
        f'<button class="help-glyph" type="button" aria-label="Help: Last run" aria-describedby="tip-pc-run-{state}">?</button>'
        f'<span class="tip" role="tooltip" id="tip-pc-run-{state}">{tip}</span></span></div>'
        f'<div class="setting-control">{time_html}<button class="btn pc-run" type="button" aria-label="Run PC check"{busy}>{word}</button></div></div>'
    )


def pc_line(rows: str = "", state: str = "done", mark: str = "Blocks", count: str = "1 found", foot: str = "") -> str:
    """The line PC check of the first run with its findings."""
    sub = f'<li class="pc-sub"><ul class="pc-list" aria-label="Findings">{rows}</ul></li>' if rows else ""
    count_html = f'<span class="check-data" data-content>{count}</span>' if count else ""
    return (
        f'<ul class="checks" style="width: 480px"><li class="check" data-pc-line="{state}"><span class="mark" role="img" aria-label="{mark}">{SYMBOL}</span>'
        f'<span class="check-name">PC check</span>{count_html}</li>{sub}</ul>{foot}'
    )


def health_bar(
    attrs: str = ' data-state="buffering" data-source="game" data-health="restarting"',
    inner: str = PC_WAIT + "<span>Restarting</span>",
    full: str = "No video from Valorant for 5 s. fn8 restarts the buffer.",
    mode: str = "On",
    cls: str = "",
) -> str:
    """A top bar whose buffer is on and gets no video: fn8 restarts the buffer."""
    return (
        f'<header class="topbar"><div class="status{cls}" id="status-h"{attrs} role="status" aria-label="{full}">{inner}</div>'
        f'{buffer_cells(mode, "status-h")}</header>'
    )


def tray_menu(state: str = "auto", bullets: tuple[str, ...] = ("Auto",), last: str = "Exit", second: str = "", end: str = "") -> str:
    """The tray menu while fn8 waits for a game. `second`: a line below the title. `end`: a line after the last item."""

    def line(text: str, attrs: str = 'role="menuitem"') -> str:
        return f'<div class="menu-item" {attrs} tabindex="-1"><span data-content>{text}</span></div>'

    gray = 'role="menuitem" aria-disabled="true"'
    radios = "".join(line(text, f'role="menuitemradio" aria-checked="{"true" if text in bullets else "false"}"') for text in ("Off", "Auto", "On"))
    return (
        f'<div class="menu" role="menu" aria-label="Tray menu" data-tray-menu="{state}">{line("fn8", gray)}{line(second, gray) if second else ""}{line("Open fn8")}'
        f'{line("Buffer", gray)}{radios}{line("Settings")}{line("Restart")}{line(last)}{line(end, gray) if end else ""}</div>'
    )


PAGE_CASES += [
    (
        "a good page with a PC check, a buffer that restarts and a tray menu",
        pc_run() + pc_found(pc_row() + PC_ROW_INFO, (1, 0, 1)) + pc_line(pc_row("c")) + health_bar() + tray_menu(second="Highlights: watching Valorant"),
        None,
    ),
    ("a good PC check with nothing found", pc_run("running", "Running", PC_BUSY) + pc_found(empty="Nothing found") + pc_line(mark="OK", count=""), None),
    ("a good PC check before its first result", pc_run("first", "Running", PC_BUSY, "") + pc_found(state="first", empty="Checking") + pc_line(state="running", mark="Waiting", count=""), None),
    (
        "a good finding with a long detail and a button",
        pc_found(pc_row(detail=pc_text("pc-detail", PC_CUT_DETAIL, PC_LONG_DETAIL), buttons=PC_OPEN), (1, 0, 0)),
        None,
    ),
    ("a finding with a name of 23 characters", pc_found(pc_row(name=pc_text("pc-name", "A" * 23)), (1, 0, 0)), ".pc-name shows 23 characters, the limit is 22"),
    (
        "a long detail that is cut 1 character early",
        pc_found(pc_row(detail=pc_text("pc-detail", PC_LONG_DETAIL[:28] + "…", PC_LONG_DETAIL)), (1, 0, 0)),
        f"and the rule gives '{PC_CUT_DETAIL}'",
    ),
    (
        "a short detail with no whole text for a screen reader",
        pc_found(pc_row(detail=pc_text("pc-detail", PC_CUT_DETAIL, PC_LONG_DETAIL, spoken=False)), (1, 0, 0)),
        ".pc-detail has no whole text for a screen reader",
    ),
    ("a name with no title", pc_found(pc_row(name='<span class="pc-name" data-content>Valorant</span>'), (1, 0, 0)), ".pc-name has no title with the whole text"),
    (
        "a detail that the row cuts off",
        f'<div style="width: 300px">{pc_found(pc_row(detail=pc_text("pc-detail", "Background recording is on now")), (1, 0, 0)).replace("width: 640px", "width: 300px")}</div>',
        'overflow: <span class="pc-detail">',
    ),
    ("a finding of the level Blocks with the mark of May affect", pc_found(pc_row(mark="may-affect"), (1, 0, 0)), "the mark does not show the level 'Blocks'"),
    ("a finding with an unknown level", pc_found(pc_row().replace('data-level="blocks"', 'data-level="error"'), (0, 0, 0)), "the finding has no level"),
    ("a list with an Info finding above a Blocks finding", pc_found(PC_ROW_INFO + pc_row(), (1, 0, 1)), "the list does not have the most severe level first"),
    ("a row Found whose count is not that of the list", pc_found(pc_row(), (2, 0, 0)), "the count of Blocks is 2, and the list has 1"),
    ("a list that reads Nothing found with 1 finding", pc_found(pc_row(), (1, 0, 0), empty="Nothing found"), "the list reads Nothing found only when it has no finding"),
    ("a row Found with no finding and no text", pc_found(), "the list reads Nothing found only when it has no finding"),
    ("a row Found with a finding before the first result", pc_found(pc_row(), state="first", empty="Checking"), "before the first result"),
    ("a finding with 2 buttons", pc_found(pc_row(buttons=PC_OPEN * 2), (1, 0, 0)), "a finding has 1 button or none (2)"),
    ("a button of a finding with no name", pc_found(pc_row(buttons='<button class="btn" type="button">Open</button>'), (1, 0, 0)), "has no name that says what it opens"),
    ("a finding with no fix", pc_found(pc_row(fix=""), (1, 0, 0)), "a finding has 1 help glyph with its fix (0)"),
    ("a button Running while no run is in progress", pc_run(word="Running"), "the button reads Running and is busy only while a run is in progress"),
    ("a busy button Run that is disabled", pc_run("running", "Running", ' aria-busy="true" disabled'), "a busy button keeps the focus"),
    ("a time before the first result", pc_run("first", "Running", PC_BUSY), "and none before the first result"),
    ("a row Last run with a time and no seconds", pc_run(time="21:30"), "the row shows 1 time of the form 21:30:04"),
    ("a row Last run whose tooltip does not name the network", pc_run(tip="fn8 checks this PC."), "the tooltip must say that the check uses no network"),
    ("a row Last run with an unknown state", pc_run("done"), "the row Last run has a state"),
    ("an Info finding in the first run", pc_line(PC_ROW_INFO, mark="Info"), "the first run shows no finding of the level Info"),
    ("a line PC check with a check mark above a Blocks finding", pc_line(pc_row("c"), mark="OK"), "the mark of the line PC check is 'Blocks' ('OK')"),
    ("a line PC check with a wrong count", pc_line(pc_row("c"), count="2 found"), "the line shows the count of its findings (1 found)"),
    ("a good line PC check with 5 of 7 findings", pc_line("".join(pc_row(key) for key in "cdefg"), count="7 found"), None),
    ("a line PC check with 6 findings below it", pc_line("".join(pc_row(key) for key in "cdefgh"), count="6 found"), "the first run shows 5 findings at most (6)"),
    ("a finding of the first run with a button", pc_line(pc_row("c", buttons=PC_OPEN)), "a finding of the first run has no button"),
    (
        "a finding that turns Next off in the first run",
        pc_line(pc_row("c"), foot='<div class="firstrun-foot"><button class="btn btn--primary" type="button" disabled>Next</button></div>'),
        "a finding does not stop the first run",
    ),
    ("a status that reads Restarting with no health", health_bar(' data-state="buffering" data-source="game"'), 'a status that says Restarting has data-health="restarting"'),
    ("a buffer that restarts with the cell Off selected", health_bar(mode="Off"), "the buffer records, and the selected cell is Off"),
    ("a buffer that restarts with the name of a good buffer", health_bar(full="Buffering: Valorant, 30 s, 20 MB"), "a buffer that restarts has the state buffering"),
    (
        "a restart that did not help with the state buffering",
        health_bar(' data-state="buffering" data-source="game" data-health="stalled"', SYMBOL + "<span data-content>No video</span>", "Error: No video from Valorant", cls=" status--error"),
        "a buffer whose restart did not help has the state error",
    ),
    ("a status with an unknown health", health_bar(' data-state="buffering" data-source="game" data-health="slow"'), "data-health is restarting or stalled ('slow')"),
    ("a tray menu with the item Quit fn8", tray_menu(last="Quit fn8"), "the tray menu has the items fn8, Open fn8, Buffer, Off, Auto, On, Settings, Restart, Exit"),
    ("a tray menu with 2 bullets", tray_menu(bullets=("Auto", "On")), "the group Buffer has 3 lines and 1 bullet, at the state of the menu (2 bullets)"),
    ("a tray menu whose bullet is not at its state", tray_menu("on"), "the group Buffer has 3 lines and 1 bullet, at the state of the menu (1 bullets)"),
    ("a tray menu with the line of the highlights at its end", tray_menu(end="Highlights: on"), "the line of the highlights is line 2 of the tray menu"),
]

# ---- Speakers (spec section 22). A workspace with 2 speakers: line 1 of the owner, line 2 of Mira. Line 2 is selected,
# and the playhead is in it.

SPK_BAR_1 = '<button class="text-bar sub-bar" type="button" data-line="1" aria-label="Line 1: go now" style="left: 10%; width: 10%"></button>'
SPK_BAR_2 = '<button class="text-bar sub-bar is-selected" type="button" data-line="2" aria-label="Line 2: pull them in" style="left: 30%; width: 10%"></button>'


def spk_lane(number: int = 1, name: str = "You", bars: str = SPK_BAR_1, pressed: str = "false", expanded: str = "false", cls: str = "", cell: str = "") -> str:
    """One speaker lane of the workspace."""
    return (
        f'<div class="tl-row tl-row--speaker{cls}" role="group" aria-label="Speaker {number}: {name}" data-speaker="{number}">'
        f'<div class="tl-head spk-head"><div class="spk-row"><button class="fold-btn" type="button" aria-expanded="{expanded}" aria-label="Unfold {name}">{SYMBOL}</button>'
        f'<span class="spk-cell" data-content>{cell or number}</span><button class="spk-name" type="button" data-content>{name}</button>'
        f'<button class="spk-hide" type="button" aria-pressed="{pressed}" aria-label="Hide {name}">{SYMBOL}</button></div></div>'
        f'<div class="tl-body">{bars}</div></div>'
    )


SPK_LANE_1 = spk_lane()
SPK_LANE_2 = spk_lane(2, "Mira", SPK_BAR_2 + SUB_ENDS, cls=" is-current")


def spk_timeline(lanes: str = SPK_LANE_1 + SPK_LANE_2, count: str = "2", clip: str = "folded", expanded: str = "false", style: str = "", sound: str = "") -> str:
    """The timeline of the workspace: the ruler, the speaker lanes, the row of the video, and the playhead at 35%."""
    return (
        f'<div class="timeline timeline--workspace" data-workspace="subtitles" data-clip-lanes="{clip}" style="--seconds: 30; --tl-top: 68px;{style}">'
        f'<div class="tl-row tl-row--ruler"><div class="tl-head"><span class="label">Speakers</span><span class="tl-head-data" data-content>{count}</span></div>'
        f'<div class="tl-body ruler"></div></div>{lanes}'
        f'<div class="tl-row tl-row--video tl-row--clip" role="group" aria-label="Video and sound"><div class="tl-head">'
        f'<button class="fold-btn" type="button" aria-expanded="{expanded}" aria-label="Unfold video and sound">{SYMBOL}</button><span class="label">Video</span></div>'
        f'<div class="tl-body filmstrip"></div></div>{sound}<div class="tl-over"><div class="playhead" style="left: 35%"></div></div></div>'
    )


def spk_shown(line: int = 2, speaker: int = 2, slot: str = "single", top: str = "92%", words: str = "pull them in") -> str:
    """One line on the picture, in the style Line."""
    return (
        f'<div class="video-subs" data-style="line" data-size="M" data-slot="{slot}" data-speaker="{speaker}" data-line="{line}" data-content '
        f'style="left: 50%; top: {top}; font-size: 10px; --sub-color: #33e0ff">{words}</div>'
    )


def spk_picture(shown: str = "") -> str:
    return f'<div class="player" style="flex: none; width: 320px; height: 180px"><div class="footage footage--valorant">{shown or spk_shown()}</div></div>'


def spk_row(line: int, speaker: int, selected: str = "false", cell: str = "") -> str:
    return (
        f'<li class="sub-row" role="option" aria-selected="{selected}" data-line="{line}" data-speaker="{speaker}"><span data-content>0:03.0</span>'
        f'<span class="spk-cell" data-content>{cell or speaker}</span><span data-content>words</span></li>'
    )


SPK_ROWS = spk_row(1, 1) + spk_row(2, 2, "true")


def spk_cells(checked: str = "2", disabled: str = "") -> str:
    cells = "".join(
        f'<button class="segment" type="button" role="radio" aria-checked="{"true" if number == checked else "false"}" aria-label="Speaker {number}"{disabled}>{number}</button>'
        for number in ("1", "2")
    )
    return f'<div class="tools tools--lines" role="toolbar" aria-label="Line"><div class="segmented segmented--keys" role="radiogroup" aria-label="Speaker of this line">{cells}</div></div>'


def spk_block(speaker: str = "2", colors: int = 7) -> str:
    swatches = "".join(
        f'<button class="sub-swatch" type="button" role="radio" aria-checked="false" aria-label="Color {index}"><i style="background: #ffffff"></i></button>' for index in range(colors)
    )
    return (
        f'<div class="spk-block" role="group" aria-label="Speaker" data-speaker="{speaker}"><span class="spk-cell" data-content>{speaker}</span>'
        f'<div class="sub-colors" role="radiogroup" aria-label="Color" data-speaker-colors>{swatches}</div></div>'
    )


def spk_editor(
    timeline: str = "",
    rows: str = SPK_ROWS,
    tools: str = "",
    block: str = "",
    shown: str = "",
    tab: str = "Subtitles",
    by: str = "0",
    mode: str = "Subtitles",
) -> str:
    """An editor in the workspace Subtitles: the picture, the tools row, the lanes, and the panel with the speaker and the list."""

    def cells(selected: str) -> str:
        return "".join(f'<button class="panel-tab" type="button" role="tab" aria-selected="{"true" if name == selected else "false"}">{name}</button>' for name in ("Export", "Subtitles"))

    return (
        f'<div class="editor"><section class="editor-main">{spk_picture(shown)}{tools or spk_cells()}{timeline or spk_timeline()}</section>'
        f'<aside class="panel" aria-label="{tab}"><div class="panel-tabs" role="tablist" aria-label="Panel">{cells(tab)}</div>{block or spk_block()}'
        f'<button class="select spk-filter" type="button" aria-label="Lines of" data-filter="{by}">All</button>'
        f'<ul class="sub-list sub-list--speakers" role="listbox" aria-label="Lines">{rows}</ul></aside></div>'
        f'<footer class="statusbar"><span class="statusbar-mode">{mode}</span></footer>'
    )


def voice_rows(state: str = "ready", action: str = "Remove", count: str = "1", remove: str = "Remove Mira", empty: str = "") -> str:
    """The row Voice model and the voices of the settings: the voice model is on the disk, and fn8 remembers 1 voice."""
    listed = empty or (
        '<ul class="voice-list" aria-label="Voices"><li class="voice" aria-label="Mira, 14 clips"><span class="voice-name" data-content>Mira</span>'
        f'<button class="icon-btn voice-remove" type="button" aria-label="{remove}">{SYMBOL}</button></li></ul>'
    )
    return (
        f'<div><div class="setting" data-voice-model="{state}"><div class="setting-name"><span>Voice model</span></div><div class="setting-control">'
        f'<span data-content>38 MB</span><button class="btn" type="button">{action}</button></div></div>'
        f'<div class="voice-head" data-voices="{count}"><div class="setting-name"><span>Voices</span><span data-content>{count}</span></div></div>{listed}</div>'
    )


SPK_HIDDEN_BAR = SPK_BAR_1.replace('class="text-bar sub-bar"', 'class="text-bar sub-bar is-off"')
SPK_TWO = spk_shown() + spk_shown(1, 1, "upper", "80%", "go now")
# Line 1 of the owner is as long as line 2 of Mira: both are at the playhead.
SPK_BOTH = spk_timeline(spk_lane(bars=SPK_BAR_1.replace("left: 10%", "left: 30%")) + SPK_LANE_2)

PAGE_CASES += [
    ("an editor in the workspace Subtitles with 2 speakers, and the voices of the settings", spk_editor() + voice_rows(), None),
    ("2 lines of 2 speakers at the same time on the picture", spk_editor(SPK_BOTH, shown=spk_shown(slot="lower") + spk_shown(1, 1, "upper", "80%", "go now")), None),
    ("a hidden speaker in the workspace", spk_editor(spk_timeline(spk_lane(bars=SPK_HIDDEN_BAR, pressed="true", cls=" is-hidden") + SPK_LANE_2)), None),
    ("2 lines of one speaker that overlap in time", spk_editor(spk_timeline(spk_lane(bars=SPK_BAR_1 + SPK_BAR_1.replace("left: 10%", "left: 15%")) + SPK_LANE_2)), "2 lines of one speaker overlap in time"),
    ("a speaker lane with no line", spk_editor(spk_timeline(spk_lane(bars="") + SPK_LANE_2)), "a speaker with no line has no lane"),
    (
        "a workspace with 8 speaker lanes",
        spk_editor(spk_timeline("".join(spk_lane(number, f"Speaker {number}", SPK_BAR_1.replace("left: 10%", f"left: {number}%").replace("width: 10%", "width: 1%")) for number in range(1, 9)), "8")),
        "the workspace has 8 speaker lanes",
    ),
    ("a workspace whose head shows a wrong count of speakers", spk_editor(spk_timeline(count="3")), "the head shows 3, and the workspace has 2 speaker lanes"),
    ("speaker lanes that are not in the order of their numbers", spk_editor(spk_timeline(SPK_LANE_2 + SPK_LANE_1)), "the lanes are in the order of their numbers"),
    ("a speaker lane whose head shows a different number", spk_editor(spk_timeline(spk_lane(cell="5") + SPK_LANE_2)), "the head does not show the number 1"),
    ("a folded speaker lane that is 44 px high", spk_editor(spk_timeline(spk_lane(cls=" is-unfolded") + SPK_LANE_2)), "a lane has 1 fold button with the state of the lane"),
    (
        "a folded speaker lane with a height of 40 px",
        "<style>.bad { height: 40px !important; }</style>" + spk_editor(spk_timeline(spk_lane(cls=" bad") + SPK_LANE_2)),
        "a folded lane is 24 px high (40 px)",
    ),
    ("a speaker lane with no hide toggle state", spk_editor(spk_timeline(spk_lane(pressed="") + SPK_LANE_2)), "a lane has 1 hide toggle"),
    ("a hidden speaker whose bars look as the other bars", spk_editor(spk_timeline(spk_lane(pressed="true", cls=" is-hidden") + SPK_LANE_2)), "the bars do not show the state of the hide toggle"),
    ("a selected line with no ends in the workspace", spk_editor(spk_timeline(SPK_LANE_1 + spk_lane(2, "Mira", SPK_BAR_2, cls=" is-current"))), "only it has 2 ends (1 selected, 0 ends)"),
    ("a folded video row with a sound lane below it", spk_editor(spk_timeline(sound=GOOD_LANE)), "folded, the video and the sound lanes are 1 row"),
    ("a video row whose fold button has the wrong state", spk_editor(spk_timeline(expanded="true")), "the row of the video has a fold button with the state"),
    (
        "a folded workspace that is higher than the timeline of section 6",
        spk_editor(spk_timeline(style=" padding-bottom: 200px")),
        "px high, the limit is 252 px",
    ),
    (
        "a workspace that leaves 120 px for the player",
        spk_editor().replace("width: 320px; height: 180px", "width: 320px; height: 120px"),
        "the player is 120 px high, the limit is 160 px",
    ),
    ("a workspace while the tab Export is selected", spk_editor(tab="Export"), "the workspace shows only while the tab Subtitles shows"),
    ("a workspace with the status bar of the editor", spk_editor(mode="Editor"), "the status bar says 'Editor' in the workspace Subtitles"),
    ("a row of the list with the cell of a different speaker", spk_editor(rows=spk_row(1, 1, cell="2") + spk_row(2, 2, "true")), "the row of line 1 shows the speaker '2', and its bar is in the lane '1'"),
    ("a list for one speaker with a line of a different speaker", spk_editor(by="2"), "the list shows the lines of speaker 2, and it has a line of speaker 1"),
    ("a list with 1 line for lanes with 2 lines", spk_editor(rows=spk_row(2, 2, "true")), "the list has 1 lines, and the lanes have 2"),
    ("a list with a selected line that the lanes do not select", spk_editor(rows=spk_row(1, 1, "true") + spk_row(2, 2)), "line '1' is selected in the list, and line '2' in the lanes"),
    ("a workspace with no tools row for the line", spk_editor(tools="<div></div>"), "the workspace has no tools row with the cells of the speakers"),
    ("a tools row whose checked cell is not the speaker of the line", spk_editor(tools=spk_cells("1")), "the checked cell is '1', and the speaker of the selected line is '2'"),
    (
        "cells that take a click with no selected line",
        spk_editor(spk_timeline(SPK_LANE_1 + spk_lane(2, "Mira", SPK_BAR_2.replace(" is-selected", ""))), rows=SPK_ROWS.replace('aria-selected="true"', 'aria-selected="false"'), tools=spk_cells(""), block="<div></div>"),
        "with no selected line, a cell takes no click",
    ),
    ("a panel that shows a different speaker", spk_editor(block=spk_block("1")), "the panel shows the speaker '1', and the current lane is '2'"),
    ("a speaker palette with 6 colors", spk_editor(block=spk_block(colors=6)), "the palette of a speaker has 6 colors"),
    ("a picture with a line that is not at the playhead", spk_editor(shown=spk_shown(1, 1)), "the lines at the playhead that are not hidden are '2', and the picture shows '1'"),
    (
        "a picture with a line of a hidden speaker",
        spk_editor(spk_timeline(spk_lane(bars=SPK_HIDDEN_BAR.replace("left: 10%", "left: 30%"), pressed="true", cls=" is-hidden") + SPK_LANE_2), shown=SPK_TWO),
        "the lines at the playhead that are not hidden are '2', and the picture shows '1,2'",
    ),
    ("3 lines at the same time on a picture", spk_picture(SPK_TWO + spk_shown(3, 3, "upper", "60%")), "a picture shows 3 lines at the same time"),
    ("2 lines at the same time in the same slot", spk_picture(spk_shown() + spk_shown(1, 1, "single", "80%")), "2 lines at the same time have the slots lower and upper"),
    ("2 lines at the same time of one speaker", spk_picture(spk_shown(slot="lower") + spk_shown(1, 2, "upper", "80%")), "2 lines at the same time are lines of 2 speakers"),
    ("2 lines at the same time that lie on each other", spk_picture(spk_shown(slot="lower") + spk_shown(1, 1, "upper", "90%")), "2 lines at the same time lie on each other"),
    (
        "2 lines at the same time, one with 2 rows",
        spk_picture(spk_shown(slot="lower", words="pull them in, pull them in, pull them in, pull them in, pull them in, pull them in") + spk_shown(1, 1, "upper", "60%")),
        "a line that shows with a second line has 1 row (2 rows)",
    ),
    (
        "2 full bars at the same time in the one subtitle lane",
        sub_lane(SUB_BARS.replace("left: 30%", "left: 15%").replace('class="text-bar sub-bar"', 'class="text-bar sub-bar sub-bar--upper"')),
        "2 lines overlap in time",
    ),
    (
        "2 half bars at the same time in the one subtitle lane",
        sub_lane(
            SUB_BARS.replace("left: 30%", "left: 15%")
            .replace('class="text-bar sub-bar is-selected"', 'class="text-bar sub-bar is-selected sub-bar--lower"')
            .replace('class="text-bar sub-bar"', 'class="text-bar sub-bar sub-bar--upper"'),
            SUB_ENDS.replace("left: 30%", "left: 15%").replace("left: 40%", "left: 25%"),
        ),
        None,
    ),
    ("a row Voice model with Remove and no voice model", voice_rows("none"), "the row Voice model has the 1 button of its state"),
    ("a head that shows 3 voices for a list with 1 voice", voice_rows(count="3"), "the head shows 3 voices, and the list has 1"),
    ("no voice and no text that says so", voice_rows(count="0", empty="<div></div>"), "the head shows 0 voices, and the list has 0"),
    ("a voice whose button does not name it", voice_rows(remove="Remove"), "a voice has a name, an accessible name with it, and a button Remove that names it"),
]

# ---- The color wheel (spec section 22.19, question 3): a popover with 3 cells of the wheel, the frame of the color now,
# the preview square, the value and Done. Only the cells and the preview square have a hue.
WHEEL_CELLS = (
    '<path class="wheel-cell" d="M50 50L50 0L100 0Z" style="fill: #ff3333"/>'
    '<path class="wheel-cell" d="M50 50L100 0L100 100Z" style="fill: #33e0ff"/>'
    '<path class="wheel-cell" d="M50 50L100 100L0 100Z" style="fill: #5cff5c"/>'
)
WHEEL_FACE = (
    '<svg class="wheel-face" viewBox="0 0 100 100" role="slider" tabindex="0" aria-label="Hue and lightness" aria-valuetext="Hue 195 · 80%">'
    f'{WHEEL_CELLS}<path class="wheel-now" d="M50 50L100 0L100 100Z"/></svg>'
)
WHEEL_PREVIEW = '<span class="wheel-preview" role="img" aria-label="Preview" style="background-color: #33e0ff"></span>'


def wheel(face: str = WHEEL_FACE, preview: str = WHEEL_PREVIEW, value: str = "", done: str = "", frame: str = "", role: str = "dialog") -> str:
    """The popover of the wheel at the right of a panel."""
    return (
        f'<div class="panel" style="height: 260px"><span class="menu-anchor"><button class="btn wheel-btn" type="button" aria-expanded="true">Wheel</button>'
        f'<div class="wheel-pop" role="{role}" aria-label="Wheel: Color of Mira" style="left: 0; right: auto{frame}">{face}<div class="wheel-side">{preview}'
        f'<span class="wheel-value" data-content{value}>#33E0FF</span><button class="btn" type="button"{done}>Done</button></div></div></span></div>'
    )


PAGE_CASES += [
    ("the popover of the color wheel", wheel(), None),
    ("a frame of the wheel with a hue", wheel(frame="; border-color: rgb(255, 77, 77)"), 'class="wheel-pop">: border-top-color rgb(255, 77, 77) has a hue'),
    ("a value of the wheel with a hue", wheel(value=' style="color: rgb(51, 224, 255)"'), 'class="wheel-value">: color rgb(51, 224, 255) has a hue'),
    ("a button of the wheel with a hue", wheel(done=' style="background-color: rgb(92, 255, 92)"'), 'class="btn">: background-color rgb(92, 255, 92) has a hue'),
    ("a wheel outside a popover", f'<div class="panel">{WHEEL_FACE}</div>', 'class="wheel-cell">: fill rgb(255, 51, 51) has a hue'),
    ("a wheel in a popover that is not a dialog", wheel(role="group"), "the wheel is outside a popover with role=\"dialog\" and a name"),
    ("a preview square outside the popover of a wheel", f'<div class="panel">{WHEEL_PREVIEW}</div>', "a preview square is outside the popover of a wheel"),
    ("a wheel with 2 cells of the color now", wheel(face=WHEEL_FACE.replace("</svg>", '<path class="wheel-now" d="M50 50L50 0L100 0Z"/></svg>')), "2 cells are the color now"),
]


# ---- Mic level (spec section 25): rows that pass the mic check. A case below changes one thing in them.

NO_OVERFLOW_X += ", .mic-text"

MIC_HELP = (
    '<span class="help"><button class="help-glyph" type="button" aria-label="Help: Mic level" aria-describedby="tip-mic">?</button>'
    '<span class="tip" role="tooltip" id="tip-mic">The sound that the buffer gets from this microphone.</span></span>'
)
MIC_WARNING = f'<span class="mark mark--mid" role="img" aria-label="Warning">{SYMBOL}</span>'
MIC_STATUS = '<span class="mic-state" role="status"></span>'
# Speech: the bar at -14 dB (23 cells), the peak mark at -9 dB (cell 26).
MIC_LIVE = 'role="meter" aria-label="Mic level" aria-valuemin="-60" aria-valuemax="0" aria-valuenow="-9" aria-valuetext="-9 dB" data-level="-14"'
MIC_LIVE_END = '<span class="mic-readout" aria-hidden="true" data-content>-9 dB</span>' + MIC_STATUS
# A loud peak: the bar at -3 dB (29 cells), the peak mark at -1 dB (cell 30, the top cell).
MIC_LOUD = 'role="meter" aria-label="Mic level" aria-valuemin="-60" aria-valuemax="0" aria-valuenow="-1" aria-valuetext="-1 dB, loud" data-level="-3"'
MIC_LOUD_TAG = '<span class="mic-loud" aria-hidden="true">Loud</span>'
MIC_LOUD_END = '<span class="mic-readout" aria-hidden="true" data-content>-1 dB</span>' + MIC_LOUD_TAG + MIC_STATUS
MIC_MUTED = 'role="meter" aria-label="Mic level" aria-valuemin="-60" aria-valuemax="0" aria-valuenow="-60" aria-valuetext="Muted"'
MIC_MUTED_END = f'<span class="mic-state" role="status">{MIC_WARNING}<span>Muted</span></span>'
MIC_IDLE = "mic-meter mic-meter--idle"


def mic_cells(lit: int = 0, peak: int = 0, hot: int = 3) -> str:
    """The 30 cells of a bar: `lit` cells from the left, the peak mark in cell `peak`, and `hot` cells near the limit."""
    cells = []
    for index in range(1, 31):
        classes = "mic-cell" + (" mic-cell--hot" if index > 30 - hot else "")
        classes += " is-lit" if index <= lit else " is-peak" if index == peak else ""
        cells.append(f'<i class="{classes}"></i>')
    return f'<span class="mic-cells" aria-hidden="true">{"".join(cells)}</span>'


def mic_row(state: str = "live", meter: str = MIC_LIVE, cells: str = "", end: str = MIC_LIVE_END, cls: str = "mic-meter") -> str:
    """The row Mic level. Without `cells`: the cells of speech."""
    return (
        f'<div class="setting" style="width: 640px" data-mic="{state}"><div class="setting-name"><span>Mic level</span>{MIC_HELP}</div>'
        f'<div class="setting-control"><div class="mic-text">{end}</div><div class="{cls}" {meter}>{cells or mic_cells(23, 26)}</div></div></div>'
    )


def mic_group(microphone: bool = True, device: bool = True, row: str = "") -> str:
    """A part of Settings > Audio: the switch Microphone, the row Mic device, and the row Mic level."""
    switch = f'<label class="switch"><input class="visually-hidden" type="checkbox" role="switch" aria-label="Microphone"{" checked" if microphone else ""}>{SWITCH_CELLS}</label>'
    device_row = '<div class="setting"><div class="setting-name"><span>Mic device</span></div><div class="setting-control"></div></div>' if device else ""
    return (
        '<section class="settings-group" aria-label="Audio"><div class="setting"><div class="setting-name"><span>Microphone</span></div>'
        f'<div class="setting-control">{switch}</div></div>{device_row}{row or mic_row()}</section>'
    )


MIC_MUTED_ROW = mic_row("muted", MIC_MUTED, mic_cells(), MIC_MUTED_END, MIC_IDLE)
MIC_OFF_ROW = mic_row("off", MIC_MUTED.replace("Muted", "Off"), mic_cells(), MIC_STATUS.replace("></span>", "><span>Off</span></span>"), MIC_IDLE)
AUTO_STATUS = '<header class="topbar"><div class="status" data-state="auto" role="status" aria-label="Auto">Auto</div></header>'

PAGE_CASES += [
    ("a row Mic level with speech", mic_row(), None),
    ("a row Mic level with a loud peak", mic_row(meter=MIC_LOUD, cells=mic_cells(29, 30), end=MIC_LOUD_END), None),
    ("a row Mic level that is muted", MIC_MUTED_ROW, None),
    ("Settings > Audio with the row Mic level below Mic device", mic_group(), None),
    ("Settings > Audio with Microphone off", mic_group(False, row=MIC_OFF_ROW), None),
    ("a bar with too few lit cells for its level", mic_row(cells=mic_cells(20, 26)), "20 lit cells, and the level -14 dB gives 23"),
    ("a bar with a gap at the left", mic_row(cells=mic_cells(23, 26).replace(" is-lit", "", 1)), "the lit cells start at the left"),
    ("a peak mark in the wrong cell", mic_row(cells=mic_cells(23, 28)), "the peak mark is the cell of -9 dB (cell 26)"),
    ("Loud with the peak mark below the top cell", mic_row(end=MIC_LIVE_END + MIC_LOUD_TAG), "Loud shows only while the peak mark is in the top cell"),
    ("a peak mark in the top cell with no Loud", mic_row(meter=MIC_LOUD, cells=mic_cells(29, 30), end=MIC_LIVE_END.replace("-9 dB", "-1 dB")), "Loud shows only while the peak mark is in the top cell"),
    ("Loud that is not inverse", mic_row(meter=MIC_LOUD, cells=mic_cells(29, 30), end=MIC_LOUD_END.replace('aria-hidden="true">Loud', 'aria-hidden="true" style="background: var(--control)">Loud')), "Loud is an inverse cell"),
    ("a loud value with no word loud for a screen reader", mic_row(meter=MIC_LOUD.replace("-1 dB, loud", "-1 dB"), cells=mic_cells(29, 30), end=MIC_LOUD_END), "the text of the value is '-1 dB, loud'"),
    ("a readout that a screen reader reads at each update", mic_row(end=MIC_LIVE_END.replace(' aria-hidden="true"', "")), "hidden from a screen reader"),
    ("a readout that is not the peak mark", mic_row(end=MIC_LIVE_END.replace("-9 dB", "-14 dB")), "1 readout of the peak mark, '-9 dB'"),
    ("a bar that takes the keyboard focus", mic_row(meter=MIC_LIVE + ' tabindex="0"'), "it takes no keyboard focus"),
    ("a bar that is not a meter", mic_row(meter=MIC_LIVE.replace('role="meter"', 'role="img"')), "the bar is a meter with the name Mic level"),
    ("a bar with no cells near the limit", mic_row(cells=mic_cells(23, 26, hot=0)), "only the last 3 cells are near the limit"),
    ("cells near the limit with no hatch", "<style>.mic-cell--hot { background: var(--sunken); }</style>" + mic_row(), "must look different (a hatch)"),
    ("a muted bar with lit cells", mic_row("muted", MIC_MUTED, mic_cells(5), MIC_MUTED_END, MIC_IDLE), "a bar with no sound has no lit cell"),
    ("a muted bar with a different word", mic_row("muted", MIC_MUTED, mic_cells(), MIC_MUTED_END.replace("Muted", "Silent"), MIC_IDLE), "the state reads 'Muted' ('Silent')"),
    ("a muted bar with the mark of a failure", mic_row("muted", MIC_MUTED, mic_cells(), MIC_MUTED_END.replace("Warning", "Failed"), MIC_IDLE), "the mark of this state is 'Warning' ('Failed')"),
    ("a muted bar with a solid frame", mic_row("muted", MIC_MUTED, mic_cells(), MIC_MUTED_END), "a bar with no sound has a dashed frame"),
    ("a muted bar that a screen reader reads as a level", mic_row("muted", MIC_MUTED.replace('aria-valuetext="Muted"', 'aria-valuetext="-60 dB"'), mic_cells(), MIC_MUTED_END, MIC_IDLE), "has the value -60 and the text 'Muted'"),
    ("a state word with no live region", mic_row("muted", MIC_MUTED, mic_cells(), MIC_MUTED_END.replace(' role="status"', ""), MIC_IDLE), 'an element with role="status"'),
    ("a row Mic level with an unknown state", mic_row("dead"), "the row Mic level has no state"),
    ("a bar that moves while the buffer does not record (way 1)", AUTO_STATUS + mic_row(), "the recorder reads the microphone only while the buffer records"),
    ("a bar in the state Off while Microphone is on", mic_group(row=MIC_OFF_ROW), "the state Off shows exactly while the switch Microphone is off"),
    ("a bar that moves while Microphone is off", mic_group(False), "the state Off shows exactly while the switch Microphone is off"),
    ("a row Mic level that is not below Mic device", mic_group(device=False), "the row Mic level is right below Mic device"),
]


def write_ico(path: Path, images: dict[int, list[list[tuple[int, int, int, int]]]], maker) -> None:
    data = [maker.dib_image(images[size]) for size in images]
    directory = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    for size, image in zip(images, data):
        directory += struct.pack("<BBBBHHII", size, size, 0, 0, 1, 32, len(image), offset)
        offset += len(image)
    path.write_bytes(directory + b"".join(data))


def self_test(browser, folder: Path) -> list[str]:
    """Gives each check a bad input. Returns the cases in which the check did not report it."""
    failures: list[str] = []
    cases = 0

    def expect(name: str, problems: list[str], needle: str | None) -> None:
        nonlocal cases
        cases += 1
        if needle is None:
            if problems:
                failures.append(f"self-test: {name}: the check reported a problem on a good input: {problems[0]}")
            return
        hits = [problem for problem in problems if needle in problem]
        if hits:
            print(f"ok, the check fails on {name}: {hits[0][:150]}")
        else:
            failures.append(f"self-test: {name}: the check did not report '{needle}'")

    tokens = (V2 / "tokens.css").read_text(encoding="utf-8")
    components = (V2 / "components.css").read_text(encoding="utf-8")
    mock = (SCREENS / "mock.css").read_text(encoding="utf-8")

    # 1. contrast
    expect("the real tokens (contrast)", contrast_problems(tokens), None)
    low = tokens.replace("--text-tertiary: #9e9e9e;", "--text-tertiary: #5c5c5c;")
    assert low != tokens, "the self-test did not find --text-tertiary in tokens.css"
    expect("a text token with low contrast", contrast_problems(low), "the limit is 4.5:1")
    expect("a text token in no pair", contrast_problems(tokens.replace("--focus: #ffffff;", "--focus: #ffffff;\n  --text-new: #ffffff;")), "is in no pair")
    design = load_module(V2 / "build.py", "fn8_v2_build_colors")
    colors, highlight = design.SPEAKER_COLORS, design.SUB_YELLOW
    expect("the real colors of the speakers", speaker_color_problems(colors, highlight), None)
    expect("a dark speaker color", speaker_color_problems([("Navy", "#1F2F8F"), *colors[1:]], highlight), "against the black edge, the limit is 4.5:1")
    expect("2 speaker colors that look alike", speaker_color_problems([*colors[:6], ("Sky", "#40D8FF")], highlight), "Cyan and Sky differ by")
    expect("a speaker color that is the highlight color", speaker_color_problems([*colors[:6], ("Yellow", highlight)], highlight), "and the highlight color")
    expect("6 speaker colors", speaker_color_problems(colors[:6], highlight), "6 colors, a clip has 7 speakers")

    # 2. css
    real = {"tokens.css": tokens, "components.css": components, "mock.css": mock}
    expect("the real CSS files", css_problems(real), None)
    expect("a 2 px radius in components.css", css_problems({**real, "components.css": components + "\n.bad { border-radius: 2px; }\n"}), "is a radius other than 0")
    expect("a radius token", css_problems({**real, "tokens.css": tokens + "\n:root { --radius-card: 8px; }\n"}), "a radius token exists")
    expect("a color literal in components.css", css_problems({**real, "components.css": components + "\n.bad { color: #3b82f6; }\n"}), "color literal")
    queue_rule = ".queue-empty {\n  display: flex;"
    assert queue_rule in components, "the self-test did not find .queue-empty in components.css"
    expect(
        "a color literal in the queue rules of components.css",
        css_problems({**real, "components.css": components.replace(queue_rule, ".queue-empty {\n  color: #3b82f6;\n  display: flex;")}),
        "color literal",
    )
    versions_rule = ".kind-tag {\n  display: inline-flex;"
    assert versions_rule in components, "the self-test did not find .kind-tag in components.css"
    expect(
        "a color literal in the rules of the clip versions in components.css",
        css_problems({**real, "components.css": components.replace(versions_rule, ".kind-tag {\n  color: #3b82f6;\n  display: inline-flex;")}),
        "color literal",
    )
    buffer_rule = ".switch[data-rest] .switch-cell--off {\n  min-width:"
    assert buffer_rule in components, "the self-test did not find the rule of the Buffer switch in components.css"
    expect(
        "a color literal in the rules of the buffer that follows the games in components.css",
        css_problems({**real, "components.css": components.replace(buffer_rule, ".switch[data-rest] .switch-cell--off {\n  color: #3b82f6;\n  min-width:")}),
        "color literal",
    )
    subtitles_rule = ".panel-tabs {\n  display: flex;"
    assert subtitles_rule in components, "the self-test did not find .panel-tabs in components.css"
    expect(
        "a color literal in the rules of the subtitles in components.css",
        css_problems({**real, "components.css": components.replace(subtitles_rule, ".panel-tabs {\n  color: #ffe600;\n  display: flex;")}),
        "color literal",
    )
    logs_rule = ".log-export {\n  min-width:"
    assert logs_rule in components, "the self-test did not find .log-export in components.css"
    expect(
        "a color literal in the rules of the log export in components.css",
        css_problems({**real, "components.css": components.replace(logs_rule, ".log-export {\n  color: #3b82f6;\n  min-width:")}),
        "color literal",
    )
    highlights_rule = ".list-tabs {\n  display: flex;"
    assert highlights_rule in components, "the self-test did not find .list-tabs in components.css"
    expect(
        "a color literal in the rules of the highlights in components.css",
        css_problems({**real, "components.css": components.replace(highlights_rule, ".list-tabs {\n  color: #3b82f6;\n  display: flex;")}),
        "color literal",
    )
    pc_rule = ".pc-run {\n  min-width:"
    assert pc_rule in components, "the self-test did not find .pc-run in components.css"
    expect(
        "a color literal in the rules of the PC check in components.css",
        css_problems({**real, "components.css": components.replace(pc_rule, ".pc-run {\n  color: #3b82f6;\n  min-width:")}),
        "color literal",
    )
    expect("a token with a hue", css_problems({**real, "tokens.css": tokens.replace("--stroke: #333333;", "--stroke: #333344;")}), "#333344, which has a hue")
    expect("a mock style with a hue outside a game picture", css_problems({**real, "mock.css": mock + "\n.sheet h1 { color: rgb(0, 95, 184); }\n"}), "has a hue")
    speakers_rule = ".fold-btn {\n  display: inline-flex;"
    assert speakers_rule in components, "the self-test did not find .fold-btn in components.css"
    expect(
        "a color literal in the rules of the speakers in components.css",
        css_problems({**real, "components.css": components.replace(speakers_rule, ".fold-btn {\n  color: #33e0ff;\n  display: inline-flex;")}),
        "color literal",
    )
    mic_rule = ".mic-text {\n  display: flex;"
    assert mic_rule in components, "the self-test did not find .mic-text in components.css"
    expect(
        "a color literal in the rules of the mic level in components.css",
        css_problems({**real, "components.css": components.replace(mic_rule, ".mic-text {\n  color: #3b82f6;\n  display: flex;")}),
        "color literal",
    )

    # 2b. motion (spec section 23.7 + 23.10 answer 4: 9 rules, each with its self-test bad input)
    ui_styles = load_ui_style_files()
    expect("the real UI styles (motion)", motion_problems(ui_styles), None)
    expect("motion-property: width transition", motion_problems({**ui_styles, "app.css": ui_styles["app.css"] + "\n.progress-fill { transition: width var(--dur-fast) linear; }\n"}), "motion-property:")
    expect("motion-property: all transition", motion_problems({**ui_styles, "app.css": ui_styles["app.css"] + "\n.card { transition: all var(--dur-enter) linear; }\n"}), "motion-property:")
    expect("motion-duration: literal 400ms", motion_problems({**ui_styles, "app.css": ui_styles["app.css"] + "\n.menu { transition: opacity 400ms linear; }\n"}), "motion-duration:")
    expect("motion-duration: token over 300ms", motion_problems({**ui_styles, "tokens.css": ui_styles["tokens.css"].replace("--dur-screen: 180ms;", "--dur-screen: 450ms;")}), "motion-duration:")
    expect("motion-idle: infinite animation", motion_problems({**ui_styles, "app.css": ui_styles["app.css"] + "\n@keyframes blink { 50% { opacity: 0.4; } } .status { animation: blink var(--dur-fast) linear infinite; }\n"}), "motion-idle:")
    expect("motion-curve: overshoot bezier", motion_problems({**ui_styles, "tokens.css": ui_styles["tokens.css"].replace("cubic-bezier(0.2, 0, 0, 1)", "cubic-bezier(0.34, 1.56, 0.64, 1)")}), "motion-curve:")
    expect("motion-curve: raw ease-out outside tokens.css", motion_problems({**ui_styles, "app.css": ui_styles["app.css"] + "\n.menu { transition: opacity var(--dur-enter) ease-out; }\n"}), "motion-curve:")
    expect("motion-reduced: missing --dur-move: 0ms", motion_problems({**ui_styles, "tokens.css": ui_styles["tokens.css"].replace("    --dur-move: 0ms;\n", "")}), "motion-reduced:")
    expect("motion-grayscale: blue in @keyframes", motion_problems({**ui_styles, "app.css": ui_styles["app.css"] + "\n@keyframes flash { from { color: #3b82f6; } to { color: #ffffff; } }\n"}), "motion-grayscale:")
    expect("motion-instant-input: hover transition", motion_problems({**ui_styles, "app.css": ui_styles["app.css"] + "\n.btn:hover { transition: opacity var(--dur-fast) linear; }\n"}), "motion-instant-input:")
    expect("motion-timeline-instant: transition on timeline", motion_problems({**ui_styles, "app.css": ui_styles["app.css"] + "\n.fold-btn .ico { transition: transform var(--dur-fast) var(--ease-out); }\n"}), "motion-timeline-instant:")
    # Browser self-test for motion-no-load-stagger (rule 8)
    stagger_page = folder / "case-stagger.html"
    stagger_page.write_text(
        FIXTURE.format(
            v2=V2.as_uri(),
            body='<style>@keyframes card-in { from { opacity: 0; } to { opacity: 1; } } .clip-card { animation: card-in 5s linear; }</style><div class="clip-card">Card</div>',
        ),
        encoding="utf-8",
    )
    expect("motion-no-load-stagger: entrance animation on mount", inspect_page(browser, stagger_page.as_uri(), "dark", font_stack(tokens)), "motion-no-load-stagger:")
    # Browser self-test for motion-reduced (rule 5 computed 0ms under emulate_media)
    rm_page = browser.new_page(viewport={"width": WIDTH, "height": HEIGHT})
    try:
        rm_page.emulate_media(reduced_motion="reduce")
        rm_html = folder / "case-reduced.html"
        rm_html.write_text(FIXTURE.format(v2=V2.as_uri(), body="<p>OK</p>"), encoding="utf-8")
        rm_page.goto(rm_html.as_uri(), wait_until="load")
        rm_vals = rm_page.evaluate(
            '() => ["--dur-fast", "--dur-enter", "--dur-exit", "--dur-move", "--dur-screen"].map(k => [k, getComputedStyle(document.documentElement).getPropertyValue(k).trim()])'
        )
        rm_probs = [f"motion-reduced: {k}={v}" for k, v in rm_vals if v not in ("0ms", "0s")]
        expect("motion-reduced: all 5 tokens compute to 0ms under reduced motion", rm_probs, None)
    finally:
        rm_page.close()

    # 3. build
    stale = folder / "stale"
    shutil.copytree(SCREENS, stale)
    expect("the real screens folder (build)", build_problems(stale), None)
    with (stale / "library.html").open("a", encoding="utf-8") as file:
        file.write("<!-- changed by hand -->\n")
    (stale / "editor.html").unlink()
    (stale / "extra.html").write_text("<!doctype html>", encoding="utf-8")
    problems = build_problems(stale)
    expect("a page that was changed by hand", problems, "library.html is not equal")
    expect("a page that is missing", problems, "editor.html is missing")
    expect("a page that build.py does not make", problems, "extra.html is not a page")

    # 4. icons
    maker = load_module(V2 / "icons" / "make_icons.py", "fn8_v2_make_icons")
    good = {state: {size: maker.render(maker.layers_for(state, size), size) for size in maker.SIZES} for state in maker.STATES}

    def icon_case(name: str, change: Callable[[dict], None], needle: str | None) -> None:
        target = folder / f"icons-{cases}"
        target.mkdir()
        images = {state: dict(sizes) for state, sizes in good.items()}
        change(images)
        for state, sizes in images.items():
            write_ico(target / f"{state}.ico", sizes, maker)
        expect(name, icon_problems(target), needle)

    def same_as_off(images: dict) -> None:
        images["buffering"] = dict(images["off"])

    def no_32(images: dict) -> None:
        del images["off"][32]

    def red_error(images: dict) -> None:
        images["error"] = {
            size: [[(224, 68, 62, alpha) if (red, alpha) == (255, 255) else (red, green, blue, alpha) for red, green, blue, alpha in row] for row in rows]
            for size, rows in images["error"].items()
        }

    def faint(images: dict) -> None:
        images["off"] = {size: [[(40, 40, 40, alpha) if alpha else (0, 0, 0, 0) for _, _, _, alpha in row] for row in rows] for size, rows in images["off"].items()}

    icon_case("icons that build.py-style code just made", lambda images: None, None)
    icon_case("2 tray states that look alike", same_as_off, "different, dark taskbar, off and buffering")
    icon_case("a tray icon with no 32 px image", no_32, "no image at 32 px")
    icon_case("a tray icon with red pixels", red_error, "pixels with a hue")
    icon_case("a tray icon that is hard to see on a dark taskbar", faint, "visible, dark taskbar, off")

    # 5. mockups
    stack = font_stack(tokens)
    for index, (name, body, needle) in enumerate(PAGE_CASES):
        path = folder / f"case-{index}.html"
        path.write_text(FIXTURE.format(v2=V2.as_uri(), body=body), encoding="utf-8")
        expect(name, inspect_page(browser, path.as_uri(), "dark", stack), needle)
    light = folder / "case-light.html"
    light.write_text(FIXTURE.format(v2=V2.as_uri(), body='<p style="color: #005fb8">text</p>'), encoding="utf-8")
    expect("a blue text color in the light theme", inspect_page(browser, light.as_uri(), "light", stack), "color rgb(0, 95, 184) has a hue")

    screens = {path.name: path.read_text(encoding="utf-8") for path in SCREENS.glob("*.html")}
    expect("the real mockups (an index of 40 games)", many_games_problems(screens), None)
    expect("mockups with 39 games in the longest index", many_games_problems({"games.html": GOOD_GAME * 39}), "One mockup must show 40 or more")

    print(f"self-test: {cases} cases, {len(failures)} in which a check did not do its work")
    return failures


# ---------------------------------------------------------------- main


def main() -> int:
    write_screenshots = "--screenshots" in sys.argv[1:]
    results: dict[str, list[str]] = {}

    def section(name: str, problems: list[str], report: list[str]) -> None:
        print(f"== {name}")
        for problem in problems:
            print(f"FAIL {problem}")
        for line in report:
            print(line)
        print(f"{name}: {len(problems)} problems")
        results[name] = problems

    tokens = (V2 / "tokens.css").read_text(encoding="utf-8")
    report: list[str] = []
    design = load_module(V2 / "build.py", "fn8_v2_build_colors")
    section("contrast", contrast_problems(tokens, report) + speaker_color_problems(design.SPEAKER_COLORS, design.SUB_YELLOW, report), report)

    files = {
        "tokens.css": tokens,
        "components.css": (V2 / "components.css").read_text(encoding="utf-8"),
        "mock.css": (SCREENS / "mock.css").read_text(encoding="utf-8"),
    }
    uses = sum(len(re.findall(r"var\(--", files[name])) for name in COMPONENT_FILES)
    section("css", css_problems(files), [f"{' and '.join(COMPONENT_FILES)}: {uses} token uses, no color literal, no radius"])

    ui_styles = load_ui_style_files()
    section("motion", motion_problems(ui_styles), [f"{len(ui_styles)} UI style sources checked against 9 motion rules"])

    section("build", build_problems(SCREENS), [])

    report = []
    section("icons", icon_problems(DESIGN.parent / "assets" / "tray", report), report)

    try:
        from playwright.sync_api import sync_playwright

        import PIL  # noqa: F401
    except ImportError as problem:
        section("mockups", [f"the Python packages 'playwright' and 'Pillow' are necessary: {problem}"], [])
        section("self-test", ["the self-test did not run"], [])
    else:
        with sync_playwright() as playwright, tempfile.TemporaryDirectory(prefix="fn8-design-check-") as folder:
            browser = launch(playwright)
            try:
                report = []
                section("mockups", mockup_problems(browser, write_screenshots, report), report)
                print("== self-test (each check must fail on a bad input)")
                failures = self_test(browser, Path(folder))
                section("self-test", failures, [])
            finally:
                browser.close()

    print("== result")
    for name, problems in results.items():
        print(f"{'PASS' if not problems else 'FAIL'} {name}")
    return 0 if not any(results.values()) else 1


if __name__ == "__main__":
    sys.exit(main())

"""Makes the proposed tray icon of the state Auto (design version 2, spec section 17.7).

The icon is a proposal for the owner. fn8 does not ship it: this script writes no
ICO file and nothing in assets/. The 4 icons that fn8 ships come from
design/v2/icons/make_icons.py.

Output, next to this script:
    auto.svg          the 16 px drawing as a vector file
    auto-<size>.png   the pixels at 16, 20, 24 and 32 px, for the sheet tray-auto.html

Shape: the 4 corners of the square frame of Off. The sides are open. In this
design an open (dashed) frame means that fn8 waits: here it waits for a game.
The icon uses the 2 colors and the pixel sizes of make_icons.py.

The script fails (exit code 1) if the icon is hard to see at 16 px, or if it
looks like one of the 4 other states to a user who sees no color. The limits
are those of design/icons/check_icons.py.

Usage: python design/v2/icons/tray/make_auto.py
Only the Python standard library is necessary. The output is the same on each run.
"""

from __future__ import annotations

import importlib.util
import sys
from pathlib import Path

sys.dont_write_bytecode = True

HERE = Path(__file__).resolve().parent
V2 = HERE.parents[1]

# The length of one arm of a corner, in pixels, for each size. The open part of a side is
# the frame side minus 2 arms: 4, 6, 6 and 8 px.
ARM = {16: 5, 20: 6, 24: 8, 32: 10}

TITLE = "fn8: auto, waits for a game"


def load(path: Path, name: str):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


maker = load(V2 / "icons" / "make_icons.py", "fn8_v2_make_icons")
checker = load(V2.parent / "icons" / "check_icons.py", "fn8_check_icons")


def corner(low: float, arm: float, thick: float, flip_x: bool, flip_y: bool, size: int) -> list[tuple[float, float]]:
    """One corner of a frame: an L with 2 arms. `low`: the distance from the icon edge."""
    points = [(low, low), (low + arm, low), (low + arm, low + thick), (low + thick, low + thick), (low + thick, low + arm), (low, low + arm)]
    return [(size - x if flip_x else x, size - y if flip_y else y) for x, y in points]


def layers_for(size: int):
    """The drawing of Auto at one size: 4 white corners, each with a black edge."""
    edge, frame, arm = maker.EDGE[size], maker.FRAME[size], ARM[size]
    flips = [(False, False), (True, False), (True, True), (False, True)]
    black = [corner(0, arm + 2 * edge, frame + 2 * edge, flip_x, flip_y, size) for flip_x, flip_y in flips]
    white = [corner(edge, arm, frame, flip_x, flip_y, size) for flip_x, flip_y in flips]
    return [(maker.BLACK, black), (maker.WHITE, white)]


def problems(small: list) -> list[str]:
    """The checks of design/icons/check_icons.py for the 16 px image, against the 4 icons that fn8 ships."""
    others = {state: maker.render(maker.layers_for(state, 16), 16) for state in maker.STATES}
    found = []
    for name, taskbar in checker.TASKBARS.items():
        backdrop = checker.luminance(taskbar)
        auto = checker.on_taskbar(small, taskbar)
        visible = sum(1 for value in auto if (max(value, backdrop) + 0.05) / (min(value, backdrop) + 0.05) >= checker.MIN_CONTRAST)
        print(f"visible, {name} taskbar: {visible} pixels at {checker.MIN_CONTRAST}:1 or more, minimum {checker.MIN_VISIBLE_PIXELS}")
        if visible < checker.MIN_VISIBLE_PIXELS:
            found.append(f"auto is hard to see on the {name} taskbar: {visible} pixels")
        for state, rows in others.items():
            other = checker.on_taskbar(rows, taskbar)
            different = sum(1 for a, b in zip(auto, other) if abs(checker.lightness(a) - checker.lightness(b)) >= checker.MIN_LIGHTNESS_STEP)
            print(f"different, {name} taskbar, auto and {state}: {different} pixels, minimum {checker.MIN_DIFFERENT_PIXELS}")
            if different < checker.MIN_DIFFERENT_PIXELS:
                found.append(f"auto looks like {state} on the {name} taskbar: {different} pixels differ")
    return found


def main() -> int:
    images = {size: maker.render(layers_for(size), size) for size in maker.SIZES}
    hue = sum(1 for rows in images.values() for row in rows for red, green, blue, alpha in row if alpha and not red == green == blue)
    found = problems(images[16]) + ([f"auto has {hue} pixels with a hue"] if hue else [])
    for problem in found:
        print(f"FAIL {problem}")
    if found:
        return 1
    svg = maker.svg_file("off", layers_for(16)).replace(maker.TITLES["off"], TITLE)
    (HERE / "auto.svg").write_text(svg, encoding="utf-8", newline="\n")
    for size, rows in images.items():
        (HERE / f"auto-{size}.png").write_bytes(maker.png_file(rows))
    print(f"auto: wrote auto.svg and {len(images)} previews ({', '.join(str(size) for size in images)} px). No ICO file: the icon is a proposal.")
    return 0


if __name__ == "__main__":
    sys.exit(main())

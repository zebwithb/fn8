"""Checks the fn8 tray icons in assets/tray.

The script reads each ICO file from disk and fails (exit code 1) if:
1. A file does not contain a 16, 20, 24 or 32 px image, or an image is not
   32-bit, or its data is outside the file.
2. At 16 px, a state is hard to see on the dark or on the light taskbar:
   fewer than MIN_VISIBLE_PIXELS pixels have 3:1 contrast with the taskbar.
3. At 16 px, two states look alike to a user who sees no color: fewer than
   MIN_DIFFERENT_PIXELS pixels differ in lightness by MIN_LIGHTNESS_STEP or more.
   The comparison uses lightness only (CIE L*), so a difference in color alone
   does not count.

Usage: python design/icons/check_icons.py
Only the Python standard library is necessary.
"""

from __future__ import annotations

import struct
import sys
from itertools import combinations
from pathlib import Path

ICO_DIR = Path(__file__).resolve().parents[2] / "assets" / "tray"
STATES = ("off", "auto", "buffering", "saving", "error")
REQUIRED_SIZES = (16, 20, 24, 32)

# Windows 11 taskbar colors without wallpaper tint.
TASKBARS = {"dark": (0x20, 0x20, 0x20), "light": (0xF3, 0xF3, 0xF3)}

MIN_CONTRAST = 3.0
MIN_VISIBLE_PIXELS = 24  # of 256
MIN_LIGHTNESS_STEP = 20.0  # CIE L* units, 0 to 100
MIN_DIFFERENT_PIXELS = 16  # of 256

Pixel = tuple[int, int, int, int]


def read_ico(path: Path) -> dict[int, list[list[Pixel]]]:
    """Returns the images of an ICO file by size, as rows of straight-alpha RGBA pixels."""
    data = path.read_bytes()
    reserved, kind, count = struct.unpack_from("<HHH", data, 0)
    if reserved != 0 or kind != 1:
        raise ValueError("not an ICO file")
    images = {}
    for index in range(count):
        width, height, _, _, _, bits, length, offset = struct.unpack_from("<BBBBHHII", data, 6 + 16 * index)
        if width != height:
            raise ValueError(f"image {index} is not square: {width} x {height}")
        if offset + length > len(data):
            raise ValueError(f"{width} px image: data is outside the file")
        if data[offset : offset + 8] == b"\x89PNG\r\n\x1a\n":
            raise ValueError(f"{width} px image: PNG data, the check reads bitmap images only")
        header_size, dib_width, dib_height, _, dib_bits = struct.unpack_from("<IiiHH", data, offset)
        if bits != 32 or dib_bits != 32:
            raise ValueError(f"{width} px image: {dib_bits}-bit, must be 32-bit")
        if dib_width != width or dib_height != height * 2:
            raise ValueError(f"{width} px image: bitmap header says {dib_width} x {dib_height // 2}")
        rows = []
        for y in range(height):
            start = offset + header_size + (height - 1 - y) * width * 4
            row = [(data[i + 2], data[i + 1], data[i], data[i + 3]) for i in range(start, start + width * 4, 4)]
            rows.append(row)
        images[width] = rows
    return images


def luminance(rgb: tuple[float, float, float]) -> float:
    def channel(value: float) -> float:
        srgb = value / 255.0
        return srgb / 12.92 if srgb <= 0.04045 else ((srgb + 0.055) / 1.055) ** 2.4

    return 0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2])


def lightness(relative_luminance: float) -> float:
    """CIE L* from relative luminance."""
    if relative_luminance <= 216 / 24389:
        return relative_luminance * 24389 / 27
    return 116 * relative_luminance ** (1 / 3) - 16


def on_taskbar(rows: list[list[Pixel]], taskbar: tuple[int, int, int]) -> list[float]:
    """Puts the image on a taskbar color. Returns the relative luminance of each pixel."""
    result = []
    for row in rows:
        for red, green, blue, alpha in row:
            cover = alpha / 255.0
            mixed = tuple(cover * top + (1 - cover) * under for top, under in zip((red, green, blue), taskbar))
            result.append(luminance(mixed))  # type: ignore[arg-type]
    return result


def main() -> int:
    failures = 0
    small: dict[str, list[list[Pixel]]] = {}
    for state in STATES:
        path = ICO_DIR / f"{state}.ico"
        try:
            images = read_ico(path)
        except (OSError, ValueError, struct.error) as problem:
            print(f"FAIL {path.name}: {problem}")
            failures += 1
            continue
        missing = [size for size in REQUIRED_SIZES if size not in images]
        if missing:
            print(f"FAIL {path.name}: no image at {', '.join(str(size) for size in missing)} px")
            failures += 1
        else:
            print(f"{path.name}: sizes {', '.join(str(size) for size in sorted(images))} px, 32-bit, {path.stat().st_size} bytes")
        if 16 in images:
            small[state] = images[16]

    for name, taskbar in TASKBARS.items():
        backdrop = luminance(taskbar)
        maps = {state: on_taskbar(rows, taskbar) for state, rows in small.items()}
        for state, pixels in maps.items():
            visible = sum(1 for value in pixels if (max(value, backdrop) + 0.05) / (min(value, backdrop) + 0.05) >= MIN_CONTRAST)
            verdict = "ok" if visible >= MIN_VISIBLE_PIXELS else "FAIL"
            failures += verdict == "FAIL"
            print(f"{verdict} visible, {name} taskbar, {state}: {visible} pixels at {MIN_CONTRAST}:1 or more, minimum {MIN_VISIBLE_PIXELS}")
        for first, second in combinations(maps, 2):
            different = sum(
                1 for a, b in zip(maps[first], maps[second]) if abs(lightness(a) - lightness(b)) >= MIN_LIGHTNESS_STEP
            )
            verdict = "ok" if different >= MIN_DIFFERENT_PIXELS else "FAIL"
            failures += verdict == "FAIL"
            print(f"{verdict} different, {name} taskbar, {first} and {second}: {different} pixels, minimum {MIN_DIFFERENT_PIXELS}")

    if failures:
        print(f"FAIL: {failures} problem(s)")
        return 1
    print(f"PASS: {len(STATES)} icons, 4 sizes each, each state visible and different without color at 16 px")
    return 0


if __name__ == "__main__":
    sys.exit(main())

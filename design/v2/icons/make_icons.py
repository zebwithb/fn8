"""Makes the monochrome fn8 tray icons (design version 2).

Output:
    assets/tray/<state>.ico                     16, 20, 24 and 32 px images, 32-bit
    design/v2/icons/<state>.svg                 the 16 px drawing as a vector file
    design/v2/icons/preview/<state>-<size>.png  the same pixels, for the icon sheet

States and shapes (each shape has straight edges only):
    off        an empty square frame
    auto       the 4 corners of the frame of off: fn8 waits for a game (spec section 17.7)
    buffering  a square frame with a solid square in the center
    saving     a solid square with a down arrow
    error      a solid triangle with an exclamation mark

Each icon uses 2 colors only: white (255, 255, 255) and black (0, 0, 0). The
white shape shows on a dark taskbar. A black edge around the white shape, and
the black marks in it, show on a light taskbar. No pixel has a hue.

Each size has its own drawing in whole pixels, so the straight edges are sharp
at 16, 20, 24 and 32 px. Only the slanted edges (arrow, triangle) have gray
edge pixels. The script draws with its own small rasterizer (8 x 8 samples for
each pixel). The output is the same on each run.

After this script, run: python design/v2/check.py

Usage: python design/v2/icons/make_icons.py
Only the Python standard library is necessary.
"""

from __future__ import annotations

import math
import struct
import zlib
from pathlib import Path

SIZES = (16, 20, 24, 32)
STATES = ("off", "auto", "buffering", "saving", "error")
SAMPLES = 8  # samples for each pixel edge

ICON_DIR = Path(__file__).resolve().parent
ICO_DIR = ICON_DIR.parents[2] / "assets" / "tray"
PREVIEW_DIR = ICON_DIR / "preview"

WHITE = 255
BLACK = 0

Point = tuple[float, float]
Polygon = list[Point]
# One layer: a gray level and polygons that fill with the even-odd rule
# (a polygon inside a polygon is a hole). Later layers are on top.
Layer = tuple[int, list[Polygon]]

# Pixels for each size: edge = black edge, frame = white frame, dot = inset of the center
# square, shaft = half of the arrow shaft and of the exclamation mark, head = half of the arrow head.
EDGE = {16: 1, 20: 1, 24: 1, 32: 2}
FRAME = {16: 2, 20: 2, 24: 3, 32: 4}
DOT = {16: 5, 20: 6, 24: 8, 32: 10}
SHAFT = {16: 1, 20: 1, 24: 2, 32: 2}
HEAD = {16: 4, 20: 5, 24: 6, 32: 8}
MARK_TOP = {16: 6, 20: 8, 24: 9, 32: 12}  # exclamation mark: top of the bar
MARK_END = {16: 10, 20: 12, 24: 15, 32: 20}  # bottom of the bar
MARK_DOT = {16: 11, 20: 14, 24: 17, 32: 22}  # top of the dot
# auto: the length of one arm of a corner. The open part of a side is the frame side minus 2 arms: 4, 6, 6 and 8 px.
ARM = {16: 5, 20: 6, 24: 8, 32: 10}

TITLES = {
    "auto": "fn8: auto, waits for a game",
    "off": "fn8: buffer off",
    "buffering": "fn8: buffering",
    "saving": "fn8: saving a clip",
    "error": "fn8: error",
}


def square(low: float, high: float) -> Polygon:
    return [(low, low), (high, low), (high, high), (low, high)]


def box(left: float, top: float, right: float, bottom: float) -> Polygon:
    return [(left, top), (right, top), (right, bottom), (left, bottom)]


def corner(low: float, arm: float, thick: float, flip_x: bool, flip_y: bool, size: int) -> Polygon:
    """One corner of a frame: an L with 2 arms. `low`: the distance from the icon edge."""
    points = [(low, low), (low + arm, low), (low + arm, low + thick), (low + thick, low + thick), (low + thick, low + arm), (low, low + arm)]
    return [(size - x if flip_x else x, size - y if flip_y else y) for x, y in points]


def inset_triangle(points: Polygon, distance: float) -> Polygon:
    """Moves each edge of a triangle inward by `distance`. The corners stay sharp."""
    center_x = sum(x for x, _ in points) / 3
    center_y = sum(y for _, y in points) / 3
    lines = []
    for (ax, ay), (bx, by) in zip(points, points[1:] + points[:1]):
        normal_x, normal_y = by - ay, ax - bx
        length = math.hypot(normal_x, normal_y)
        normal_x, normal_y = normal_x / length, normal_y / length
        if (center_x - ax) * normal_x + (center_y - ay) * normal_y < 0:
            normal_x, normal_y = -normal_x, -normal_y
        # Line: normal . p = offset
        lines.append((normal_x, normal_y, normal_x * ax + normal_y * ay + distance))
    result = []
    for (a1, b1, c1), (a2, b2, c2) in zip(lines[-1:] + lines[:-1], lines):
        determinant = a1 * b2 - a2 * b1
        result.append(((c1 * b2 - c2 * b1) / determinant, (a1 * c2 - a2 * c1) / determinant))
    return result


def layers_for(state: str, size: int) -> list[Layer]:
    """The drawing of one state at one size, in pixels."""
    edge, frame, half = EDGE[size], FRAME[size], size / 2
    outer = square(edge, size - edge)
    hole = square(edge + frame, size - edge - frame)
    if state == "off":
        inner_edge = square(edge + frame + edge, size - edge - frame - edge)
        return [(BLACK, [square(0, size), inner_edge]), (WHITE, [outer, hole])]
    if state == "buffering":
        return [(BLACK, [square(0, size)]), (WHITE, [outer, hole]), (WHITE, [square(DOT[size], size - DOT[size])])]
    if state == "saving":
        shaft, head = SHAFT[size], HEAD[size]
        top = size // 4
        arrow = [
            (half - shaft, top),
            (half + shaft, top),
            (half + shaft, half),
            (half + head, half),
            (half, half + head),
            (half - head, half),
            (half - shaft, half),
        ]
        return [(BLACK, [square(0, size)]), (WHITE, [outer, arrow])]
    if state == "auto":
        arm, flips = ARM[size], [(False, False), (True, False), (True, True), (False, True)]
        black = [corner(0, arm + 2 * edge, frame + 2 * edge, flip_x, flip_y, size) for flip_x, flip_y in flips]
        white = [corner(edge, arm, frame, flip_x, flip_y, size) for flip_x, flip_y in flips]
        return [(BLACK, black), (WHITE, white)]
    if state == "error":
        shaft = SHAFT[size]
        black = [(half, 0.0), (float(size), size - 1.0), (0.0, size - 1.0)]
        bar = box(half - shaft, MARK_TOP[size], half + shaft, MARK_END[size])
        dot = box(half - shaft, MARK_DOT[size], half + shaft, MARK_DOT[size] + 2 * shaft)
        return [(BLACK, [black]), (WHITE, [inset_triangle(black, edge), bar, dot])]
    raise ValueError(state)


def inside(point: Point, polygons: list[Polygon]) -> bool:
    """Even-odd fill test."""
    px, py = point
    result = False
    for points in polygons:
        for (ax, ay), (bx, by) in zip(points, points[1:] + points[:1]):
            if (ay > py) != (by > py) and px < ax + (py - ay) * (bx - ax) / (by - ay):
                result = not result
    return result


def render(layers: list[Layer], size: int) -> list[list[tuple[int, int, int, int]]]:
    """Draws the layers at size x size pixels. Returns rows of straight-alpha RGBA pixels."""
    rows = []
    for y in range(size):
        row = []
        for x in range(size):
            gray = alpha = 0.0  # premultiplied
            for level, polygons in layers:
                hits = sum(
                    inside((x + (sx + 0.5) / SAMPLES, y + (sy + 0.5) / SAMPLES), polygons)
                    for sy in range(SAMPLES)
                    for sx in range(SAMPLES)
                )
                coverage = hits / (SAMPLES * SAMPLES)
                gray = level * coverage + gray * (1 - coverage)
                alpha = coverage + alpha * (1 - coverage)
            if alpha == 0.0:
                row.append((0, 0, 0, 0))
            else:
                value = round(gray / alpha)
                row.append((value, value, value, round(alpha * 255)))
        rows.append(row)
    return rows


def dib_image(rows: list[list[tuple[int, int, int, int]]]) -> bytes:
    """One ICO image: BITMAPINFOHEADER, 32-bit BGRA rows from the bottom up, then the 1-bit AND mask."""
    size = len(rows)
    header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, size * size * 4, 0, 0, 0, 0)
    color = b"".join(bytes((blue, green, red, alpha)) for row in reversed(rows) for red, green, blue, alpha in row)
    mask_row_bytes = ((size + 31) // 32) * 4
    mask = bytearray()
    for row in reversed(rows):
        bits = bytearray(mask_row_bytes)
        for x, pixel in enumerate(row):
            if pixel[3] == 0:
                bits[x // 8] |= 0x80 >> (x % 8)
        mask += bits
    return header + color + bytes(mask)


def ico_file(images: dict[int, list[list[tuple[int, int, int, int]]]]) -> bytes:
    data = [dib_image(images[size]) for size in SIZES]
    directory = struct.pack("<HHH", 0, 1, len(SIZES))
    offset = 6 + 16 * len(SIZES)
    for size, image in zip(SIZES, data):
        directory += struct.pack("<BBBBHHII", size, size, 0, 0, 1, 32, len(image), offset)
        offset += len(image)
    return directory + b"".join(data)


def png_file(rows: list[list[tuple[int, int, int, int]]]) -> bytes:
    def chunk(kind: bytes, body: bytes) -> bytes:
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    size = len(rows)
    raw = b"".join(b"\x00" + b"".join(bytes(pixel) for pixel in row) for row in rows)
    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def svg_file(state: str, layers: list[Layer]) -> str:
    """The 16 px drawing as SVG paths. The paths have straight lines only."""
    shapes = []
    for level, polygons in layers:
        path = " ".join("M" + " L".join(f"{x:g} {y:g}" for x, y in points) + " Z" for points in polygons)
        color = "#ffffff" if level == WHITE else "#000000"
        shapes.append(f'<path fill="{color}" fill-rule="evenodd" d="{path}"/>')
    body = "\n  ".join(shapes)
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" width="16" height="16" role="img" aria-label="{TITLES[state]}">\n'
        f"  <title>{TITLES[state]}</title>\n"
        f"  {body}\n"
        "</svg>\n"
    )


def main() -> None:
    ICO_DIR.mkdir(parents=True, exist_ok=True)
    PREVIEW_DIR.mkdir(parents=True, exist_ok=True)
    for state in STATES:
        images = {size: render(layers_for(state, size), size) for size in SIZES}
        (ICO_DIR / f"{state}.ico").write_bytes(ico_file(images))
        (ICON_DIR / f"{state}.svg").write_text(svg_file(state, layers_for(state, 16)), encoding="utf-8", newline="\n")
        for size, rows in images.items():
            (PREVIEW_DIR / f"{state}-{size}.png").write_bytes(png_file(rows))
        print(f"{state}: wrote {state}.svg, {state}.ico ({', '.join(str(size) for size in SIZES)} px), {len(SIZES)} previews")


if __name__ == "__main__":
    main()

"""Makes the fn8 tray icons from one geometry table.

Output:
    design/icons/<state>.svg                 source drawing, 16 x 16 units
    assets/tray/<state>.ico                  16, 20, 24 and 32 px images, 32-bit
    design/icons/preview/<state>-<size>.png  the same pixels, for the icon sheet

States: off, buffering, saving, error. Each state has its own shape, so a user
who cannot see color can still tell the states apart:
    off        an empty ring
    buffering  a ring with a dot in the center
    saving     a solid disc with a down arrow
    error      a solid triangle with an exclamation mark

The colors are mid tones that have 3:1 contrast or more on the dark and on the
light Windows taskbar. The "saving" disc is white with a dark edge: on a dark
taskbar the disc shows, on a light taskbar the edge and the arrow show.

The script draws with its own small rasterizer (8 x 8 samples per pixel), so
the ICO pixels and the SVG files come from the same numbers. The output is the
same on each run. Run design/icons/check_icons.py after this script.

Usage: python design/icons/make_icons.py
Only the Python standard library is necessary.
"""

from __future__ import annotations

import math
import struct
import zlib
from pathlib import Path

SIZES = (16, 20, 24, 32)
UNITS = 16.0  # the drawings use a 16 x 16 unit grid
SAMPLES = 8  # samples per pixel edge

ICON_DIR = Path(__file__).resolve().parent
ICO_DIR = ICON_DIR.parents[1] / "assets" / "tray"
PREVIEW_DIR = ICON_DIR / "preview"

GRAY = "#7f7f7f"
GREEN = "#2b9a40"
RED = "#e0443e"
WHITE = "#ffffff"
DARK = "#1f1f1f"

Point = tuple[float, float]

# Each layer: (kind, parameters, color). Later layers are on top.
#   ring: center x, center y, outer radius, inner radius
#   disc: center x, center y, radius
#   line: points, stroke width (round caps and joins)
#   poly: points, corner radius (the points are the polygon before rounding)
ICONS: dict[str, list[tuple[str, tuple, str]]] = {
    "off": [
        ("ring", (8.0, 8.0, 7.0, 5.0), GRAY),
    ],
    "buffering": [
        ("ring", (8.0, 8.0, 7.0, 5.0), GREEN),
        ("disc", (8.0, 8.0, 3.0), GREEN),
    ],
    "saving": [
        ("disc", (8.0, 8.0, 7.0), DARK),
        ("disc", (8.0, 8.0, 5.75), WHITE),
        ("line", (((8.0, 4.5), (8.0, 11.0)), 2.0), DARK),
        ("line", (((5.25, 8.25), (8.0, 11.0), (10.75, 8.25)), 2.0), DARK),
    ],
    "error": [
        ("poly", (((8.0, 2.0), (14.0, 13.0), (2.0, 13.0)), 1.0), RED),
        ("line", (((8.0, 6.0), (8.0, 9.0)), 2.0), WHITE),
        ("disc", (8.0, 11.5, 1.0), WHITE),
    ],
}

TITLES = {
    "off": "fn8: buffer off",
    "buffering": "fn8: buffering",
    "saving": "fn8: saving a clip",
    "error": "fn8: error",
}


def hex_to_rgb(color: str) -> tuple[int, int, int]:
    number = int(color[1:], 16)
    return number >> 16, (number >> 8) & 255, number & 255


def segment_distance(point: Point, start: Point, end: Point) -> float:
    """Distance from a point to a line segment."""
    px, py = point
    ax, ay = start
    bx, by = end
    dx, dy = bx - ax, by - ay
    length_squared = dx * dx + dy * dy
    position = 0.0 if length_squared == 0 else max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / length_squared))
    return math.hypot(px - (ax + position * dx), py - (ay + position * dy))


def inside_polygon(point: Point, points: tuple[Point, ...]) -> bool:
    px, py = point
    inside = False
    for (ax, ay), (bx, by) in zip(points, points[1:] + points[:1]):
        if (ay > py) != (by > py) and px < ax + (py - ay) * (bx - ax) / (by - ay):
            inside = not inside
    return inside


def covers(kind: str, parameters: tuple, point: Point) -> bool:
    """True if the layer covers the point. All values are in drawing units."""
    if kind == "ring":
        cx, cy, outer, inner = parameters
        return inner <= math.hypot(point[0] - cx, point[1] - cy) <= outer
    if kind == "disc":
        cx, cy, radius = parameters
        return math.hypot(point[0] - cx, point[1] - cy) <= radius
    if kind == "line":
        points, width = parameters
        return any(segment_distance(point, a, b) <= width / 2 for a, b in zip(points, points[1:]))
    if kind == "poly":
        points, radius = parameters
        if inside_polygon(point, points):
            return True
        return any(segment_distance(point, a, b) <= radius for a, b in zip(points, points[1:] + points[:1]))
    raise ValueError(kind)


def render(layers: list[tuple[str, tuple, str]], size: int) -> list[list[tuple[int, int, int, int]]]:
    """Draws the layers at size x size pixels. Returns rows of straight-alpha RGBA pixels."""
    unit = UNITS / size
    rows = []
    for y in range(size):
        row = []
        for x in range(size):
            red = green = blue = alpha = 0.0  # premultiplied
            for kind, parameters, color in layers:
                hits = sum(
                    covers(kind, parameters, ((x + (sx + 0.5) / SAMPLES) * unit, (y + (sy + 0.5) / SAMPLES) * unit))
                    for sy in range(SAMPLES)
                    for sx in range(SAMPLES)
                )
                coverage = hits / (SAMPLES * SAMPLES)
                if coverage == 0.0:
                    continue
                layer_red, layer_green, layer_blue = hex_to_rgb(color)
                red = layer_red * coverage + red * (1 - coverage)
                green = layer_green * coverage + green * (1 - coverage)
                blue = layer_blue * coverage + blue * (1 - coverage)
                alpha = coverage + alpha * (1 - coverage)
            if alpha == 0.0:
                row.append((0, 0, 0, 0))
            else:
                row.append((round(red / alpha), round(green / alpha), round(blue / alpha), round(alpha * 255)))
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


def number(value: float) -> str:
    return f"{value:g}"


def svg_file(state: str, layers: list[tuple[str, tuple, str]]) -> str:
    shapes = []
    for kind, parameters, color in layers:
        if kind == "ring":
            cx, cy, outer, inner = parameters
            shapes.append(
                f'<circle cx="{number(cx)}" cy="{number(cy)}" r="{number((outer + inner) / 2)}" fill="none" '
                f'stroke="{color}" stroke-width="{number(outer - inner)}"/>'
            )
        elif kind == "disc":
            cx, cy, radius = parameters
            shapes.append(f'<circle cx="{number(cx)}" cy="{number(cy)}" r="{number(radius)}" fill="{color}"/>')
        elif kind == "line":
            points, width = parameters
            path = " ".join(f"{number(x)},{number(y)}" for x, y in points)
            shapes.append(
                f'<polyline points="{path}" fill="none" stroke="{color}" stroke-width="{number(width)}" '
                'stroke-linecap="round" stroke-linejoin="round"/>'
            )
        elif kind == "poly":
            points, radius = parameters
            path = " ".join(f"{number(x)},{number(y)}" for x, y in points)
            shapes.append(
                f'<polygon points="{path}" fill="{color}" stroke="{color}" stroke-width="{number(radius * 2)}" '
                'stroke-linejoin="round"/>'
            )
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
    for state, layers in ICONS.items():
        images = {size: render(layers, size) for size in SIZES}
        (ICO_DIR / f"{state}.ico").write_bytes(ico_file(images))
        (ICON_DIR / f"{state}.svg").write_text(svg_file(state, layers), encoding="utf-8", newline="\n")
        for size, rows in images.items():
            (PREVIEW_DIR / f"{state}-{size}.png").write_bytes(png_file(rows))
        print(f"{state}: wrote {state}.svg, {state}.ico ({', '.join(str(size) for size in SIZES)} px), {len(SIZES)} previews")


if __name__ == "__main__":
    main()

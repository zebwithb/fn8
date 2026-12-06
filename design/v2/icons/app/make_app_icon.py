"""Makes the fn8 app icon: a clean "F8" (design version 2, WP-D5 and WP-D9).

The icon has 4 variants. Each variant shows the same 2 letters:
    A   tile                a solid white square with a black "F8"
    B   key cap             a black key with a white frame, a thick bottom edge and a white "F8"
    C   letters             a white "F8" with a black edge, no square
    B2  key cap with depth  a black key face with a white rim, a gray front side and a
                            white "F8" with round bowls in the 8. This variant ships.

A, B and C use 2 colors only: white (255, 255, 255) and black (0, 0, 0). All their
edges are horizontal or vertical: no curve, no slanted line, no gray pixel.
B2 has gray pixels in 2 places only: the front side of the key (1 flat tone, 140 of
255) and the curves of the 8. Each edge of its key and each edge of its F is on a
whole pixel. The corners of its key are square.
In each variant, the white parts show on a dark background and the black parts show
on a light background.

Sources:
    pixels/<variant>-<size>.txt  the drawings for 16, 20, 24 and 32 px, made by hand.
                                 "." is empty, "#" is black, "o" is white.
                                 B2 only: "=" is the tone of the front side. A digit
                                 from 1 to 9 is a pixel on a curve of the 8: white
                                 on that many tenths of a black pixel.
    MASTER (in this file)        the vector master of A, B and C for all other sizes.
                                 Its unit is 1/64 of the icon width. At 64, 128, 256,
                                 512 and 1024 px, each unit is a whole number of
                                 pixels. At other sizes (40, 48), the script moves
                                 each edge to a whole pixel and gives each line a
                                 whole number of pixels. Thus a line has the same
                                 width in each place and no edge is soft.
    KEY and LETTERS (in this     the vector master of B2 for all other sizes. The key
    file)                        has the unit of MASTER. The letters have their own
                                 unit: 1/512 of the icon width. The F is 3 rectangles.
                                 The 8 is 2 bowls. The outline and the hole of a bowl
                                 are rectangles with 4 round corners: each corner is a
                                 quarter of an ellipse. These shapes were drawn for fn8,
                                 after the letters of the picture that the owner chose
                                 (modern/out/B2-256.png). The script reads no font
                                 file, and the repo has no outline data of a font.
                                 The script computes each curve with whole numbers:
                                 16 x 16 sample points for each pixel. Thus each PC
                                 writes the same bytes.

Output of each run (the 4 variants):
    masters/<variant>.svg        the vector master, 256 units wide
    variants/<variant>.ico       16, 20, 24, 32, 40, 48, 64 and 256 px, 32-bit

Output of each run (the variant of --variant, default: RECOMMENDED):
    crates/fn8-ui/icons/icon.ico, icon.png (512 px), icon.icns and the other PNG files
    assets/app/fn8.svg

The output is the same on each run. After this script, run:
    python design/v2/icons/app/check.py
    python design/v2/icons/app/preview.py
    python design/v2/icons/app/b2_sheet.py

Do not use "tauri icon" for these files. It scales one picture to each size, so the
small sizes get gray, soft edges.

Usage: python design/v2/icons/app/make_app_icon.py [--variant A|B|C|B2] [--root FOLDER]
Only the Python standard library is necessary.
"""

from __future__ import annotations

import argparse
import struct
import zlib
from dataclasses import dataclass
from functools import lru_cache
from itertools import groupby
from math import isqrt
from pathlib import Path

APP_DIR = Path(__file__).resolve().parent
REPO = APP_DIR.parents[3]
PIXEL_DIR = APP_DIR / "pixels"

VARIANTS = ("A", "B", "C", "B2")
VARIANT_NAMES = {"A": "tile", "B": "key cap", "C": "letters", "B2": "key cap with depth"}
# The variants with the key of B2: a front side in the tone SIDE and round bowls in the 8.
DEPTH_VARIANTS = ("B2",)
# The owner chose B2 on 2026-12-06 with the words "this one", about the line
# "B2 depth: B1 with a flat gray front side" of the experiment (modern/sheet.png).
# Before that: "B is nicest. wondering if we can make a more modern version just to experiment".
RECOMMENDED = "B2"

PIXEL_SIZES = (16, 20, 24, 32)  # drawn by hand
ICO_SIZES = (16, 20, 24, 32, 40, 48, 64, 256)
UNITS = 64  # the master is 64 units wide
SVG_SIZE = 256

# Repo-relative folders of the output.
OWN_DIR = "design/v2/icons/app"
TAURI_DIR = "crates/fn8-ui/icons"
ASSET_DIR = "assets/app"

# The PNG files of the Tauri icon folder and their sizes in pixels.
TAURI_PNG = {
    "32x32.png": 32,
    "64x64.png": 64,
    "128x128.png": 128,
    "128x128@2x.png": 256,
    "icon.png": 512,
    "Square30x30Logo.png": 30,
    "Square44x44Logo.png": 44,
    "Square71x71Logo.png": 71,
    "Square89x89Logo.png": 89,
    "Square107x107Logo.png": 107,
    "Square142x142Logo.png": 142,
    "Square150x150Logo.png": 150,
    "Square284x284Logo.png": 284,
    "Square310x310Logo.png": 310,
    "StoreLogo.png": 50,
}
# The PNG images of the ICNS file: type and size in pixels.
ICNS_PNG = ((b"ic07", 128), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024), (b"ic11", 32), (b"ic12", 64), (b"ic13", 256), (b"ic14", 512))

BLACK = 0
WHITE = 255
SIDE = 140  # B2: the 1 flat gray tone of the front side of the key

# The characters of pixels/*.txt and their gray levels. "." is an empty pixel.
# A digit n is white on n tenths of a black pixel: 5 is the level 128.
PIXEL_LEVELS = {"#": BLACK, "o": WHITE, "=": SIDE, **{str(tenths): (WHITE * tenths + 5) // 10 for tenths in range(1, 10)}}

# One filled rectangle: gray level, left, top, right, bottom. Later rectangles are on top.
Rect = tuple[int, int, int, int, int]
# One box in pixels: left, top, right, bottom. Right and bottom are not in the box.
Box = tuple[int, int, int, int]


@dataclass
class Bitmap:
    """A square picture. Each pixel has a gray level and an alpha value."""

    size: int
    gray: bytearray
    alpha: bytearray

    @classmethod
    def empty(cls, size: int) -> Bitmap:
        return cls(size, bytearray(size * size), bytearray(size * size))

    def fill(self, rect: Rect) -> None:
        level, left, top, right, bottom = rect
        if not (0 <= left < right <= self.size and 0 <= top < bottom <= self.size):
            raise ValueError(f"the rectangle {rect} does not fit in {self.size} px")
        width = right - left
        for y in range(top, bottom):
            start = y * self.size + left
            self.gray[start : start + width] = bytes((level,)) * width
            self.alpha[start : start + width] = b"\xff" * width

    def rgba_rows(self) -> list[bytes]:
        """The rows from the top down. Each pixel is 4 bytes: red, green, blue, alpha."""
        rows = []
        for y in range(self.size):
            gray = self.gray[y * self.size : (y + 1) * self.size]
            row = bytearray(4 * self.size)
            row[0::4] = row[1::4] = row[2::4] = gray
            row[3::4] = self.alpha[y * self.size : (y + 1) * self.size]
            rows.append(bytes(row))
        return rows


# ---------------------------------------------------------------- vector master


@dataclass(frozen=True)
class Spec:
    """One variant in units. 64 units are the icon width. Positions start at the top left corner."""

    square: int  # left and top edge of the square (A, B)
    edge: int  # width of the black edge
    frame: int  # width of the white frame of the key cap (B)
    bar: int  # height of the thick bottom edge of the key cap (B)
    stroke: int  # width of each line of a letter
    notch: int  # depth of the cut at each side of the 8. Without it, the 8 looks like a B or a 0.
    left: int  # left edge of the F
    f_right: int  # right end of the top line of the F
    arm_right: int  # right end of the middle line of the F
    eight_left: int
    right: int  # right edge of the 8
    top: int
    middle: int  # top of the middle line of the F and of the 8
    bottom: int


MASTER = {
    "A": Spec(square=4, edge=2, frame=0, bar=0, stroke=6, notch=2, left=10, f_right=28, arm_right=24, eight_left=34, right=54, top=14, middle=28, bottom=50),
    "B": Spec(square=4, edge=2, frame=4, bar=8, stroke=4, notch=1, left=14, f_right=28, arm_right=25, eight_left=34, right=50, top=14, middle=27, bottom=46),
    "C": Spec(square=0, edge=2, frame=0, bar=0, stroke=8, notch=2, left=6, f_right=28, arm_right=24, eight_left=34, right=58, top=6, middle=26, bottom=58),
}


def master_rects(variant: str, size: int) -> list[Rect]:
    """The vector master of one variant at `size` pixels. Each edge is on a whole pixel.

    For B2 these are the key and the F. The 8 has curves: see eight_cover.
    """
    if variant in DEPTH_VARIANTS:
        parts = depth(size)
        return [*parts.key, *((WHITE, *box) for box in parts.f_boxes)]
    spec = MASTER[variant]

    def at(units: int) -> int:
        """A position in pixels. A position and its mirror position get the same distance from the center."""
        if 2 * units > UNITS:
            return size - at(UNITS - units)
        return (2 * units * size + UNITS) // (2 * UNITS)

    def line(units: int) -> int:
        """The width of a line in pixels: 1 or more, the same in each place."""
        return max(1, (2 * units * size + UNITS) // (2 * UNITS))

    left, f_right, arm_right, eight_left, right = at(spec.left), at(spec.f_right), at(spec.arm_right), at(spec.eight_left), at(spec.right)
    top, middle, bottom = at(spec.top), at(spec.middle), at(spec.bottom)
    stroke, notch, edge = line(spec.stroke), line(spec.notch), line(spec.edge)
    if variant == "C":
        # Each letter has its own black edge. One empty pixel or more stays between the 2 edges.
        edge = min(edge, (eight_left - f_right - 1) // 2)
        space = (left - edge, top - edge, size - right - edge, size - bottom - edge)
        rects: list[Rect] = []
        ink = WHITE
    else:
        low, high = at(spec.square), size - at(spec.square)
        frame, bar = (line(spec.frame), line(spec.bar)) if variant == "B" else (0, 0)
        inner = (low + edge + frame, low + edge + frame, high - edge - frame, high - edge - bar)
        space = (left - inner[0] - 1, top - inner[1] - 1, inner[2] - right - 1, inner[3] - bottom - 1)
        rects = [(BLACK, low, low, high, high), (WHITE, low + edge, low + edge, high - edge, high - edge)]
        if variant == "B":
            rects.append((BLACK, *inner))
        ink = WHITE if variant == "B" else BLACK
    parts = (
        edge - 1,
        *space,  # around the letters
        stroke - notch - 1,
        arm_right - left - stroke - 1,
        f_right - arm_right,
        eight_left - f_right - 1,
        right - eight_left - 2 * stroke - 1,  # the holes of the 8
        middle - top - stroke - 1,
        bottom - middle - 2 * stroke - 1,
    )
    if min(parts) < 0:
        raise ValueError(f"variant {variant} has no vector drawing at {size} px: a part has no room")
    f_rects = [
        (ink, left, top, left + stroke, bottom),
        (ink, left, top, f_right, top + stroke),
        (ink, left, middle, arm_right, middle + stroke),
    ]
    eight_rects = [
        (ink, eight_left, top, right, top + stroke),
        (ink, eight_left + notch, middle, right - notch, middle + stroke),
        (ink, eight_left, bottom - stroke, right, bottom),
        (ink, eight_left, top, eight_left + stroke, middle),
        (ink, right - stroke, top, right, middle),
        (ink, eight_left, middle + stroke, eight_left + stroke, bottom),
        (ink, right - stroke, middle + stroke, right, bottom),
    ]
    if variant == "C":
        # The edge follows the F. Around the 8 the edge is one box, so the holes and the notches of the 8 are black.
        rects += [(BLACK, x0 - edge, y0 - edge, x1 + edge, y1 + edge) for _, x0, y0, x1, y1 in [*f_rects, (ink, eight_left, top, right, bottom)]]
    return rects + f_rects + eight_rects


# ---------------------------------------------------------------- vector master of B2

LETTER_UNITS = 512  # the letters of B2 have their own unit: 512 letter units are the icon width
SAMPLES = 16  # sample points for each pixel, across and down


@dataclass(frozen=True)
class KeySpec:
    """The key of B2 in units. 64 units are the icon width. Positions start at the top left corner."""

    square: int  # left and top edge of the key
    edge: int  # width of the black edge. Half a pixel goes down: 1 px at 48 px.
    face: int  # left and top edge of the black face. The white rim is between the edge and the face.
    face_bottom: int  # bottom edge of the face. Below it: the rim, then the front side down to the edge.


@dataclass(frozen=True)
class Oval:
    """One closed line of the 8 in letter units: a rectangle with 4 round corners.

    Each corner is a quarter of an ellipse. The middle of the shape is the center line of
    the 8. `top` and `bottom` are down from the top of the F.
    """

    half: int  # half of the width
    top: int
    bottom: int
    top_rx: int  # the 2 top corners: the radius across
    top_ry: int  # and the radius down
    bottom_rx: int  # the 2 bottom corners
    bottom_ry: int


@dataclass(frozen=True)
class LetterSpec:
    """The "F" and the "8" of B2 in letter units. Positions start at the left edge and at the top of the F."""

    cap: int  # height of the F
    stem: int  # width of the upright line of the F
    arm: int  # height of the top line and of the middle line of the F
    f_right: int  # right end of the top line of the F
    arm_right: int  # right end of the middle line of the F
    middle: int  # top of the middle line of the F
    axis: int  # center line of the 8
    bowls: tuple[tuple[Oval, Oval], tuple[Oval, Oval]]  # the top and the bottom bowl of the 8: (outline, hole). The bowls overlap at the middle.

    @property
    def right(self) -> int:
        """The right edge of the 8."""
        return self.axis + max(outline.half for outline, _ in self.bowls)


# The parts of the pictures that the owner chose: at 256 px a margin of 16 px, an edge of 8 px,
# a rim of 8 px and a front side of 32 px. At 48 px: 3, 1, 2 and 6 px.
KEY = KeySpec(square=4, edge=2, face=8, face_bottom=48)
# Measured in modern/out/B2-256.png (2 letter units are 1 px there): the F is 88 px high and its
# lines are 16 and 15 px wide. The 8 goes 1 px above and 1 px below the F, as a round letter does.
# The corners of the 8 are smaller than half of a bowl: the bowls have short straight sides, as
# the letters of the app have (Cascadia Mono Bold). The numbers are the best fit to that picture.
LETTERS = LetterSpec(
    cap=176,
    stem=32,
    arm=30,
    f_right=120,
    arm_right=96,
    middle=80,
    axis=203,
    bowls=(
        (
            Oval(half=57, top=-2, bottom=85, top_rx=49, top_ry=40, bottom_rx=56, bottom_ry=39),
            Oval(half=23, top=29, bottom=68, top_rx=19, top_ry=19, bottom_rx=23, bottom_ry=18),
        ),
        (
            Oval(half=62, top=80, bottom=178, top_rx=60, top_ry=43, bottom_rx=54, bottom_ry=45),
            Oval(half=27, top=98, bottom=147, top_rx=27, top_ry=20, bottom_rx=24, bottom_ry=20),
        ),
    ),
)


@dataclass(frozen=True)
class Depth:
    """B2 at one size, in pixels. Each number is a whole number."""

    key: tuple[Rect, ...]  # the black edge, the front side, the white rim, the black face
    face: Box
    f_boxes: tuple[Box, Box, Box]  # the upright line, the top line and the middle line of the F
    cap: int  # height of the F
    axis: int  # center line of the 8 in halves of a pixel: the 8 is the same at its left and at its right


@lru_cache(maxsize=None)
def depth(size: int) -> Depth:
    """The key and the F of B2 at `size` pixels. Each edge is on a whole pixel."""

    def at(units: int) -> int:
        return (2 * units * size + UNITS) // (2 * UNITS)

    low = at(KEY.square)
    high = size - low
    edge = max(1, KEY.edge * size // UNITS)
    face = (at(KEY.face), at(KEY.face), size - at(KEY.face), size - at(UNITS - KEY.face_bottom))
    frame = face[0] - low - edge
    rim = (low + edge, low + edge, high - edge, face[3] + frame)
    side = (rim[0], rim[3], rim[2], high - edge)

    # The F is `cap` pixels high. Half a pixel goes down: 16 px at 48 px, as in the picture that the owner chose.
    cap = (LETTERS.cap * size + LETTER_UNITS // 2 - 1) // LETTER_UNITS

    def line(letter_units: int) -> int:
        """A length of the letters in pixels: 1 or more."""
        return max(1, (2 * letter_units * cap + LETTERS.cap) // (2 * LETTERS.cap))

    # The letters are in the middle of the face.
    left = face[0] + ((face[2] - face[0]) * LETTERS.cap - LETTERS.right * cap + LETTERS.cap) // (2 * LETTERS.cap)
    top = face[1] + (face[3] - face[1] - cap) // 2
    stem, arm, middle = line(LETTERS.stem), line(LETTERS.arm), line(LETTERS.middle)
    f_right, arm_right = left + line(LETTERS.f_right), left + line(LETTERS.arm_right)
    axis = 2 * left + (4 * LETTERS.axis * cap + LETTERS.cap) // (2 * LETTERS.cap)
    parts = (
        frame - 1,
        side[3] - side[1] - 1,
        left - face[0] - 1,
        top - face[1] - 1,
        arm_right - left - stem - 1,
        f_right - arm_right,
        middle - arm - 1,
        cap - middle - arm - 1,
    )
    if cap < 1 or min(parts) < 0:
        raise ValueError(f"variant B2 has no vector drawing at {size} px: a part has no room")
    return Depth(
        key=((BLACK, low, low, high, high), (SIDE, *side), (WHITE, *rim), (BLACK, *face)),
        face=face,
        f_boxes=((left, top, left + stem, top + cap), (left, top, f_right, top + arm), (left, top + middle, arm_right, top + middle + arm)),
        cap=cap,
        axis=axis,
    )


@lru_cache(maxsize=None)
def eight_cover(size: int) -> tuple[tuple[int, int, int], ...]:
    """The 8 of B2 at `size` pixels: (x, y, part) for each pixel that the 8 touches.

    `part` is the number of the 256 sample points of the pixel (16 x 16) that are in the 8.
    All numbers are whole numbers, so each PC gives the same result. Positions are in
    1/32 of a pixel: the sample points are at the odd positions.
    """
    parts = depth(size)
    scale = 2 * SAMPLES * parts.cap  # LETTERS.cap letter units are `scale` positions
    axis = SAMPLES * parts.axis
    top = 2 * SAMPLES * parts.f_boxes[0][1]

    def span(y: int, oval: Oval) -> tuple[int, int] | None:
        """The sample points of the row at `y` that are in one shape: the first, and 1 after the last."""
        down = (y - top) * LETTERS.cap
        if not oval.top * scale <= down <= oval.bottom * scale:
            return None
        straight, bend = oval.half * scale, 0
        corners = ((oval.top_rx, oval.top_ry, (oval.top + oval.top_ry) * scale - down), (oval.bottom_rx, oval.bottom_ry, down - (oval.bottom - oval.bottom_ry) * scale))
        for rx, ry, inside in corners:
            if inside > 0:  # the row goes through 2 corners: the quarter of an ellipse gives the width
                straight = (oval.half - rx) * scale
                bend = isqrt(rx * rx * (ry * ry * scale * scale - inside * inside) // (ry * ry))
        reach = (straight + bend) // LETTERS.cap
        first, end = (axis - reach) // 2, (axis + reach - 1) // 2 + 1
        return (first, end) if first < end else None

    first_row = top // (2 * SAMPLES) + min(outline.top * parts.cap // LETTERS.cap for outline, _ in LETTERS.bowls)
    end_row = top // (2 * SAMPLES) - min(-outline.bottom * parts.cap // LETTERS.cap for outline, _ in LETTERS.bowls)
    cover = []
    for row in range(first_row, end_row):
        counts: dict[int, int] = {}
        for sample in range(row * SAMPLES, (row + 1) * SAMPLES):
            y = 2 * sample + 1
            pieces = []
            for outline, gap in LETTERS.bowls:
                outer = span(y, outline)
                if outer is None:
                    continue
                hole = span(y, gap)
                pieces += [outer] if hole is None else [(outer[0], min(hole[0], outer[1])), (max(hole[1], outer[0]), outer[1])]
            reached = 0  # the 2 bowls overlap: count each sample point 1 time
            for first, end in sorted(pieces):
                first = max(first, reached)
                if first >= end:
                    continue
                reached = end
                for x in range(first // SAMPLES, (end - 1) // SAMPLES + 1):
                    counts[x] = counts.get(x, 0) + min(end, (x + 1) * SAMPLES) - max(first, x * SAMPLES)
        cover += [(x, row, part) for x, part in sorted(counts.items())]
    left, face_top, right, bottom = parts.face
    if not cover or any(not (max(left + 1, parts.f_boxes[1][2]) <= x < right - 1 and face_top < y < bottom - 1) for x, y, _ in cover):
        raise ValueError(f"variant B2 has no vector drawing at {size} px: the 8 has no room")
    return tuple(cover)


# ---------------------------------------------------------------- bitmaps


def read_pixels(variant: str, size: int) -> Bitmap:
    """Reads one drawing that was made by hand."""
    path = PIXEL_DIR / f"{variant}-{size}.txt"
    rows = path.read_text(encoding="ascii").split()
    if len(rows) != size or any(len(row) != size or set(row) - {".", *PIXEL_LEVELS} for row in rows):
        raise ValueError(f"{path.name} must have {size} rows of {size} characters from '.', '#', 'o', '=' and the digits 1 to 9")
    bitmap = Bitmap.empty(size)
    for y, row in enumerate(rows):
        for x, character in enumerate(row):
            if character != ".":
                bitmap.fill((PIXEL_LEVELS[character], x, y, x + 1, y + 1))
    return bitmap


def bitmap(variant: str, size: int) -> Bitmap:
    """One variant at one size: the drawing by hand if there is one, else the vector master."""
    if size in PIXEL_SIZES:
        return read_pixels(variant, size)
    result = Bitmap.empty(size)
    for rect in master_rects(variant, size):
        result.fill(rect)
    if variant in DEPTH_VARIANTS:
        # The 8 is white on the black face. A pixel on a curve gets the part of white that covers it.
        for x, y, part in eight_cover(size):
            result.gray[y * size + x] = (2 * WHITE * part + SAMPLES * SAMPLES) // (2 * SAMPLES * SAMPLES)
    return result


# ---------------------------------------------------------------- file formats


def png_file(image: Bitmap) -> bytes:
    """A PNG file: 8 bits for each of red, green, blue and alpha."""

    def chunk(kind: bytes, body: bytes) -> bytes:
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    raw = b"".join(b"\x00" + row for row in image.rgba_rows())
    header = struct.pack(">IIBBBBB", image.size, image.size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def dib_image(image: Bitmap) -> bytes:
    """One ICO image: BITMAPINFOHEADER, 32-bit BGRA rows from the bottom up, then the 1-bit AND mask."""
    size = image.size
    header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, size * size * 4, 0, 0, 0, 0)
    mask_row_bytes = ((size + 31) // 32) * 4
    mask = bytearray()
    for y in reversed(range(size)):
        bits = bytearray(mask_row_bytes)
        for x in range(size):
            if image.alpha[y * size + x] == 0:
                bits[x // 8] |= 0x80 >> (x % 8)
        mask += bits
    # Red, green and blue are equal, so RGBA and BGRA have the same bytes.
    return header + b"".join(reversed(image.rgba_rows())) + bytes(mask)


def ico_file(images: list[Bitmap]) -> bytes:
    """An ICO file. The 256 px image is a PNG (the Windows convention), the smaller images are bitmaps."""
    data = [png_file(image) if image.size >= 256 else dib_image(image) for image in images]
    directory = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    for image, body in zip(images, data):
        directory += struct.pack("<BBBBHHII", image.size % 256, image.size % 256, 0, 0, 1, 32, len(body), offset)
        offset += len(body)
    return directory + b"".join(data)


def icns_runs(data: bytes) -> bytes:
    """The run-length code of the ICNS types is32 and il32, for one color channel."""
    out = bytearray()
    index = 0
    while index < len(data):
        run = 1
        while index + run < len(data) and run < 130 and data[index + run] == data[index]:
            run += 1
        if run >= 3:
            out += bytes((run + 125, data[index]))
            index += run
            continue
        start = index
        while index < len(data) and index - start < 128:
            if index + 2 < len(data) and data[index] == data[index + 1] == data[index + 2]:
                break
            index += 1
        out += bytes((index - start - 1,)) + data[start:index]
    return bytes(out)


def icns_file(variant: str) -> bytes:
    """An ICNS file with the same images that "tauri icon" makes: 16 and 32 px as RGB and mask, the others as PNG."""

    def entry(kind: bytes, body: bytes) -> bytes:
        return kind + struct.pack(">I", len(body) + 8) + body

    small, large = bitmap(variant, 16), bitmap(variant, 32)
    parts = [
        entry(b"is32", icns_runs(bytes(small.gray)) * 3),
        entry(b"s8mk", bytes(small.alpha)),
        entry(b"il32", icns_runs(bytes(large.gray)) * 3),
        entry(b"l8mk", bytes(large.alpha)),
    ]
    parts += [entry(kind, png_file(bitmap(variant, size))) for kind, size in ICNS_PNG]
    body = b"".join(parts)
    return b"icns" + struct.pack(">I", len(body) + 8) + body


def svg_number(halves: int) -> str:
    """A position of the SVG file. The letters of B2 are on halves of a unit."""
    return f"{halves // 2}.5" if halves % 2 else str(halves // 2)


def eight_outline() -> str:
    """The 8 of B2 as the path data of the SVG file: lines and arcs. A hole goes the other way around."""
    parts = depth(SVG_SIZE)
    if 2 * parts.cap != LETTERS.cap:
        raise ValueError("in the SVG file, 1 letter unit must be half a unit")
    top = 2 * parts.f_boxes[0][1]
    shapes = []
    for bowl in LETTERS.bowls:
        for oval, way in zip(bowl, (1, -1)):

            def x(across: int) -> str:
                return svg_number(parts.axis + way * across)

            def arc(rx: int, ry: int, across: int, down: int) -> str:
                return f"A{svg_number(rx)} {svg_number(ry)} 0 0 {(way + 1) // 2} {x(across)} {svg_number(top + down)}"

            # A line with no length is not written: a corner can be as wide as half of the shape.
            shapes.append(
                f"M{x(oval.top_rx - oval.half)} {svg_number(top + oval.top)}"
                + (f"H{x(oval.half - oval.top_rx)}" if oval.half > oval.top_rx else "")
                + arc(oval.top_rx, oval.top_ry, oval.half, oval.top + oval.top_ry)
                + f"V{svg_number(top + oval.bottom - oval.bottom_ry)}"
                + arc(oval.bottom_rx, oval.bottom_ry, oval.half - oval.bottom_rx, oval.bottom)
                + (f"H{x(oval.bottom_rx - oval.half)}" if oval.half > oval.bottom_rx else "")
                + arc(oval.bottom_rx, oval.bottom_ry, -oval.half, oval.bottom - oval.bottom_ry)
                + f"V{svg_number(top + oval.top + oval.top_ry)}"
                + arc(oval.top_rx, oval.top_ry, oval.top_rx - oval.half, oval.top)
                + "Z"
            )
    return " ".join(shapes)


def svg_file(variant: str) -> bytes:
    """The vector master as an SVG file, 256 units wide.

    Each path has horizontal and vertical lines only. The exception is the 8 of B2: its path
    has arcs, and the attribute data-letter marks it. check.py permits a curve in such a path only.
    """
    title = f"fn8 app icon, variant {variant} ({VARIANT_NAMES[variant]})"

    def outline(boxes: list[Box]) -> str:
        return " ".join(f"M{left} {top}H{right}V{bottom}H{left}Z" for left, top, right, bottom in boxes)

    letters = variant in DEPTH_VARIANTS
    rects = list(depth(SVG_SIZE).key) if letters else master_rects(variant, SVG_SIZE)
    paths = []
    for level, group in groupby(rects, key=lambda rect: rect[0]):
        paths.append(f'  <path fill="#{bytes((level,) * 3).hex()}" d="{outline([rect[1:] for rect in group])}"/>\n')
    if letters:
        paths.append(f'  <path data-letter="F" fill="#ffffff" d="{outline(list(depth(SVG_SIZE).f_boxes))}"/>\n')
        paths.append(f'  <path data-letter="8" fill="#ffffff" shape-rendering="geometricPrecision" d="{eight_outline()}"/>\n')
    text = (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {SVG_SIZE} {SVG_SIZE}" width="{SVG_SIZE}" height="{SVG_SIZE}" '
        f'shape-rendering="crispEdges" role="img" aria-label="{title}" data-variant="{variant}">\n'
        f"  <title>{title}</title>\n" + "".join(paths) + "</svg>\n"
    )
    return text.encode("utf-8")


# ---------------------------------------------------------------- output


def build(variant: str) -> dict[str, bytes]:
    """All files of one run. The key is the path from the repo root."""
    files = {}
    for each in VARIANTS:
        files[f"{OWN_DIR}/masters/{each}.svg"] = svg_file(each)
        files[f"{OWN_DIR}/variants/{each}.ico"] = ico_file([bitmap(each, size) for size in ICO_SIZES])
    files[f"{TAURI_DIR}/icon.ico"] = files[f"{OWN_DIR}/variants/{variant}.ico"]
    files[f"{TAURI_DIR}/icon.icns"] = icns_file(variant)
    for name, size in TAURI_PNG.items():
        files[f"{TAURI_DIR}/{name}"] = png_file(bitmap(variant, size))
    files[f"{ASSET_DIR}/fn8.svg"] = files[f"{OWN_DIR}/masters/{variant}.svg"]
    return files


def main() -> None:
    parser = argparse.ArgumentParser(description="Makes the fn8 app icon.")
    parser.add_argument("--variant", choices=VARIANTS, default=RECOMMENDED, help=f"the variant for the app files (default: {RECOMMENDED})")
    parser.add_argument("--root", type=Path, default=REPO, help="the folder that gets the output (default: the repo)")
    arguments = parser.parse_args()
    files = build(arguments.variant)
    for name, content in files.items():
        path = arguments.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        # Git on Windows can give a text file other line ends. Such a file has the content of this run: it stays as it is.
        if path.suffix == ".svg" and path.is_file() and path.read_bytes().replace(b"\r\n", b"\n") == content:
            continue
        path.write_bytes(content)
    print(f"variant {arguments.variant} ({VARIANT_NAMES[arguments.variant]}) is the app icon: wrote {len(files)} files to {arguments.root}")
    print(f"  {TAURI_DIR}/icon.ico ({', '.join(str(size) for size in ICO_SIZES)} px), icon.icns, {len(TAURI_PNG)} PNG files")
    print(f"  {ASSET_DIR}/fn8.svg")
    print(f"  {OWN_DIR}/masters/ and variants/: the {len(VARIANTS)} variants")


if __name__ == "__main__":
    main()

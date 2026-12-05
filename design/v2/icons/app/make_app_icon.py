"""Makes the fn8 app icon: a clean "F8" (design version 2, WP-D5).

The icon has 3 variants. Each variant shows the same 2 letters:
    A  tile     a solid white square with a black "F8"
    B  key cap  a black key with a white frame, a thick bottom edge and a white "F8"
    C  letters  a white "F8" with a black edge, no square

Each variant uses 2 colors only: white (255, 255, 255) and black (0, 0, 0). The
white parts show on a dark background. The black parts show on a light
background. All edges are horizontal or vertical: no curve, no slanted line, no
gray pixel.

Sources:
    pixels/<variant>-<size>.txt  the drawings for 16, 20, 24 and 32 px, made by hand.
                                 "." is empty, "#" is black, "o" is white.
    MASTER (in this file)        the vector master for all other sizes. Its unit is
                                 1/64 of the icon width. At 64, 128, 256, 512 and
                                 1024 px, each unit is a whole number of pixels. At
                                 other sizes (40, 48), the script moves each edge
                                 to a whole pixel and gives each line a whole number
                                 of pixels. Thus a line has the same width in each
                                 place and no edge is soft.

Output of each run (the 3 variants):
    masters/<variant>.svg        the vector master, 256 units wide
    variants/<variant>.ico       16, 20, 24, 32, 40, 48, 64 and 256 px, 32-bit

Output of each run (the variant of --variant, default: RECOMMENDED):
    crates/fn8-ui/icons/icon.ico, icon.png (512 px), icon.icns and the other PNG files
    assets/app/fn8.svg

The output is the same on each run. After this script, run:
    python design/v2/icons/app/check.py
    python design/v2/icons/app/preview.py

Do not use "tauri icon" for these files. It scales one picture to each size, so the
small sizes get gray, soft edges.

Usage: python design/v2/icons/app/make_app_icon.py [--variant A|B|C] [--root FOLDER]
Only the Python standard library is necessary.
"""

from __future__ import annotations

import argparse
import struct
import zlib
from dataclasses import dataclass
from itertools import groupby
from pathlib import Path

APP_DIR = Path(__file__).resolve().parent
REPO = APP_DIR.parents[3]
PIXEL_DIR = APP_DIR / "pixels"

VARIANTS = ("A", "B", "C")
VARIANT_NAMES = {"A": "tile", "B": "key cap", "C": "letters"}
# The owner picked B as the closest ("icon B seems p good", 2026-12-05) and asked for a
# terminal-style spin-off of it (WP-D6). B is the app icon until then.
RECOMMENDED = "B"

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

# One filled rectangle: gray level, left, top, right, bottom. Later rectangles are on top.
Rect = tuple[int, int, int, int, int]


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
    """The vector master of one variant at `size` pixels. Each edge is on a whole pixel."""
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


# ---------------------------------------------------------------- bitmaps


def read_pixels(variant: str, size: int) -> Bitmap:
    """Reads one drawing that was made by hand."""
    path = PIXEL_DIR / f"{variant}-{size}.txt"
    rows = path.read_text(encoding="ascii").split()
    if len(rows) != size or any(len(row) != size or set(row) - set(".#o") for row in rows):
        raise ValueError(f"{path.name} must have {size} rows of {size} characters from '.', '#' and 'o'")
    bitmap = Bitmap.empty(size)
    for y, row in enumerate(rows):
        for x, character in enumerate(row):
            if character != ".":
                bitmap.fill((BLACK if character == "#" else WHITE, x, y, x + 1, y + 1))
    return bitmap


def bitmap(variant: str, size: int) -> Bitmap:
    """One variant at one size: the drawing by hand if there is one, else the vector master."""
    if size in PIXEL_SIZES:
        return read_pixels(variant, size)
    result = Bitmap.empty(size)
    for rect in master_rects(variant, size):
        result.fill(rect)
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


def svg_file(variant: str) -> bytes:
    """The vector master as an SVG file, 256 units wide. Each path has horizontal and vertical lines only."""
    title = f"fn8 app icon, variant {variant} ({VARIANT_NAMES[variant]})"
    paths = []
    for level, group in groupby(master_rects(variant, SVG_SIZE), key=lambda rect: rect[0]):
        outline = " ".join(f"M{left} {top}H{right}V{bottom}H{left}Z" for _, left, top, right, bottom in group)
        paths.append(f'  <path fill="{"#ffffff" if level == WHITE else "#000000"}" d="{outline}"/>\n')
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
        path.write_bytes(content)
    print(f"variant {arguments.variant} ({VARIANT_NAMES[arguments.variant]}) is the app icon: wrote {len(files)} files to {arguments.root}")
    print(f"  {TAURI_DIR}/icon.ico ({', '.join(str(size) for size in ICO_SIZES)} px), icon.icns, {len(TAURI_PNG)} PNG files")
    print(f"  {ASSET_DIR}/fn8.svg")
    print(f"  {OWN_DIR}/masters/ and variants/: the {len(VARIANTS)} variants")


if __name__ == "__main__":
    main()

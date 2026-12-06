"""Draws the fn8 app icon experiment "a more modern key cap" (WP-D7).

This is an experiment. It makes pictures for the owner. It changes no file that ships.
The owner chose B2 on 2026-12-06. The icon that ships is variant B2 of make_app_icon.py now.
The pictures out/B2-<size>.png are the pictures that the owner chose: ../check.py compares
the icon with them. The name "(now)" of B is the state at the time of the experiment.

The pictures (each at 16, 24, 32, 48 and 256 px, transparent background):
    B   key cap (now)  the app icon that shipped then, from make_app_icon.py, not changed
    B1  app key        B with the letters of the app, more space, a thinner frame
    B2  depth          B1 with a top face and a gray front side
    B3  shadow         B1 with a hard shadow at an offset
    B4  soft (round)   B1 with a small corner radius and a slight gradient
    B5  wide key       B1 on a key that is less high than wide          (second sheet)
    B6  tonal          B1 without the white frame, in gray tones        (second sheet)
    B7  slab           B1 with a solid white slab as the hard shadow    (second sheet)

How a picture is made:
    The key   FIT (in this file) gives each part of the key in whole pixels for each
              size. Each part is a filled rectangle in one flat tone. Only B4 has round
              corners and a gradient: 8 times more pixels are drawn, then averaged.
    Letters   16, 24 and 32 px: PIXEL_LETTERS (in this file), drawn by hand on the pixel
              grid. "#" is a full pixel, "." is empty, a digit is a part of a pixel
              (5 = 50 %). A digit is on a curve of the "8" only. The "F" has full
              pixels only.
              48 and 256 px: "F8" from the installed font Cascadia Mono, weight 700
              (Bold), the typeface of the app. The script reads the font file of
              Windows. The repo has no copy of the font and no outline data.

Output of each run:
    out/<name>-<size>.png   8 names, 5 sizes
    sheet.png               B, B1, B2, B3, B4: a large picture and the true pixels
    sheet-zoom.png          the 16 px and the 24 px pictures, 8 times larger
    sheet-more.png          B1, B5, B6, B7 in the layout of sheet.png

The output has the same bytes on each run on one PC. After this script, run:
    python design/v2/icons/app/modern/check_modern.py

Usage: python design/v2/icons/app/modern/make_modern.py [--to FOLDER]
The Python packages "Pillow" and "numpy" are necessary. The script opens no window.
"""

from __future__ import annotations

import argparse
import math
import os
import sys
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

# The script loads make_app_icon.py as a module. It must leave no __pycache__ folder next to it.
sys.dont_write_bytecode = True

MODERN_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(MODERN_DIR.parent))

import make_app_icon as maker  # noqa: E402

SIZES = (16, 24, 32, 48, 256)
SMALL_SIZES = (16, 24, 32)  # fitted to the pixel grid by hand
MAIN = ("B", "B1", "B2", "B3", "B4")
MORE = ("B5", "B6", "B7")
NAMES = MAIN + MORE
LABELS = {
    "B": "key cap (now)",
    "B1": "app key",
    "B2": "depth",
    "B3": "shadow",
    "B4": "soft (round)",
    "B5": "wide key",
    "B6": "tonal",
    "B7": "slab",
}
# The variants with soft edges on purpose. All other variants have flat tones only.
SOFT = ("B4",)

FONT_FILE = Path(os.environ.get("WINDIR", r"C:\Windows")) / "Fonts" / "CascadiaMono.ttf"
FONT_WEIGHT = 700  # Bold, the weight of --font-display in ui/src/styles/tokens.css
LABEL_WEIGHT = 400

BLACK = 0
WHITE = 255
# B2: the front side of the key. The light comes from above, so the side is darker than the frame.
SIDE = 0x8C
# B6: the top face and its front side.
TONAL_FACE = 0x2E
TONAL_SIDE = 0x80
# B4: the gradient of the top face, from the top left corner to the bottom right corner.
SOFT_FACE = (0x3A, 0x08)
# The flat tones of each key without its letters at 16, 24 and 32 px. B4 has no entry: it is soft.
TONES = {
    "B": (BLACK, WHITE),
    "B1": (BLACK, WHITE),
    "B2": (BLACK, SIDE, WHITE),
    "B3": (BLACK, WHITE),
    "B5": (BLACK, WHITE),
    "B6": (BLACK, TONAL_FACE, TONAL_SIDE),
    "B7": (BLACK, WHITE),
}
# The tone of the face behind the letters.
FACE_TONE = {"B1": BLACK, "B2": BLACK, "B3": BLACK, "B5": BLACK, "B6": TONAL_FACE, "B7": BLACK}

Box = tuple[int, int, int, int]  # left, top, right, bottom. Right and bottom are not in the box.
Rect = tuple[int, int, int, int, int]  # tone, then a box. Later rectangles are on top.


@dataclass(frozen=True)
class Fit:
    """The parts of the key at one size, in pixels."""

    margin: int  # empty pixels around the key
    edge: int  # the black edge. It shows the key on a light background.
    frame: int  # the white frame
    bar: int  # the thick bottom edge: the white pixels below the face
    side: int  # B2 and B6: the height of the front side
    shift: int  # B3 and B7: the offset of the shadow, to the right and down
    line: int  # B3: the white line around the shadow
    crop: int  # B5: rows that the key loses at the top and at the bottom
    cap: float  # the height of the letters
    radius: float  # B4: the radius of the outer corners (2 px at 48 px, the Windows 11 guideline)


FIT = {
    16: Fit(margin=0, edge=1, frame=1, bar=2, side=3, shift=2, line=1, crop=1, cap=7, radius=1.0),
    24: Fit(margin=1, edge=1, frame=1, bar=3, side=4, shift=2, line=1, crop=1, cap=10, radius=1.0),
    32: Fit(margin=2, edge=1, frame=1, bar=4, side=5, shift=2, line=1, crop=2, cap=13, radius=4 / 3),
    48: Fit(margin=3, edge=1, frame=2, bar=6, side=6, shift=3, line=1, crop=3, cap=16, radius=2.0),
    256: Fit(margin=16, edge=8, frame=8, bar=32, side=32, shift=16, line=8, crop=16, cap=88, radius=32 / 3),
}

# The letters for the small sizes. "#" full pixel, "." empty, digit n = n/10 of a pixel.
# The shapes follow Cascadia Mono Bold: the middle line of the F is shorter than its top
# line and at the height of the middle of the 8, and the 8 has round bowls.
# At 16 px, each corner of the 8 is 1 pixel at 60 %. A darker corner cuts the 8 into 7 parts.
PIXEL_LETTERS = {
    16: {
        "F": ("####", "#...", "#...", "###.", "#...", "#...", "#..."),
        "8": ("6###6", "#...#", "#...#", "6###6", "#...#", "#...#", "6###6"),
        "gap": 1,
    },
    24: {
        "F": ("#####", "#####", "##...", "##...", "####.", "####.", "##...", "##...", "##...", "##..."),
        "8": ("28###82", "8#####8", "##...##", "##...##", "5#####5", "5#####5", "##...##", "##...##", "8#####8", "28###82"),
        "gap": 2,
    },
    32: {
        "F": (
            "#######",
            "#######",
            "##.....",
            "##.....",
            "##.....",
            "######.",
            "######.",
            "##.....",
            "##.....",
            "##.....",
            "##.....",
            "##.....",
            "##.....",
        ),
        "8": (
            ".6#####6.",
            "6#######6",
            "##2...2##",
            "##.....##",
            "##2...2##",
            "5#######5",
            "5#######5",
            "##2...2##",
            "##.....##",
            "##.....##",
            "##2...2##",
            "6#######6",
            ".6#####6.",
        ),
        "gap": 2,
    },
}
# B3 and B7 at 16 px: the shadow takes 2 columns, so the F and the 8 are 1 column narrower.
NARROW_LETTERS = {
    16: {
        "F": ("###", "#..", "#..", "##.", "#..", "#..", "#.."),
        "8": ("6##6", "#..#", "#..#", "6##6", "#..#", "#..#", "6##6"),
        "gap": 1,
    },
}


@dataclass
class Picture:
    """A square picture: a gray level and an alpha value for each pixel."""

    gray: np.ndarray  # uint8, rows from the top
    alpha: np.ndarray  # uint8

    @classmethod
    def empty(cls, size: int) -> Picture:
        return cls(np.zeros((size, size), np.uint8), np.zeros((size, size), np.uint8))

    @property
    def size(self) -> int:
        return self.gray.shape[0]

    def fill(self, rect: Rect) -> None:
        tone, left, top, right, bottom = rect
        if not (0 <= left < right <= self.size and 0 <= top < bottom <= self.size):
            raise ValueError(f"the rectangle {rect} does not fit in {self.size} px")
        self.gray[top:bottom, left:right] = tone
        self.alpha[top:bottom, left:right] = 255

    def image(self) -> Image.Image:
        """The picture as a Pillow image with a gray band and an alpha band."""
        return Image.merge("LA", (Image.fromarray(self.gray, "L"), Image.fromarray(self.alpha, "L")))


@dataclass(frozen=True)
class Key:
    """The key of one variant at one size, without its letters."""

    picture: Picture
    face: Box  # the letters go in the middle of this box
    narrow: bool = False  # the letters of NARROW_LETTERS, if this size has them


# ---------------------------------------------------------------- the keys


def flat(size: int, rects: list[Rect]) -> Picture:
    picture = Picture.empty(size)
    for rect in rects:
        picture.fill(rect)
    return picture


def inset(box: Box, left: int, top: int | None = None, right: int | None = None, bottom: int | None = None) -> Box:
    top = left if top is None else top
    right = left if right is None else right
    bottom = top if bottom is None else bottom
    return (box[0] + left, box[1] + top, box[2] - right, box[3] - bottom)


def cap_rects(fit: Fit, box: Box) -> tuple[list[Rect], Box]:
    """The key of B1 in `box`: a black edge, a white frame with a thick bottom edge, a black face."""
    white = inset(box, fit.edge)
    face = inset(white, fit.frame, fit.frame, fit.frame, fit.bar)
    return [(BLACK, *box), (WHITE, *white), (BLACK, *face)], face


def key_b1(size: int) -> Key:
    fit = FIT[size]
    rects, face = cap_rects(fit, inset((0, 0, size, size), fit.margin))
    return Key(flat(size, rects), face)


def key_b2(size: int) -> Key:
    """B1 with depth: the white frame is the rim of the top face. Below it is the front side in gray."""
    fit = FIT[size]
    box = inset((0, 0, size, size), fit.margin)
    inner = inset(box, fit.edge)
    rim = (inner[0], inner[1], inner[2], inner[3] - fit.side)
    face = inset(rim, fit.frame)
    return Key(flat(size, [(BLACK, *box), (SIDE, *inner), (WHITE, *rim), (BLACK, *face)]), face)


def key_b3(size: int) -> Key:
    """B1 with a hard shadow: a black copy of the key outline at an offset, with a white line around it.

    The white line shows the shadow on a dark background. The black fill shows it on a light background.
    """
    fit = FIT[size]
    margin = max(0, fit.margin - fit.shift // 2)
    low, high = margin, size - margin
    box = (low, low, high - fit.shift, high - fit.shift)
    shadow = (low + fit.shift, low + fit.shift, high, high)
    rects, face = cap_rects(fit, box)
    return Key(flat(size, [(WHITE, *shadow), (BLACK, *inset(shadow, fit.line)), *rects]), face, narrow=True)


def key_b5(size: int) -> Key:
    """B1 on a key that is less high than wide, like the key of the app."""
    fit = FIT[size]
    box = inset((0, 0, size, size), fit.margin, fit.margin + fit.crop)
    rects, face = cap_rects(fit, box)
    return Key(flat(size, rects), face)


def key_b6(size: int) -> Key:
    """B1 without the white frame: a dark gray top face and a lighter front side."""
    fit = FIT[size]
    box = inset((0, 0, size, size), fit.margin)
    inner = inset(box, fit.edge)
    top = (inner[0], inner[1], inner[2], inner[3] - fit.side)
    return Key(flat(size, [(BLACK, *box), (TONAL_SIDE, *inner), (TONAL_FACE, *top)]), inset(top, fit.frame))


def key_b7(size: int) -> Key:
    """B1 with a solid shadow: a white slab at an offset, with a black edge."""
    fit = FIT[size]
    margin = max(0, fit.margin - fit.shift // 2)
    low, high = margin, size - margin
    box = (low, low, high - fit.shift, high - fit.shift)
    slab = (low + fit.shift, low + fit.shift, high, high)
    rects, face = cap_rects(fit, box)
    return Key(flat(size, [(BLACK, *slab), (WHITE, *inset(slab, fit.edge)), *rects]), face, narrow=True)


def key_b4(size: int) -> Key:
    """B1 in the Windows 11 style: round corners and a slight gradient on the top face.

    The key is drawn with `scale` times more pixels. Then each pixel is the average of its block.
    """
    fit = FIT[size]
    scale = 8 if size <= 48 else 4
    box = inset((0, 0, size, size), fit.margin)
    white = inset(box, fit.edge)
    face = inset(white, fit.frame, fit.frame, fit.frame, fit.bar)
    large = size * scale

    def mask(shape: Box, radius: float) -> np.ndarray:
        image = Image.new("L", (large, large), 0)
        left, top, right, bottom = (edge * scale for edge in shape)
        ImageDraw.Draw(image).rounded_rectangle((left, top, right - 1, bottom - 1), radius=round(radius * scale), fill=255)
        return np.asarray(image, np.float64) / 255

    alpha = mask(box, fit.radius)
    # The gradient: 0 at the top left corner of the face, 1 at the bottom right corner. The angle
    # is 120 degrees, the default of the Windows 11 guideline: more down than to the right.
    rows, columns = np.mgrid[0:large, 0:large] / scale
    along = (0.5 * (columns - face[0]) / (face[2] - face[0]) + 0.866 * (rows - face[1]) / (face[3] - face[1])) / 1.366
    gradient = np.rint(SOFT_FACE[0] + (SOFT_FACE[1] - SOFT_FACE[0]) * np.clip(along, 0, 1))
    gray = np.zeros((large, large))
    for tone, shape, radius in ((WHITE, white, fit.radius - fit.edge), (gradient, face, fit.radius / 2)):
        cover = mask(shape, max(radius, 0))
        gray = gray * (1 - cover) + tone * cover
    blocks = (size, scale, size, scale)
    weight = alpha.reshape(blocks).sum(axis=(1, 3))
    level = (gray * alpha).reshape(blocks).sum(axis=(1, 3)) / np.maximum(weight, 1e-9)
    picture = Picture(np.rint(level).astype(np.uint8), np.rint(255 * weight / scale**2).astype(np.uint8))
    picture.gray[picture.alpha == 0] = 0
    return Key(picture, face)


KEYS = {"B1": key_b1, "B2": key_b2, "B3": key_b3, "B4": key_b4, "B5": key_b5, "B6": key_b6, "B7": key_b7}


def key(name: str, size: int) -> Key:
    """The key of a variant without its letters. B is not here: it comes from make_app_icon.py."""
    return KEYS[name](size)


# ---------------------------------------------------------------- the letters


def weighted_font(pixels: float, weight: int) -> ImageFont.FreeTypeFont:
    try:
        font = ImageFont.truetype(str(FONT_FILE), pixels, layout_engine=ImageFont.Layout.BASIC)
    except OSError as problem:
        raise SystemExit(f"the font file {FONT_FILE.name} of Windows is necessary, and it is not readable: {problem}") from None
    font.set_variation_by_axes([weight])
    return font


def letter_rows(size: int, narrow: bool) -> dict:
    return NARROW_LETTERS[size] if narrow and size in NARROW_LETTERS else PIXEL_LETTERS[size]


def letter_boxes(size: int, face: Box, narrow: bool = False) -> tuple[Box, Box]:
    """Small sizes: the box of the F and the box of the 8, in the middle of the face."""
    rows = letter_rows(size, narrow)
    widths = (len(rows["F"][0]), len(rows["8"][0]))
    height = len(rows["F"])
    room = face[2] - face[0] - sum(widths) - rows["gap"]
    if room < 2 or room % 2 or face[3] - face[1] - height < 2:
        raise ValueError(f"the letters do not fit in the middle of the face {face} at {size} px")
    left = face[0] + room // 2
    top = face[1] + (face[3] - face[1] - height) // 2
    eight = left + widths[0] + rows["gap"]
    return (left, top, left + widths[0], top + height), (eight, top, eight + widths[1], top + height)


def pixel_letters(size: int, face: Box, narrow: bool) -> np.ndarray:
    rows = letter_rows(size, narrow)
    cover = np.zeros((size, size))
    for letter, box in zip("F8", letter_boxes(size, face, narrow)):
        for y, row in enumerate(rows[letter]):
            for x, character in enumerate(row):
                cover[box[1] + y, box[0] + x] = {"#": 1.0, ".": 0.0}.get(character) if character in "#." else int(character) / 10
    return cover


def drawn(text: str, font: ImageFont.FreeTypeFont, origin: tuple[float, float], canvas: int) -> np.ndarray:
    """The part of each pixel that `text` fills. `origin` is the left end of the base line."""
    image = Image.new("L", (canvas, canvas), 0)
    ImageDraw.Draw(image).text(origin, text, font=font, fill=255, anchor="ls")
    return np.asarray(image, np.float64) / 255


def f_edges(cover: np.ndarray) -> tuple[float, float, float]:
    """The left edge, the top and the bottom of a drawn F, in pixels and parts of a pixel."""
    rows = np.nonzero(cover.max(axis=1) >= 0.5)[0]
    row = cover[rows[-1] - len(rows) // 8]  # this row goes through the upright line only
    first = np.nonzero(row >= 0.999)[0][0]
    column = cover[:, first]
    full = np.nonzero(column >= 0.999)[0]
    return first - row[:first].sum(), full[0] - column[: full[0]].sum(), full[-1] + 1 + column[full[-1] + 1 :].sum()


@lru_cache(maxsize=None)
def font_letters(size: int, face: Box) -> np.ndarray:
    """ "F8" in Cascadia Mono Bold. The left edge, the top and the bottom of the F are on whole pixels.

    The letters are drawn 8 times larger. Then each pixel is the average of its block of 8 x 8.
    """
    cap = FIT[size].cap
    scale = 8
    canvas = size * scale
    start = (canvas // 4, canvas * 3 // 4)
    # Find the font size at which the F is `cap` pixels high.
    pixels = cap * scale / 0.7
    for _ in range(3):
        _, top, bottom = f_edges(drawn("F", weighted_font(pixels, FONT_WEIGHT), start, canvas))
        pixels *= cap * scale / (bottom - top)
    font = weighted_font(pixels, FONT_WEIGHT)
    left, top, bottom = f_edges(drawn("F", font, start, canvas))
    columns = np.nonzero(drawn("F8", font, start, canvas).max(axis=0) >= 0.5)[0]
    width = (columns[-1] + 1 - left) / scale
    x = face[0] + round((face[2] - face[0] - width) / 2)
    y = face[1] + int((face[3] - face[1] - cap) // 2)
    # Pillow puts text on whole pixels only. Move the last part of a pixel with a weighted average.
    move = x * scale - left
    whole = math.ceil(move)
    part = whole - move
    cover = drawn("F8", font, (start[0] + whole, start[1] + y * scale - round(top)), canvas)
    cover[:, :-1] = (1 - part) * cover[:, :-1] + part * cover[:, 1:]
    cover = cover.reshape(size, scale, size, scale).mean(axis=(1, 3))
    # A pixel that is less than 4 % away from empty or full is empty or full: straight edges stay sharp.
    cover[cover < 0.04] = 0
    cover[cover > 0.96] = 1
    return cover


def letters(size: int, face: Box, narrow: bool = False) -> np.ndarray:
    """The part of each pixel that the letters fill, from 0 to 1."""
    if size in SMALL_SIZES:
        return pixel_letters(size, face, narrow)
    return font_letters(size, face)


# ---------------------------------------------------------------- the pictures


def shipped(size: int) -> Picture:
    """Variant B: the drawing that shipped at the time of the experiment, from make_app_icon.py."""
    bitmap = maker.bitmap("B", size)
    as_array = lambda data: np.frombuffer(bytes(data), np.uint8).reshape(size, size).copy()  # noqa: E731
    return Picture(as_array(bitmap.gray), as_array(bitmap.alpha))


def with_letters(part: Picture, cover: np.ndarray) -> Picture:
    """White letters on a key. `cover` is the part of each pixel that the letters fill."""
    return Picture(np.rint(part.gray * (1 - cover) + WHITE * cover).astype(np.uint8), part.alpha.copy())


def picture(name: str, size: int) -> Picture:
    """One variant at one size: the key, and white letters on its face."""
    if name == "B":
        return shipped(size)
    part = key(name, size)
    return with_letters(part.picture, letters(size, part.face, part.narrow))


def large(name: str) -> Image.Image:
    """The 256 px picture at 224 px, for the sheets.

    Each edge of a key is on a multiple of 8 px at 256 px. Thus it is on a whole pixel at 224 px,
    and the average of each block (BOX) keeps it sharp. The letters have curves. They get a
    smooth filter (LANCZOS), because the average of blocks makes a curve uneven.
    """
    to = (LARGE, LARGE)
    if name == "B":
        return shipped(256).image().resize(to, Image.BOX)
    part = key(name, 256)
    small = part.picture.image().resize(to, Image.BOX)
    cover = Image.fromarray(np.rint(255 * letters(256, part.face, part.narrow)).astype(np.uint8), "L").resize(to, Image.LANCZOS)
    return with_letters(Picture(np.asarray(small.getchannel("L")), np.asarray(small.getchannel("A"))), np.asarray(cover, np.float64) / 255).image()


# ---------------------------------------------------------------- the sheets

DARK = 0x1C
LIGHT = 0xF3
COLUMN = 300
LARGE = 224
HALF = 470
ZOOM_HALF = 500
THEMES = ((DARK, 0xF2, 0xA6), (LIGHT, 0x1A, 0x5C))  # background, text, small text
SHEETS = ("sheet.png", "sheet-zoom.png", "sheet-more.png")


def paste(sheet: Image.Image, image: Image.Image, left: int, top: int) -> None:
    sheet.paste(image.getchannel("L"), (left, top), image.getchannel("A"))


def sheet(names: tuple[str, ...], pictures: dict[tuple[str, int], Picture]) -> Image.Image:
    """A large picture (224 px, from the 256 px picture) and the true pixels at 16, 24, 32 and 48 px."""
    title, small = weighted_font(20, LABEL_WEIGHT), weighted_font(13, LABEL_WEIGHT)
    image = Image.new("L", (COLUMN * len(names), HALF * 2), DARK)
    draw = ImageDraw.Draw(image)
    for half, (background, text, dim) in enumerate(THEMES):
        top = half * HALF
        draw.rectangle((0, top, image.width - 1, top + HALF - 1), fill=background)
        for column, name in enumerate(names):
            left = column * COLUMN
            draw.text((left + 22, top + 20), f"{name:<4}{LABELS[name]}", font=title, fill=text)
            paste(image, large(name), left + 38, top + 74)
            x = left + 22
            for size in (16, 24, 32, 48):
                paste(image, pictures[name, size].image(), x, top + 382 - size)
                draw.text((x, top + 395), str(size), font=small, fill=dim)
                x += size + 26
    return image


def zoom_sheet(names: tuple[str, ...], pictures: dict[tuple[str, int], Picture]) -> Image.Image:
    """The 16 px and the 24 px pictures, 8 times larger with hard pixel edges, and at their true size."""
    title, small = weighted_font(20, LABEL_WEIGHT), weighted_font(13, LABEL_WEIGHT)
    image = Image.new("L", (COLUMN * len(names), ZOOM_HALF * 2), DARK)
    draw = ImageDraw.Draw(image)
    for half, (background, text, dim) in enumerate(THEMES):
        top = half * ZOOM_HALF
        draw.rectangle((0, top, image.width - 1, top + ZOOM_HALF - 1), fill=background)
        for column, name in enumerate(names):
            left = column * COLUMN
            draw.text((left + 22, top + 20), f"{name:<4}{LABELS[name]}", font=title, fill=text)
            y = top + 66
            for size, place in ((16, "title bar"), (24, "taskbar")):
                icon = pictures[name, size].image()
                paste(image, icon.resize((size * 8, size * 8), Image.NEAREST), left + 22, y)
                paste(image, icon, left + 22 + size * 8 + 20, y + size * 8 - size)
                draw.text((left + 22, y + size * 8 + 6), f"{size} px, {place}", font=small, fill=dim)
                y += size * 8 + 40
    return image


# ---------------------------------------------------------------- output


def png(image: Image.Image, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(path, format="PNG", optimize=True)


def build(folder: Path) -> list[Path]:
    """Writes all files to `folder`. Returns the paths."""
    pictures = {(name, size): picture(name, size) for name in NAMES for size in SIZES}
    written = []
    for (name, size), each in pictures.items():
        written.append(folder / "out" / f"{name}-{size}.png")
        png(each.image(), written[-1])
    images = (sheet(MAIN, pictures), zoom_sheet(MAIN, pictures), sheet(("B1", *MORE), pictures))
    for file, image in zip(SHEETS, images):
        written.append(folder / file)
        png(image, written[-1])
    return written


def main() -> None:
    parser = argparse.ArgumentParser(description='Draws the fn8 app icon experiment "a more modern key cap".')
    parser.add_argument("--to", type=Path, default=MODERN_DIR, help="the folder that gets the output (default: the folder of this script)")
    folder = parser.parse_args().to
    written = build(folder)
    print(f"wrote {len(written)} files to {folder.name}/: {len(NAMES)} names at {', '.join(str(size) for size in SIZES)} px in out/, and {len(SHEETS)} sheets")
    print(f"font: {FONT_FILE.name}, weight {FONT_WEIGHT}")


if __name__ == "__main__":
    main()

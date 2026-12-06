"""Makes the 2 sheets of the fn8 app icon B2 for the owner (WP-D9): b2-sheet.png and b2-zoom.png.

b2-sheet.png has 3 columns, in the layout of modern/sheet.png:
    B (before)    variant B of make_app_icon.py: the icon that fn8 had
    B2 (chosen)   the pictures that the owner chose: modern/out/B2-<size>.png
    B2 (ships)    variant B2 of make_app_icon.py: the icon that ships
The top half has a dark background (#1c1c1c), the bottom half a light background (#f3f3f3).
Each column has a large picture (224 px, from the 256 px picture) and one row with the true
pixels (no scaling), with the size below each picture. Each size has its own place in the row,
so the same size is at the same place in each column. The pictures that the owner chose have
no 20 px and no 40 px picture: these 2 places are empty in that column.

b2-zoom.png has the 16, 20 and 24 px pictures of B (before) and B2 (ships), 8 times larger
with hard pixel edges, and at their true size. B2 is below B, so one size is in one column.
The last column is the picture that the taskbar of Windows 11 shows: the 32 px picture,
resized to 24 px (preview.taskbar_icon). The taskbar does not show the 24 px picture.

The script draws in memory and writes 2 PNG files. It opens no window. A second run writes
the same bytes on the same PC.

Usage: python design/v2/icons/app/b2_sheet.py
The Python package "Pillow" is necessary. The text uses the font Cascadia Mono of Windows 11.
If the font is not there, the text uses a different font.
"""

from __future__ import annotations

import sys
from pathlib import Path

from PIL import Image, ImageDraw

# The script loads the other scripts as modules. It must leave no __pycache__ folder next to them.
sys.dont_write_bytecode = True

import make_app_icon as maker  # noqa: E402
import preview  # noqa: E402  (the fonts and the pictures of make_app_icon.py as Pillow images)

APP_DIR = Path(__file__).resolve().parent
CHOSEN_DIR = APP_DIR / "modern" / "out"
SHIPS = "B2"

DARK = 0x1C
LIGHT = 0xF3
THEMES = ((DARK, 0xF2, 0xA6), (LIGHT, 0x1A, 0x5C))  # background, text, small text

SIZES = (16, 20, 24, 32, 40, 48)  # the true pixels of the main sheet
CHOSEN_SIZES = (16, 24, 32, 48)  # the sizes of the pictures that the owner chose
# The tiles of the zoom sheet: the label, the size on the screen, and True for the picture of the taskbar.
ZOOM_TILES = (("16 px, title bar", 16, False), ("20 px", 20, False), ("24 px", 24, False), ("taskbar: 32 px at 24 px", 24, True))
ZOOM_LARGEST = max(size for _, size, _ in ZOOM_TILES)
ZOOM = 8
LARGE = 224
MARGIN = 22
GAP = 26
COLUMN = 2 * MARGIN + sum(SIZES) + GAP * (len(SIZES) - 1)
HALF = 470
ROW = 34 + ZOOM_LARGEST * ZOOM + 46  # zoom sheet: a title, the pictures, the sizes


def chosen(size: int) -> Image.Image:
    with Image.open(CHOSEN_DIR / f"{SHIPS}-{size}.png") as file:
        return file.convert("LA")


def large(picture: Image.Image, round_letters: bool) -> Image.Image:
    """The 256 px picture at 224 px.

    Each edge of a key is on a multiple of 8 px at 256 px. Thus it is on a whole pixel at
    224 px, and the average of each block (BOX) keeps it sharp. The round letters of B2
    get a smooth filter (LANCZOS), because the average of blocks makes a curve uneven:
    the face of the key is scaled as one separate picture.
    """
    result = picture.resize((LARGE, LARGE), Image.BOX)
    if round_letters:
        left, top, right, bottom = maker.depth(256).face
        place = tuple(edge * LARGE // 256 for edge in (left, top, right, bottom))
        face = picture.crop((left, top, right, bottom)).resize((place[2] - place[0], place[3] - place[1]), Image.LANCZOS)
        result.paste(face, place[:2])
    return result


def columns() -> list[tuple[str, Image.Image, dict[int, Image.Image]]]:
    """Each column: its title, its 256 px picture at 224 px, and its small pictures."""
    return [
        ("B (before)", large(preview.icon("B", 256), False), {size: preview.icon("B", size) for size in SIZES}),
        ("B2 (chosen)", large(chosen(256), True), {size: chosen(size) for size in CHOSEN_SIZES}),
        ("B2 (ships)", large(preview.icon(SHIPS, 256), True), {size: preview.icon(SHIPS, size) for size in SIZES}),
    ]


def sheet() -> Image.Image:
    parts = columns()
    image = Image.new("L", (COLUMN * len(parts), HALF * 2), DARK)
    draw = ImageDraw.Draw(image)
    for half, (background, text, dim) in enumerate(THEMES):
        top = half * HALF
        draw.rectangle((0, top, image.width - 1, top + HALF - 1), fill=background)
        for column, (title, picture, small) in enumerate(parts):
            left = column * COLUMN
            draw.text((left + MARGIN, top + 20), title, font=preview.MONO_LARGE, fill=text)
            preview.paste(image, picture, left + (COLUMN - LARGE) // 2, top + 74)
            x = left + MARGIN
            for size in SIZES:
                if size in small:
                    preview.paste(image, small[size], x, top + 382 - size)
                    draw.text((x, top + 395), str(size), font=preview.MONO, fill=dim)
                x += size + GAP
    return image


def zoom_sheet() -> Image.Image:
    rows = (("B (before)", "B"), ("B2 (ships)", SHIPS))
    width = 2 * MARGIN + sum(size * ZOOM + 12 + size for _, size, _ in ZOOM_TILES) + 36 * (len(ZOOM_TILES) - 1)
    half = 14 + ROW * len(rows)
    image = Image.new("L", (width, half * 2), DARK)
    draw = ImageDraw.Draw(image)
    for number, (background, text, dim) in enumerate(THEMES):
        draw.rectangle((0, number * half, width - 1, (number + 1) * half - 1), fill=background)
        for row, (title, variant) in enumerate(rows):
            top = number * half + 14 + row * ROW
            draw.text((MARGIN, top), title, font=preview.MONO_LARGE, fill=text)
            base = top + 34 + ZOOM_LARGEST * ZOOM
            x = MARGIN
            for label, size, on_taskbar in ZOOM_TILES:
                picture = preview.taskbar_icon(variant, size, background) if on_taskbar else preview.icon(variant, size)
                preview.paste(image, picture.resize((size * ZOOM, size * ZOOM), Image.NEAREST), x, base - size * ZOOM)
                preview.paste(image, picture, x + size * ZOOM + 12, base - size)
                draw.text((x, base + 8), label, font=preview.MONO, fill=dim)
                x += size * ZOOM + 12 + size + 36
    return image


def main() -> None:
    for name, image in (("b2-sheet.png", sheet()), ("b2-zoom.png", zoom_sheet())):
        path = APP_DIR / name
        image.save(path, format="PNG", optimize=True)
        print(f"wrote {path.relative_to(maker.REPO).as_posix()} ({image.width} x {image.height} px)")


if __name__ == "__main__":
    main()

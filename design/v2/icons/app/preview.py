"""Makes the preview sheet of the fn8 app icon: preview.png.

The sheet shows the 4 variants of make_app_icon.py. The variant that ships (RECOMMENDED)
is the first one. For each variant, on a dark and on a light background:
    - each size at its real size: 16, 20, 24, 32, 40, 48, 64, 128 and 256 px
    - the 16 px drawing, 8 times larger
    - a title bar with the 16 px icon
    - a taskbar at 100 % scale: the 32 px icon, resized to 24 px, and the 4 tray icons at 16 px
    - a taskbar at 125 % scale: the 40 px icon, resized to 30 px, and the 4 tray icons at 20 px
    - a desktop with the 48 px icon and the 256 px icon

The taskbar of Windows 11 does not show the picture of its size from the icon file. It takes
the large icon and resizes it to 3/4: see taskbar_icon.

The script draws in memory and writes one PNG file. It opens no window. The title
bar, the taskbar and the desktop are drawings, not captures of the screen.

Usage: python design/v2/icons/app/preview.py
The Python package "Pillow" is necessary. The text uses fonts of Windows 11
(Cascadia Mono and Segoe UI). If a font is not there, the text uses the Pillow font.
"""

from __future__ import annotations

import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

# The script loads make_app_icon.py as a module. It must leave no __pycache__ folder next to it.
sys.dont_write_bytecode = True

import make_app_icon as maker  # noqa: E402

APP_DIR = Path(__file__).resolve().parent
TRAY_DIR = maker.REPO / "assets" / "tray"
TRAY_STATES = ("off", "buffering", "saving", "error")
SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)

# Gray levels. The taskbar levels are the Windows 11 taskbar colors without wallpaper tint.
SHEET = 0x00
TEXT = 0xF2
LABEL = 0x9E
THEMES = {
    "dark": {"bar": 0x20, "plate": 0x33, "line": 0x3D, "text": 0xFF, "dim": 0x8C, "desktop": 0x3A},
    "light": {"bar": 0xF3, "plate": 0xFF, "line": 0xD9, "text": 0x1A, "dim": 0x70, "desktop": 0xC4},
}

GAP = 16
PANEL_WIDTH = 880
SIZE_ROW = 304
CONTEXT_ROW = 344
BLOCK_TITLE = 40
HEADER = 76


def font(names: tuple[str, ...], size: int) -> ImageFont.ImageFont:
    for name in names:
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            continue
    return ImageFont.load_default()


MONO = font(("CascadiaMono.ttf", "consola.ttf"), 13)
MONO_LARGE = font(("CascadiaMono.ttf", "consola.ttf"), 20)
UI = font(("segoeui.ttf", "arial.ttf"), 12)


def icon(variant: str, size: int) -> Image.Image:
    bitmap = maker.bitmap(variant, size)
    gray = Image.frombytes("L", (size, size), bytes(bitmap.gray))
    alpha = Image.frombytes("L", (size, size), bytes(bitmap.alpha))
    return Image.merge("LA", (gray, alpha))


def tray_icon(state: str, size: int) -> Image.Image:
    with Image.open(TRAY_DIR / f"{state}.ico") as file:
        return file.ico.getimage((size, size)).convert("LA")


def paste(sheet: Image.Image, picture: Image.Image, left: int, top: int) -> None:
    sheet.paste(picture.getchannel("L"), (left, top), picture.getchannel("A"))


def taskbar_icon(variant: str, size: int, backdrop: int) -> Image.Image:
    """The picture that the taskbar of Windows 11 shows at `size` px, on the gray level `backdrop`.

    For a program with a shortcut in the Start menu, the taskbar takes the large icon (4/3 of
    `size`: 32 px at 100 % scale) and resizes it. It does not take the picture of `size` px.
    Measured on 2026-12-06 with a capture of the real taskbar at 100 % scale: README.md,
    "Where Windows shows which picture". The filter of Windows is not known. BICUBIC is the
    filter of Pillow that is nearest to the capture.
    """
    source = size * 4 // 3
    flat = Image.new("L", (source, source), backdrop)
    paste(flat, icon(variant, source), 0, 0)
    small = flat.resize((size, size), Image.BICUBIC)
    return Image.merge("LA", (small, Image.new("L", small.size, 255)))


def size_row(sheet: Image.Image, draw: ImageDraw.ImageDraw, variant: str, theme: str, left: int, top: int) -> None:
    """Each size at its real size, with the bottom edges in one line."""
    colors = THEMES[theme]
    draw.rectangle((left, top, left + PANEL_WIDTH - 1, top + SIZE_ROW - 1), fill=colors["bar"])
    x = left + GAP
    base = top + GAP + 256
    for size in SIZES:
        paste(sheet, icon(variant, size), x, base - size)
        draw.text((x, base + 6), str(size), font=MONO, fill=colors["dim"])
        x += size + 26


def title_bar(sheet: Image.Image, draw: ImageDraw.ImageDraw, variant: str, theme: str, left: int, top: int, width: int) -> None:
    colors = THEMES[theme]
    draw.rectangle((left, top, left + width - 1, top + 31), fill=colors["plate"] if theme == "light" else colors["bar"], outline=colors["line"])
    paste(sheet, icon(variant, 16), left + 10, top + 8)
    draw.text((left + 34, top + 8), "fn8", font=UI, fill=colors["text"])
    # The 3 buttons at the right: minimize, maximize, close.
    x, y = left + width - 3 * 46 + 18, top + 11
    draw.line((x, y + 5, x + 10, y + 5), fill=colors["text"])
    draw.rectangle((x + 46, y, x + 56, y + 10), outline=colors["text"])
    draw.line((x + 92, y, x + 102, y + 10), fill=colors["text"])
    draw.line((x + 92, y + 10, x + 102, y), fill=colors["text"])


def taskbar(sheet: Image.Image, draw: ImageDraw.ImageDraw, variant: str, theme: str, left: int, top: int, width: int, size: int, tray: int) -> None:
    """A taskbar with 1 empty app place, the fn8 icon as an app that runs, the 4 tray icons and a clock.

    `size` is the size of the icon on the taskbar. The picture is the large icon, resized: taskbar_icon.
    """
    colors = THEMES[theme]
    height = size * 2
    draw.rectangle((left, top, left + width - 1, top + height - 1), fill=colors["bar"])
    draw.line((left, top, left + width - 1, top), fill=colors["line"])
    plate = size * 5 // 3
    x = left + GAP
    y = top + (height - plate) // 2
    inset = (plate - size) // 2
    draw.rectangle((x + inset, y + inset, x + inset + size - 1, y + inset + size - 1), outline=colors["line"])
    x += plate + 4
    paste(sheet, taskbar_icon(variant, size, colors["bar"]), x + inset, y + inset)
    draw.rectangle((x + plate // 2 - size // 6, y + plate - 3, x + plate // 2 + size // 6 - 1, y + plate - 1), fill=colors["dim"])
    clock = "12:00"
    x = left + width - GAP - int(draw.textlength(clock, font=UI))
    draw.text((x, top + height // 2 - 8), clock, font=UI, fill=colors["text"])
    for state in reversed(TRAY_STATES):
        x -= tray + 10
        paste(sheet, tray_icon(state, tray), x, top + (height - tray) // 2)


def desktop(sheet: Image.Image, draw: ImageDraw.ImageDraw, variant: str, theme: str, left: int, top: int, width: int, height: int) -> None:
    """A plain desktop with the 48 px icon and the 256 px icon. Each icon has its name below it."""
    colors = THEMES[theme]
    draw.rectangle((left, top, left + width - 1, top + height - 1), fill=colors["desktop"])
    x = left + GAP + 14
    for size in (48, 256):
        y = top + GAP + (256 - size if size == 48 else 0)
        paste(sheet, icon(variant, size), x, y)
        text_x = x + size // 2 - int(draw.textlength("fn8", font=UI)) // 2
        draw.text((text_x, y + size + 6), "fn8", font=UI, fill=colors["text"])
        x += size + 42


def context_row(sheet: Image.Image, draw: ImageDraw.ImageDraw, variant: str, theme: str, left: int, top: int) -> None:
    colors = THEMES[theme]
    draw.rectangle((left, top, left + PANEL_WIDTH - 1, top + CONTEXT_ROW - 1), fill=colors["bar"])
    # The 16 px drawing, 8 times larger.
    large = icon(variant, 16).resize((128, 128), Image.NEAREST)
    paste(sheet, large, left + GAP, top + GAP)
    draw.text((left + GAP, top + GAP + 134), "16 px, 8 times larger", font=MONO, fill=colors["dim"])
    # The bars.
    x, width = left + GAP + 128 + GAP + 26, 300
    title_bar(sheet, draw, variant, theme, x, top + GAP, width)
    draw.text((x, top + GAP + 36), "title bar, 16 px", font=MONO, fill=colors["dim"])
    taskbar(sheet, draw, variant, theme, x, top + GAP + 64, width, 24, 16)
    draw.text((x, top + GAP + 116), "taskbar: 32 px at 24 px. Tray, 16 px", font=MONO, fill=colors["dim"])
    taskbar(sheet, draw, variant, theme, x, top + GAP + 144, width, 30, 20)
    draw.text((x, top + GAP + 212), "taskbar: 40 px at 30 px. Tray, 20 px", font=MONO, fill=colors["dim"])
    # The desktop.
    x += width + GAP
    desktop(sheet, draw, variant, theme, x, top + GAP, left + PANEL_WIDTH - GAP - x, CONTEXT_ROW - 2 * GAP)


def main() -> None:
    width = 2 * PANEL_WIDTH + 3 * GAP
    block = BLOCK_TITLE + SIZE_ROW + GAP + CONTEXT_ROW + GAP
    sheet = Image.new("L", (width, HEADER + len(maker.VARIANTS) * block), SHEET)
    draw = ImageDraw.Draw(sheet)
    ships = maker.RECOMMENDED
    variants = (ships, *(variant for variant in maker.VARIANTS if variant != ships))
    draw.text((GAP, 14), f"fn8 app icon: variant {ships} ({maker.VARIANT_NAMES[ships]}) ships", font=MONO_LARGE, fill=TEXT)
    names = ". ".join(f"{variant} = {maker.VARIANT_NAMES[variant]}" for variant in variants)
    draw.text((GAP, 44), f"{len(variants)} variants: {names}. Left: dark background. Right: light background. Sizes in pixels.", font=MONO, fill=LABEL)
    top = HEADER
    for variant in variants:
        mark = "  (ships)" if variant == ships else ""
        draw.text((GAP, top + 8), f"{variant}  {maker.VARIANT_NAMES[variant]}{mark}", font=MONO_LARGE, fill=TEXT)
        for column, theme in enumerate(THEMES):
            left = GAP + column * (PANEL_WIDTH + GAP)
            size_row(sheet, draw, variant, theme, left, top + BLOCK_TITLE)
            context_row(sheet, draw, variant, theme, left, top + BLOCK_TITLE + SIZE_ROW + GAP)
        top += block
    path = APP_DIR / "preview.png"
    sheet.save(path, optimize=True)
    print(f"wrote {path.relative_to(maker.REPO).as_posix()} ({sheet.width} x {sheet.height} px)")


if __name__ == "__main__":
    main()

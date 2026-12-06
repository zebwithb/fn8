"""Checks the fn8 app icon (WP-D5, WP-D9). Exit code 1 if a check fails.

The checks read the files of the repo in these folders:
design/v2/icons/app, crates/fn8-ui/icons and assets/app.

Checks:
1. gray       Each pixel of each ICO image, each PNG file and each ICNS image has R = G = B.
2. sizes      Each ICO file has the images 16, 20, 24, 32, 40, 48, 64 and 256 px, and no
              other image. Each image is 32-bit.
3. corners    No SVG file has a rounded corner: no rx or ry other than 0, no arc, no curve,
              no circle, no ellipse, no round line join, no round line end.
              Exception: a path of a letter (the attribute data-letter) can have arcs. Such
              a path has the commands M, H, V, A and Z only, it is inside the path before
              the letters (the face of the key), and it is less than half of the icon wide.
              Thus a key with round corners cannot pass as a letter.
4. letters    In each ICO image, on a dark and on a light taskbar, the "F" and the "8" are
              2 separate shapes with 1 empty column or more between them. The left shape
              has no hole (F). The right shape has 2 holes (8). The work packages ask this
              for 16, 20, 24 and 32 px. The check does it for each size.
5. repeat     2 runs of make_app_icon.py give the same bytes in each file.
6. sharp      Each ICO image has 3 kinds of pixel only: black, white and empty. A gray
              pixel is a soft edge.
              Exception: the key cap with depth (B2) has gray pixels in 2 places. The front
              side is 1 rectangle in 1 tone (140) below the white rim, with the black edge
              at its left, at its right and below it. The curves of the 8 are in the box of
              the 8, 1 pixel larger at each side. A gray pixel in each other place (the
              edge, the rim, the face, the F) is a soft edge.
7. current    Each file that make_app_icon.py makes is in the repo and shows the same
              picture as a new run for the variant that assets/app/fn8.svg names.
8. chosen     B2 is the picture that the owner chose (modern/out/B2-<size>.png).
              16, 24 and 32 px: 0 pixels differ.
              48 and 256 px: 0 pixels differ outside the box of the letters. In the box, the
              share of the pixels that differ by more than half of the range (127 of 255)
              is not larger than CHOSEN_LIMIT. The letters of these 2 sizes are drawn
              without the font, so their gray pixels are not equal.
9. self-test  Each check above gets a bad input (for example a pink pixel, an ICO with no
              20 px image, a 24-bit image, an rx of 8, an arc, an F that touches the 8, a
              gray pixel on the rim, letters that are 10 % larger) and must report it. A
              check that cannot fail is a failure.

Usage: python design/v2/icons/app/check.py
The Python package "Pillow" is necessary: it reads the PNG data. The check opens no window.
"""

from __future__ import annotations

import io
import math
import re
import shutil
import struct
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path
from typing import Callable
from xml.etree import ElementTree

# The check loads make_app_icon.py as a module. It must leave no __pycache__ folder next to it.
sys.dont_write_bytecode = True

import make_app_icon as maker  # noqa: E402

try:
    from PIL import Image, ImageChops
except ImportError:  # main() reports it
    Image = None

FOLDERS = (maker.OWN_DIR, maker.TAURI_DIR, maker.ASSET_DIR)
# Windows 11 taskbar gray levels without wallpaper tint (the same values as design/icons/check_icons.py).
TASKBARS = {"dark": 0x20, "light": 0xF3}
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
PNG_CHANNELS = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}  # PNG color type: channels for each pixel
SCRIPT = Path(maker.__file__)

# make_app_icon.py marks each path of a letter of B2 with this attribute. Only such a path can have arcs.
LETTER_MARK = "data-letter"
# The variant and the pictures that the owner chose on 2026-12-06 ("this one"): B2-<size>.png.
CHOSEN_VARIANT = "B2"
CHOSEN_DIR = maker.APP_DIR / "modern" / "out"
CHOSEN_EXACT = (16, 24, 32)  # px: each pixel is equal to the picture
# px: the largest share of the pixels in the box of the letters that can differ by more than half of
# the range. Measured on 2026-12-06: B2 has 0.00 % at 48 px (0 of 468 pixels) and 0.01 % at 256 px
# (1 of 13818 pixels). The smallest value of the bad inputs of the self-test is 16.67 % at 48 px and
# 18.76 % at 256 px (the letters 10 % larger). Half of such an error also fails: letters that are
# 5 % larger give 8.76 % and 9.80 %, and letters that are 1/64 of the width to the right give
# 13.03 % and 12.82 %.
CHOSEN_LIMIT = {48: 0.01, 256: 0.01}


# ---------------------------------------------------------------- readers


@dataclass
class IcoImage:
    size: int
    bits: int
    picture: Image.Image | None  # None if the image is not 32-bit


def read_ico(data: bytes) -> list[IcoImage]:
    reserved, kind, count = struct.unpack_from("<HHH", data)
    if (reserved, kind) != (0, 1):
        raise ValueError("this is not an ICO file")
    images = []
    for index in range(count):
        length, offset = struct.unpack_from("<II", data, 6 + 16 * index + 8)
        body = data[offset : offset + length]
        if body[:8] == PNG_SIGNATURE:
            width, height, depth, color = struct.unpack_from(">IIBB", body, 16)
            bits = depth * PNG_CHANNELS[color]
            picture = Image.open(io.BytesIO(body)).convert("RGBA")
        else:
            header, width, double_height, _, bits = struct.unpack_from("<IiiHH", body)
            height = double_height // 2
            picture = Image.frombuffer("RGBA", (width, height), body[header : header + width * height * 4], "raw", "BGRA", 0, -1) if bits == 32 else None
        if width != height:
            raise ValueError(f"an image is {width} x {height} px, not square")
        images.append(IcoImage(width, bits, picture))
    return images


def icns_unpack(data: bytes, length: int) -> bytes:
    """Decodes the run-length code of the ICNS types is32 and il32."""
    out = bytearray()
    index = 0
    while index < len(data) and len(out) < length:
        control = data[index]
        index += 1
        if control < 128:
            out += data[index : index + control + 1]
            index += control + 1
        else:
            out += data[index : index + 1] * (control - 125)
            index += 1
    if len(out) != length:
        raise ValueError("an ICNS image has the wrong length")
    return bytes(out)


def read_icns(data: bytes) -> list[tuple[str, Image.Image]]:
    if data[:4] != b"icns":
        raise ValueError("this is not an ICNS file")
    entries: dict[bytes, bytes] = {}
    offset = 8
    while offset + 8 <= len(data):
        length = struct.unpack_from(">I", data, offset + 4)[0]
        entries[data[offset : offset + 4]] = data[offset + 8 : offset + length]
        offset += max(length, 8)
    pictures = []
    for kind, mask, size in ((b"is32", b"s8mk", 16), (b"il32", b"l8mk", 32)):
        if kind in entries:
            area = size * size
            rgb = icns_unpack(entries[kind], 3 * area)
            bands = [Image.frombytes("L", (size, size), band) for band in (rgb[:area], rgb[area : 2 * area], rgb[2 * area :], entries.get(mask, b"\xff" * area))]
            pictures.append((kind.decode(), Image.merge("RGBA", bands)))
    for kind, body in entries.items():
        if body[:8] == PNG_SIGNATURE:
            pictures.append((kind.decode(), Image.open(io.BytesIO(body)).convert("RGBA")))
    return pictures


def pictures_of(path: Path) -> list[tuple[str, Image.Image]]:
    """Each picture of a PNG, ICO or ICNS file, with a label for messages."""
    data = path.read_bytes()
    if path.suffix == ".png":
        return [("", Image.open(io.BytesIO(data)).convert("RGBA"))]
    if path.suffix == ".ico":
        return [(f", {image.size} px", image.picture) for image in read_ico(data) if image.picture is not None]
    return [(f", {kind}", picture) for kind, picture in read_icns(data)]


def files(root: Path, *suffixes: str) -> list[tuple[str, Path]]:
    """The files with these suffixes in the 3 folders of the app icon: (path from the root, path)."""
    found = []
    for folder in FOLDERS:
        for path in sorted((root / folder).rglob("*")):
            if path.is_file() and path.suffix in suffixes:
                found.append((path.relative_to(root).as_posix(), path))
    return found


def unreadable(name: str, problem: Exception) -> str:
    return f"{name} is not readable: {problem}"


READ_ERRORS = (OSError, ValueError, KeyError, struct.error, SyntaxError)

# ---------------------------------------------------------------- 1. gray


def hue_count(picture: Image.Image) -> int:
    red, green, blue, _ = picture.split()
    difference = ImageChops.lighter(ImageChops.difference(red, green), ImageChops.difference(green, blue))
    return picture.width * picture.height - difference.histogram()[0]


def gray_problems(root: Path, report: list[str] | None = None) -> list[str]:
    problems = []
    count = 0
    for name, path in files(root, ".png", ".ico", ".icns"):
        try:
            pictures = pictures_of(path)
        except READ_ERRORS as problem:
            problems.append("gray: " + unreadable(name, problem))
            continue
        for label, picture in pictures:
            count += 1
            hue = hue_count(picture)
            if hue:
                problems.append(f"gray: {name}{label} has {hue} pixels with a hue (R, G and B are not equal)")
    if report is not None:
        report.append(f"{count} pictures in {len(files(root, '.png', '.ico', '.icns'))} files, each pixel has R = G = B")
    return problems


# ---------------------------------------------------------------- 2. sizes


def size_problems(root: Path, report: list[str] | None = None) -> list[str]:
    problems = []
    necessary = ", ".join(str(size) for size in maker.ICO_SIZES)
    icons = files(root, ".ico")
    if not icons:
        problems.append("sizes: there is no ICO file")
    for name, path in icons:
        try:
            images = read_ico(path.read_bytes())
        except READ_ERRORS as problem:
            problems.append("sizes: " + unreadable(name, problem))
            continue
        sizes = [image.size for image in images]
        if sorted(sizes) != list(maker.ICO_SIZES):
            problems.append(f"sizes: {name} has the images {', '.join(str(size) for size in sizes)} px. Necessary: {necessary} px")
        for image in images:
            if image.bits != 32:
                problems.append(f"sizes: {name}, {image.size} px is a {image.bits}-bit image. Necessary: 32-bit")
    if report is not None:
        report.append(f"{len(icons)} ICO files, each has {necessary} px, 32-bit")
    return problems


# ---------------------------------------------------------------- 3. corners


PathBox = tuple[float, float, float, float]  # left, top, right, bottom


def arc_points(start: tuple[float, float], radii: tuple[float, float], large: bool, sweep: bool, end: tuple[float, float]) -> list[tuple[float, float]]:
    """Points whose box contains an SVG arc that is not turned.

    These are its 2 ends, and each point of its ellipse that is the most left, right, up or
    down, if the arc goes through it. The center comes from the rule of the SVG standard.
    """
    (x1, y1), (x2, y2), (rx, ry) = start, end, radii
    points = [start, end]
    if rx <= 0 or ry <= 0 or start == end:
        return points
    dx, dy = (x1 - x2) / 2, (y1 - y2) / 2
    grow = math.sqrt(max(1.0, dx * dx / (rx * rx) + dy * dy / (ry * ry)))
    rx, ry = rx * grow, ry * grow
    factor = math.sqrt(max(0.0, rx * rx * ry * ry - rx * rx * dy * dy - ry * ry * dx * dx) / (rx * rx * dy * dy + ry * ry * dx * dx))
    if large == sweep:
        factor = -factor
    cx, cy = factor * rx * dy / ry + (x1 + x2) / 2, -factor * ry * dx / rx + (y1 + y2) / 2
    first = math.atan2((y1 - cy) / ry, (x1 - cx) / rx)
    last = math.atan2((y2 - cy) / ry, (x2 - cx) / rx)
    turn = (last - first) % math.tau if sweep else (first - last) % math.tau
    for quarter in range(4):
        angle = quarter * math.pi / 2
        along = (angle - first) % math.tau if sweep else (first - angle) % math.tau
        if along <= turn + 1e-9:
            points.append((cx + rx * math.cos(angle), cy + ry * math.sin(angle)))
    return points


def path_box(data: str) -> PathBox | str:
    """The box of a path with the commands M, H, V, A and Z. Returns the problem, if the path has other content."""
    tokens = re.findall(r"[A-Za-z]|[-+]?(?:\d+\.?\d*|\.\d+)", data)
    counts = {"M": 2, "H": 1, "V": 1, "A": 7, "Z": 0}
    points: list[tuple[float, float]] = []
    x = y = 0.0
    index = 0
    while index < len(tokens):
        command = tokens[index]
        if command not in counts:
            return f"the path content '{command}'"
        try:
            numbers = [float(token) for token in tokens[index + 1 : index + 1 + counts[command]]]
        except ValueError:
            numbers = []
        if len(numbers) != counts[command]:
            return f"the command {command} without its {counts[command]} numbers"
        index += 1 + counts[command]
        if command == "A":
            if numbers[2] != 0:
                return "an arc that is turned"
            points += arc_points((x, y), (numbers[0], numbers[1]), numbers[3] != 0, numbers[4] != 0, (numbers[5], numbers[6]))
            x, y = numbers[5], numbers[6]
        elif command == "M":
            x, y = numbers
        elif command == "H":
            x = numbers[0]
        elif command == "V":
            y = numbers[0]
        points.append((x, y))
    if not points:
        return "no path content"
    return (min(x for x, _ in points), min(y for _, y in points), max(x for x, _ in points), max(y for _, y in points))


def letter_path_problems(data: str, face: PathBox | None, width: float | None) -> list[str]:
    """The problems of one path of a letter. `face` is the box of the path before the letters. `width` is the width of the icon."""
    box = path_box(data)
    if isinstance(box, str):
        return [f"is a letter with {box}. The check permits the commands M, H, V, A and Z in a letter"]
    problems = []
    if face is None or not (face[0] < box[0] and face[1] < box[1] and box[2] < face[2] and box[3] < face[3]):
        problems.append("is a letter that is not inside the path before the letters (the face of the key)")
    if width is None or 2 * (box[2] - box[0]) >= width:
        problems.append("is a letter that is half of the icon wide or more")
    return problems


def corner_problems(root: Path, report: list[str] | None = None) -> list[str]:
    problems = []
    drawings = files(root, ".svg")
    letters = 0
    if not drawings:
        problems.append("corners: there is no SVG file")
    for name, path in drawings:
        try:
            tree = ElementTree.fromstring(path.read_text(encoding="utf-8"))
        except (OSError, ValueError, ElementTree.ParseError) as problem:
            problems.append("corners: " + unreadable(name, problem))
            continue
        view = re.findall(r"[-+]?(?:\d+\.?\d*|\.\d+)", tree.get("viewBox", ""))
        width = float(view[2]) if len(view) == 4 else None
        face: PathBox | None = None  # the box of the last path that is not a letter
        for element in tree.iter():
            tag = element.tag.rsplit("}", 1)[-1]
            where = f"corners: {name}, <{tag}>"
            if tag in ("circle", "ellipse"):
                problems.append(f"{where} is a round shape")
            for attribute in ("rx", "ry"):
                value = element.get(attribute)
                if value is not None and not re.fullmatch(r"\s*[+-]?0*\.?0*(?:[a-z%]*)\s*", value):
                    problems.append(f"{where} has {attribute}=\"{value}\" (a rounded corner)")
            data = element.get("d", "")
            if tag == "path" and element.get(LETTER_MARK) is not None:
                letters += 1
                problems += [f"{where} {problem}" for problem in letter_path_problems(data, face, width)]
            else:
                curves = sorted(set(re.findall(r"[AaCcSsQqTt]", data)))
                if curves:
                    problems.append(f"{where} has the path commands {', '.join(curves)} (an arc or a curve)")
                if tag == "path":
                    box = path_box(data)
                    face = None if isinstance(box, str) else box
            for attribute in ("stroke-linejoin", "stroke-linecap"):
                if element.get(attribute) == "round":
                    problems.append(f"{where} has {attribute}=\"round\"")
            style = element.get("style", "") + (element.text or "" if tag == "style" else "")
            if re.search(r"round|\br[xy]\s*:|radius", style):
                problems.append(f"{where} has a style that can round a corner: {style.strip()[:60]}")
    if report is not None:
        report.append(f"{len(drawings)} SVG files, no rounded corner. {letters} paths of letters, each inside the face of its key")
    return problems


# ---------------------------------------------------------------- 4. letters


@dataclass
class Shape:
    """Connected pixels that are all light or all dark."""

    light: bool
    left: int
    top: int
    right: int  # the last column of the shape
    bottom: int
    at_border: bool

    def contains(self, other: Shape) -> bool:
        return self is not other and self.left <= other.left and self.top <= other.top and self.right >= other.right and self.bottom >= other.bottom


def shapes_on(picture: Image.Image, backdrop: int) -> list[Shape]:
    """Puts the picture on a gray backdrop and finds the light shapes and the dark shapes (4 neighbors)."""
    size = picture.width
    light = [(alpha * (red + green + blue) // 3 + (255 - alpha) * backdrop) // 255 >= 128 for red, green, blue, alpha in picture.getdata()]
    seen = [False] * (size * size)
    shapes = []
    for start in range(size * size):
        if seen[start]:
            continue
        seen[start] = True
        shape = Shape(light[start], size, size, -1, -1, False)
        stack = [start]
        while stack:
            index = stack.pop()
            y, x = divmod(index, size)
            shape.left, shape.right = min(shape.left, x), max(shape.right, x)
            shape.top, shape.bottom = min(shape.top, y), max(shape.bottom, y)
            if x in (0, size - 1) or y in (0, size - 1):
                shape.at_border = True
            for step, inside in ((-1, x > 0), (1, x < size - 1), (-size, y > 0), (size, y < size - 1)):
                if inside and not seen[index + step] and light[index + step] == shape.light:
                    seen[index + step] = True
                    stack.append(index + step)
        shapes.append(shape)
    return shapes


def letter_shapes(picture: Image.Image, backdrop: int) -> tuple[Shape, Shape, list[Shape]] | str:
    """Looks for the F and the 8 on one backdrop. Returns the 2 letters and all shapes, or the problem."""
    size = picture.width
    shapes = shapes_on(picture, backdrop)
    # A letter is not at the border, is 5/16 of the icon high or more and 3/16 wide or more
    # (the holes of the 8 are smaller), and has no other such shape in it (a square has).
    large = [shape for shape in shapes if not shape.at_border and (shape.bottom - shape.top + 1) * 16 >= 5 * size and (shape.right - shape.left + 1) * 16 >= 3 * size]
    letters = sorted((shape for shape in large if not any(shape.contains(other) for other in large)), key=lambda shape: shape.left)
    if len(letters) != 2 or letters[0].light != letters[1].light:
        return f"there are {len(letters)} letter shapes. Necessary: 2 separate shapes, the F and the 8"
    return letters[0], letters[1], shapes


def letter_problem(picture: Image.Image, backdrop: int) -> str | None:
    """Looks for the F and the 8 on one backdrop. Returns the problem, or None."""
    found = letter_shapes(picture, backdrop)
    if isinstance(found, str):
        return found
    first, second, shapes = found
    if second.left - first.right - 1 < 1:
        return "there is no empty column between the F and the 8"
    holes = [sum(1 for shape in shapes if shape.light != letter.light and letter.contains(shape)) for letter in (first, second)]
    if holes != [0, 2]:
        return f"the left shape has {holes[0]} holes and the right shape has {holes[1]} holes. Necessary: 0 (F) and 2 (8)"
    return None


def letter_problems(root: Path, report: list[str] | None = None) -> list[str]:
    problems = []
    count = 0
    for name, path in files(root, ".ico"):
        try:
            images = read_ico(path.read_bytes())
        except READ_ERRORS as problem:
            problems.append("letters: " + unreadable(name, problem))
            continue
        for image in images:
            if image.picture is None:
                continue
            for taskbar, backdrop in TASKBARS.items():
                count += 1
                problem = letter_problem(image.picture, backdrop)
                if problem:
                    problems.append(f"letters: {name}, {image.size} px, {taskbar} taskbar: {problem}")
    if report is not None:
        report.append(f"{count} cases (ICO image and taskbar): the F and the 8 are separate, the F has 0 holes, the 8 has 2 holes")
    return problems


# ---------------------------------------------------------------- 5. repeat


def run_script(script: Path, variant: str, target: Path) -> str | None:
    """Runs a generator in a new Python process. Returns the problem, or None."""
    try:
        done = subprocess.run([sys.executable, "-B", str(script), "--variant", variant, "--root", str(target)], capture_output=True, text=True, timeout=120)
    except subprocess.TimeoutExpired:
        return f"{script.name} did not stop in 120 s"
    if done.returncode:
        return f"{script.name} failed: {(done.stderr or done.stdout).strip().splitlines()[-1:]}"
    return None


def tree(root: Path) -> dict[str, bytes]:
    return {path.relative_to(root).as_posix(): path.read_bytes() for path in sorted(root.rglob("*")) if path.is_file()}


def repeat_problems(script: Path, variant: str, folder: Path, report: list[str] | None = None) -> list[str]:
    """Runs the generator 2 times, into folder/run-1 and folder/run-2, and compares the bytes."""
    runs = []
    for number in (1, 2):
        problem = run_script(script, variant, folder / f"run-{number}")
        if problem:
            return [f"repeat: run {number}: {problem}"]
        runs.append(tree(folder / f"run-{number}"))
    problems = [f"repeat: {name} is in one run only" for name in sorted(set(runs[0]) ^ set(runs[1]))]
    problems += [f"repeat: {name} has different bytes in the 2 runs" for name in sorted(set(runs[0]) & set(runs[1])) if runs[0][name] != runs[1][name]]
    if not runs[0]:
        problems.append(f"repeat: {script.name} wrote no file")
    if report is not None:
        report.append(f"2 runs for variant {variant}: {len(runs[0])} files, {sum(len(content) for content in runs[0].values())} bytes, the same bytes")
    return problems


# ---------------------------------------------------------------- 6. sharp


def variant_of(root: Path, path: Path) -> str | None:
    """The variant of an ICO file: its name in the folder variants, else the variant that assets/app/fn8.svg names."""
    if path.parent.name == "variants" and path.stem in maker.VARIANTS:
        return path.stem
    return repo_variant(root)


def depth_gray_problems(picture: Image.Image) -> list[str]:
    """The gray pixels of one picture of the key cap with depth (B2) that are in a wrong place.

    A gray pixel is permitted in 2 places: on the front side and on the curves of the 8.
    The check finds the 2 places in the picture. It does not ask make_app_icon.py.
    """
    size = picture.width
    pixels = picture.load()
    black, white, side = ((level, level, level, 255) for level in (maker.BLACK, maker.WHITE, maker.SIDE))
    problems = []
    found = letter_shapes(picture, TASKBARS["dark"])
    if isinstance(found, str):
        problems.append(f"no 8 that the check can find, so no gray pixel is on a curve ({found})")
        curves = None
    else:
        curves = (found[1].left - 1, found[1].top - 1, found[1].right + 1, found[1].bottom + 1)
    partly = soft = 0
    tone = []  # the pixels in the tone of the front side
    for y in range(size):
        for x in range(size):
            pixel = pixels[x, y]
            if pixel[3] == 0 or pixel in (black, white):
                continue
            if pixel[3] != 255:
                partly += 1
            elif curves and curves[0] <= x <= curves[2] and curves[1] <= y <= curves[3]:
                continue
            elif pixel == side:
                tone.append((x, y))
            else:
                soft += 1
    if partly:
        problems.append(f"{partly} pixels that are partly transparent (a soft edge)")
    if soft:
        problems.append(f"{soft} gray pixels that are not on the front side and not on a curve of the 8 (a soft edge)")
    if not tone:
        problems.append(f"no front side in the tone {maker.SIDE}")
        return problems
    left, right = min(x for x, _ in tone), max(x for x, _ in tone)
    top, bottom = min(y for _, y in tone), max(y for _, y in tone)
    flat = len(tone) == (right - left + 1) * (bottom - top + 1)
    framed = (
        0 < left
        and right < size - 1
        and 0 < top
        and bottom < size - 1
        and all(pixels[left - 1, y] == black and pixels[right + 1, y] == black for y in range(top, bottom + 1))
        and all(pixels[x, top - 1] == white and pixels[x, bottom + 1] == black for x in range(left, right + 1))
    )
    if not (flat and framed):
        problems.append(f"pixels in the tone {maker.SIDE} that are not the front side: 1 rectangle below the white rim, with the black edge at its left, at its right and below it")
    return problems


def sharp_problems(root: Path, report: list[str] | None = None) -> list[str]:
    problems = []
    count = 0
    for name, path in files(root, ".ico"):
        try:
            images = read_ico(path.read_bytes())
        except READ_ERRORS as problem:
            problems.append("sharp: " + unreadable(name, problem))
            continue
        depth = variant_of(root, path) in maker.DEPTH_VARIANTS
        for image in images:
            if image.picture is None:
                continue
            count += 1
            if depth:
                problems += [f"sharp: {name}, {image.size} px has {problem}" for problem in depth_gray_problems(image.picture)]
                continue
            soft = sum(number for number, (red, green, blue, alpha) in image.picture.getcolors(image.size * image.size) if alpha != 0 and (red, green, blue, alpha) not in ((0, 0, 0, 255), (255, 255, 255, 255)))
            if soft:
                problems.append(f"sharp: {name}, {image.size} px has {soft} pixels that are not black, white or empty (a soft edge)")
    if report is not None:
        report.append(f"{count} ICO images, each pixel is black, white or empty. {', '.join(maker.DEPTH_VARIANTS)}: also the tone {maker.SIDE} on the front side and gray pixels on the curves of the 8")
    return problems


# ---------------------------------------------------------------- 7. current


def repo_variant(root: Path) -> str | None:
    """The variant that assets/app/fn8.svg names."""
    try:
        text = (root / maker.ASSET_DIR / "fn8.svg").read_text(encoding="utf-8")
    except OSError:
        return None
    match = re.search(r'data-variant="([A-Z][0-9]?)"', text)
    return match.group(1) if match and match.group(1) in maker.VARIANTS else None


def same_picture(suffix: str, first: bytes, second: bytes) -> bool:
    """True if 2 files show the same picture. The compression of a PNG and the line ends of an SVG can be different."""
    if suffix == ".svg":
        return first.decode("utf-8").split() == second.decode("utf-8").split()
    if suffix == ".ico":
        images = [[(image.size, image.bits, image.picture.tobytes() if image.picture else b"") for image in read_ico(data)] for data in (first, second)]
        return images[0] == images[1]
    readers: dict[str, Callable[[bytes], list]] = {".png": lambda data: [("", Image.open(io.BytesIO(data)).convert("RGBA"))], ".icns": read_icns}
    pictures = [[(label, picture.size, picture.tobytes()) for label, picture in readers[suffix](data)] for data in (first, second)]
    return pictures[0] == pictures[1]


def current_problems(root: Path, fresh: Path, report: list[str] | None = None) -> list[str]:
    """Compares each file of a new run (in `fresh`) with the file in `root`."""
    problems = []
    made = tree(fresh)
    for name, content in made.items():
        path = root / name
        if not path.is_file():
            problems.append(f"current: {name} is missing. Run make_app_icon.py")
            continue
        try:
            same = same_picture(path.suffix, path.read_bytes(), content)
        except READ_ERRORS as problem:
            problems.append("current: " + unreadable(name, problem))
            continue
        if not same:
            problems.append(f"current: {name} does not show the output of make_app_icon.py. Run make_app_icon.py")
    if report is not None:
        report.append(f"{len(made)} files are equal to a new run")
    return problems


# ---------------------------------------------------------------- 8. chosen


def letter_box(picture: Image.Image) -> tuple[int, int, int, int] | str:
    """The box of the F and the 8 of a picture, 1/64 of the width larger at each side. Returns the problem, if there are no letters.

    The last column and the last row are in the box.
    """
    found = letter_shapes(picture, TASKBARS["dark"])
    if isinstance(found, str):
        return found
    more = -(-picture.width // 64)
    return (
        min(found[0].left, found[1].left) - more,
        min(found[0].top, found[1].top) - more,
        max(found[0].right, found[1].right) + more,
        max(found[0].bottom, found[1].bottom) + more,
    )


def chosen_problems(root: Path, chosen: Path, report: list[str] | None = None) -> list[str]:
    """Compares the ICO images of the chosen variant with the pictures that the owner chose (in `chosen`)."""
    problems = []
    names = [f"{maker.OWN_DIR}/variants/{CHOSEN_VARIANT}.ico"]
    if repo_variant(root) == CHOSEN_VARIANT:
        names.append(f"{maker.TAURI_DIR}/icon.ico")
    for name in names:
        try:
            images = {image.size: image.picture for image in read_ico((root / name).read_bytes())}
        except READ_ERRORS as problem:
            problems.append("chosen: " + unreadable(name, problem))
            continue
        for size in (*CHOSEN_EXACT, *CHOSEN_LIMIT):
            file = f"{CHOSEN_VARIANT}-{size}.png"
            where = f"chosen: {name}, {size} px"
            try:
                with Image.open(chosen / file) as opened:
                    wanted = opened.convert("RGBA")
            except READ_ERRORS as problem:
                problems.append(f"chosen: the picture that the owner chose, {file}, is not readable: {problem}")
                continue
            picture = images.get(size)
            if picture is None or picture.size != wanted.size:
                problems.append(f"{where}: there is no 32-bit image of the size of {file}")
                continue
            # Each pair: the pixel of the icon and the pixel that the owner chose. 2 empty pixels are equal.
            pairs = [(ours, theirs) if ours[3] or theirs[3] else (ours, ours) for ours, theirs in zip(picture.getdata(), wanted.getdata())]
            if size in CHOSEN_EXACT:
                different = sum(1 for ours, theirs in pairs if ours != theirs)
                if different:
                    problems.append(f"{where}: {different} pixels differ from {file}. Necessary: 0")
                if report is not None:
                    report.append(f"{name}, {size} px: {different} pixels differ from {file}")
                continue
            box = letter_box(wanted)
            if isinstance(box, str):
                problems.append(f"chosen: the check cannot find the letters in {file}: {box}")
                continue
            outside = inside = 0
            for index, (ours, theirs) in enumerate(pairs):
                y, x = divmod(index, size)
                if not (box[0] <= x <= box[2] and box[1] <= y <= box[3]):
                    outside += ours != theirs
                elif max(abs(first - second) for first, second in zip(ours, theirs)) > 127:
                    inside += 1
            area = (box[2] - box[0] + 1) * (box[3] - box[1] + 1)
            share, limit = inside / area, CHOSEN_LIMIT[size]
            if outside:
                problems.append(f"{where}: {outside} pixels differ from {file} outside the box of the letters. Necessary: 0")
            if share > limit:
                problems.append(f"{where}: {share:.2%} of the pixels in the box of the letters differ from {file} by more than half of the range. Limit: {limit:.2%}")
            if report is not None:
                report.append(f"{name}, {size} px: {outside} pixels differ from {file} outside the box of the letters. In the box: {share:.2%} ({inside} of {area} pixels) differ by more than half of the range, limit {limit:.2%}")
    return problems


# ---------------------------------------------------------------- 9. self-test

RANDOM_SCRIPT = """import os, sys, pathlib
root = pathlib.Path(sys.argv[sys.argv.index("--root") + 1])
root.mkdir(parents=True, exist_ok=True)
(root / "icon.ico").write_bytes(os.urandom(64))
"""


def ico_bodies(data: bytes) -> list[tuple[int, bytes]]:
    """The images of an ICO file: (size, image data)."""
    count = struct.unpack_from("<H", data, 4)[0]
    bodies = []
    for index in range(count):
        width, _, _, _, _, _, length, offset = struct.unpack_from("<BBBBHHII", data, 6 + 16 * index)
        bodies.append((width or 256, data[offset : offset + length]))
    return bodies


def ico_from_bodies(bodies: list[tuple[int, bytes]]) -> bytes:
    directory = struct.pack("<HHH", 0, 1, len(bodies))
    offset = 6 + 16 * len(bodies)
    for size, body in bodies:
        directory += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(body), offset)
        offset += len(body)
    return directory + b"".join(body for _, body in bodies)


def self_test(good: Path, folder: Path) -> list[str]:
    """Gives each check a bad input. Returns the cases in which the check did not report it.

    `good` has the output of one run of make_app_icon.py. Each case changes a copy of it.
    """
    failures = []
    cases = 0
    icon = f"{maker.TAURI_DIR}/icon.ico"
    chosen_icon = f"{maker.OWN_DIR}/variants/{CHOSEN_VARIANT}.ico"

    def expect(name: str, problems: list[str], needle: str | None) -> None:
        nonlocal cases
        cases += 1
        if needle is None:
            ok = not problems
            detail = f"it reported: {problems[0]}" if problems else ""
        else:
            ok = any(needle in problem for problem in problems)
            detail = f"it did not report '{needle}'"
        print(f"{'ok  ' if ok else 'FAIL'} {name}{'' if ok else ': ' + detail}")
        if not ok:
            failures.append(f"self-test: {name}: {detail}")

    def case(name: str, check: Callable[[Path], list[str]], change: Callable[[Path], None], needle: str | None) -> None:
        root = folder / f"case-{cases}"
        shutil.copytree(good, root)
        change(root)
        expect(name, check(root), needle)

    def with_images(variant: str, change: Callable[[dict[int, maker.Bitmap]], None], file: str = icon) -> Callable[[Path], None]:
        """Writes an ICO again from the bitmaps of a variant, after `change`. The app ICO gets the fn8.svg of its variant."""

        def apply(root: Path) -> None:
            images = {size: maker.bitmap(variant, size) for size in maker.ICO_SIZES}
            change(images)
            (root / file).write_bytes(maker.ico_file(list(images.values())))
            if file == icon:
                (root / maker.ASSET_DIR / "fn8.svg").write_bytes(maker.svg_file(variant))

        return apply

    def all_checks(root: Path) -> list[str]:
        return gray_problems(root) + size_problems(root) + corner_problems(root) + letter_problems(root) + sharp_problems(root) + current_problems(root, good) + chosen_problems(root, CHOSEN_DIR)

    case("the output of make_app_icon.py (no problem)", all_checks, lambda root: None, None)

    # 1. gray
    def pink_png(root: Path) -> None:
        path = root / maker.TAURI_DIR / "icon.png"
        picture = Image.open(path).convert("RGBA")
        picture.putpixel((100, 100), (219, 39, 119, 255))
        picture.save(path)

    def blue_ico(root: Path) -> None:
        bodies = ico_bodies((root / icon).read_bytes())
        index = [size for size, _ in bodies].index(48)
        body = bytearray(bodies[index][1])
        body[40] ^= 0x80  # the blue byte of the first pixel
        bodies[index] = (48, bytes(body))
        (root / icon).write_bytes(ico_from_bodies(bodies))

    def old_icon(root: Path) -> None:
        # The app icon of the first design: a pink square with rounded corners.
        picture = Image.new("RGBA", (128, 128), (219, 39, 119, 255))
        picture.save(root / maker.TAURI_DIR / "128x128.png")

    case("a PNG with 1 pink pixel", gray_problems, pink_png, "icon.png has 1 pixels with a hue")
    case("an ICO image with 1 pixel that has a hue", gray_problems, blue_ico, "icon.ico, 48 px has 1 pixels with a hue")
    case("the pink app icon of the first design", gray_problems, old_icon, "128x128.png has 16384 pixels with a hue")

    # 2. sizes
    def no_20(root: Path) -> None:
        (root / icon).write_bytes(ico_from_bodies([(size, body) for size, body in ico_bodies((root / icon).read_bytes()) if size != 20]))

    def bits_24(root: Path) -> None:
        bodies = ico_bodies((root / icon).read_bytes())
        row = b"\xff\xff\xff" * 16
        mask = b"\x00" * 4 * 16
        bodies[0] = (16, struct.pack("<IiiHHIIiiII", 40, 16, 32, 1, 24, 0, 16 * 16 * 3, 0, 0, 0, 0) + row * 16 + mask)
        (root / icon).write_bytes(ico_from_bodies(bodies))

    case("an ICO with no 20 px image", size_problems, no_20, "icon.ico has the images 16, 24, 32, 40, 48, 64, 256 px")
    case("an ICO with a 24-bit image", size_problems, bits_24, "icon.ico, 16 px is a 24-bit image")

    # 3. corners
    def svg(body: str) -> Callable[[Path], None]:
        text = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" data-variant="A">{body}</svg>\n'
        return lambda root: (root / maker.ASSET_DIR / "fn8.svg").write_text(text, encoding="utf-8")

    case("an SVG with a rounded rectangle", corner_problems, svg('<rect width="64" height="64" rx="8" fill="#ffffff"/>'), 'rx="8"')
    case("an SVG with a rectangle that has rx 0 (no problem)", corner_problems, svg('<rect width="64" height="64" rx="0" ry="0.0" fill="#ffffff"/>'), None)
    case("an SVG with an arc in a path", corner_problems, svg('<path d="M0 8A8 8 0 0 1 8 0H64V64H0Z"/>'), "path commands A")
    case("an SVG with a curve in a path", corner_problems, svg('<path d="M0 8Q0 0 8 0H64V64H0Z"/>'), "path commands Q")
    case("an SVG with a circle", corner_problems, svg('<circle cx="32" cy="32" r="8"/>'), "<circle> is a round shape")
    case("an SVG with a round line join", corner_problems, svg('<path d="M8 8H56V56H8Z" stroke="#000000" stroke-linejoin="round"/>'), 'stroke-linejoin="round"')
    # A key with round corners is not a letter, also not with the mark of a letter.
    round_key = '<path data-letter="8" d="M8 16A8 8 0 0 1 16 8H48A8 8 0 0 1 56 16V48A8 8 0 0 1 48 56H16A8 8 0 0 1 8 48Z"/>'
    face = '<path d="M0 0H64V64H0Z"/><path fill="#000000" d="M8 8H56V48H8Z"/>'
    case("an SVG with a round key that has the mark of a letter", corner_problems, svg(round_key), "is a letter that is not inside the path before the letters")
    case("an SVG with a round face that has the mark of a letter", corner_problems, svg('<path d="M0 0H64V64H0Z"/>' + round_key), "is a letter that is half of the icon wide or more")
    case("an SVG with a letter that goes out of the face", corner_problems, svg(face + '<path data-letter="8" d="M40 20A10 10 0 0 1 60 20V40A10 10 0 0 1 40 40Z"/>'), "is a letter that is not inside the path before the letters")
    case("an SVG with a letter in the face (no problem)", corner_problems, svg(face + '<path data-letter="8" d="M34 20A10 10 0 0 1 54 20V36A10 10 0 0 1 34 36Z"/>'), None)
    case("an SVG with an arc of a letter that goes through the left end of its ellipse (no problem)", corner_problems, svg(face + '<path data-letter="8" d="M40 20A10 10 0 1 0 40 40Z"/>'), None)
    case("the same arc, 24 units to the left: its 2 ends are in the face, its left end is not", corner_problems, svg(face + '<path data-letter="8" d="M16 20A10 10 0 1 0 16 40Z"/>'), "is a letter that is not inside the path before the letters")
    case("an SVG with a letter that has a curve of a different kind", corner_problems, svg(face + '<path data-letter="8" d="M34 20Q44 10 54 20V36H34Z"/>'), "is a letter with the path content 'Q'")
    case("an SVG with a curve in the face of the key", corner_problems, svg('<path d="M0 0H64V64H0Z"/><path d="M8 16A8 8 0 0 1 16 8H56V48H8Z"/>'), "path commands A")

    # 4. letters
    def touch(images: dict[int, maker.Bitmap]) -> None:
        images[16].fill((maker.BLACK, 6, 7, 10, 8))  # a line from the F to the 8 of variant A

    def no_edge(images: dict[int, maker.Bitmap]) -> None:
        small = images[16]  # variant C without its black edge: white letters only
        for index, level in enumerate(small.gray):
            if level == maker.BLACK:
                small.alpha[index] = 0

    def no_holes(images: dict[int, maker.Bitmap]) -> None:
        images[16].fill((maker.BLACK, 9, 3, 14, 13))  # the 8 of variant A as a solid block

    case("an F that touches the 8 at 16 px", letter_problems, with_images("A", touch), "icon.ico, 16 px, dark taskbar: there are 1 letter shapes")
    case("an F that touches the 8 at 16 px, light taskbar", letter_problems, with_images("A", touch), "icon.ico, 16 px, light taskbar: there are 1 letter shapes")
    case("white letters with no black edge (not visible on a light taskbar)", letter_problems, with_images("C", no_edge), "icon.ico, 16 px, light taskbar: there are 0 letter shapes")
    case("an 8 with no holes", letter_problems, with_images("A", no_holes), "the right shape has 0 holes")

    # 5. repeat
    script = folder / "random_icon.py"
    script.write_text(RANDOM_SCRIPT, encoding="utf-8")
    expect("a generator that gives different bytes on each run", repeat_problems(script, "A", folder / "random"), "icon.ico has different bytes in the 2 runs")

    # 6. sharp
    def gray_pixel(images: dict[int, maker.Bitmap]) -> None:
        images[32].fill((128, 5, 7, 6, 8))

    def as_picture(image: maker.Bitmap) -> Image.Image:
        return Image.frombytes("RGBA", (image.size, image.size), b"".join(image.rgba_rows()))

    def as_bitmap(picture: Image.Image) -> maker.Bitmap:
        red, _, _, alpha = picture.convert("RGBA").split()
        return maker.Bitmap(picture.width, bytearray(red.tobytes()), bytearray(alpha.tobytes()))

    def dot(size: int, x: int, y: int, level: int) -> Callable[[dict[int, maker.Bitmap]], None]:
        return lambda images: images[size].fill((level, x, y, x + 1, y + 1))

    def scaled_down(images: dict[int, maker.Bitmap]) -> None:
        # What "tauri icon" does: it scales one large picture to each size.
        images[40] = as_bitmap(as_picture(images[256]).resize((40, 40), Image.LANCZOS))

    def soft_rim(images: dict[int, maker.Bitmap]) -> None:
        # The left column of the white rim at 48 px in gray: an edge of the key that is not on a whole pixel.
        _, left, top, _, bottom = maker.depth(48).key[2]
        images[48].fill((128, left, top, left + 1, bottom))

    def side_in_2_tones(images: dict[int, maker.Bitmap]) -> None:
        _, left, top, right, _ = maker.depth(64).key[1]
        images[64].fill((maker.SIDE + 20, left, top, right, top + 1))

    f_left, f_top, _, _ = maker.depth(48).f_boxes[0]
    face_left, face_top, _, _ = maker.depth(48).face
    case("an ICO image with 1 gray pixel", sharp_problems, with_images("A", gray_pixel), "icon.ico, 32 px has 1 pixels that are not black, white or empty")
    case("variant B with 1 pixel in the tone of the front side", sharp_problems, with_images("B", dot(16, 5, 13, maker.SIDE)), "icon.ico, 16 px has 1 pixels that are not black, white or empty")
    case("B2 with 1 gray pixel on the white rim at 16 px", sharp_problems, with_images("B2", dot(16, 1, 1, 128)), "icon.ico, 16 px has 1 gray pixels that are not on the front side")
    case("B2 with 1 gray pixel on the black edge at 24 px", sharp_problems, with_images("B2", dot(24, 1, 12, 128)), "icon.ico, 24 px has 1 gray pixels that are not on the front side")
    case("B2 with 1 gray pixel in the F at 48 px", sharp_problems, with_images("B2", dot(48, f_left, f_top, 128)), "icon.ico, 48 px has 1 gray pixels that are not on the front side")
    case("B2 with 1 gray pixel on the face at 48 px", sharp_problems, with_images("B2", dot(48, face_left + 1, face_top + 1, 128)), "icon.ico, 48 px has 1 gray pixels that are not on the front side")
    case("B2 with a soft edge of the rim at 48 px", sharp_problems, with_images("B2", soft_rim), "icon.ico, 48 px has 34 gray pixels that are not on the front side")
    case("B2 at 40 px, scaled down from 256 px", sharp_problems, with_images("B2", scaled_down), "icon.ico, 40 px has")
    case("B2 with 1 pixel in the tone of the front side on the face at 16 px", sharp_problems, with_images("B2", dot(16, 4, 10, maker.SIDE)), f"icon.ico, 16 px has pixels in the tone {maker.SIDE} that are not the front side")
    case("B2 with a front side in 2 tones at 64 px", sharp_problems, with_images("B2", side_in_2_tones), "icon.ico, 64 px has 52 gray pixels that are not on the front side")
    case("B2 with 1 pixel that is partly transparent at 20 px", sharp_problems, with_images("B2", lambda images: images[20].alpha.__setitem__(1 * 20 + 1, 128)), "icon.ico, 20 px has 1 pixels that are partly transparent")

    # 7. current
    def by_hand(root: Path) -> None:
        path = root / maker.TAURI_DIR / "32x32.png"
        picture = Image.open(path).convert("RGBA")
        picture.putpixel((16, 16), (0, 0, 0, 255) if picture.getpixel((16, 16))[0] else (255, 255, 255, 255))
        picture.save(path)

    def other_variant(root: Path) -> None:
        other = next(variant for variant in maker.VARIANTS if variant != repo_variant(good))
        shutil.copyfile(root / maker.OWN_DIR / "variants" / f"{other}.ico", root / icon)

    case("a PNG that was changed by hand", lambda root: current_problems(root, good), by_hand, "32x32.png does not show the output")
    case("a file that is missing", lambda root: current_problems(root, good), lambda root: (root / maker.TAURI_DIR / "icon.icns").unlink(), "icon.icns is missing")
    case("an app ICO of a different variant than fn8.svg", lambda root: current_problems(root, good), other_variant, "icon.ico does not show the output")

    # 8. chosen
    def chosen(root: Path) -> list[str]:
        return chosen_problems(root, CHOSEN_DIR)

    def letters(size: int, change: Callable[[Image.Image], Image.Image]) -> Callable[[Path], None]:
        """Changes the face of B2 with its letters at one size. `change` gets the face as a gray picture and returns the new face."""

        def apply(images: dict[int, maker.Bitmap]) -> None:
            left, top, right, bottom = maker.depth(size).face
            rows = change(Image.frombytes("L", (size, size), bytes(images[size].gray)).crop((left, top, right, bottom))).tobytes()
            for row in range(bottom - top):
                images[size].gray[(top + row) * size + left : (top + row) * size + right] = rows[row * (right - left) : (row + 1) * (right - left)]

        return with_images(CHOSEN_VARIANT, apply, chosen_icon)

    def larger(face: Image.Image) -> Image.Image:
        # The letters 10 % larger, around the middle of the face.
        large = face.resize((round(face.width * 1.1), round(face.height * 1.1)), Image.BICUBIC)
        left, top = (large.width - face.width) // 2, (large.height - face.height) // 2
        return large.crop((left, top, left + face.width, top + face.height))

    def moved(face: Image.Image) -> Image.Image:
        # The letters 2/64 of the icon width to the right. The face is 48/64 of the icon wide.
        return face.transform(face.size, Image.AFFINE, (1, 0, -face.width / 24, 0, 1, 0), Image.BILINEAR)

    def block(size: int) -> Callable[[Image.Image], Image.Image]:
        def apply(face: Image.Image) -> Image.Image:
            left, top, _, _ = maker.depth(size).face
            new = Image.new("L", face.size, maker.BLACK)
            for _, x0, y0, x1, y1 in maker.master_rects("B", size)[3:]:  # after the 3 rectangles of the key of B: its letters
                new.paste(maker.WHITE, (x0 - left, y0 - top, x1 - left, y1 - top))
            return new

        return apply

    def letters_of_b(images: dict[int, maker.Bitmap]) -> None:
        images[16] = maker.bitmap("B", 16)  # letters that are 9 px high: the front side has 2 rows only

    def at_size(size: int) -> Callable[[Path], list[str]]:
        return lambda root: [problem for problem in chosen(root) if f"B2.ico, {size} px: " in problem]

    share = "of the pixels in the box of the letters differ"
    case("B2 with 1 changed pixel at 16 px", chosen, with_images(CHOSEN_VARIANT, dot(16, 4, 10, maker.WHITE), chosen_icon), "B2.ico, 16 px: 1 pixels differ from B2-16.png")
    case("B2 with the taller letters of B at 16 px", at_size(16), with_images(CHOSEN_VARIANT, letters_of_b, chosen_icon), "pixels differ from B2-16.png")
    case("B2 with 1 changed pixel on the rim at 32 px", chosen, with_images(CHOSEN_VARIANT, dot(32, 3, 3, maker.BLACK), chosen_icon), "B2.ico, 32 px: 1 pixels differ from B2-32.png")
    case("B2 with a front side that is 1 row higher at 48 px", chosen, with_images(CHOSEN_VARIANT, lambda images: images[48].fill((maker.SIDE, 4, 37, 44, 38)), chosen_icon), "B2.ico, 48 px: 40 pixels differ from B2-48.png outside the box of the letters")
    for size in CHOSEN_LIMIT:
        case(f"B2 with letters that are 10 % larger at {size} px", at_size(size), letters(size, larger), share)
        case(f"B2 with letters that are 2/64 of the width to the right at {size} px", at_size(size), letters(size, moved), share)
        case(f"B2 with the block letters of variant B at {size} px", at_size(size), letters(size, block(size)), share)
    expect("the pictures that the owner chose are missing", chosen_problems(good, folder / "no-pictures"), "B2-16.png, is not readable")

    print(f"self-test: {cases} cases, {len(failures)} in which a check did not do its work")
    return failures


# ---------------------------------------------------------------- main


def main() -> int:
    if Image is None:
        print("FAIL the Python package 'Pillow' is necessary")
        return 1
    results: dict[str, list[str]] = {}

    def section(name: str, check: Callable[[list[str]], list[str]]) -> None:
        print(f"== {name}")
        report: list[str] = []
        problems = check(report)
        for problem in problems:
            print(f"FAIL {problem}")
        for line in report:
            print(line)
        print(f"{name}: {len(problems)} problems")
        results[name] = problems

    root = maker.REPO
    with tempfile.TemporaryDirectory(prefix="fn8-app-icon-check-") as temporary:
        folder = Path(temporary)
        section("gray", lambda report: gray_problems(root, report))
        section("sizes", lambda report: size_problems(root, report))
        section("corners", lambda report: corner_problems(root, report))
        section("letters", lambda report: letter_problems(root, report))
        variant = repo_variant(root)
        section("repeat", lambda report: repeat_problems(SCRIPT, variant or maker.RECOMMENDED, folder, report))
        section("sharp", lambda report: sharp_problems(root, report))
        fresh = folder / "run-1"
        if variant is None:
            section("current", lambda report: [f"current: {maker.ASSET_DIR}/fn8.svg is missing or does not name its variant (data-variant). Run make_app_icon.py"])
        elif results["repeat"]:
            section("current", lambda report: ["current: the check did not run, because make_app_icon.py failed"])
        else:
            section("current", lambda report: current_problems(root, fresh, report))
        section("chosen", lambda report: chosen_problems(root, CHOSEN_DIR, report))
        print("== self-test (each check must fail on a bad input)")
        if fresh.is_dir() and not results["repeat"]:
            failures = self_test(fresh, folder)
        else:
            failures = ["self-test: the self-test did not run, because make_app_icon.py failed"]
        results["self-test"] = failures
        for failure in failures:
            print(f"FAIL {failure}")

    print("== result")
    for name, problems in results.items():
        print(f"{'PASS' if not problems else 'FAIL'} {name}")
    return 0 if not any(results.values()) else 1


if __name__ == "__main__":
    sys.exit(main())

"""Checks the fn8 app icon (WP-D5). Exit code 1 if a check fails.

The checks read the files of the repo in these folders:
design/v2/icons/app, crates/fn8-ui/icons and assets/app.

Checks:
1. gray       Each pixel of each ICO image, each PNG file and each ICNS image has R = G = B.
2. sizes      Each ICO file has the images 16, 20, 24, 32, 40, 48, 64 and 256 px, and no
              other image. Each image is 32-bit.
3. corners    No SVG file has a rounded corner: no rx or ry other than 0, no arc, no curve,
              no circle, no ellipse, no round line join, no round line end.
4. letters    In each ICO image, on a dark and on a light taskbar, the "F" and the "8" are
              2 separate shapes with 1 empty column or more between them. The left shape
              has no hole (F). The right shape has 2 holes (8). The work package asks this
              for 16 px. The check does it for each size.
5. repeat     2 runs of make_app_icon.py give the same bytes in each file.
6. sharp      Each ICO image has 3 kinds of pixel only: black, white and empty. A gray
              pixel is a soft edge.
7. current    Each file that make_app_icon.py makes is in the repo and shows the same
              picture as a new run for the variant that assets/app/fn8.svg names.
8. self-test  Each check above gets a bad input (for example a pink pixel, an ICO with no
              20 px image, a 24-bit image, an rx of 8, an arc, an F that touches the 8)
              and must report it. A check that cannot fail is a failure.

Usage: python design/v2/icons/app/check.py
The Python package "Pillow" is necessary: it reads the PNG data. The check opens no window.
"""

from __future__ import annotations

import io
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


def corner_problems(root: Path, report: list[str] | None = None) -> list[str]:
    problems = []
    drawings = files(root, ".svg")
    if not drawings:
        problems.append("corners: there is no SVG file")
    for name, path in drawings:
        try:
            tree = ElementTree.fromstring(path.read_text(encoding="utf-8"))
        except (OSError, ValueError, ElementTree.ParseError) as problem:
            problems.append("corners: " + unreadable(name, problem))
            continue
        for element in tree.iter():
            tag = element.tag.rsplit("}", 1)[-1]
            where = f"corners: {name}, <{tag}>"
            if tag in ("circle", "ellipse"):
                problems.append(f"{where} is a round shape")
            for attribute in ("rx", "ry"):
                value = element.get(attribute)
                if value is not None and not re.fullmatch(r"\s*[+-]?0*\.?0*(?:[a-z%]*)\s*", value):
                    problems.append(f"{where} has {attribute}=\"{value}\" (a rounded corner)")
            curves = sorted(set(re.findall(r"[AaCcSsQqTt]", element.get("d", ""))))
            if curves:
                problems.append(f"{where} has the path commands {', '.join(curves)} (an arc or a curve)")
            for attribute in ("stroke-linejoin", "stroke-linecap"):
                if element.get(attribute) == "round":
                    problems.append(f"{where} has {attribute}=\"round\"")
            style = element.get("style", "") + (element.text or "" if tag == "style" else "")
            if re.search(r"round|\br[xy]\s*:|radius", style):
                problems.append(f"{where} has a style that can round a corner: {style.strip()[:60]}")
    if report is not None:
        report.append(f"{len(drawings)} SVG files, no rounded corner")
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


def letter_problem(picture: Image.Image, backdrop: int) -> str | None:
    """Looks for the F and the 8 on one backdrop. Returns the problem, or None."""
    size = picture.width
    shapes = shapes_on(picture, backdrop)
    # A letter is not at the border, is 5/16 of the icon high or more and 3/16 wide or more
    # (the holes of the 8 are smaller), and has no other such shape in it (a square has).
    large = [shape for shape in shapes if not shape.at_border and (shape.bottom - shape.top + 1) * 16 >= 5 * size and (shape.right - shape.left + 1) * 16 >= 3 * size]
    letters = sorted((shape for shape in large if not any(shape.contains(other) for other in large)), key=lambda shape: shape.left)
    if len(letters) != 2 or letters[0].light != letters[1].light:
        return f"there are {len(letters)} letter shapes. Necessary: 2 separate shapes, the F and the 8"
    first, second = letters
    if second.left - first.right - 1 < 1:
        return "there is no empty column between the F and the 8"
    holes = [sum(1 for shape in shapes if shape.light != letter.light and letter.contains(shape)) for letter in letters]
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


def sharp_problems(root: Path, report: list[str] | None = None) -> list[str]:
    problems = []
    count = 0
    for name, path in files(root, ".ico"):
        try:
            images = read_ico(path.read_bytes())
        except READ_ERRORS as problem:
            problems.append("sharp: " + unreadable(name, problem))
            continue
        for image in images:
            if image.picture is None:
                continue
            count += 1
            soft = sum(number for number, (red, green, blue, alpha) in image.picture.getcolors(image.size * image.size) if alpha != 0 and (red, green, blue, alpha) not in ((0, 0, 0, 255), (255, 255, 255, 255)))
            if soft:
                problems.append(f"sharp: {name}, {image.size} px has {soft} pixels that are not black, white or empty (a soft edge)")
    if report is not None:
        report.append(f"{count} ICO images, each pixel is black, white or empty")
    return problems


# ---------------------------------------------------------------- 7. current


def repo_variant(root: Path) -> str | None:
    """The variant that assets/app/fn8.svg names."""
    try:
        text = (root / maker.ASSET_DIR / "fn8.svg").read_text(encoding="utf-8")
    except OSError:
        return None
    match = re.search(r'data-variant="([A-Z])"', text)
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


# ---------------------------------------------------------------- 8. self-test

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

    def with_images(variant: str, change: Callable[[dict[int, maker.Bitmap]], None]) -> Callable[[Path], None]:
        """Writes the app ICO again from the bitmaps of a variant, after `change`."""

        def apply(root: Path) -> None:
            images = {size: maker.bitmap(variant, size) for size in maker.ICO_SIZES}
            change(images)
            (root / icon).write_bytes(maker.ico_file(list(images.values())))

        return apply

    def all_checks(root: Path) -> list[str]:
        return gray_problems(root) + size_problems(root) + corner_problems(root) + letter_problems(root) + sharp_problems(root) + current_problems(root, good)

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

    case("an ICO image with 1 gray pixel", sharp_problems, with_images("A", gray_pixel), "icon.ico, 32 px has 1 pixels that are not black, white or empty")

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

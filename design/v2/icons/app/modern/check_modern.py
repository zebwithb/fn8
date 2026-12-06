"""Checks the fn8 app icon experiment "a more modern key cap" (WP-D7). Exit code 1 if a check fails.

The checks read the files of design/v2/icons/app/modern: out/*.png and the sheets.

Checks:
1. gray       Each pixel of each picture in out/ and of each sheet has R = G = B.
2. sizes      Each of the 8 names has a picture at 16, 24, 32, 48 and 256 px with exactly
              that width and height. out/ has no other file.
3. letters    At 16, 24, 32 and 48 px, on the dark and on the light background of the
              sheets, with a threshold at half brightness, the "F" and the "8" are 2
              separate shapes with 1 empty column or more between them. The F has no
              hole. The 8 has 2 holes. This is the rule of check.py (letter_problem).
4. sharp      At 16, 24 and 32 px, the key without its letters has only the flat tones of
              its variant (TONES in make_modern.py, 4 gray values or fewer), no pixel is
              partly transparent, and each pixel of the F is full. B4 is exempt, because
              it is soft on purpose.
5. repeat     2 runs of make_modern.py give the same bytes in each file.
6. current    Each file of a new run is in the folder and shows the same picture.
7. shipped    The experiment changed no file of make_app_icon.py: each picture of B is equal
              to the drawing of variant B in make_app_icon.py (the icon that shipped during
              the experiment), and design/v2/icons/app/check.py has the exit code 0.
8. self-test  Each check above gets a bad input (for example a pink pixel, a picture of
              20 px, an F that touches the 8, a gray pixel on the frame, a blurred key)
              and must report it. A check that cannot fail is a failure.

Usage: python design/v2/icons/app/modern/check_modern.py
The Python packages "Pillow" and "numpy" are necessary. The check opens no window.
"""

from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Callable

# The check loads the scripts as modules. It must leave no __pycache__ folder next to them.
sys.dont_write_bytecode = True

MODERN_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(MODERN_DIR.parent))

import numpy as np  # noqa: E402
from PIL import Image, ImageFilter  # noqa: E402

import check as shipped_check  # noqa: E402  (design/v2/icons/app/check.py)
import make_app_icon as maker  # noqa: E402
import make_modern as modern  # noqa: E402

SCRIPT = Path(modern.__file__)
SHIPPED_CHECK = Path(shipped_check.__file__)
LETTER_SIZES = (16, 24, 32, 48)
BACKGROUNDS = {"dark": modern.DARK, "light": modern.LIGHT}
MAX_TONES = 4
READ_ERRORS = shipped_check.READ_ERRORS
unreadable = shipped_check.unreadable


def load(path: Path) -> Image.Image:
    with Image.open(path) as file:
        return file.convert("RGBA")


def png_files(folder: Path) -> list[tuple[str, Path]]:
    """The pictures in out/ and the sheets: (path from the folder, path)."""
    paths = sorted((folder / "out").glob("*.png")) + sorted(folder.glob("*.png"))
    return [(path.relative_to(folder).as_posix(), path) for path in paths]


def icon_file(name: str, size: int) -> str:
    return f"out/{name}-{size}.png"


# ---------------------------------------------------------------- 1. gray


def gray_problems(folder: Path, report: list[str] | None = None) -> list[str]:
    problems = []
    found = png_files(folder)
    for sheet in modern.SHEETS:
        if not (folder / sheet).is_file():
            problems.append(f"gray: {sheet} is missing")
    for name, path in found:
        try:
            hue = shipped_check.hue_count(load(path))
        except READ_ERRORS as problem:
            problems.append("gray: " + unreadable(name, problem))
            continue
        if hue:
            problems.append(f"gray: {name} has {hue} pixels with a hue (R, G and B are not equal)")
    if report is not None:
        report.append(f"{len(found)} PNG files (out/ and the sheets), each pixel has R = G = B")
    return problems


# ---------------------------------------------------------------- 2. sizes


def size_problems(folder: Path, report: list[str] | None = None) -> list[str]:
    problems = []
    necessary = {icon_file(name, size): size for name in modern.NAMES for size in modern.SIZES}
    for file, size in necessary.items():
        try:
            picture = load(folder / file)
        except READ_ERRORS as problem:
            problems.append("sizes: " + unreadable(file, problem))
            continue
        if picture.size != (size, size):
            problems.append(f"sizes: {file} is {picture.width} x {picture.height} px. Necessary: {size} x {size} px")
    for path in sorted((folder / "out").glob("*")):
        if f"out/{path.name}" not in necessary:
            problems.append(f"sizes: out/{path.name} is not a file that make_modern.py writes")
    if report is not None:
        report.append(f"{len(necessary)} pictures: {len(modern.NAMES)} names at {', '.join(str(size) for size in modern.SIZES)} px")
    return problems


# ---------------------------------------------------------------- 3. letters


def letter_problems(folder: Path, report: list[str] | None = None) -> list[str]:
    problems = []
    count = 0
    for name in modern.NAMES:
        for size in LETTER_SIZES:
            file = icon_file(name, size)
            try:
                picture = load(folder / file)
            except READ_ERRORS as problem:
                problems.append("letters: " + unreadable(file, problem))
                continue
            for background, level in BACKGROUNDS.items():
                count += 1
                problem = shipped_check.letter_problem(picture, level)
                if problem:
                    problems.append(f"letters: {file}, {background} background: {problem}")
    if report is not None:
        report.append(f"{count} cases (picture and background): the F and the 8 are separate, the F has 0 holes, the 8 has 2 holes")
    return problems


# ---------------------------------------------------------------- 4. sharp


def sharp_problems(folder: Path, report: list[str] | None = None, tones: dict[str, tuple[int, ...]] = modern.TONES, soft: tuple[str, ...] = modern.SOFT) -> list[str]:
    problems = []
    count = 0
    for name in modern.NAMES:
        if name in soft:
            continue
        allowed = tuple(sorted(set(tones.get(name, (modern.BLACK, modern.WHITE)))))
        if len(allowed) > MAX_TONES:
            problems.append(f"sharp: {name} has {len(allowed)} flat tones. Maximum: {MAX_TONES}")
        for size in modern.SMALL_SIZES:
            file = icon_file(name, size)
            try:
                picture = load(folder / file)
            except READ_ERRORS as problem:
                problems.append("sharp: " + unreadable(file, problem))
                continue
            if picture.size != (size, size):
                problems.append(f"sharp: {file} is not {size} x {size} px")
                continue
            count += 1
            data = np.asarray(picture)
            gray, alpha = data[..., 0], data[..., 3]
            partly = int(((alpha != 0) & (alpha != 255)).sum())
            if partly:
                problems.append(f"sharp: {file} has {partly} pixels that are partly transparent (a soft edge)")
            key = alpha == 255
            if name != "B":  # the letters of B are black and white, so B gets no letter boxes
                part = modern.key(name, size)
                f_box, eight_box = modern.letter_boxes(size, part.face, part.narrow)
                for left, top, right, bottom in (f_box, eight_box):
                    key[top:bottom, left:right] = False
                left, top, right, bottom = f_box
                full = (modern.FACE_TONE.get(name, modern.BLACK), modern.WHITE)
                not_full = int((~np.isin(gray[top:bottom, left:right], full)).sum())
                if not_full:
                    problems.append(f"sharp: {file}: the F has {not_full} pixels that are not full (the F has straight lines only)")
            other = int((key & ~np.isin(gray, allowed)).sum())
            if other:
                problems.append(f"sharp: {file}: the key without its letters has {other} pixels that are not one of its {len(allowed)} flat tones (a soft edge)")
    if report is not None:
        exempt = ", ".join(soft) or "none"
        report.append(f"{count} pictures at {', '.join(str(size) for size in modern.SMALL_SIZES)} px: flat tones only ({MAX_TONES} or fewer). Exempt: {exempt}")
    return problems


# ---------------------------------------------------------------- 5. repeat


def run_script(script: Path, arguments: list[str], limit: int) -> str | None:
    """Runs a script in a new Python process. Returns the problem, or None."""
    try:
        done = subprocess.run([sys.executable, "-B", str(script), *arguments], capture_output=True, text=True, timeout=limit)
    except subprocess.TimeoutExpired:
        return f"{script.name} did not stop in {limit} s"
    if done.returncode:
        return f"{script.name} has the exit code {done.returncode}: {(done.stderr or done.stdout).strip().splitlines()[-1:]}"
    return None


def repeat_problems(script: Path, work: Path, report: list[str] | None = None) -> list[str]:
    """Runs the generator 2 times, into work/run-1 and work/run-2, and compares the bytes."""
    runs = []
    for number in (1, 2):
        problem = run_script(script, ["--to", str(work / f"run-{number}")], 120)
        if problem:
            return [f"repeat: run {number}: {problem}"]
        runs.append(shipped_check.tree(work / f"run-{number}"))
    problems = [f"repeat: {name} is in one run only" for name in sorted(set(runs[0]) ^ set(runs[1]))]
    problems += [f"repeat: {name} has different bytes in the 2 runs" for name in sorted(set(runs[0]) & set(runs[1])) if runs[0][name] != runs[1][name]]
    if not runs[0]:
        problems.append(f"repeat: {script.name} wrote no file")
    if report is not None:
        report.append(f"2 runs: {len(runs[0])} files, {sum(len(content) for content in runs[0].values())} bytes, the same bytes")
    return problems


# ---------------------------------------------------------------- 6. current


def current_problems(folder: Path, fresh: Path, report: list[str] | None = None) -> list[str]:
    """Compares each file of a new run (in `fresh`) with the file in `folder`. The compression of a PNG can be different."""
    problems = []
    made = png_files(fresh)
    for name, path in made:
        if not (folder / name).is_file():
            problems.append(f"current: {name} is missing. Run make_modern.py")
            continue
        try:
            pictures = [load(path), load(folder / name)]
        except READ_ERRORS as problem:
            problems.append("current: " + unreadable(name, problem))
            continue
        if pictures[0].size != pictures[1].size or pictures[0].tobytes() != pictures[1].tobytes():
            problems.append(f"current: {name} does not show the output of make_modern.py. Run make_modern.py")
    if report is not None:
        report.append(f"{len(made)} files are equal to a new run")
    return problems


# ---------------------------------------------------------------- 7. shipped


def shipped_problems(folder: Path, report: list[str] | None = None) -> list[str]:
    """Each picture of B must be the drawing of make_app_icon.py."""
    problems = []
    for size in modern.SIZES:
        file = icon_file("B", size)
        try:
            picture = load(folder / file)
        except READ_ERRORS as problem:
            problems.append("shipped: " + unreadable(file, problem))
            continue
        if picture.size != (size, size) or picture.tobytes() != b"".join(maker.bitmap("B", size).rgba_rows()):
            problems.append(f"shipped: {file} is not the drawing of variant B in make_app_icon.py")
    if report is not None:
        report.append(f"{len(modern.SIZES)} pictures of B are equal to the drawings of make_app_icon.py")
    return problems


def shipped_check_problems(script: Path, report: list[str] | None = None) -> list[str]:
    """The check of the app icon that ships must pass."""
    problem = run_script(script, [], 600)
    if report is not None and not problem:
        report.append(f"{script.name} has the exit code 0")
    return [f"shipped: {problem}"] if problem else []


# ---------------------------------------------------------------- 8. self-test

RANDOM_SCRIPT = """import os, sys, pathlib
folder = pathlib.Path(sys.argv[sys.argv.index("--to") + 1])
(folder / "out").mkdir(parents=True, exist_ok=True)
(folder / "out" / "B1-16.png").write_bytes(os.urandom(64))
"""
FAIL_SCRIPT = "import sys\nprint('FAIL gray')\nsys.exit(1)\n"
PINK = (219, 39, 119, 255)


def self_test(good: Path, work: Path) -> list[str]:
    """Gives each check a bad input. Returns the cases in which the check did not report it.

    `good` has the output of one run of make_modern.py. Each case changes a copy of it.
    """
    failures = []
    cases = 0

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
        folder = work / f"case-{cases}"
        shutil.copytree(good, folder)
        change(folder)
        expect(name, check(folder), needle)

    def edit(file: str, change: Callable[[Image.Image], Image.Image | None]) -> Callable[[Path], None]:
        """Changes one picture of the copy. `change` draws in the picture, or returns a new picture."""

        def apply(folder: Path) -> None:
            picture = load(folder / file)
            (change(picture) or picture).save(folder / file)

        return apply

    def dot(x: int, y: int, color: tuple[int, int, int, int]) -> Callable[[Image.Image], None]:
        return lambda picture: picture.putpixel((x, y), color)

    def boxes(name: str, size: int) -> tuple[modern.Box, modern.Box]:
        part = modern.key(name, size)
        return modern.letter_boxes(size, part.face, part.narrow)

    def level(tone: int) -> tuple[int, int, int, int]:
        return (tone, tone, tone, 255)

    def all_checks(folder: Path) -> list[str]:
        return gray_problems(folder) + size_problems(folder) + letter_problems(folder) + sharp_problems(folder) + current_problems(folder, good) + shipped_problems(folder)

    case("the output of make_modern.py (no problem)", all_checks, lambda folder: None, None)

    # 1. gray
    case("a picture with 1 pink pixel", gray_problems, edit("out/B1-48.png", dot(20, 20, PINK)), "out/B1-48.png has 1 pixels with a hue")
    case("a sheet with 1 pink pixel", gray_problems, edit("sheet.png", dot(700, 300, PINK)), "sheet.png has 1 pixels with a hue")
    case("a zoom sheet with a blue area", gray_problems, edit("sheet-zoom.png", lambda picture: picture.paste((37, 99, 235, 255), (0, 0, 10, 10))), "sheet-zoom.png has 100 pixels with a hue")
    case("a sheet that is missing", gray_problems, lambda folder: (folder / "sheet-zoom.png").unlink(), "sheet-zoom.png is missing")

    # 2. sizes
    case("a picture that is missing", size_problems, lambda folder: (folder / "out" / "B2-24.png").unlink(), "out/B2-24.png is not readable")
    case("a 16 px picture that is 20 px", size_problems, edit("out/B3-16.png", lambda picture: picture.resize((20, 20), Image.NEAREST)), "out/B3-16.png is 20 x 20 px")
    case("a picture that is not square", size_problems, edit("out/B4-256.png", lambda picture: picture.crop((0, 0, 256, 224))), "out/B4-256.png is 256 x 224 px")
    case("a file that make_modern.py does not write", size_problems, lambda folder: shutil.copyfile(folder / "out" / "B1-16.png", folder / "out" / "B9-16.png"), "out/B9-16.png is not a file")

    # 3. letters
    def touch(picture: Image.Image) -> None:
        f_box, eight_box = boxes("B1", 16)
        for x in range(f_box[2], eight_box[0]):
            picture.putpixel((x, f_box[1]), level(255))  # a line from the top of the F to the 8

    def no_holes(picture: Image.Image) -> None:
        picture.paste(level(255), boxes("B1", 24)[1])  # the 8 as a solid block

    def empty_corners(picture: Image.Image) -> None:
        left, top, right, bottom = boxes("B1", 16)[1]  # the 8 with empty corners: 7 parts that do not touch
        for y in (top, (top + bottom) // 2, bottom - 1):
            for x in (left, right - 1):
                picture.putpixel((x, y), level(0))

    def dim_letters(picture: Image.Image) -> None:
        for left, top, right, bottom in boxes("B1", 24):  # letters at 40 % brightness: the face has no light shape
            for y in range(top, bottom):
                for x in range(left, right):
                    picture.putpixel((x, y), level(picture.getpixel((x, y))[0] * 2 // 5))

    case("an F that touches the 8 at 16 px, dark background", letter_problems, edit("out/B1-16.png", touch), "out/B1-16.png, dark background: there are 1 letter shapes")
    case("an F that touches the 8 at 16 px, light background", letter_problems, edit("out/B1-16.png", touch), "out/B1-16.png, light background: there are 1 letter shapes")
    case("an 8 with no holes at 24 px", letter_problems, edit("out/B1-24.png", no_holes), "out/B1-24.png, dark background: the left shape has 0 holes and the right shape has 0 holes")
    case("an 8 with empty corners at 16 px (7 parts)", letter_problems, edit("out/B1-16.png", empty_corners), "out/B1-16.png, light background: there are 1 letter shapes")
    case("letters at 40 % brightness at 24 px", letter_problems, edit("out/B1-24.png", dim_letters), "out/B1-24.png, dark background: there are 1 letter shapes")

    # 4. sharp
    def gray_in_f(picture: Image.Image) -> None:
        left, top, _, _ = boxes("B1", 32)[0]
        picture.putpixel((left, top), level(128))

    five_tones = {**modern.TONES, "B2": (0, 64, 128, 192, 255)}
    case("a key with 1 gray pixel on its frame", sharp_problems, edit("out/B1-24.png", dot(2, 2, level(128))), "out/B1-24.png: the key without its letters has 1 pixels")
    case("a key with a blurred edge", sharp_problems, edit("out/B3-32.png", lambda picture: picture.filter(ImageFilter.GaussianBlur(0.6))), "out/B3-32.png: the key without its letters has")
    case("a key that was scaled down from 256 px", sharp_problems, lambda folder: load(folder / "out" / "B2-256.png").resize((16, 16), Image.LANCZOS).save(folder / "out" / "B2-16.png"), "out/B2-16.png: the key without its letters has")
    case("a key with 1 pixel that is partly transparent", sharp_problems, edit("out/B5-16.png", dot(0, 1, (0, 0, 0, 128))), "out/B5-16.png has 1 pixels that are partly transparent")
    case("a key with a tone of a different variant", sharp_problems, edit("out/B6-24.png", dot(3, 3, level(modern.SIDE))), "out/B6-24.png: the key without its letters has 1 pixels")
    case("an F with 1 gray pixel", sharp_problems, edit("out/B1-32.png", gray_in_f), "out/B1-32.png: the F has 1 pixels that are not full")
    expect("a variant with 5 flat tones", sharp_problems(good, tones=five_tones), "B2 has 5 flat tones")
    expect("B4 soft, if it is not exempt", sharp_problems(good, soft=()), "out/B4-16.png: the key without its letters has")

    # 5. repeat
    script = work / "random_modern.py"
    script.write_text(RANDOM_SCRIPT, encoding="utf-8")
    expect("a generator that gives different bytes on each run", repeat_problems(script, work / "random"), "out/B1-16.png has different bytes in the 2 runs")

    # 6. current
    case("a picture that was changed by hand", lambda folder: current_problems(folder, good), edit("out/B2-48.png", dot(24, 24, level(128))), "out/B2-48.png does not show the output")
    case("a sheet of an older run", lambda folder: current_problems(folder, good), edit("sheet-more.png", dot(5, 5, level(128))), "sheet-more.png does not show the output")
    case("a file that is missing", lambda folder: current_problems(folder, good), lambda folder: (folder / "out" / "B7-256.png").unlink(), "out/B7-256.png is missing")

    # 7. shipped
    script = work / "failing_check.py"
    script.write_text(FAIL_SCRIPT, encoding="utf-8")
    case("a picture of B with 1 changed pixel", shipped_problems, edit("out/B-24.png", dot(12, 12, level(255))), "out/B-24.png is not the drawing of variant B")
    case("a picture of B1 with the name of B", shipped_problems, lambda folder: shutil.copyfile(folder / "out" / "B1-256.png", folder / "out" / "B-256.png"), "out/B-256.png is not the drawing of variant B")
    expect("a check of the shipped icon that fails", shipped_check_problems(script), "failing_check.py has the exit code 1")

    print(f"self-test: {cases} cases, {len(failures)} in which a check did not do its work")
    return failures


# ---------------------------------------------------------------- main


def main() -> int:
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

    folder = MODERN_DIR
    with tempfile.TemporaryDirectory(prefix="fn8-modern-check-") as temporary:
        work = Path(temporary)
        section("gray", lambda report: gray_problems(folder, report))
        section("sizes", lambda report: size_problems(folder, report))
        section("letters", lambda report: letter_problems(folder, report))
        section("sharp", lambda report: sharp_problems(folder, report))
        section("repeat", lambda report: repeat_problems(SCRIPT, work, report))
        fresh = work / "run-1"
        if results["repeat"]:
            section("current", lambda report: ["current: the check did not run, because make_modern.py failed"])
        else:
            section("current", lambda report: current_problems(folder, fresh, report))
        section("shipped", lambda report: shipped_problems(folder, report) + shipped_check_problems(SHIPPED_CHECK, report))
        print("== self-test (each check must fail on a bad input)")
        if results["repeat"]:
            failures = ["self-test: the self-test did not run, because make_modern.py failed"]
        else:
            failures = self_test(fresh, work)
        results["self-test"] = failures
        for failure in failures:
            print(f"FAIL {failure}")

    print("== result")
    for name, problems in results.items():
        print(f"{'PASS' if not problems else 'FAIL'} {name}")
    return 0 if not any(results.values()) else 1


if __name__ == "__main__":
    sys.exit(main())

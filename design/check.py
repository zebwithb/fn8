"""Runs every WP-D1 design check. Exit code 1 if a check fails.

Checks:
1. contrast   design/contrast.py: each text and background token pair is 4.5:1 or more.
2. icons      design/icons/check_icons.py: each tray ICO has 16, 20, 24 and 32 px images,
              and the 4 states are visible and different at 16 px without color.
3. sounds     design/sounds/make_sounds.py --check: length and peak limits of the WAV files.
4. tokens     design/components.css has no color literal (colors come from tokens.css).
5. mockups    each page in design/screens loads in a headless browser, in the dark and in
              the light theme, with no console error, no script error, no missing file and
              no network request. A screen page fits the 1280 x 800 window, and no checked
              container cuts off its content.

Usage:
    python design/check.py                 run the checks
    python design/check.py --screenshots   run the checks and write design/screenshots/*.png

Checks 1 to 4 use only the Python standard library. Check 5 needs the Python package
"playwright" with its Chromium browser. The browser is headless: no window opens.
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

DESIGN = Path(__file__).resolve().parent
SCREENS = DESIGN / "screens"
SHOTS = DESIGN / "screenshots"
WIDTH, HEIGHT = 1280, 800
THEMES = ("dark", "light")

# Containers whose content must not be wider than the container.
NO_OVERFLOW = (
    ".topbar, .filterbar, .footerbar, .card-foot, .trim-header, .transport, .panel, .target, "
    ".size-meter, .export-actions, .result, .setting, .settings-nav, .firstrun, .choices, .stepper, "
    ".infobar, .snackbar, .menu-item, .custom-fields"
)

COLOR_LITERAL = re.compile(r"#[0-9a-fA-F]{3,8}\b|\b(?:rgb|rgba|hsl|hsla)\(")

# Draws one icon glyph with the icon font and with a font that does not exist.
# If both drawings are the same, the icon font is missing on this computer.
ICON_FONT_TEST = """() => {
  const draw = (family) => {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 32;
    const context = canvas.getContext("2d");
    context.font = `24px ${family}`;
    context.fillText("\\uE8C8", 4, 26);
    return canvas.toDataURL();
  };
  return draw('"Segoe Fluent Icons", "Segoe MDL2 Assets"') !== draw('"fn8 font that does not exist"');
}"""

OVERFLOW_TEST = """(selector) => {
  const cut = [];
  for (const element of document.querySelectorAll(selector)) {
    if (element.scrollWidth > element.clientWidth + 1) {
      cut.push(`${element.className}: content ${element.scrollWidth} px, box ${element.clientWidth} px`);
    }
  }
  return cut;
}"""


def run_script(label: str, arguments: list[str]) -> bool:
    print(f"== {label}")
    result = subprocess.run([sys.executable, *arguments], cwd=DESIGN.parent, timeout=120)
    return result.returncode == 0


def check_token_use() -> bool:
    print("== tokens: no color literal in components.css")
    text = re.sub(r"/\*.*?\*/", "", (DESIGN / "components.css").read_text(encoding="utf-8"), flags=re.S)
    problems = [f"line {number}: {line.strip()}" for number, line in enumerate(text.splitlines(), 1) if COLOR_LITERAL.search(line)]
    for problem in problems:
        print(f"FAIL components.css {problem}")
    uses = len(re.findall(r"var\(--", text))
    print(f"components.css: {uses} token uses, {len(problems)} color literals")
    return not problems


def check_mockups(write_screenshots: bool) -> bool:
    print("== mockups: headless browser")
    try:
        from playwright.sync_api import sync_playwright
    except ImportError:
        print("FAIL: the Python package 'playwright' is not installed, so the mockups cannot be checked")
        return False

    pages = sorted(SCREENS.glob("*.html"))
    if not pages:
        print(f"FAIL: no mockups in {SCREENS}")
        return False
    if write_screenshots:
        SHOTS.mkdir(exist_ok=True)

    failures = 0
    renders = 0
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(headless=True)
        try:
            for path in pages:
                for theme in THEMES:
                    problems: list[str] = []
                    page = browser.new_page(viewport={"width": WIDTH, "height": HEIGHT}, device_scale_factor=1)
                    page.set_default_timeout(15_000)
                    page.on("console", lambda message, p=problems: p.append(f"console {message.type}: {message.text}") if message.type in ("error", "warning") else None)
                    page.on("pageerror", lambda error, p=problems: p.append(f"script error: {error}"))
                    page.on("requestfailed", lambda request, p=problems: p.append(f"missing file: {request.url}"))
                    page.on("request", lambda request, p=problems: p.append(f"network request: {request.url}") if not request.url.startswith(("file:", "data:")) else None)

                    page.goto(path.as_uri() + ("#light" if theme == "light" else ""), wait_until="load")
                    page.evaluate("() => document.fonts.ready.then(() => true)")
                    renders += 1

                    if page.evaluate("() => document.documentElement.dataset.theme") != theme:
                        problems.append(f"the page did not select the {theme} theme")
                    is_sheet = page.evaluate("() => document.body.hasAttribute('data-sheet')")
                    if not is_sheet:
                        width, height = page.evaluate("() => [document.documentElement.scrollWidth, document.documentElement.scrollHeight]")
                        if width > WIDTH or height > HEIGHT:
                            problems.append(f"page is {width} x {height} px, the window is {WIDTH} x {HEIGHT} px")
                    problems += [f"content cut off in {item}" for item in page.evaluate(OVERFLOW_TEST, NO_OVERFLOW)]
                    broken = page.evaluate("() => [...document.images].filter((i) => !i.complete || i.naturalWidth === 0).map((i) => i.getAttribute('src'))")
                    problems += [f"image did not load: {source}" for source in broken]

                    if write_screenshots:
                        if not page.evaluate(ICON_FONT_TEST):
                            problems.append("the icon font 'Segoe Fluent Icons' is missing, so a screenshot would be wrong")
                        page.screenshot(path=str(SHOTS / f"{path.stem}-{theme}.png"), full_page=bool(is_sheet))
                    page.close()

                    for problem in problems:
                        print(f"FAIL {path.name} ({theme}): {problem}")
                    failures += len(problems)
        finally:
            browser.close()

    written = f", {renders} screenshots written to {SHOTS.relative_to(DESIGN.parent).as_posix()}" if write_screenshots else ""
    print(f"mockups: {len(pages)} pages, {renders} renders (dark and light), {failures} problems{written}")
    return failures == 0


def main() -> int:
    write_screenshots = "--screenshots" in sys.argv[1:]
    results = {
        "contrast": run_script("contrast", ["design/contrast.py"]),
        "icons": run_script("icons", ["design/icons/check_icons.py"]),
        "sounds": run_script("sounds", ["design/sounds/make_sounds.py", "--check"]),
        "tokens": check_token_use(),
        "mockups": check_mockups(write_screenshots),
    }
    print("== result")
    for name, passed in results.items():
        print(f"{'PASS' if passed else 'FAIL'} {name}")
    return 0 if all(results.values()) else 1


if __name__ == "__main__":
    sys.exit(main())

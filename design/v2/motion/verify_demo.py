"""Headless Playwright verifier and mid-motion frame capture for design/v2/motion/demo.html.

Checks (at 1000 x 900, dark & light, plus prefers-reduced-motion: reduce):
- zero console errors, zero page errors, zero network requests
- zero horizontal overflow at 1000 px width
- zero border-radius > 0 on every element and pseudo-element
- grayscale only outside .footage, .sub-swatch > i, .wheel-cell, .wheel-preview
- monospace font stack on every non-SVG element
- zero idle animations on load and after settle
- zero layout-property transitions/keyframes, zero infinite animations, zero overshoot curves
- reduced-motion sets all 5 animated duration tokens to 0ms
- captures 3 mid-motion PNG frames in design/v2/motion/

Usage:
    scripts/low.cmd python design/v2/motion/verify_demo.py
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

sys.dont_write_bytecode = True

HERE = Path(__file__).resolve().parent
DEMO = HERE / "demo.html"

STATIC_CHECK_JS = r"""() => {
  const problems = [];
  const RADIUS = ["border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"];
  const COLOR_PROPS = ["color", "background-color", "border-top-color", "border-right-color", "border-bottom-color", "border-left-color", "outline-color"];
  const RGB = /rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)(?:\s*[,/]\s*([\d.]+))?\s*\)/g;
  const isZero = (v) => (v.match(/-?\d*\.?\d+/g) || ["x"]).every((n) => Number(n) === 0);

  if (document.documentElement.scrollWidth > document.documentElement.clientWidth) {
    problems.push(`overflow-x: scrollWidth ${document.documentElement.scrollWidth} > clientWidth ${document.documentElement.clientWidth}`);
  }

  for (const el of document.body.querySelectorAll("*")) {
    if (el.tagName === "SCRIPT" || el.tagName === "STYLE") continue;
    const inFootage = el.closest(".footage") !== null;
    const isSwatchFill = el.matches(".sub-colors > .sub-swatch > i");
    const isWheelCell = el.matches(".wheel-face > .wheel-cell");
    const isWheelPreview = el.matches(".wheel-preview");
    for (const pseudo of [null, "::before", "::after"]) {
      const s = getComputedStyle(el, pseudo);
      if (pseudo && (s.content === "none" || s.content === "normal")) continue;
      for (const p of RADIUS) {
        if (!isZero(s.getPropertyValue(p))) {
          problems.push(`radius: <${el.tagName.toLowerCase()} class="${el.className}">${pseudo || ""} ${p}=${s.getPropertyValue(p)}`);
        }
      }
      if (!inFootage) {
        for (const p of COLOR_PROPS) {
          if (!pseudo && p === "background-color" && (isSwatchFill || isWheelPreview)) continue;
          if (!pseudo && isWheelCell) continue;
          const val = s.getPropertyValue(p);
          for (const m of val.matchAll(RGB)) {
            if (m[4] !== undefined && Number(m[4]) === 0) continue;
            if (!(m[1] === m[2] && m[2] === m[3])) {
              problems.push(`color: <${el.tagName.toLowerCase()} class="${el.className}">${pseudo || ""} ${p}=${m[0]}`);
            }
          }
        }
      }
      if (!pseudo && el.closest("svg") === null && !s.fontFamily.toLowerCase().includes("mono") && !s.fontFamily.toLowerCase().includes("consolas")) {
        problems.push(`font: <${el.tagName.toLowerCase()} class="${el.className}"> fontFamily=${s.fontFamily}`);
      }
    }
  }

  const idleAnims = document.getAnimations().filter((a) => a.playState === "running");
  if (idleAnims.length > 0) {
    problems.push(`idle-animations: ${idleAnims.length} running animation(s) while idle`);
  }

  // Inline SVG: straight edges only
  for (const shape of document.body.querySelectorAll("svg *")) {
    if (shape.tagName === "circle" || shape.tagName === "ellipse") {
      problems.push(`svg-curve: <${shape.tagName}>`);
    }
    if (shape.tagName === "path") {
      const d = shape.getAttribute("d") || "";
      if (/[^MLHVZmlhvz\d\s.,-]/.test(d)) {
        problems.push(`svg-curve: path has curve command`);
      }
    }
  }

  return problems;
}"""


def check_css_motion_rules(html: str) -> list[str]:
    problems: list[str] = []
    style_match = re.search(r"<style>(.*?)</style>", html, flags=re.S)
    if not style_match:
        return ["missing <style> block"]
    css = re.sub(r"/\*.*?\*/", "", style_match.group(1), flags=re.S)

    allowed_props = {"transform", "opacity", "clip-path", "none"}

    # Check transition declarations
    for m in re.finditer(r"transition(?:-property)?\s*:\s*([^;{}]+);", css):
        val = m.group(1).strip()
        if val == "none":
            continue
        for part in val.split(","):
            tokens = part.strip().split()
            if not tokens:
                continue
            prop = tokens[0]
            if prop not in allowed_props:
                problems.append(f"motion-property: transition animates '{prop}' in '{val}'")

    # Check @keyframes bodies for disallowed properties
    for km in re.finditer(r"@keyframes\s+([a-zA-Z0-9_-]+)\s*\{((?:[^{}]|\{[^{}]*\})*)\}", css):
        kname, body = km.group(1), km.group(2)
        for decl in re.finditer(r"([a-z-]+)\s*:\s*([^;{}]+);", body):
            prop = decl.group(1).strip()
            if prop not in allowed_props:
                problems.append(f"motion-property: @keyframes {kname} animates '{prop}'")

    # Check infinite iteration
    if re.search(r"\binfinite\b", css):
        problems.append("motion-idle: found 'infinite' in CSS")

    # Check cubic-bezier overshoot
    for bm in re.finditer(r"cubic-bezier\(\s*([-\d.]+)\s*,\s*([-\d.]+)\s*,\s*([-\d.]+)\s*,\s*([-\d.]+)\s*\)", css):
        y1, y2 = float(bm.group(2)), float(bm.group(4))
        if not (0.0 <= y1 <= 1.0 and 0.0 <= y2 <= 1.0):
            problems.append(f"motion-curve: overshoot curve {bm.group(0)}")

    # Check reduced motion block zeroes all 5 tokens
    rm_match = re.search(r"@media\s*\(prefers-reduced-motion:\s*reduce\)\s*\{(.*?\}\s*)\}", css, flags=re.S)
    if not rm_match:
        problems.append("motion-reduced: missing @media (prefers-reduced-motion: reduce)")
    else:
        rm_body = rm_match.group(1)
        for tok in ("--dur-fast", "--dur-enter", "--dur-exit", "--dur-move", "--dur-screen"):
            if not re.search(rf"{re.escape(tok)}\s*:\s*0m?s\b", rm_body):
                problems.append(f"motion-reduced: {tok} is not set to 0ms in reduced-motion block")

    return problems


def main() -> int:
    from playwright.sync_api import sync_playwright

    html = DEMO.read_text(encoding="utf-8")
    size = DEMO.stat().st_size
    print(f"demo.html size: {size:,} bytes ({size / 1024:.1f} KB)")
    if size >= 300 * 1024:
        print("FAIL: demo.html >= 300 KB")
        return 1

    css_probs = check_css_motion_rules(html)
    print(f"CSS static motion check: {len(css_probs)} problems")
    for p in css_probs:
        print("  FAIL", p)

    all_problems = list(css_probs)
    console_errors: list[str] = []
    network_requests: list[str] = []

    with sync_playwright() as pw:
        browser = pw.chromium.launch(headless=True)
        try:
            context = browser.new_context(viewport={"width": 1000, "height": 900}, device_scale_factor=1)
            page = context.new_page()
            page.on("console", lambda msg: console_errors.append(f"console.{msg.type}: {msg.text}") if msg.type in ("error", "warning") else None)
            page.on("pageerror", lambda err: console_errors.append(f"pageerror: {err}"))
            page.on("request", lambda req: network_requests.append(req.url) if not req.url.startswith("file:") else None)

            page.goto(DEMO.as_uri(), wait_until="load")
            page.wait_for_timeout(120)

            # Dark theme static check
            dark_probs = page.evaluate(STATIC_CHECK_JS)
            print(f"Dark theme @ 1000 px: {len(dark_probs)} problems")
            for p in dark_probs[:15]:
                print("  FAIL", p)
            all_problems.extend(dark_probs)

            # Light theme static check
            page.click("#theme-btn")
            page.wait_for_timeout(120)
            light_probs = page.evaluate(STATIC_CHECK_JS)
            print(f"Light theme @ 1000 px: {len(light_probs)} problems")
            for p in light_probs[:15]:
                print("  FAIL", p)
            all_problems.extend(light_probs)

            # Back to Dark theme
            page.click("#theme-btn")
            page.wait_for_timeout(100)

            # Verify reduced-motion gives 0ms for all 5 tokens
            page.emulate_media(reduced_motion="reduce")
            page.wait_for_timeout(50)
            rm_vals = page.evaluate("""() => {
              const s = getComputedStyle(document.documentElement);
              return ["--dur-fast", "--dur-enter", "--dur-exit", "--dur-move", "--dur-screen"].map(k => [k, s.getPropertyValue(k).trim()]);
            }""")
            for k, v in rm_vals:
                if v not in ("0ms", "0s"):
                    all_problems.append(f"reduced-motion: {k} computed to '{v}', expected 0ms")
            print(f"Reduced-motion tokens: {dict(rm_vals)}")

            # Verify zero running animations when triggering places under reduced motion
            page.click("#btn-p2")
            page.click("#btn-p5")
            rm_anims = page.evaluate("() => document.getAnimations().filter(a => a.playState === 'running').length")
            if rm_anims != 0:
                all_problems.append(f"reduced-motion: {rm_anims} animations ran when reduced motion was active")
            print(f"Reduced-motion running animations on click: {rm_anims}")

            # Reset to normal motion, Quick variant, 0.25x slow inspection so mid-motion captures are deterministic
            page.emulate_media(reduced_motion="no-preference")
            page.click("#btn-q-reset")
            page.wait_for_timeout(200)

            # Enable 0.25x slow inspection (Quick becomes 400 / 520 / 600 / 720 ms) for crisp mid-motion captures
            page.click("#speed-btn")
            page.wait_for_timeout(60)

            # --- Capture 1: Place 1 mid-screen transition (Library -> Editor View Transition) ---
            page.evaluate("window.scrollTo(0, 0)")
            page.wait_for_timeout(80)
            # Trigger Library -> Editor and capture mid-flight (~300 ms into 720 ms slow-mo transition)
            page.click('#mini-library [data-clip="eldenring"]')
            page.wait_for_timeout(280)
            f1 = HERE / "frame-1-screen-morph.png"
            page.screenshot(path=str(f1), clip={"x": 0, "y": 0, "width": 1000, "height": 560})
            print(f"Captured {f1.name}")
            page.wait_for_timeout(600)
            # Return to Library
            page.click("#btn-p1-back")
            page.wait_for_timeout(850)

            # --- Capture 2: Place 2 mid-glide segmented indicator + Place 3 mid-wipe clip-path shutter ---
            y2 = page.evaluate("document.getElementById('place-2').getBoundingClientRect().top + window.scrollY - 56")
            page.evaluate(f"window.scrollTo(0, {int(y2)})")
            page.wait_for_timeout(80)
            # Start at Off, then jump to On while simultaneously opening Menu + Wheel + Keys + Tooltip
            page.click('#buf-seg [data-mode="off"]')
            page.wait_for_timeout(700)
            page.click('#buf-seg [data-mode="on"]')
            page.click('#spk-seg [data-spk="4"]')
            page.click("#demo-switch")
            page.click("#btn-p3")
            page.wait_for_timeout(190)
            f2 = HERE / "frame-2-segmented-and-surfaces.png"
            page.screenshot(path=str(f2), clip={"x": 0, "y": 0, "width": 1000, "height": 900})
            print(f"Captured {f2.name}")
            page.wait_for_timeout(700)
            page.click("#btn-p3")  # close surfaces cleanly
            page.wait_for_timeout(600)

            # --- Capture 3: Place 5 mid-FLIP queue reorder + Place 6 mid-shutter F8 new clip card ---
            y5 = page.evaluate("document.getElementById('place-5').getBoundingClientRect().top + window.scrollY - 56")
            page.evaluate(f"window.scrollTo(0, {int(y5)})")
            page.wait_for_timeout(80)
            page.click("#btn-p5")
            page.click("#btn-p6")
            page.wait_for_timeout(200)
            f3 = HERE / "frame-3-queue-and-f8-flip.png"
            page.screenshot(path=str(f3), clip={"x": 0, "y": 0, "width": 1000, "height": 760})
            print(f"Captured {f3.name}")
            page.wait_for_timeout(900)

            # Verify Place 7 (timeline fold) and Place 8 (progress scaleX + Copied) work and settle cleanly
            page.click("#speed-btn")  # back to 1x
            page.click("#btn-p7")
            page.click("#btn-p7-clip")
            page.click("#btn-p8")
            page.wait_for_timeout(1600)
            settled_anims = page.evaluate("() => document.getAnimations().filter(a => a.playState === 'running').length")
            print(f"Settled running animations at 1x after all interactions: {settled_anims}")
            if settled_anims != 0:
                all_problems.append(f"idle-after-use: {settled_anims} running animations remained after settle")

        finally:
            browser.close()

    if console_errors:
        print(f"Console/page errors: {len(console_errors)}")
        for e in console_errors:
            print("  FAIL", e)
        all_problems.extend(console_errors)

    if network_requests:
        print(f"External network requests: {len(network_requests)}")
        for u in network_requests:
            print("  FAIL", u)
        all_problems.extend(network_requests)

    print(f"Total problems: {len(all_problems)}")
    return 1 if all_problems else 0


if __name__ == "__main__":
    sys.exit(main())

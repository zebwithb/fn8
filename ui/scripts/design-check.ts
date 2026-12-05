// The design rules of design/v2 on the real app (WP-U2 acceptance 2 and 3).
//
// 1. A self-test: each rule must report one bad input that the script puts
//    into a page. If a rule misses its bad input, the script fails.
// 2. Each screen and state of the app in mock mode, dark and light, at
//    1280 x 800, in headless Edge. The script fails on any of these:
//    - radius: a computed border-radius above 0 px (also in style rules);
//    - color: a UI color with R, G and B not equal (video and canvas excluded);
//    - words: a visible text node of more than 6 words that is not data
//      (data has the attribute data-content);
//    - help: a help glyph whose tooltip is visible by default, does not show
//      on keyboard focus, or has no role="tooltip";
//    - name: a button with no word and no aria-label;
//    - overflow: the page, or a container that must not cut off its
//      content, is wider than its box;
//    - console: a console error, a page error or a failed request.
// 3. Side-by-side sheets in scratch/u2/: the app next to each mockup of
//    design/v2/screens/, dark and light.
//
// Run: bun run design-check. Nothing opens on the desktop: the browser is
// headless and muted. Exit code 1 when a check fails.

import { mkdir, readFile, rm } from "node:fs/promises";
import { resolve } from "node:path";

import { chromium, type Browser, type Page } from "playwright-core";
import { createServer } from "vite";

const ROOT = resolve(import.meta.dir, "..");
const OUT = resolve(ROOT, "../scratch/u2");
const DESIGN = resolve(ROOT, "../design/v2/screenshots");
const WIDTH = 1280;
const HEIGHT = 800;
const TIME_LIMIT_MS = 600_000;
/** The fixed time of the mock data: Friday 4 December 2026, 22:00 in Amsterdam. */
const NOW = new Date("2026-12-04T21:00:00Z");
/** The new clip of the "over" mockup: 21:52:33. */
const NOW_OVER = new Date("2026-12-04T20:52:33Z");
const THEMES = ["dark", "light"] as const;
type Theme = (typeof THEMES)[number];

/** The containers whose content must not be wider than the container (design/v2/check.py). */
const NO_OVERFLOW_X =
  ".topbar, .tab, .status, .toolbar, .statusbar, .sidebar, .nav-item, .card-foot, .card-progress, .editor-header, " +
  ".transport, .panel, .target, .size-meter, .size-meter-format, .export-actions, .action-row, .result, .result-row, " +
  ".setting, .setting-control, .firstrun-body, .firstrun-foot, .choices, .choice, .stepper, .check, .infobar, .snackbar, " +
  ".menu-item, .custom-fields, .keys-list, .badge-size, .btn, .icon-btn, .segmented, .switch, .tip";
const WORD_LIMIT = 6;

const deadline = setTimeout(() => {
  console.error(`Time limit of ${TIME_LIMIT_MS / 1000} s reached.`);
  process.exit(1);
}, TIME_LIMIT_MS);

/** The rules, run in the page. Returns one line for each problem, with the rule name first. */
function pageRules([noOverflowX, wordLimit, width]: [string, number, number]): string[] {
  const problems = new Set<string>();
  const describe = (element: Element) => {
    const name = typeof element.className === "string" ? element.className : (element.getAttribute("class") ?? "");
    return `<${element.tagName.toLowerCase()}${name ? ` class="${name}"` : ""}>`;
  };
  const RGB = /rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)(?:\s*[,/]\s*([\d.]+))?\s*\)/g;
  const COLOR_PROPERTIES = [
    "color",
    "background-color",
    "border-top-color",
    "border-right-color",
    "border-bottom-color",
    "border-left-color",
    "outline-color",
    "text-decoration-color",
    "caret-color",
    "fill",
    "stroke",
    "background-image",
    "box-shadow",
    "text-shadow",
  ];
  const RADIUS = ["border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"];
  const isZero = (value: string) => (value.match(/-?\d*\.?\d+/g) ?? ["x"]).every((n) => Number(n) === 0);
  const hue = (value: string) => {
    for (const match of value.matchAll(RGB)) {
      if (match[4] !== undefined && Number(match[4]) === 0) continue;
      if (!(match[1] === match[2] && match[2] === match[3])) return match[0];
    }
    return null;
  };
  const content = (element: Element) => element.closest("video, canvas") !== null;

  // Radius and color of each element and its ::before and ::after.
  for (const element of document.body.querySelectorAll("*")) {
    if (element.tagName === "SCRIPT" || element.tagName === "STYLE" || content(element)) continue;
    for (const pseudo of [null, "::before", "::after"]) {
      const style = getComputedStyle(element, pseudo);
      if (pseudo && (style.content === "none" || style.content === "normal")) continue;
      for (const property of RADIUS) {
        const value = style.getPropertyValue(property);
        if (!isZero(value)) problems.add(`radius: ${describe(element)}${pseudo ?? ""} ${property} is ${value}`);
      }
      for (const property of COLOR_PROPERTIES) {
        const found = hue(style.getPropertyValue(property));
        if (found) problems.add(`color: ${describe(element)}${pseudo ?? ""} ${property} ${found} has a hue`);
      }
    }
  }
  // Style rules: also the states that the page does not show now (hover, focus, menus).
  const probe = document.createElement("div");
  document.body.appendChild(probe);
  const resolveValue = (property: string, value: string) => {
    probe.style.cssText = "";
    probe.style.setProperty(property, value);
    return getComputedStyle(probe).getPropertyValue(property);
  };
  const checkRules = (rules: CSSRuleList) => {
    for (const rule of rules) {
      if ("cssRules" in rule && !("selectorText" in rule)) {
        checkRules((rule as CSSGroupingRule).cssRules);
        continue;
      }
      if (!(rule instanceof CSSStyleRule)) continue;
      for (const property of rule.style) {
        const value = rule.style.getPropertyValue(property);
        if (property.includes("radius") && !isZero(resolveValue(property, value))) {
          problems.add(`radius: rule '${rule.selectorText}' sets ${property}: ${value}`);
        }
        if (COLOR_PROPERTIES.includes(property) || property.startsWith("--")) {
          const found = hue(property.startsWith("--") ? resolveValue("color", value.trim()) : resolveValue(property, value));
          if (found) problems.add(`color: rule '${rule.selectorText}' sets ${property}: ${value}`);
        }
      }
    }
  };
  for (const sheet of document.styleSheets) checkRules(sheet.cssRules);
  probe.remove();

  // Words: visible text that is not data, not a tooltip, not a key hint.
  const visible = (element: Element) => {
    if (element.closest(".visually-hidden") !== null) return false;
    const style = getComputedStyle(element);
    if (style.display === "none" || style.visibility !== "visible") return false;
    const box = element.getBoundingClientRect();
    return box.width > 0 && box.height > 0;
  };
  const countWords = (text: string) => (text.match(/\S+/g) ?? []).filter((word) => /[\p{L}\p{N}]/u.test(word)).length;
  for (const element of document.body.querySelectorAll("*")) {
    if (element.closest("[data-content], [role=tooltip], .hint, .kbd, script, style") !== null || !visible(element)) continue;
    let own = "";
    for (const node of element.childNodes) if (node.nodeType === Node.TEXT_NODE) own += ` ${node.textContent}`;
    if (countWords(own) > wordLimit) {
      problems.add(`words: ${describe(element)} '${own.trim().replace(/\s+/g, " ").slice(0, 60)}' has ${countWords(own)} words`);
    }
  }

  // Help glyphs: a name, keyboard focus, a tooltip hidden until hover or focus.
  for (const glyph of document.body.querySelectorAll<HTMLElement>(".help-glyph")) {
    const where = `${describe(glyph)} '${glyph.getAttribute("aria-label") ?? ""}'`;
    const id = glyph.getAttribute("aria-describedby");
    const tip = id ? document.getElementById(id) : null;
    if (!tip || tip.getAttribute("role") !== "tooltip") {
      problems.add(`help: ${where} has no tooltip with role="tooltip"`);
      continue;
    }
    if (glyph.tabIndex < 0 || (glyph as HTMLButtonElement).disabled) problems.add(`help: ${where} is not reachable by keyboard`);
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    if (visible(tip)) problems.add(`help: ${where}: the tooltip is visible by default`);
    glyph.focus();
    if (document.activeElement !== glyph || !visible(tip)) problems.add(`help: ${where}: the tooltip does not show on keyboard focus`);
    glyph.blur();
  }

  // A button with no word needs an aria-label.
  for (const control of document.body.querySelectorAll("button, a[href], [role=button], [role=menuitem]")) {
    const copy = control.cloneNode(true) as Element;
    for (const part of copy.querySelectorAll(".hint, svg")) part.remove();
    if (countWords(copy.textContent ?? "") > 0) continue;
    if ((control.getAttribute("aria-label") ?? "").trim() === "") problems.add(`name: ${describe(control)} has no word and no aria-label`);
  }

  // Horizontal overflow of the page and of the containers that must not cut off their content.
  if (document.documentElement.scrollWidth > width) problems.add(`overflow: the page is ${document.documentElement.scrollWidth} px wide`);
  for (const element of document.querySelectorAll(noOverflowX)) {
    if (!visible(element)) continue;
    if (element.scrollWidth > element.clientWidth + 1) {
      problems.add(`overflow: ${describe(element)} content ${element.scrollWidth} px, box ${element.clientWidth} px`);
    }
  }
  return [...problems];
}

/** One state of the app. `mockup`: the design file that shows the same state. */
interface State {
  name: string;
  scenario?: string;
  hash: string;
  mockup?: string;
  clock?: Date;
  setup?: (page: Page) => Promise<void>;
}

const MALENIA = "#/editor/" + encodeURIComponent("C:\\Users\\Sam\\Videos\\fn8\\Elden Ring\\Elden Ring 2026-12-03 23-05-41.mp4");
const MIRAGE = "#/editor/" + encodeURIComponent("C:\\Users\\Sam\\Videos\\fn8\\Counter-Strike 2\\Counter-Strike 2 2026-12-04 20-47-33.mp4");

const card = (page: Page, title: string) => page.locator(".clip-card", { hasText: title }).first();

/** The editor of the Malenia clip with Fit 20 MB and the selection 0:12 to 0:46, as in the mockup. */
async function malenia(page: Page) {
  await page.locator(".size-meter").waitFor();
  await page.keyboard.press("2");
  const start = page.getByRole("slider", { name: "Clip start" });
  await start.focus();
  for (let i = 0; i < 12; i += 1) await start.press("ArrowRight");
  const end = page.getByRole("slider", { name: "Clip end" });
  await end.focus();
  for (let i = 0; i < 14; i += 1) await end.press("ArrowLeft");
  await page.locator(".player").click({ position: { x: 5, y: 5 }, trial: true });
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.locator(".size-meter small", { hasText: "/20 MB" }).waitFor();
}

const STATES: State[] = [
  {
    name: "library",
    hash: "#/library",
    mockup: "library",
    setup: async (page) => {
      await card(page, "Ceiling shot").getByRole("button", { name: "Copy" }).click();
      await card(page, "Clutch 1v3 on Ascent").hover();
    },
  },
  {
    name: "library-select",
    hash: "#/library",
    mockup: "library-select",
    setup: async (page) => {
      for (const title of ["Clutch 1v3 on Ascent", "Ace on Mirage", "Malenia, finally"]) await card(page, title).click({ modifiers: ["Control"] });
      await page.mouse.move(0, HEIGHT - 1);
    },
  },
  {
    name: "library-search",
    hash: "#/library",
    mockup: "library-search",
    setup: async (page) => {
      await page.keyboard.press("/");
      await page.keyboard.type("shot");
      await page.locator(".toolbar-count").waitFor();
      await page.getByRole("button", { name: "Sort" }).click();
    },
  },
  { name: "library-empty", scenario: "empty", hash: "#/library", mockup: "library-empty" },
  { name: "library-error", scenario: "encoder-error", hash: "#/library", mockup: "library-error" },
  { name: "library-save-failed", scenario: "save-failed", hash: "#/library", mockup: "library-save-failed" },
  { name: "library-over", scenario: "over", hash: "#/library", mockup: "library-over", clock: NOW_OVER },
  { name: "library-no-frames", scenario: "no-frames", hash: "#/library" },
  { name: "library-no-recorder", scenario: "no-recorder", hash: "#/library" },
  {
    name: "library-sort-largest",
    hash: "#/library",
    setup: async (page) => {
      await page.getByRole("button", { name: "Sort" }).click();
      await page.getByRole("menuitemradio", { name: "Largest" }).click();
    },
  },
  {
    name: "library-menu-over",
    hash: "#/library",
    setup: async (page) => {
      await card(page, "Ace on Mirage").hover();
      await card(page, "Ace on Mirage").getByRole("button", { name: "More" }).click();
    },
  },
  {
    name: "library-no-match",
    hash: "#/library",
    setup: async (page) => {
      await page.keyboard.press("/");
      await page.keyboard.type("nothing like this");
      await page.getByText("No match").waitFor();
    },
  },
  {
    name: "library-deleted",
    hash: "#/library",
    setup: async (page) => {
      await card(page, "Double save").focus();
      await page.keyboard.press("Delete");
      await page.getByRole("button", { name: /Undo/ }).waitFor();
    },
  },
  {
    name: "library-rename",
    hash: "#/library",
    setup: async (page) => {
      await card(page, "Ceiling shot").focus();
      await page.keyboard.press("F2");
      await page.getByRole("textbox", { name: "Clip title" }).waitFor();
    },
  },
  {
    name: "library-fit",
    scenario: "export-slow",
    hash: "#/library",
    setup: async (page) => {
      await card(page, "Ace on Mirage").getByRole("button", { name: "Fit 20 MB" }).click();
      await page.locator(".card-progress").waitFor();
    },
  },
  { name: "library-keys", hash: "#/library", setup: async (page) => page.keyboard.press("?") },
  { name: "editor", hash: MALENIA, mockup: "editor", setup: malenia },
  {
    name: "editor-over",
    hash: MIRAGE,
    mockup: "editor-over",
    setup: async (page) => {
      await page.locator(".size-meter").waitFor();
      await page.keyboard.press("1");
      await page.locator(".size-meter-over-by").waitFor();
    },
  },
  {
    name: "editor-exporting",
    scenario: "export-slow",
    hash: MALENIA,
    mockup: "editor-exporting",
    setup: async (page) => {
      await malenia(page);
      await page.keyboard.press("Control+Enter");
      await page.getByText("62%").waitFor();
    },
  },
  {
    name: "editor-done",
    hash: MALENIA,
    mockup: "editor-done",
    setup: async (page) => {
      await malenia(page);
      await page.keyboard.press("Control+Enter");
      await page.getByRole("button", { name: "Copy again" }).waitFor();
    },
  },
  {
    name: "editor-keys",
    hash: MALENIA,
    mockup: "editor-keys",
    setup: async (page) => {
      await malenia(page);
      await page.keyboard.press("?");
    },
  },
  {
    name: "editor-failed",
    scenario: "export-failed",
    hash: MALENIA,
    setup: async (page) => {
      await malenia(page);
      await page.keyboard.press("Control+Enter");
      await page.getByText("Export failed").waitFor();
    },
  },
  {
    name: "editor-custom",
    hash: MALENIA,
    setup: async (page) => {
      await page.locator(".size-meter").waitFor();
      await page.keyboard.press("4");
      await page.locator(".custom-fields").waitFor();
    },
  },
  {
    name: "editor-menu",
    hash: MALENIA,
    setup: async (page) => {
      await page.locator(".size-meter").waitFor();
      await page.getByRole("button", { name: "More" }).click();
    },
  },
  {
    name: "editor-cuts",
    hash: MALENIA,
    setup: async (page) => {
      // The mock video is 8 s long, so the playhead stays inside it: cut 0:02 to 0:06.
      await page.locator(".size-meter").waitFor();
      await page.keyboard.press("2");
      for (let i = 0; i < 2; i += 1) await page.keyboard.press("ArrowRight");
      await page.keyboard.press("s");
      for (let i = 0; i < 4; i += 1) await page.keyboard.press("ArrowRight");
      await page.keyboard.press("s");
      for (let i = 0; i < 2; i += 1) await page.keyboard.press("ArrowLeft");
      await page.keyboard.press("x");
      await page.locator(".cut-part").waitFor();
      await page.getByRole("button", { name: "Keep" }).waitFor();
      await page.locator(".transport-end span", { hasText: "56.0 s" }).waitFor();
      await page.locator(".size-meter-format", { hasText: "56.0 s" }).waitFor();
    },
  },
  {
    name: "editor-split-handle",
    hash: MALENIA,
    setup: async (page) => {
      // A split at 0:03: S on the split reads Join, then the focused split line shows its ✕.
      await page.locator(".size-meter").waitFor();
      for (let i = 0; i < 3; i += 1) await page.keyboard.press("ArrowRight");
      await page.keyboard.press("s");
      await page.locator(".transport button", { hasText: "Join" }).waitFor();
      await page.keyboard.press("ArrowRight");
      await page.locator(".transport button", { hasText: "Split" }).waitFor();
      await page.getByRole("button", { name: "Remove split 0:03.0" }).focus();
      await page.locator(".split-remove").waitFor({ state: "visible" });
    },
  },
  {
    name: "settings",
    hash: "#/settings/clip",
    mockup: "settings",
    setup: async (page) => page.getByRole("button", { name: "Help: Limit" }).hover(),
  },
  { name: "settings-capture", hash: "#/settings/capture", mockup: "settings-capture" },
  { name: "settings-audio", hash: "#/settings/audio", mockup: "settings-audio" },
  { name: "settings-save", hash: "#/settings/save", mockup: "settings-save" },
  { name: "settings-storage", hash: "#/settings/storage", mockup: "settings-storage" },
  { name: "settings-games", hash: "#/settings/games", mockup: "settings-games" },
  { name: "settings-app", hash: "#/settings/app", mockup: "settings-app" },
  {
    name: "settings-limit-custom",
    hash: "#/settings/clip",
    setup: async (page) => page.getByRole("radio", { name: "Custom" }).click(),
  },
  {
    name: "settings-save-listening",
    hash: "#/settings/save",
    setup: async (page) => page.getByRole("button", { name: "Change" }).click(),
  },
  {
    name: "settings-save-game-key",
    hash: "#/settings/save",
    setup: async (page) => {
      await page.getByRole("button", { name: "Change" }).click();
      await page.keyboard.press("g");
      await page.getByText("Game key").waitFor();
    },
  },
  {
    name: "settings-save-tested",
    hash: "#/settings/save",
    setup: async (page) => {
      await page.getByRole("button", { name: "Test" }).click();
      await page.keyboard.press("F8");
      await page.getByText("F8 works").waitFor();
    },
  },
  {
    name: "settings-games-add",
    hash: "#/settings/games",
    setup: async (page) => page.getByRole("button", { name: "Add program to Always" }).click(),
  },
  {
    name: "settings-storage-no-cap",
    hash: "#/settings/storage",
    setup: async (page) => page.getByRole("switch", { name: "Cap" }).click({ force: true }),
  },
  // WP-UP1: a newer package in the local update folder, and the first start after the update.
  {
    name: "library-update",
    scenario: "update",
    hash: "#/library",
    setup: async (page) => page.getByRole("button", { name: "Help: Update ready" }).focus(),
  },
  { name: "settings-app-update", scenario: "update", hash: "#/settings/app" },
  {
    name: "settings-app-updated",
    scenario: "updated",
    hash: "#/library",
    setup: async (page) => {
      await page.locator(".snackbar", { hasText: "Updated" }).hover();
    },
  },
  // WP-UP2: the Check button of the row Version, in each state.
  {
    name: "settings-app-checking",
    scenario: "update-none",
    hash: "#/settings/app",
    setup: async (page) => void (await page.getByRole("button", { name: "Checking" }).waitFor()),
  },
  {
    name: "settings-app-up-to-date",
    scenario: "update-none",
    hash: "#/settings/app",
    setup: async (page) => void (await page.getByText("Up to date").waitFor()),
  },
  {
    name: "settings-app-update-ready",
    scenario: "update-ready",
    hash: "#/settings/app",
    setup: async (page) => {
      await page.getByRole("button", { name: "Check", exact: true }).click();
      await page.getByText("Update ready").waitFor();
    },
  },
  {
    name: "settings-app-check-failed",
    scenario: "update-error",
    hash: "#/settings/app",
    setup: async (page) => void (await page.getByText("Check failed").waitFor()),
  },
  { name: "settings-app-dev", scenario: "update-dev", hash: "#/settings/app" },
  { name: "first-run-1", scenario: "first-run", hash: "#/setup/1", mockup: "first-run-1" },
  { name: "first-run-1-failed", scenario: "first-run-failed", hash: "#/setup/1", mockup: "first-run-1-failed" },
  { name: "first-run-2", scenario: "first-run", hash: "#/setup/2", mockup: "first-run-2" },
  { name: "first-run-3", scenario: "first-run", hash: "#/setup/3", mockup: "first-run-3" },
  {
    name: "first-run-3-done",
    scenario: "first-run",
    hash: "#/setup/3",
    mockup: "first-run-3-done",
    setup: async (page) => {
      await page.locator("p", { hasText: "Press F8" }).waitFor();
      await page.keyboard.press("F8");
      await page.getByText("Received").waitFor();
    },
  },
];

async function openState(browser: Browser, base: string, state: State, theme: Theme, errors: string[]): Promise<Page> {
  const context = await browser.newContext({ viewport: { width: WIDTH, height: HEIGHT }, timezoneId: "Europe/Amsterdam", locale: "en-GB" });
  const page = await context.newPage();
  await page.clock.setFixedTime(state.clock ?? NOW);
  page.on("console", (msg) => {
    if (msg.type() === "error") errors.push(`console: ${state.name} ${theme}: ${msg.text()}`);
  });
  page.on("pageerror", (err) => errors.push(`console: ${state.name} ${theme}: page error ${err.message}`));
  page.on("requestfailed", (req) => {
    // A video that moves to a new source cancels its old range request. That is not an error.
    if (req.failure()?.errorText !== "net::ERR_ABORTED") errors.push(`console: ${state.name} ${theme}: request failed ${req.url()}`);
  });
  page.on("response", (res) => {
    if (res.status() >= 400) errors.push(`console: ${state.name} ${theme}: HTTP ${res.status()} ${res.url()}`);
  });
  const query = new URLSearchParams({ theme, ...(state.scenario ? { mock: state.scenario } : {}) });
  await page.goto(`${base}?${query}${state.hash}`);
  await page.locator(".statusbar").waitFor();
  await page.evaluate(() => document.fonts.ready.then(() => true));
  return page;
}

async function checkState(page: Page): Promise<string[]> {
  return page.evaluate(pageRules, [NO_OVERFLOW_X, WORD_LIMIT, WIDTH] as [string, number, number]);
}

/** Each rule must find its bad input exactly where the script put it. */
async function selfTest(browser: Browser, base: string): Promise<string[]> {
  const failures: string[] = [];
  const cases: { rule: string; inject: string }[] = [
    { rule: "radius", inject: `document.querySelector(".btn").style.borderRadius = "4px"` },
    { rule: "color", inject: `document.querySelector(".tab").style.color = "rgb(40, 120, 255)"` },
    {
      rule: "words",
      inject: `document.querySelector(".statusbar").append(Object.assign(document.createElement("span"), { textContent: "this label has far more than six words in it" }))`,
    },
    // The mockups show an open tooltip with the class is-open (components.css).
    { rule: "help", inject: `document.querySelector(".help").classList.add("is-open")` },
    {
      rule: "name",
      inject: `document.querySelector(".statusbar").append(Object.assign(document.createElement("button"), { innerHTML: '<svg class="ico" viewBox="0 0 16 16"></svg>' }))`,
    },
    { rule: "overflow", inject: `document.querySelector(".statusbar").append(Object.assign(document.createElement("div"), { style: "flex: none; width: 3000px; height: 1px" }))` },
    { rule: "console", inject: `console.error("bad input for the self-test")` },
  ];
  for (const { rule, inject } of cases) {
    const errors: string[] = [];
    const page = await openState(browser, base, { name: `self-test ${rule}`, hash: "#/settings/clip" }, "dark", errors);
    const clean = [...(await checkState(page)), ...errors];
    await page.evaluate(inject);
    await page.waitForTimeout(50);
    const found = [...(await checkState(page)), ...errors].filter((problem) => !clean.includes(problem));
    const hits = found.filter((problem) => problem.startsWith(`${rule}:`));
    const others = found.filter((problem) => !problem.startsWith(`${rule}:`));
    if (hits.length === 0) failures.push(`self-test: the rule '${rule}' did not report its bad input: ${found.join(" | ")}`);
    else console.log(`self-test ${rule}: fails on its bad input: "${hits[0].slice(0, 100)}"`);
    if (rule !== "overflow" && others.length > 0) failures.push(`self-test: the bad input for '${rule}' also tripped: ${others.join(" | ")}`);
    await page.context().close();
  }
  return failures;
}

/** The app screenshot next to the mockup screenshot, with a caption. */
async function sideBySide(browser: Browser, name: string, mockup: string, theme: Theme) {
  const app = (await readFile(`${OUT}/app/${name}-${theme}.png`)).toString("base64");
  const design = (await readFile(`${DESIGN}/${mockup}-${theme}.png`)).toString("base64");
  const page = await browser.newPage({ viewport: { width: WIDTH * 2 + 48, height: HEIGHT + 64 } });
  const background = theme === "dark" ? "#000" : "#fff";
  const text = theme === "dark" ? "#f2f2f2" : "#0a0a0a";
  await page.setContent(
    `<body style="margin:0;padding:16px;background:${background};color:${text};font:13px Consolas,monospace">` +
      `<div style="display:flex;gap:16px"><figure style="margin:0"><figcaption>app: ${name} (${theme})</figcaption>` +
      `<img src="data:image/png;base64,${app}" width="${WIDTH}" height="${HEIGHT}" style="border:1px solid #888"></figure>` +
      `<figure style="margin:0"><figcaption>mockup: design/v2/screens/${mockup}.html</figcaption>` +
      `<img src="data:image/png;base64,${design}" width="${WIDTH}" height="${HEIGHT}" style="border:1px solid #888"></figure></div></body>`,
  );
  await page.screenshot({ path: `${OUT}/${mockup}-${theme}.png` });
  await page.close();
}

const errors: string[] = [];
await rm(OUT, { recursive: true, force: true });
await mkdir(`${OUT}/app`, { recursive: true });
const server = await createServer({
  root: ROOT,
  mode: "mock",
  logLevel: "warn",
  server: { port: 0, strictPort: false, host: "127.0.0.1" },
});
await server.listen();
const base = server.resolvedUrls?.local[0];
if (!base) throw new Error("Vite did not report a URL");

const browser = await chromium.launch({ channel: "msedge", headless: true, args: ["--mute-audio"] });
let checked = 0;
try {
  errors.push(...(await selfTest(browser, base)));
  for (const state of STATES) {
    for (const theme of THEMES) {
      const pageErrors: string[] = [];
      const page = await openState(browser, base, state, theme, pageErrors);
      try {
        await state.setup?.(page);
      } catch (err) {
        errors.push(`setup: ${state.name} ${theme}: ${err instanceof Error ? err.message.split("\n")[0] : String(err)}`);
      }
      await page.waitForTimeout(250);
      await page.screenshot({ path: `${OUT}/app/${state.name}-${theme}.png` });
      // A hover is for the screenshot only: the help rule needs the pointer away from each glyph.
      await page.mouse.move(1, 1);
      const problems = await checkState(page);
      errors.push(...problems.map((problem) => `${problem} (${state.name}, ${theme})`), ...pageErrors);
      await page.context().close();
      checked += 1;
      if (state.mockup) await sideBySide(browser, state.name, state.mockup, theme);
    }
  }
} finally {
  await browser.close();
  await server.close();
  clearTimeout(deadline);
}

if (errors.length > 0) {
  console.error(`${errors.length} problem(s):\n${errors.join("\n")}`);
  process.exit(1);
}
console.log(`${checked} screens (${STATES.length} states, dark and light), 7 rules, 0 problems. Sheets in ${OUT}`);

// Headless browser checks for WP-NV1 (design/v2/spec.md section 24):
//
// 1. Highlights + game filter + 3rd card + Esc: list stays Highlights, filter stays the same,
//    3rd card has keyboard focus and lies in the viewport.
// 2. Same flow + 2 presses of Next (button and PageDown) + Esc: 5th card has focus and lies in
//    the viewport (also verified on an off-screen card further down the grid).
// 3. First card has Prev disabled (PageUp is a no-op), last card has Next disabled (PageDown is
//    a no-op), opening with no list disables both, and PageUp/PageDown do nothing while the
//    rename field has focus.
// 4. Clicking the clip name in the editor header opens inline rename; Enter saves the new name
//    and the Library card shows it after Back.
// 5. Search, sort and favorites filter survive the editor; deleting an open clip focuses the
//    card at its old index; Keys list contains PageUp/PageDown -> Prev/Next.
//
// Also writes 2 dark 1280 x 800 PNG screenshots to scratch/nv1/ when NV1_SHOTS=1.
// Run: bun run nav-check. Exit code 1 on a failure.

import { mkdir } from "node:fs/promises";
import { resolve } from "node:path";

import { chromium, type Page } from "playwright-core";
import { createServer } from "vite";

const ROOT = resolve(import.meta.dir, "..");
const SHOTS = resolve(ROOT, "../scratch/nv1");
const WRITE_SHOTS = process.env.NV1_SHOTS === "1";
const WIDTH = 1280;
const HEIGHT = 800;
const TIME_LIMIT_MS = 120_000;

const deadline = setTimeout(() => {
  console.error(`Time limit of ${TIME_LIMIT_MS / 1000} s reached.`);
  process.exit(1);
}, TIME_LIMIT_MS);

const failures: string[] = [];
let checks = 0;
const expect = (ok: boolean, text: string) => {
  checks += 1;
  if (!ok) failures.push(text);
};

async function waitForEditor(page: Page, expectedPath?: string) {
  if (expectedPath !== undefined) {
    const encoded = `#/editor/${encodeURIComponent(expectedPath)}`;
    const baseName = expectedPath.split(/[\\/]/).pop() ?? expectedPath;
    await page.waitForFunction(
      ([h, name]) =>
        location.hash === h &&
        document.querySelector(".editor-header .editor-title-btn") !== null &&
        (document.querySelector(".statusbar .path")?.textContent ?? "").endsWith(name),
      [encoded, baseName] as const,
      { timeout: 10_000 },
    );
  } else {
    await page.locator(".editor-header .editor-title-btn").waitFor({ state: "visible", timeout: 10_000 });
  }
}

async function waitForLibrary(page: Page) {
  await page.locator(".clip-card").first().waitFor({ state: "visible", timeout: 10_000 });
}

async function cardState(page: Page, path: string) {
  return page.evaluate((p) => {
    const card = [...document.querySelectorAll<HTMLElement>(".clip-card")].find((c) => c.dataset.path === p);
    if (!card) return { present: false, focused: false, inView: false, title: "" };
    const r = card.getBoundingClientRect();
    const scroller = card.closest(".clip-scroll");
    const sr = scroller ? scroller.getBoundingClientRect() : { top: 0, bottom: window.innerHeight };
    const inView = r.width > 0 && r.height > 0 && r.top >= sr.top - 1 && r.bottom <= sr.bottom + 1 && r.top >= 0 && r.bottom <= window.innerHeight;
    return {
      present: true,
      focused: document.activeElement === card,
      inView,
      rect: { top: Math.round(r.top), bottom: Math.round(r.bottom), srTop: Math.round(sr.top), srBottom: Math.round(sr.bottom) },
      title: card.querySelector(".card-title")?.textContent?.trim() ?? "",
    };
  }, path);
}

async function waitForFocusCard(page: Page, path: string) {
  await page.waitForFunction(
    (p) => document.activeElement instanceof HTMLElement && document.activeElement.dataset.path === p,
    path,
    { timeout: 10_000 },
  );
}

const server = await createServer({ root: ROOT, mode: "mock", logLevel: "warn", server: { port: 0, strictPort: false, host: "127.0.0.1" } });
await server.listen();
const base = server.resolvedUrls?.local[0];
if (!base) throw new Error("Vite did not report a URL");
const browser = await chromium.launch({ channel: "msedge", headless: true, args: ["--mute-audio"] });

if (WRITE_SHOTS) await mkdir(SHOTS, { recursive: true });

try {
  // ---- Scenarios 1 & 2: Highlights + game filter + 3rd card + Esc, then 2x Next + Esc, plus off-screen card ----
  {
    const page = await browser.newPage({ viewport: { width: WIDTH, height: HEIGHT } });
    page.on("console", (msg) => {
      if (msg.type() === "error") failures.push(`console (highlights): ${msg.text()}`);
    });
    page.on("pageerror", (err) => failures.push(`page error (highlights): ${err.message}`));

    await page.goto(`${base}?mock=highlights&theme=dark#/library`);
    await waitForLibrary(page);

    // Switch to Highlights tab.
    await page.locator('.list-tab', { hasText: "Highlights" }).click();
    await page.locator('.library-main[data-list="highlights"]').waitFor();

    // Pick game filter Valorant.
    await page.locator(".sidebar .nav-item", { hasText: "Valorant" }).click();
    await page.waitForFunction(
      () => document.querySelector('.sidebar .nav-item[aria-current="true"]')?.textContent?.includes("Valorant") ?? false,
    );
    await waitForLibrary(page);

    const order = await page.evaluate(() => [...document.querySelectorAll<HTMLElement>(".clip-card")].map((c) => c.dataset.path ?? ""));
    expect(order.length >= 15, `highlights Valorant: expected >= 15 cards, got ${order.length}`);

    // Open the 3rd card (index 2).
    await page.locator(".clip-card").nth(2).click();
    await waitForEditor(page, order[2]);

    const prevBtn = page.locator('.editor-header button.btn', { hasText: /^Prev/ });
    const nextBtn = page.locator('.editor-header button.btn', { hasText: /^Next/ });
    expect(!(await prevBtn.isDisabled()), "3rd card: Prev should be enabled");
    expect(!(await nextBtn.isDisabled()), "3rd card: Next should be enabled");

    if (WRITE_SHOTS) {
      await page.waitForFunction(() => document.getAnimations().length === 0, null, { timeout: 5_000 });
      await page.waitForTimeout(100);
      await page.screenshot({ path: resolve(SHOTS, "editor-header-dark.png") });
    }

    // Press Esc -> returns to Highlights, Valorant, 3rd card focused and in viewport.
    await page.keyboard.press("Escape");
    await waitForLibrary(page);
    await waitForFocusCard(page, order[2]);

    const listAfter1 = await page.locator(".library-main").getAttribute("data-list");
    const gameAfter1 = await page.locator('.sidebar .nav-item[aria-current="true"]').textContent();
    const card3 = await cardState(page, order[2]);
    expect(listAfter1 === "highlights", `after Esc: list is '${listAfter1}', expected 'highlights'`);
    expect((gameAfter1 ?? "").includes("Valorant"), `after Esc: game filter is '${gameAfter1}', expected Valorant`);
    expect(card3.focused, "after Esc: 3rd card does not have focus");
    expect(card3.inView, "after Esc: 3rd card is not in viewport");

    if (WRITE_SHOTS) {
      await page.waitForFunction(() => document.getAnimations().length === 0, null, { timeout: 5_000 });
      await page.waitForTimeout(100);
      await page.screenshot({ path: resolve(SHOTS, "highlights-back-dark.png") });
    }

    // Acceptance 2: open 3rd card via Enter, press Next (button) then PageDown -> 5th card, Esc -> 5th card focused.
    await page.keyboard.press("Enter");
    await waitForEditor(page, order[2]);

    await nextBtn.click();
    await waitForEditor(page, order[3]);

    await page.keyboard.press("PageDown");
    await waitForEditor(page, order[4]);

    await page.keyboard.press("Escape");
    await waitForLibrary(page);
    await waitForFocusCard(page, order[4]);

    const listAfter2 = await page.locator(".library-main").getAttribute("data-list");
    const gameAfter2 = await page.locator('.sidebar .nav-item[aria-current="true"]').textContent();
    const card5 = await cardState(page, order[4]);
    expect(listAfter2 === "highlights", `after 2x Next + Esc: list is '${listAfter2}', expected 'highlights'`);
    expect((gameAfter2 ?? "").includes("Valorant"), `after 2x Next + Esc: game filter is '${gameAfter2}'`);
    expect(card5.focused, "after 2x Next + Esc: 5th card does not have focus");
    expect(card5.inView, "after 2x Next + Esc: 5th card is not in viewport");

    // Step far down (off-screen card) via Next and confirm Back scrolls it into view.
    await page.keyboard.press("Enter");
    await waitForEditor(page, order[4]);
    for (let i = 5; i <= 12; i += 1) {
      await page.keyboard.press("PageDown");
      await waitForEditor(page, order[i]);
    }
    await page.keyboard.press("Escape");
    await waitForLibrary(page);
    await waitForFocusCard(page, order[12]);
    await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
    const card13 = await cardState(page, order[12]);
    expect(card13.focused && card13.inView, `after stepping to card 13: focused=${card13.focused}, inView=${card13.inView}, rect=${JSON.stringify(card13.rect)}`);

    await page.close();
  }

  // ---- Scenarios 3, 4 & 5: bounds, typing guard, no-list disabled, click-to-rename, filters survival, delete fallback ----
  {
    const page = await browser.newPage({ viewport: { width: WIDTH, height: HEIGHT } });
    page.on("console", (msg) => {
      if (msg.type() === "error") failures.push(`console (clips): ${msg.text()}`);
    });
    page.on("pageerror", (err) => failures.push(`page error (clips): ${err.message}`));

    await page.goto(`${base}?mock=default&theme=dark#/library`);
    await waitForLibrary(page);

    // Set sort = Smallest, toggle Favorites only, filter by All games, and verify survival across editor.
    await page.getByRole("button", { name: "Sort" }).click();
    await page.locator(".menu-item", { hasText: "Smallest" }).click();
    await page.getByRole("button", { name: "Favorites only" }).click();
    await page.locator(".sidebar .nav-item", { hasText: "All games" }).click();
    await page.waitForFunction(() => document.querySelectorAll(".clip-card").length > 0);
    const favOrder = await page.evaluate(() => [...document.querySelectorAll<HTMLElement>(".clip-card")].map((c) => c.dataset.path ?? ""));
    expect(favOrder.length >= 2, `favorites filter: expected >= 2 cards, got ${favOrder.length}`);

    // Open first card -> Prev disabled, Next enabled, PageUp does nothing.
    await page.locator(".clip-card").first().click();
    await waitForEditor(page, favOrder[0]);

    const prevBtn = page.locator('.editor-header button.btn', { hasText: /^Prev/ });
    const nextBtn = page.locator('.editor-header button.btn', { hasText: /^Next/ });
    expect(await prevBtn.isDisabled(), "first card: Prev must be disabled");
    expect(!(await nextBtn.isDisabled()), "first card: Next must be enabled");

    const hashFirst = await page.evaluate(() => location.hash);
    await page.keyboard.press("PageUp");
    await page.waitForTimeout(50);
    expect((await page.evaluate(() => location.hash)) === hashFirst, "first card: PageUp must do nothing");

    // Check Keys list includes PageUp/PageDown -> Prev/Next.
    await page.keyboard.press("?");
    await page.locator(".keys-list").waitFor({ state: "visible" });
    const keysText = (await page.locator(".keys-list").textContent()) ?? "";
    expect(keysText.includes("PageUp/PageDown") && keysText.includes("Prev/Next"), `KeysList missing Prev/Next: '${keysText}'`);
    await page.keyboard.press("Escape");
    await page.locator(".keys-list").waitFor({ state: "detached" });

    // Click clip name -> opens rename input; PageDown and PageUp do nothing while renaming; Enter saves.
    const titleBtn = page.locator(".editor-title-btn");
    const aria = (await titleBtn.getAttribute("aria-label")) ?? "";
    expect(aria.startsWith("Rename "), `editor title aria-label '${aria}' must name the Rename action`);
    await titleBtn.click();
    const titleInput = page.locator(".editor-heading .input--title");
    await titleInput.waitFor({ state: "visible" });
    expect(await page.evaluate(() => document.activeElement?.classList.contains("input--title") ?? false), "rename input must have focus");

    await page.keyboard.press("PageDown");
    await page.keyboard.press("PageUp");
    await page.waitForTimeout(50);
    expect((await page.evaluate(() => location.hash)) === hashFirst, "PageUp/PageDown must do nothing while renaming");
    expect(await titleInput.isVisible(), "rename input must stay open after PageUp/PageDown");

    await titleInput.fill("Clutch rename check");
    await titleInput.press("Enter");
    await titleBtn.waitFor({ state: "visible" });
    expect(((await titleBtn.textContent()) ?? "").trim() === "Clutch rename check", "editor title did not update after rename Enter");

    // Step to last card -> Next disabled, PageDown does nothing; Prev works.
    for (let i = 1; i < favOrder.length; i += 1) {
      await page.keyboard.press("PageDown");
      await waitForEditor(page, favOrder[i]);
    }
    expect(!(await prevBtn.isDisabled()), "last card: Prev must be enabled");
    expect(await nextBtn.isDisabled(), "last card: Next must be disabled");
    const hashLast = await page.evaluate(() => location.hash);
    await page.keyboard.press("PageDown");
    await page.waitForTimeout(50);
    expect((await page.evaluate(() => location.hash)) === hashLast, "last card: PageDown must do nothing");

    // Step back to first card via PageUp and click Back link -> Library keeps sort/favorites and shows new title.
    for (let i = favOrder.length - 2; i >= 0; i -= 1) {
      await page.keyboard.press("PageUp");
      await waitForEditor(page, favOrder[i]);
    }
    await page.locator('.editor-header a[href="#/library"]').click();
    await waitForLibrary(page);
    await waitForFocusCard(page, favOrder[0]);

    const firstCard = await cardState(page, favOrder[0]);
    expect(firstCard.title === "Clutch rename check", `Library card title after Back is '${firstCard.title}', expected 'Clutch rename check'`);
    expect((await page.getByRole("button", { name: "Favorites only" }).getAttribute("aria-pressed")) === "true", "Favorites filter did not survive editor");
    expect(((await page.getByRole("button", { name: "Sort" }).textContent()) ?? "").includes("Smallest"), "Sort order did not survive editor");

    // Search survival across editor.
    await page.keyboard.press("/");
    await page.locator(".search input").fill("Clutch rename");
    await page.waitForTimeout(250);
    await page.waitForFunction(() => document.querySelectorAll(".clip-card").length === 1);
    await page.locator(".clip-card").first().click();
    await waitForEditor(page, favOrder[0]);
    expect(await prevBtn.isDisabled(), "single-card list: Prev must be disabled");
    expect(await nextBtn.isDisabled(), "single-card list: Next must be disabled");
    await page.keyboard.press("Escape");
    await waitForLibrary(page);
    expect((await page.locator(".search input").inputValue()) === "Clutch rename", "Search text did not survive editor");

    // Clear filters and test delete fallback: open 2nd card (index 1), press Delete -> returns to Library with new index 1 focused.
    await page.locator(".search input").fill("");
    await page.waitForTimeout(250);
    await page.getByRole("button", { name: "Favorites only" }).click();
    await page.waitForFunction(() => document.querySelectorAll(".clip-card").length >= 4);
    const allOrder = await page.evaluate(() => [...document.querySelectorAll<HTMLElement>(".clip-card")].map((c) => c.dataset.path ?? ""));
    await page.locator(".clip-card").nth(1).click();
    await waitForEditor(page, allOrder[1]);
    await page.keyboard.press("Delete");
    await waitForLibrary(page);
    await waitForFocusCard(page, allOrder[2]);
    const fallbackCard = await cardState(page, allOrder[2]);
    expect(fallbackCard.focused && fallbackCard.inView, "deleted clip fallback did not focus card at old index");

    // Opened directly by hash (no list): both Prev and Next disabled.
    await page.goto(`${base}?mock=default&theme=dark#/editor/${encodeURIComponent(allOrder[0])}`);
    await waitForEditor(page, allOrder[0]);
    expect(await prevBtn.isDisabled(), "opened with no list: Prev must be disabled");
    expect(await nextBtn.isDisabled(), "opened with no list: Next must be disabled");
    const directHash = await page.evaluate(() => location.hash);
    await page.keyboard.press("PageUp");
    await page.keyboard.press("PageDown");
    await page.waitForTimeout(50);
    expect((await page.evaluate(() => location.hash)) === directHash, "opened with no list: PageUp/PageDown must do nothing");

    await page.close();
  }
} finally {
  clearTimeout(deadline);
  await browser.close();
  await server.close();
}

if (failures.length > 0) {
  for (const problem of failures) console.error(`FAIL ${problem}`);
  console.error(`nav-check: ${checks - failures.length}/${checks} passed, ${failures.length} failed`);
  process.exit(1);
}
console.log(`nav-check: ${checks}/${checks} checks passed, 0 failed`);

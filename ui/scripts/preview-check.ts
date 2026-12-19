// The hover preview and the status marks of the clip cards in headless Edge (WP-MD3).
//
// 1. The pointer rests on a card: no preview before 400 ms, then exactly 1 playing muted
//    <video> in that card, over the picture.
// 2. The pointer goes to another card: the first card has no preview video at once, and the
//    second plays after the delay. At no sample do 2 cards have a preview video.
// 3. The pointer leaves the grid: no preview video stays (the source is released).
// 4. A window blur stops the preview. With Motion off or with `Preview` off, no preview plays.
//    Keyboard focus on a card starts no preview.
// 5. The scenario `card-marks`: the marks Export 40%, Queued, Edited and Broken on their cards,
//    each with screen reader text and in the name of its card, and no mark on a plain card.
// No page error and no console error. Run: bun run preview-check. Exit code 1 on a failure.

import { resolve } from "node:path";

import { chromium, type Page } from "playwright-core";
import { createServer } from "vite";

const ROOT = resolve(import.meta.dir, "..");
const TIME_LIMIT_MS = 120_000;
/** The delay of the preview (`PREVIEW_DELAY_MS`). */
const DELAY_MS = 400;

const deadline = setTimeout(() => {
  console.error(`Time limit of ${TIME_LIMIT_MS / 1000} s reached.`);
  process.exit(1);
}, TIME_LIMIT_MS);

const failures: string[] = [];
const expect = (ok: boolean, text: string) => {
  if (!ok) failures.push(text);
};

const server = await createServer({ root: ROOT, mode: "mock", logLevel: "warn", server: { port: 0, strictPort: false, host: "127.0.0.1" } });
await server.listen();
const base = server.resolvedUrls?.local[0];
if (!base) throw new Error("Vite did not report a URL");
const browser = await chromium.launch({ channel: "msedge", headless: true, args: ["--mute-audio"] });

async function open(scenario: string, theme = "dark"): Promise<Page> {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  page.on("console", (msg) => {
    if (msg.type() === "error") failures.push(`console (${scenario}): ${msg.text()}`);
  });
  page.on("pageerror", (err) => failures.push(`page error (${scenario}): ${err.message}`));
  await page.goto(`${base}?mock=${scenario}&theme=${theme}#/library`);
  await page.locator(".clip-card").nth(1).waitFor();
  return page;
}

/** The paths of the cards with a preview video, and whether each plays muted. */
const previews = (page: Page) =>
  page.evaluate(() =>
    [...document.querySelectorAll<HTMLVideoElement>(".clip-card .thumb-preview")].map((video) => ({
      path: video.closest<HTMLElement>(".clip-card")?.dataset.path ?? "",
      muted: video.muted,
      playing: !video.paused && video.readyState >= 2,
    })),
  );

const cardBox = async (page: Page, index: number) => {
  const box = await page.locator(".clip-card .thumb").nth(index).boundingBox();
  if (!box) throw new Error(`card ${index} has no box`);
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
};

const pathOf = (page: Page, index: number) => page.locator(".clip-card").nth(index).getAttribute("data-path");

try {
  {
    const page = await open("default");
    const first = await cardBox(page, 0);
    const second = await cardBox(page, 1);
    const firstPath = await pathOf(page, 0);
    const secondPath = await pathOf(page, 1);

    // 1. The delay, then 1 playing muted video.
    await page.mouse.move(first.x, first.y);
    await page.waitForTimeout(DELAY_MS - 150);
    expect((await previews(page)).length === 0, "1: a preview video before the delay");
    await page.waitForFunction(() => document.querySelectorAll(".thumb-preview.is-started").length === 1, null, { timeout: 5_000 });
    const one = await previews(page);
    expect(one.length === 1 && one[0].path === firstPath && one[0].muted && one[0].playing, `1: expected 1 playing muted preview in the first card, got ${JSON.stringify(one)}`);
    console.log("preview-check: no preview before 400 ms, then 1 playing muted video");

    // 2. The second card: the first stops at once; never 2 previews.
    let most = 0;
    await page.mouse.move(second.x, second.y);
    const atLeave = await previews(page);
    expect(atLeave.length === 0, `2: the first card still has a preview after the leave: ${JSON.stringify(atLeave)}`);
    for (let i = 0; i < 10; i += 1) {
      most = Math.max(most, (await previews(page)).length);
      await page.waitForTimeout(60);
    }
    await page.waitForFunction(() => document.querySelectorAll(".thumb-preview.is-started").length === 1, null, { timeout: 5_000 });
    const two = await previews(page);
    expect(most <= 1 && two.length === 1 && two[0].path === secondPath, `2: expected only the second card to play (most ${most}), got ${JSON.stringify(two)}`);
    console.log("preview-check: the next card plays, the first card stopped at once, never 2 previews");

    // 3. Leave the grid: no preview video stays.
    await page.mouse.move(1, 1);
    expect((await previews(page)).length === 0, "3: a preview video stays after the leave");
    await page.waitForTimeout(DELAY_MS + 200);
    expect((await previews(page)).length === 0, "3: a preview came back after the leave");
    console.log("preview-check: the leave removes the preview video");

    // 4a. A window blur stops the preview.
    await page.mouse.move(first.x, first.y);
    await page.waitForFunction(() => document.querySelectorAll(".thumb-preview").length === 1, null, { timeout: 5_000 });
    await page.evaluate(() => window.dispatchEvent(new Event("blur")));
    await page.waitForTimeout(50);
    expect((await previews(page)).length === 0, "4: the preview plays after a window blur");
    await page.mouse.move(1, 1);

    // 4b. Keyboard focus starts no preview.
    await page.locator(".clip-card").nth(1).focus();
    await page.waitForTimeout(DELAY_MS + 200);
    expect((await previews(page)).length === 0, "4: keyboard focus started a preview");

    // 4c. Motion off: no preview.
    await page.evaluate(() => (document.documentElement.dataset.motion = "off"));
    await page.mouse.move(first.x, first.y);
    await page.waitForTimeout(DELAY_MS + 200);
    expect((await previews(page)).length === 0, "4: a preview plays with Motion off");
    await page.mouse.move(1, 1);
    await page.evaluate(() => (document.documentElement.dataset.motion = "on"));

    // 4d. Preview off (Settings > App): no preview, and Preview on again plays (the control of 4d).
    await page.evaluate(() => (location.hash = "#/settings/app"));
    await page.getByRole("switch", { name: "Preview", exact: true }).uncheck({ force: true });
    await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).ui.preview === false);
    await page.evaluate(() => (location.hash = "#/library"));
    await page.locator(".clip-card").nth(1).waitFor();
    await page.mouse.move(first.x, first.y);
    await page.waitForTimeout(DELAY_MS + 200);
    expect((await previews(page)).length === 0, "4: a preview plays with Preview off");
    await page.mouse.move(1, 1);
    await page.evaluate(() => (location.hash = "#/settings/app"));
    await page.getByRole("switch", { name: "Preview", exact: true }).check({ force: true });
    await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).ui.preview === true);
    await page.evaluate(() => (location.hash = "#/library"));
    await page.locator(".clip-card").nth(1).waitFor();
    await page.mouse.move(first.x, first.y);
    await page.waitForFunction(() => document.querySelectorAll(".thumb-preview").length === 1, null, { timeout: 5_000 });
    console.log("preview-check: blur stops it; focus, Motion off and Preview off start none; Preview on plays again");
    await page.close();
  }
  {
    // 5. The marks.
    const page = await open("card-marks");
    await page.waitForFunction(() => document.querySelector('.thumb-status[data-mark="broken"]') !== null, null, { timeout: 10_000 });
    const marks = await page.evaluate(() =>
      [...document.querySelectorAll<HTMLElement>(".clip-card")].map((card) => {
        const mark = card.querySelector<HTMLElement>(".thumb-status");
        return {
          title: card.querySelector(".card-title")?.textContent?.trim() ?? "",
          kind: mark?.dataset.mark ?? null,
          text: mark?.querySelector("[aria-hidden=true]:not(svg)")?.textContent ?? null,
          spoken: mark?.querySelector(".visually-hidden")?.textContent ?? null,
          name: card.getAttribute("aria-label") ?? "",
        };
      }),
    );
    const want: Record<string, [string, string, string]> = {
      "Clutch 1v3 on Ascent": ["export", "Export 40%", "export 40 percent done"],
      "Ace on Mirage": ["queued", "Queued", "export queued"],
      "Ceiling shot": ["edited", "Edited", "edited"],
      Valorant: ["broken", "Broken", "broken, the file is missing or does not play"],
    };
    for (const [title, [kind, text, spoken]] of Object.entries(want)) {
      const found = marks.find((mark) => mark.title === title);
      expect(found !== undefined && found.kind === kind && found.text === text && found.spoken === spoken && found.name.includes(spoken), `5: ${title}: ${JSON.stringify(found)}`);
    }
    const plain = marks.filter((mark) => !(mark.title in want));
    expect(plain.length > 0 && plain.every((mark) => mark.kind === null), `5: a plain card has a mark: ${JSON.stringify(plain.filter((mark) => mark.kind !== null))}`);
    // A broken card starts no preview.
    const broken = page.locator(".clip-card", { has: page.locator('.thumb-status[data-mark="broken"]') });
    await broken.hover();
    await page.waitForTimeout(DELAY_MS + 200);
    expect((await previews(page)).length === 0, "5: a broken card plays a preview");
    console.log(`preview-check: 4 marks on their cards, ${plain.length} plain cards with no mark`);
    await page.close();
  }
} catch (err) {
  failures.push(`step: ${err instanceof Error ? err.message.split("\n")[0] : String(err)}`);
} finally {
  await browser.close();
  await server.close();
  clearTimeout(deadline);
}

if (failures.length > 0) {
  console.error(`${failures.length} failure(s):\n${failures.join("\n")}`);
  process.exit(1);
}
console.log("preview-check: 0 failures");

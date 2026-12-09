// The pictures of the clip cards in headless Edge (WP-U14).
//
// 1. The default mock sends no `thumb`: each card of the grid has a <video> and no <img> (the
//    state before WP-U14).
// 2. The hook `?mock=thumbs`: each card with a `thumb` has an <img> that loaded
//    (naturalWidth > 0) and no <video>.
// 3. The event `thumb_ready` for the card without a picture: the card gets the <img>, its
//    <video> goes away, and the card element is the same DOM node as before.
// No page error and no console error. Run: bun run thumbs-check. Exit code 1 on a failure.

import { resolve } from "node:path";

import { chromium, type Page } from "playwright-core";
import { createServer } from "vite";

import type { ClipMeta } from "../src/lib/types";

const ROOT = resolve(import.meta.dir, "..");
const TIME_LIMIT_MS = 120_000;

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

/** The library of the mock `scenario`, in a window tall enough for every card. */
async function open(scenario: string): Promise<Page> {
  const page = await browser.newPage({ viewport: { width: 1600, height: 4000 } });
  page.on("console", (msg) => {
    if (msg.type() === "error") failures.push(`console (${scenario}): ${msg.text()}`);
  });
  page.on("pageerror", (err) => failures.push(`page error (${scenario}): ${err.message}`));
  await page.goto(`${base}?mock=${scenario}&theme=dark#/library`);
  await page.locator(".clip-card").first().waitFor();
  return page;
}

/** For each card of the grid: its clip, its count of <video> and <img>, and the natural width of its <img>. */
const cards = (page: Page) =>
  page.evaluate(() =>
    [...document.querySelectorAll<HTMLElement>(".clip-card")].map((card) => {
      const img = card.querySelector<HTMLImageElement>(".thumb img");
      return {
        path: card.dataset.path ?? "",
        videos: card.querySelectorAll(".thumb video").length,
        imgs: card.querySelectorAll(".thumb img").length,
        loaded: img !== null && img.complete && img.naturalWidth > 0,
      };
    }),
  );

const clips = (page: Page) => page.evaluate(() => window.fn8Mock!.listClips({ game: null, favorites_only: false, query: null, sort: "newest" })) as Promise<ClipMeta[]>;

try {
  {
    const page = await open("default");
    await page.waitForFunction(() => [...document.querySelectorAll(".clip-card")].every((card) => card.querySelector(".thumb video") !== null), null, { timeout: 10_000 });
    const found = await cards(page);
    expect(found.length > 0, "default: the grid has no card");
    expect((await clips(page)).every((clip) => clip.thumb === undefined), "default: the mock sent a thumb");
    for (const card of found) expect(card.videos === 1 && card.imgs === 0, `default: ${card.path} has ${card.videos} video and ${card.imgs} img`);
    console.log(`thumbs-check: default mock, ${found.length} cards with a video and no img`);
    await page.close();
  }
  {
    const page = await open("thumbs");
    const listed = await clips(page);
    const pictured = new Set(listed.filter((clip) => clip.thumb !== undefined).map((clip) => clip.path));
    const bare = listed.filter((clip) => clip.thumb === undefined);
    expect(pictured.size > 0 && bare.length === 1, `thumbs: ${pictured.size} clips with a picture, ${bare.length} without`);
    await page.waitForFunction(
      () =>
        [...document.querySelectorAll<HTMLElement>(".clip-card")].every((card) => {
          const img = card.querySelector<HTMLImageElement>(".thumb img");
          return img === null ? card.querySelector(".thumb video") !== null : img.complete && img.naturalWidth > 0;
        }),
      null,
      { timeout: 10_000 },
    );
    const before = await cards(page);
    for (const card of before) {
      if (pictured.has(card.path)) expect(card.imgs === 1 && card.loaded && card.videos === 0, `thumbs: ${card.path} has img ${card.imgs} (loaded ${card.loaded}) and ${card.videos} video`);
      else expect(card.imgs === 0 && card.videos === 1, `thumbs: ${card.path} without a picture has ${card.imgs} img and ${card.videos} video`);
    }
    console.log(`thumbs-check: hook, ${pictured.size} cards with a loaded img and no video`);

    const path = bare[0]?.path ?? "";
    const handle = await page.evaluateHandle((p) => [...document.querySelectorAll<HTMLElement>(".clip-card")].find((card) => card.dataset.path === p) ?? null, path);
    await page.evaluate((p) => window.fn8Mock!.sendThumbReady(p), path);
    await page.waitForFunction(
      (p) => {
        const card = [...document.querySelectorAll<HTMLElement>(".clip-card")].find((c) => c.dataset.path === p);
        const img = card?.querySelector<HTMLImageElement>(".thumb img");
        return img !== null && img !== undefined && img.complete && img.naturalWidth > 0;
      },
      path,
      { timeout: 10_000 },
    );
    const after = (await cards(page)).find((card) => card.path === path);
    expect(after !== undefined && after.imgs === 1 && after.loaded && after.videos === 0, `thumb_ready: ${path} has ${JSON.stringify(after)}`);
    const same = await page.evaluate(
      ([node, p]) => node !== null && (node as HTMLElement).isConnected && [...document.querySelectorAll<HTMLElement>(".clip-card")].find((c) => c.dataset.path === p) === node,
      [handle, path] as const,
    );
    expect(same, "thumb_ready: the card is not the same DOM node");
    console.log("thumbs-check: thumb_ready, the same card shows the img and no video");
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
console.log("thumbs-check: 0 failures");

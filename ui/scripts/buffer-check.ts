// The buffer mode Off, Auto, On in headless Edge on the mock (WP-U8 acceptance 2, WP-U11,
// design/v2/spec.md sections 17 and 21).
//
// 1. fn8 waits for a game: the status says Auto (4 corners), the cell Auto is selected.
// 2. A game starts: the status names it, and Auto stays selected. The game ends: Auto again.
// 3. Settings > Capture has the rows Desktop, Source, Max FPS, Pointer in this order (no
//    Follow games). Desktop on writes `capture.desktop`: the status shows the tag Desktop, and
//    Auto stays selected.
// 4. A change between the desktop and a game shows no Auto and no Off in the top bar (each
//    change of the status is recorded), and the selected cell does not move.
// 5. A click on Off: the status says Off, and a game that starts does not start the buffer.
// 6. A click on On: the game records, and On is selected. The cell moves only after the reply.
// No page error and no console error. Run: bun run buffer-check. Exit code 1 on a failure.

import { resolve } from "node:path";

import { chromium, type Page } from "playwright-core";
import { createServer } from "vite";

import type { Config } from "../src/lib/types";

const ROOT = resolve(import.meta.dir, "..");
const TIME_LIMIT_MS = 60_000;
const CAPTURE_ROWS = ["Desktop", "Source", "Max FPS", "Pointer"];
const GAME = { name: "Apex Legends", path: "C:\\Games\\Apex\\r5apex.exe" };

declare global {
  interface Window {
    /** Step 4: each state of the top bar during a change of the source. */
    fn8BufferSeen?: string[];
  }
}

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

/** What the top bar shows: the state, the source, the symbol, the text, the name, and the selected cell. */
async function topBar(page: Page) {
  return page.evaluate(() => {
    const status = document.querySelector(".topbar .status") as HTMLElement;
    const group = document.querySelector('.topbar .buffer-mode [role="radiogroup"]') as HTMLElement;
    return {
      state: status.dataset.state ?? null,
      source: status.dataset.source ?? null,
      symbol: status.querySelector("svg path")?.getAttribute("d") ?? "",
      tag: status.querySelector(".kind-tag")?.textContent ?? null,
      text: status.innerText.replace(/\s+/g, " ").trim(),
      name: status.getAttribute("aria-label") ?? "",
      cells: [...group.querySelectorAll('[role="radio"]')].map((cell) => cell.textContent?.trim() ?? ""),
      selected: group.querySelector('[aria-checked="true"]')?.textContent?.trim() ?? null,
    };
  });
}

const config = (page: Page) => page.evaluate(() => window.fn8Mock!.readConfig()) as Promise<Config>;
/** A click on a switch: on its label, as a user does. */
const clickSwitch = (page: Page, name: string) => page.getByRole("switch", { name, exact: true }).locator("xpath=..").click();
/** A click on a cell of the buffer. */
const clickCell = (page: Page, name: string) => page.getByRole("radiogroup", { name: "Buffer" }).getByRole("radio", { name, exact: true }).click();
/** Waits until the top bar shows `state`. */
const waitState = (page: Page, state: string) => page.waitForFunction((s) => (document.querySelector(".topbar .status") as HTMLElement | null)?.dataset.state === s, state);

try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  page.on("console", (msg) => {
    if (msg.type() === "error") failures.push(`console: ${msg.text()}`);
  });
  page.on("pageerror", (err) => failures.push(`page error: ${err.message}`));
  await page.goto(`${base}?theme=dark&mock=auto#/library`);
  await waitState(page, "auto");

  // 1. fn8 waits for a game.
  let bar = await topBar(page);
  const autoSymbol = bar.symbol;
  expect(bar.text === "Auto" && bar.name.startsWith("Auto.") && bar.source === null, `1: the status does not say Auto: ${JSON.stringify(bar)}`);
  expect(JSON.stringify(bar.cells) === '["Off","Auto","On"]' && bar.selected === "Auto", `1: the cells are not Off [Auto] On: ${JSON.stringify(bar)}`);

  // 2. A game starts, then ends.
  await page.evaluate((game) => window.fn8Mock!.gameStarts(game.name, game.path), GAME);
  await waitState(page, "buffering");
  bar = await topBar(page);
  expect(bar.source === "game" && bar.text.startsWith(GAME.name) && bar.tag === null, `2: the status does not name the game: ${JSON.stringify(bar)}`);
  expect(bar.selected === "Auto", `2: Auto is not selected while a game records in Auto: ${JSON.stringify(bar)}`);
  await page.evaluate(() => window.fn8Mock!.gameEnds());
  await waitState(page, "auto");
  bar = await topBar(page);
  expect(bar.symbol === autoSymbol && bar.selected === "Auto", `2: the end of the game does not give Auto: ${JSON.stringify(bar)}`);

  // 3. Settings > Capture: the rows, and Desktop on.
  await page.evaluate(() => (location.hash = "#/settings/capture"));
  await page.locator(".settings-group[aria-label=Capture] .setting").first().waitFor();
  const rows = await page.locator(".settings-group .setting-name > span:first-child").allTextContents();
  expect(JSON.stringify(rows) === JSON.stringify(CAPTURE_ROWS), `3: the rows of Capture are ${JSON.stringify(rows)}`);
  const start = await config(page);
  expect(!start.capture.desktop, "3: the default is not Desktop off");
  await clickSwitch(page, "Desktop");
  await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).capture.desktop);
  await waitState(page, "buffering");
  bar = await topBar(page);
  expect(bar.source === "desktop" && bar.tag === "Desktop" && bar.name.startsWith("Buffering: the desktop"), `3: the status does not show the desktop: ${JSON.stringify(bar)}`);
  expect(bar.selected === "Auto", `3: Auto is not selected while Auto records the desktop: ${JSON.stringify(bar)}`);
  expect((await page.locator(".infobar").count()) === 0, "3: an info bar shows after Desktop");
  const after = await config(page);
  expect(after.capture.mode === start.capture.mode && after.capture.cursor === start.capture.cursor, "3: Desktop changed another field of capture");

  // 4. Desktop -> game -> desktop: no Auto and no Off between the 2 sources.
  await page.evaluate(() => {
    const seen: string[] = [];
    window.fn8BufferSeen = seen;
    const topbar = document.querySelector(".topbar") as HTMLElement;
    new MutationObserver(() => {
      const now = document.querySelector(".topbar .status") as HTMLElement;
      const cell = document.querySelector('.topbar .buffer-mode [aria-checked="true"]');
      seen.push(`${now.dataset.state}/${now.dataset.source}/${cell?.textContent?.trim()}`);
    }).observe(topbar, { subtree: true, attributes: true, childList: true, characterData: true });
  });
  await page.evaluate((game) => window.fn8Mock!.gameStarts(game.name, game.path), GAME);
  await page.waitForFunction(() => (document.querySelector(".topbar .status") as HTMLElement).dataset.source === "game");
  bar = await topBar(page);
  expect(bar.text.startsWith(GAME.name) && bar.tag === null && bar.selected === "Auto", `4: the game does not replace the desktop: ${JSON.stringify(bar)}`);
  await page.evaluate(() => window.fn8Mock!.gameEnds());
  await page.waitForFunction(() => (document.querySelector(".topbar .status") as HTMLElement).dataset.source === "desktop");
  const seen = await page.evaluate(() => window.fn8BufferSeen ?? []);
  const gaps = seen.filter((entry) => !entry.startsWith("buffering/") || !entry.endsWith("/Auto"));
  expect(seen.length > 0 && gaps.length === 0, `4: the top bar showed another state during a change of the source: ${JSON.stringify(gaps)}`);

  // 5. Off: the desktop stops, and a game does not start the buffer.
  await clickCell(page, "Off");
  await waitState(page, "off");
  bar = await topBar(page);
  expect(bar.text === "Off" && bar.name === "Off. The buffer stays off until you select Auto or On." && bar.selected === "Off", `5: Off: ${JSON.stringify(bar)}`);
  await page.evaluate((game) => window.fn8Mock!.gameStarts(game.name, game.path), GAME);
  await page.waitForTimeout(300);
  bar = await topBar(page);
  expect(bar.state === "off" && bar.selected === "Off", `5: a game started the buffer in Off: ${JSON.stringify(bar)}`);

  // 6. On: the game records, and On is selected.
  await clickCell(page, "On");
  await waitState(page, "buffering");
  bar = await topBar(page);
  expect(bar.source === "game" && bar.selected === "On", `6: the click on On does not record the game: ${JSON.stringify(bar)}`);
  await page.close();
  console.log("buffer-check: Auto, a game, the desktop, a seamless change, Off and On");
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
console.log("buffer-check: 0 failures");

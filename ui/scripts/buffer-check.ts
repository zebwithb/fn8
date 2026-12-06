// The buffer that follows the games, in headless Edge on the mock (WP-U8 acceptance 2,
// design/v2/spec.md section 17).
//
// 1. fn8 waits for a game: the status says Auto (4 corners), the switch reads [Auto] On.
// 2. A game starts: the status names it, the switch reads Auto [On]. The game ends: Auto again.
// 3. Settings > Capture has the rows Follow games, Desktop, Source, Max FPS, Pointer in this
//    order. Desktop on writes `capture.desktop`: the status shows the tag Desktop, the switch
//    reads Auto [On].
// 4. A change between the desktop and a game shows no Auto and no Off in the top bar (each
//    change of the status is recorded), and the switch keeps [On].
// 5. Follow games off writes `capture.auto_buffer`: the first cell reads Off. A click on the
//    switch turns the buffer off: the status says Off, and it stays off.
// 6. A click on the switch in Off: On again.
// No page error and no console error. Run: bun run buffer-check. Exit code 1 on a failure.

import { resolve } from "node:path";

import { chromium, type Page } from "playwright-core";
import { createServer } from "vite";

import type { Config } from "../src/lib/types";

const ROOT = resolve(import.meta.dir, "..");
const TIME_LIMIT_MS = 60_000;
const CAPTURE_ROWS = ["Follow games", "Desktop", "Source", "Max FPS", "Pointer"];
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

/** What the top bar shows: the state, the source, the symbol, the text, the name, and the switch. */
async function topBar(page: Page) {
  return page.evaluate(() => {
    const status = document.querySelector(".topbar .status") as HTMLElement;
    const toggle = document.querySelector(".topbar .switch") as HTMLElement;
    const input = toggle.querySelector("input") as HTMLInputElement;
    return {
      state: status.dataset.state ?? null,
      source: status.dataset.source ?? null,
      symbol: status.querySelector("svg path")?.getAttribute("d") ?? "",
      tag: status.querySelector(".kind-tag")?.textContent ?? null,
      text: status.innerText.replace(/\s+/g, " ").trim(),
      name: status.getAttribute("aria-label") ?? "",
      rest: toggle.dataset.rest ?? null,
      first: toggle.querySelector(".switch-cell--off")?.textContent ?? "",
      on: input.checked,
      title: toggle.getAttribute("title") ?? "",
    };
  });
}

const config = (page: Page) => page.evaluate(() => window.fn8Mock!.readConfig()) as Promise<Config>;
/** A click on a switch: on its label, as a user does. */
const clickSwitch = (page: Page, name: string) => page.getByRole("switch", { name, exact: true }).locator("xpath=..").click();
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
  expect(bar.rest === "auto" && bar.first === "Auto" && !bar.on, `1: the switch does not read [Auto] On: ${JSON.stringify(bar)}`);
  expect(bar.title === "Start now: fn8 records the desktop", `1: the title of the switch is '${bar.title}'`);

  // 2. A game starts, then ends.
  await page.evaluate((game) => window.fn8Mock!.gameStarts(game.name, game.path), GAME);
  await waitState(page, "buffering");
  bar = await topBar(page);
  expect(bar.source === "game" && bar.text.startsWith(GAME.name) && bar.tag === null, `2: the status does not name the game: ${JSON.stringify(bar)}`);
  expect(bar.rest === "auto" && bar.first === "Auto" && bar.on && bar.title === "Stop for this game", `2: the switch does not read Auto [On]: ${JSON.stringify(bar)}`);
  await page.evaluate(() => window.fn8Mock!.gameEnds());
  await waitState(page, "auto");
  bar = await topBar(page);
  expect(bar.symbol === autoSymbol && bar.first === "Auto" && !bar.on, `2: the end of the game does not give Auto: ${JSON.stringify(bar)}`);

  // 3. Settings > Capture: the rows, and Desktop on.
  await page.evaluate(() => (location.hash = "#/settings/capture"));
  await page.locator(".settings-group[aria-label=Capture] .setting").first().waitFor();
  const rows = await page.locator(".settings-group .setting-name > span:first-child").allTextContents();
  expect(JSON.stringify(rows) === JSON.stringify(CAPTURE_ROWS), `3: the rows of Capture are ${JSON.stringify(rows)}`);
  const start = await config(page);
  expect(start.capture.auto_buffer && !start.capture.desktop, "3: the defaults are not Follow games on and Desktop off");
  await clickSwitch(page, "Desktop");
  await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).capture.desktop);
  await waitState(page, "buffering");
  bar = await topBar(page);
  expect(bar.source === "desktop" && bar.tag === "Desktop" && bar.name.startsWith("Buffering: the desktop"), `3: the status does not show the desktop: ${JSON.stringify(bar)}`);
  expect(bar.first === "Auto" && bar.on && bar.title === "Stop: back to Auto", `3: the switch does not read Auto [On]: ${JSON.stringify(bar)}`);
  expect((await page.locator(".infobar").count()) === 0, "3: an info bar shows after Desktop");
  const after = await config(page);
  expect(after.capture.auto_buffer === start.capture.auto_buffer && after.capture.mode === start.capture.mode, "3: Desktop changed another field of capture");

  // 4. Desktop -> game -> desktop: no Auto and no Off between the 2 sources.
  await page.evaluate(() => {
    const seen: string[] = [];
    window.fn8BufferSeen = seen;
    const status = document.querySelector(".topbar") as HTMLElement;
    new MutationObserver(() => {
      const now = document.querySelector(".topbar .status") as HTMLElement;
      const input = document.querySelector(".topbar .switch input") as HTMLInputElement;
      seen.push(`${now.dataset.state}/${now.dataset.source}/${input.checked}`);
    }).observe(status, { subtree: true, attributes: true, childList: true, characterData: true });
  });
  await page.evaluate((game) => window.fn8Mock!.gameStarts(game.name, game.path), GAME);
  await page.waitForFunction(() => (document.querySelector(".topbar .status") as HTMLElement).dataset.source === "game");
  bar = await topBar(page);
  expect(bar.text.startsWith(GAME.name) && bar.tag === null && bar.on, `4: the game does not replace the desktop: ${JSON.stringify(bar)}`);
  await page.evaluate(() => window.fn8Mock!.gameEnds());
  await page.waitForFunction(() => (document.querySelector(".topbar .status") as HTMLElement).dataset.source === "desktop");
  const seen = await page.evaluate(() => window.fn8BufferSeen ?? []);
  const gaps = seen.filter((entry) => !entry.startsWith("buffering/") || !entry.endsWith("/true"));
  expect(seen.length > 0 && gaps.length === 0, `4: the top bar showed another state during a change of the source: ${JSON.stringify(gaps)}`);

  // 5. Follow games off: the first cell reads Off; Off stays.
  await clickSwitch(page, "Follow games");
  await page.waitForFunction(async () => !(await window.fn8Mock!.readConfig()).capture.auto_buffer);
  await page.waitForFunction(() => document.querySelector(".topbar .switch-cell--off")?.textContent === "Off");
  bar = await topBar(page);
  expect(bar.state === "buffering" && bar.rest === "off" && bar.on && bar.title === "Stop: the buffer stays off", `5: Follow games off while the desktop records: ${JSON.stringify(bar)}`);
  expect((await config(page)).capture.desktop, "5: Follow games changed capture.desktop");
  await clickSwitch(page, "Buffer");
  await waitState(page, "off");
  bar = await topBar(page);
  expect(bar.text === "Off" && bar.name === "Off. The buffer stays off until you turn it on." && bar.rest === "off" && bar.first === "Off" && !bar.on, `5: the manual Off: ${JSON.stringify(bar)}`);
  await page.evaluate((game) => window.fn8Mock!.gameStarts(game.name, game.path), GAME);
  await page.waitForTimeout(300);
  expect((await topBar(page)).state === "off", "5: a game started the buffer after an Off with Follow games off");

  // 6. A click in Off: On again, and the game records.
  await clickSwitch(page, "Buffer");
  await waitState(page, "buffering");
  bar = await topBar(page);
  expect(bar.source === "game" && bar.on && bar.first === "Off", `6: the click in Off does not give On: ${JSON.stringify(bar)}`);
  await page.close();
  console.log("buffer-check: Auto, a game, the desktop, a seamless change, Follow games off, Off and On");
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

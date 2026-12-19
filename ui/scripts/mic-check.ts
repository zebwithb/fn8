// The row Mic level of Settings > Audio in headless Edge (WP-U15, design/v2/spec.md section 25, way 2).
//
// 1. The row Mic level is right below Mic device and above Noise filter (WP-MD4). The tooltip of
//    Microphone is the text of way 2.
// 2. The bar is a meter named Mic level with the range -60 to 0, no keyboard focus, 30 cells, and the
//    3 top cells hatched. Tab goes from the help glyph of Mic level to the help glyph of Noise filter.
// 3. The lease: the page asks the app when Audio opens, again every 5 s, stops when the page goes
//    hidden, asks again when it is visible, stops when the section changes, and asks no stream with
//    Microphone off. A new Mic device stops and asks again, and the row reads Reconnecting up to the
//    first reading.
// 4. The states of section 25.6 (way 2): live (lit cells from the left, the peak mark, the readout,
//    Loud exactly while the peak mark is in the top cell, aria-valuetext), Muted, Reconnecting,
//    Cannot open, Off (dashed frame, no lit cell, no readout, the word in role=status, value -60).
// 5. The motion of section 25.7: the bar falls 4 dB each update, the peak mark holds 2 s; no CSS
//    transition or animation on the bar; the DOM does not change while the readings stay at silence.
// No page error and no console error. Run: bun run mic-check. Exit code 1 on a failure.
// MIC_SHOTS=1 also writes 1280 x 800 PNG screenshots of each state, dark and light, to scratch/wp-u15/.

import { mkdir } from "node:fs/promises";
import { resolve } from "node:path";

import { chromium, type Page } from "playwright-core";
import { createServer } from "vite";

import type { MicHealth } from "../src/lib/types";

const ROOT = resolve(import.meta.dir, "..");
const SHOTS = resolve(ROOT, "../scratch/wp-u15");
const TIME_LIMIT_MS = 120_000;
const TIP_MICROPHONE = "Adds the microphone, which fn8 opens while the buffer is on or while this page is open.";
const TIP_LIVE = "The sound of this microphone, also with the buffer off, while this page is open.";
const TIP_LOUD = "The voice is near the limit and can distort, so lower the gain of the microphone.";
/** The states with no sound: the reading that makes them, the word, the mark and the tooltip. `off`: Microphone is off. */
const IDLE: { name: string; health: MicHealth | "off"; word: string; mark: string | null; tip: string }[] = [
  { name: "muted", health: "muted", word: "Muted", mark: "Warning", tip: "The microphone sends only silence for 10 s, so check its mute button and the microphone access of Windows." },
  { name: "reconnecting", health: "reopening", word: "Reconnecting", mark: "Waiting", tip: "The microphone stopped, so fn8 opens it again, and clips have no voice until then." },
  { name: "cannot-open", health: "failed", word: "Cannot open", mark: "Failed", tip: "fn8 cannot open a microphone and tries again every 2 s, so check the cable and Mic device." },
  { name: "off", health: "off", word: "Off", mark: null, tip: "Microphone is off, so clips have no voice." },
];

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
const shots = process.env.MIC_SHOTS === "1";
if (shots) await mkdir(SHOTS, { recursive: true });

/** The state of the row as the page shows it. */
interface Row {
  state: string;
  lit: number[];
  peak: number[];
  hot: number[];
  cells: number;
  readout: string | null;
  loud: boolean;
  status: string;
  marks: string[];
  frame: string;
  now: string | null;
  text: string | null;
  role: string | null;
  label: string | null;
  min: string | null;
  max: string | null;
  tabindex: string | null;
  tip: string;
  transition: string;
  animation: string;
}

const row = (page: Page) =>
  page.evaluate((): Row => {
    const el = document.querySelector<HTMLElement>("[data-mic]")!;
    const meter = el.querySelector<HTMLElement>(".mic-meter")!;
    const cells = [...el.querySelectorAll<HTMLElement>(".mic-cell")];
    const at = (cls: string) => cells.flatMap((cell, index) => (cell.classList.contains(cls) ? [index + 1] : []));
    const cellStyle = getComputedStyle(cells[0]);
    return {
      state: el.dataset.mic ?? "",
      lit: at("is-lit"),
      peak: at("is-peak"),
      hot: at("mic-cell--hot"),
      cells: cells.length,
      readout: el.querySelector(".mic-readout")?.textContent ?? null,
      loud: el.querySelector(".mic-loud") !== null,
      status: el.querySelector("[role=status]")?.textContent?.trim() ?? "",
      marks: [...el.querySelectorAll("[role=status] .mark")].map((m) => m.getAttribute("aria-label") ?? ""),
      frame: getComputedStyle(meter).borderTopStyle,
      now: meter.getAttribute("aria-valuenow"),
      text: meter.getAttribute("aria-valuetext"),
      role: meter.getAttribute("role"),
      label: meter.getAttribute("aria-label"),
      min: meter.getAttribute("aria-valuemin"),
      max: meter.getAttribute("aria-valuemax"),
      tabindex: meter.getAttribute("tabindex"),
      tip: el.querySelector(".tip")?.textContent?.trim() ?? "",
      transition: `${cellStyle.transitionDuration}|${getComputedStyle(meter).transitionDuration}`,
      animation: `${cellStyle.animationName}|${getComputedStyle(meter).animationName}`,
    };
  });

/** Sends readings as the app does, then waits for the next frame. */
async function send(page: Page, readings: [MicHealth, number][]) {
  await page.evaluate((list) => {
    for (const [health, db] of list) window.fn8Mock!.mic.send(health, db);
  }, readings);
  await page.evaluate(() => {
    const { promise, resolve } = Promise.withResolvers<void>();
    requestAnimationFrame(() => resolve());
    return promise;
  });
}

/** 25 readings of only zeros: the bar and the peak mark are at -60 dB. */
const settle = (page: Page) => send(page, Array.from({ length: 25 }, () => ["open", -60] as [MicHealth, number]));
const asks = (page: Page) => page.evaluate(() => [...window.fn8Mock!.mic.asks]);
const open = (page: Page) => page.evaluate(() => window.fn8Mock!.mic.open);
const rowNames = (page: Page) => page.locator(".settings-group .setting-name > span:first-child").allTextContents();
const range = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => from + i);

async function shot(page: Page, theme: string, name: string, tipOpen: boolean) {
  if (!shots) return;
  // No focus from an earlier step: only the tooltip of this shot shows, after its opening motion.
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  if (tipOpen) await page.locator("[data-mic] .help-glyph").focus();
  await page.waitForTimeout(400);
  await page.screenshot({ path: resolve(SHOTS, `settings-audio-mic-${name}-${theme}.png`) });
  if (tipOpen) await page.locator("[data-mic] .help-glyph").blur();
}

/** Sets `audio.microphone` through the switch of the page. */
async function setMicrophone(page: Page, on: boolean) {
  const sw = page.getByRole("switch", { name: "Microphone", exact: true });
  if ((await sw.isChecked()) !== on) await sw.click({ force: true });
  await page.waitForFunction(async (want) => (await window.fn8Mock!.readConfig()).audio.microphone === want, on);
}

try {
  for (const theme of ["dark", "light"]) {
    const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    page.on("console", (msg) => {
      if (msg.type() === "error") failures.push(`${theme} console: ${msg.text()}`);
    });
    page.on("pageerror", (err) => failures.push(`${theme} page error: ${err.message}`));
    await page.goto(`${base}?theme=${theme}#/settings/audio`);
    await page.locator("[data-mic]").waitFor();
    await page.evaluate(() => (window.fn8Mock!.mic.paused = true));

    // 1. The place of the row, and the tooltip of Microphone.
    const names = await rowNames(page);
    const at = names.indexOf("Mic level");
    expect(at > 0 && names[at - 1] === "Mic device" && names[at + 1] === "Noise filter", `${theme}: rows ${JSON.stringify(names)}`);
    const micTip = (await page.locator(".setting", { has: page.locator(".setting-name > span:first-child", { hasText: /^Microphone$/ }) }).locator(".tip").textContent())?.trim();
    expect(micTip === TIP_MICROPHONE, `${theme}: Microphone tooltip ${micTip}`);

    // 3. The first ask, and the state up to the first reading.
    expect(JSON.stringify(await asks(page)) === "[true]", `${theme}: first asks ${JSON.stringify(await asks(page))}`);
    expect(await open(page), `${theme}: the mock stream is not open after the first ask`);
    let r = await row(page);
    expect(r.state === "reconnecting" && r.status === "Reconnecting", `${theme}: before the first reading ${r.state} ${r.status}`);

    // 2. The meter.
    expect(r.role === "meter" && r.label === "Mic level" && r.min === "-60" && r.max === "0" && r.tabindex === null, `${theme}: meter ${JSON.stringify(r)}`);
    expect(r.cells === 30 && JSON.stringify(r.hot) === JSON.stringify([28, 29, 30]), `${theme}: cells ${r.cells}, hot ${JSON.stringify(r.hot)}`);
    expect(r.transition === "0s|0s" && r.animation === "none|none", `${theme}: transition ${r.transition}, animation ${r.animation}`);
    // The meter takes no focus: Tab goes from the help glyph of Mic level to the next row (its help glyph).
    await page.locator("[data-mic] .help-glyph").focus();
    await page.keyboard.press("Tab");
    const focused = await page.evaluate(() => document.activeElement?.getAttribute("aria-label"));
    expect(focused === "Help: Noise filter", `${theme}: Tab from the help glyph of Mic level went to ${focused}`);

    // 4. Live: speech at -14 dB, the peak mark at -9 dB (the mockup settings-audio-mic-app.html).
    await settle(page);
    r = await row(page);
    expect(r.state === "live" && r.lit.length === 0 && r.peak.length === 0 && r.readout === "-60 dB" && r.text === "-60 dB", `${theme}: silence ${JSON.stringify(r)}`);
    expect(r.frame === "solid" && r.status === "", `${theme}: live frame ${r.frame}, status "${r.status}"`);
    await send(page, [
      ["open", -9],
      ["open", -14],
      ["open", -14],
    ]);
    r = await row(page);
    expect(JSON.stringify(r.lit) === JSON.stringify(range(1, 23)), `${theme}: speech lit ${JSON.stringify(r.lit)}`);
    expect(JSON.stringify(r.peak) === "[26]", `${theme}: speech peak ${JSON.stringify(r.peak)}`);
    expect(r.readout === "-9 dB" && r.now === "-9" && r.text === "-9 dB" && !r.loud && r.tip === TIP_LIVE, `${theme}: speech ${JSON.stringify(r)}`);
    await shot(page, theme, "live", true);
    // The microphone tooltip of way 2, open.
    if (shots) {
      const glyph = page.locator(".setting", { has: page.locator(".setting-name > span:first-child", { hasText: /^Microphone$/ }) }).locator(".help-glyph");
      await glyph.focus();
      await page.waitForTimeout(400);
      await page.screenshot({ path: resolve(SHOTS, `settings-audio-mic-app-tip-${theme}.png`) });
      await glyph.blur();
    }

    // 5. The motion: -4 dB each update, the peak mark holds 20 updates (2 s) after the -9 dB reading.
    await send(page, [["open", -60]]);
    r = await row(page);
    expect(r.lit.length === 21 && JSON.stringify(r.peak) === "[26]", `${theme}: fall 1 lit ${r.lit.length}, peak ${JSON.stringify(r.peak)}`);
    // 16 more: 19 updates after the -9 dB reading.
    await send(page, Array.from({ length: 16 }, () => ["open", -60] as [MicHealth, number]));
    r = await row(page);
    expect(r.readout === "-9 dB", `${theme}: the peak mark left before 2 s: ${r.readout}`);
    await send(page, [["open", -60]]);
    r = await row(page);
    expect(r.readout === "-60 dB" && r.peak.length === 0, `${theme}: the peak mark did not go to the bar after 2 s: ${r.readout}`);

    // 5. No DOM change while the readings stay at silence.
    await settle(page);
    // The count of the DOM changes of the row, in a data attribute of the body (outside the row).
    await page.evaluate(() => {
      const target = document.querySelector("[data-mic]")!;
      document.body.dataset.micMutations = "0";
      new MutationObserver((list) => {
        document.body.dataset.micMutations = String(Number(document.body.dataset.micMutations) + list.length);
      }).observe(target, { attributes: true, childList: true, subtree: true, characterData: true });
    });
    await send(page, Array.from({ length: 10 }, () => ["open", -60] as [MicHealth, number]));
    const mutations = Number(await page.evaluate(() => document.body.dataset.micMutations));
    expect(mutations === 0, `${theme}: ${mutations} DOM changes during 10 readings of silence`);

    // 4. The noise of a quiet room: 2 cells at -57 dB.
    await send(page, Array.from({ length: 21 }, () => ["open", -57] as [MicHealth, number]));
    r = await row(page);
    expect(JSON.stringify(r.lit) === "[1,2]" && r.peak.length === 0 && r.readout === "-57 dB", `${theme}: room ${JSON.stringify(r.lit)} ${r.readout}`);
    await shot(page, theme, "silence", false);

    // 4. Loud: the bar at -3 dB, the peak mark at -1 dB in the top cell.
    await send(page, [
      ["open", -1],
      ["open", -3],
    ]);
    r = await row(page);
    expect(r.loud && r.text === "-1 dB, loud" && r.readout === "-1 dB" && r.tip === TIP_LOUD, `${theme}: loud ${JSON.stringify(r)}`);
    expect(JSON.stringify(r.lit) === JSON.stringify(range(1, 29)) && JSON.stringify(r.peak) === "[30]", `${theme}: loud cells ${JSON.stringify(r.lit)} ${JSON.stringify(r.peak)}`);
    await shot(page, theme, "loud", true);
    // -2 dB is not loud.
    await settle(page);
    await send(page, [["open", -2]]);
    r = await row(page);
    expect(!r.loud && r.text === "-2 dB", `${theme}: -2 dB is loud`);

    // 4. The states with no sound.
    for (const idle of IDLE) {
      if (idle.health === "off") await setMicrophone(page, false);
      else await send(page, [[idle.health, -60]]);
      r = await row(page);
      const ok =
        r.state === (idle.name === "cannot-open" ? "failed" : idle.name) &&
        r.frame === "dashed" &&
        r.lit.length === 0 &&
        r.peak.length === 0 &&
        r.readout === null &&
        !r.loud &&
        r.now === "-60" &&
        r.text === idle.word &&
        r.status === idle.word &&
        JSON.stringify(r.marks) === JSON.stringify(idle.mark ? [idle.mark] : []) &&
        r.tip === idle.tip;
      expect(ok, `${theme}: ${idle.name} ${JSON.stringify(r)}`);
      await shot(page, theme, idle.name, true);
      // The open stream gives the bar again.
      if (idle.health !== "off") {
        await send(page, [["open", -30]]);
        expect((await row(page)).state === "live", `${theme}: ${idle.name} did not end with a reading`);
      }
    }

    // 3. Microphone off: no stream; on again: an ask.
    const offAsks = await asks(page);
    expect(offAsks.at(-1) === false && !(await open(page)), `${theme}: Microphone off left the stream open (${JSON.stringify(offAsks)})`);
    await setMicrophone(page, true);
    expect((await asks(page)).at(-1) === true && (await open(page)), `${theme}: Microphone on did not ask`);
    expect((await row(page)).state === "reconnecting", `${theme}: Microphone on: not Reconnecting before the first reading`);

    // 3. Asks every 5 s.
    const before = (await asks(page)).length;
    await page.waitForTimeout(5_300);
    expect((await asks(page)).length === before + 1, `${theme}: no ask after 5 s (${(await asks(page)).length - before})`);
    await page.evaluate(() => (window.fn8Mock!.mic.paused = true));

    // 3. A new Mic device: stop, ask again, Reconnecting up to the first reading.
    await send(page, [["open", -20]]);
    const asked = (await asks(page)).length;
    await page.getByRole("button", { name: "Mic device", exact: true }).click();
    await page.getByRole("menuitemradio").nth(1).click();
    await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).audio.microphone_device !== null);
    const changed = (await asks(page)).slice(asked);
    expect(JSON.stringify(changed) === "[false,true]", `${theme}: Mic device change asks ${JSON.stringify(changed)}`);
    expect((await row(page)).state === "reconnecting", `${theme}: Mic device change: not Reconnecting`);

    // 3. Hidden page: stop; visible again: ask.
    await page.evaluate(() => {
      Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true });
      document.dispatchEvent(new Event("visibilitychange"));
    });
    expect((await asks(page)).at(-1) === false && !(await open(page)), `${theme}: a hidden page left the stream open`);
    await page.evaluate(() => {
      Object.defineProperty(document, "visibilityState", { value: "visible", configurable: true });
      document.dispatchEvent(new Event("visibilitychange"));
    });
    expect((await asks(page)).at(-1) === true && (await open(page)), `${theme}: a visible page did not ask`);

    // 3. Another section: stop at once.
    await page.evaluate(() => (location.hash = "#/settings/save"));
    await page.locator(".settings-group[aria-label=Save]").waitFor();
    expect((await asks(page)).at(-1) === false && !(await open(page)), `${theme}: leaving Audio left the stream open`);
    await page.close();
    console.log(`mic-check: ${theme}: row, meter, lease, 4 live views, ${IDLE.length} states with no sound`);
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
console.log(`mic-check: 0 failures${shots ? `; screenshots in ${SHOTS}` : ""}`);

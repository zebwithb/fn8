// The row Push to talk of Settings > Audio and the state Held of the row Mic level, in headless Edge (WP-MD5).
//
// 1. The row Push to talk is right below Noise filter, with the key recorder of WP-MD1: the keycap Off, Change, and Test
//    (disabled while no key is set). Each visible text of the row has 6 words or fewer.
// 2. Change and a key set `audio.push_to_talk_vk`; the keycap shows the key, `Off` shows, and Test is enabled. The recorder
//    reports the key up (`Status.mic_held`): Mic level shows Held (gray, no mark, dashed frame, its own tooltip).
// 3. The key down gives the bar again; the key up gives Held again. A fault of the stream (Cannot open) shows over Held.
// 4. A key on the main key of the save key (F8, also with Ctrl) shows the info bar Same key and changes nothing.
// 5. Test takes the next press of the key: `V works`.
// 6. Microphone off: Change, Off and Test are disabled, the keycap is dim, Mic level reads Off.
// 7. Off: no key again, and Mic level leaves Held.
// No page error and no console error. Run: bun run talk-check. Exit code 1 on a failure.
// TALK_SHOTS=1 also writes 1280 x 800 PNG screenshots of each state, dark and light, to scratch/wp-md5/.

import { mkdir } from "node:fs/promises";
import { resolve } from "node:path";

import { chromium, type Page } from "playwright-core";
import { createServer } from "vite";

const ROOT = resolve(import.meta.dir, "..");
const SHOTS = resolve(ROOT, "../scratch/wp-md5");
const TIME_LIMIT_MS = 120_000;
const TIP_HELD = "Push to talk is set, so clips get the microphone only while its key is held.";
const TIP_ROW = "Clips get the microphone only while you hold this key, and the game also receives it.";
const VK_V = 0x56;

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
const shots = process.env.TALK_SHOTS === "1";
if (shots) await mkdir(SHOTS, { recursive: true });

/** The row Push to talk and the row Mic level as the page shows them. */
interface View {
  keycap: string;
  dim: boolean;
  buttons: { name: string; disabled: boolean }[];
  texts: string[];
  tip: string;
  info: string;
  infoTip: string;
  mic: string;
  micWord: string;
  micMarks: number;
  micFrame: string;
  micTip: string;
  micGray: boolean;
}

const view = (page: Page) =>
  page.evaluate((): View => {
    const rows = [...document.querySelectorAll<HTMLElement>(".settings-group .setting")];
    const row = rows.find((el) => el.querySelector(".setting-name > span")?.textContent === "Push to talk")!;
    const info = row.nextElementSibling?.classList.contains("infobar") ? (row.nextElementSibling as HTMLElement) : null;
    const mic = document.querySelector<HTMLElement>("[data-mic]")!;
    const state = mic.querySelector<HTMLElement>(".mic-state")!;
    const name = mic.querySelector<HTMLElement>(".setting-name > span")!;
    const texts = [...row.querySelectorAll<HTMLElement>("span, button")]
      .filter((el) => el.offsetParent !== null && !el.classList.contains("tip"))
      .map((el) => [...el.childNodes].filter((n) => n.nodeType === Node.TEXT_NODE).map((n) => n.textContent ?? "").join("").trim())
      .filter((text) => text.length > 0);
    return {
      keycap: row.querySelector(".keycap")?.textContent?.trim() ?? "",
      dim: row.querySelector(".keycap")?.classList.contains("dim") ?? false,
      buttons: [...row.querySelectorAll<HTMLButtonElement>(".setting-control button")].map((b) => ({
        name: b.getAttribute("aria-label") ?? b.textContent?.trim() ?? "",
        disabled: b.disabled,
      })),
      texts,
      tip: row.querySelector(".tip")?.textContent?.trim() ?? "",
      info: info?.querySelector(".infobar-title")?.textContent?.trim() ?? "",
      infoTip: info?.querySelector(".tip")?.textContent?.trim() ?? "",
      mic: mic.dataset.mic ?? "",
      micWord: state.textContent?.trim() ?? "",
      micMarks: state.querySelectorAll(".mark").length,
      micFrame: getComputedStyle(mic.querySelector(".mic-meter")!).borderTopStyle,
      micTip: mic.querySelector(".tip")?.textContent?.trim() ?? "",
      micGray: getComputedStyle(state).color !== getComputedStyle(name).color,
    };
  });

const config = (page: Page) => page.evaluate(() => window.fn8Mock!.readConfig());
const rowNames = (page: Page) => page.locator(".settings-group .setting-name > span:first-child").allTextContents();
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });

async function shot(page: Page, theme: string, name: string, help: "row" | "mic" | null) {
  if (!shots) return;
  // No hover and no focus from an earlier step: only the tooltip of this shot shows.
  await page.mouse.move(1200, 700);
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  const glyph = help === "mic" ? page.locator("[data-mic] .help-glyph") : page.getByRole("button", { name: "Help: Push to talk", exact: true });
  if (help) await glyph.focus();
  await page.waitForTimeout(400);
  await page.screenshot({ path: resolve(SHOTS, `settings-audio-talk-${name}-${theme}.png`) });
  if (help) await glyph.blur();
}

/** Waits for the next frame, after a status of the mock recorder. */
const frame = (page: Page) =>
  page.evaluate(() => {
    const { promise, resolve } = Promise.withResolvers<void>();
    requestAnimationFrame(() => resolve());
    return promise;
  });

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
    // A reading of silence: the bar is live, so Held below is the state of the key and not of the stream.
    await page.evaluate(() => window.fn8Mock!.mic.send("open", -60));

    // 1. The place of the row and its controls with no key.
    const names = await rowNames(page);
    const at = names.indexOf("Push to talk");
    expect(at > 0 && names[at - 1] === "Noise filter", `${theme}: rows ${JSON.stringify(names)}`);
    let v = await view(page);
    expect(v.keycap === "Off" && v.dim, `${theme}: no key: keycap ${v.keycap}, dim ${v.dim}`);
    const names0 = JSON.stringify(v.buttons);
    expect(names0 === JSON.stringify([
      { name: "Change push to talk", disabled: false },
      { name: "Test push to talk", disabled: true },
    ]), `${theme}: no key: buttons ${names0}`);
    expect(v.tip === TIP_ROW, `${theme}: row tooltip ${v.tip}`);
    expect(v.mic === "live", `${theme}: no key: Mic level ${v.mic}`);
    await shot(page, theme, "off", "row");

    // 2. Change and V.
    await button(page, "Change push to talk").click();
    await page.keyboard.press("KeyV");
    await page.waitForFunction(async (vk) => (await window.fn8Mock!.readConfig()).audio.push_to_talk_vk === vk, VK_V);
    // The app sends a reading every 100 ms while the page shows: one reading of silence.
    await page.evaluate(() => window.fn8Mock!.mic.send("open", -60));
    await frame(page);
    v = await view(page);
    expect(v.keycap === "V" && !v.dim, `${theme}: set: keycap ${v.keycap}`);
    expect(JSON.stringify(v.buttons) === JSON.stringify([
      { name: "Change push to talk", disabled: false },
      { name: "Push to talk off", disabled: false },
      { name: "Test push to talk", disabled: false },
    ]), `${theme}: set: buttons ${JSON.stringify(v.buttons)}`);
    expect(v.info === "", `${theme}: set: an info bar ${v.info}`);
    expect(v.texts.every((text) => text.split(/\s+/).length <= 6), `${theme}: a text over 6 words: ${JSON.stringify(v.texts)}`);
    expect(
      v.mic === "held" && v.micWord === "Held" && v.micMarks === 0 && v.micFrame === "dashed" && v.micTip === TIP_HELD && v.micGray,
      `${theme}: Held ${JSON.stringify(v)}`,
    );
    await shot(page, theme, "set", null);
    await shot(page, theme, "held", "mic");

    // 3. The key down: the bar again; up: Held again.
    await page.evaluate(() => window.fn8Mock!.setTalkKey(true));
    await page.evaluate(() => window.fn8Mock!.mic.send("open", -14));
    await frame(page);
    v = await view(page);
    expect(v.mic === "live", `${theme}: key down: Mic level ${v.mic}`);
    await page.evaluate(() => window.fn8Mock!.setTalkKey(false));
    await frame(page);
    expect((await view(page)).mic === "held", `${theme}: key up: not Held`);
    // A fault of the stream shows over Held: the user must see that the microphone does not open.
    await page.evaluate(() => window.fn8Mock!.mic.send("failed", -60));
    await frame(page);
    v = await view(page);
    expect(v.mic === "failed" && v.micWord === "Cannot open", `${theme}: key up and a failed stream: ${v.mic} ${v.micWord}`);
    await page.evaluate(() => window.fn8Mock!.mic.send("open", -60));
    await frame(page);
    expect((await view(page)).mic === "held", `${theme}: the stream opens again: not Held`);

    // 4. Same key: F8 (the save key), and Ctrl+F8 (the same main key).
    for (const key of ["F8", "Control+F8"]) {
      await button(page, "Change push to talk").click();
      await page.keyboard.press(key);
      await frame(page);
      v = await view(page);
      expect(v.info === "Same key" && v.infoTip === "The save key already uses this key, so pick a different one.", `${theme}: ${key}: info ${v.info} / ${v.infoTip}`);
      expect((await config(page)).audio.push_to_talk_vk === VK_V, `${theme}: ${key} changed the key`);
    }
    await shot(page, theme, "same-key", null);

    // 5. Test: the next press of V.
    await button(page, "Test push to talk").click();
    await page.waitForTimeout(100);
    await page.keyboard.press("KeyV");
    await page.waitForFunction(() => [...document.querySelectorAll(".infobar-title")].some((el) => el.textContent === "V works"));

    // 6. Microphone off, also while the row listens for a key: the row stops listening.
    await button(page, "Change push to talk").click();
    const sw = page.getByRole("switch", { name: "Microphone", exact: true });
    await sw.click({ force: true });
    await page.waitForFunction(async () => !(await window.fn8Mock!.readConfig()).audio.microphone);
    await frame(page);
    v = await view(page);
    expect(v.dim && v.buttons.every((b) => b.disabled) && v.mic === "off", `${theme}: Microphone off ${JSON.stringify(v)}`);
    expect(v.buttons[0]?.name === "Change push to talk", `${theme}: Microphone off: still listening ${JSON.stringify(v.buttons)}`);
    expect(v.tip === "Microphone is off, so clips have no voice.", `${theme}: Microphone off tooltip ${v.tip}`);
    await shot(page, theme, "mic-off", null);
    await sw.click({ force: true });
    await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).audio.microphone);

    // 7. Off.
    await button(page, "Push to talk off").click();
    await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).audio.push_to_talk_vk === 0);
    await page.evaluate(() => window.fn8Mock!.mic.send("open", -60));
    await frame(page);
    v = await view(page);
    expect(v.keycap === "Off" && v.mic === "live", `${theme}: Off: keycap ${v.keycap}, Mic level ${v.mic}`);
    await page.close();
    console.log(`talk-check: ${theme}: row, Held, key edges, Same key, Test, Microphone off, Off`);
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
console.log(`talk-check: 0 failures${shots ? `; screenshots in ${SHOTS}` : ""}`);

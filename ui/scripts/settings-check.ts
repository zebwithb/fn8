// Settings > Clip with Resolution and Advanced in headless Edge (WP-U6 acceptance 3).
//
// 1. Advanced off: the section has the rows Length, Limit, Resolution, Profile, Auto copy and
//    the switch Advanced, no advanced row; Limit has 20 MB, 50 MB, Custom; Capture has Max FPS.
// 2. Advanced on: the 7 rows Size, Floor, Max FPS, Audio bitrate, Speed, GPU, Encoder in this
//    order; Limit has 6 values; Speed shows Fast, Balanced, Slow; Capture has no Max FPS.
// 3. Advanced off again: the old rows, and the config keeps the advanced values (only
//    `advanced.enabled` changes).
// 4. The custom limit refuses 51 MB with Advanced off (the field and the config give 50 MB) and
//    accepts 500 MB with Advanced on.
// 5. Settings > Audio: the rows end with Loudness, Balance. Balance is off with its tooltip. A click
//    on Balance sets only `audio.balance`, disables Loudness (its state stays) and changes its
//    tooltip. A second click undoes it. With Source Off and Microphone off, both are disabled.
// 6. Settings > App: Motion below Theme, on by default, and its tokens.
// 7. Settings > App: Preview below Motion (WP-MD3), on by default; off writes `ui.preview` only.
// 8. Settings > Save (WP-MD1): one key recorder listens at a time. `Change` of `Key`, then `Change
//    long key`: only `Long key` listens, `Test` of `Key` shows again, and one press sets only the
//    long key. `Test` of `Key` hides while `Key` listens. The help of `Long length` names the memory.
// No page error and no console error. Run: bun run settings-check. Exit code 1 on a failure.

import { resolve } from "node:path";

import { chromium, type Page } from "playwright-core";
import { createServer } from "vite";

import type { Config } from "../src/lib/types";

const ROOT = resolve(import.meta.dir, "..");
const TIME_LIMIT_MS = 60_000;
const BASIC_ROWS = ["Length", "Limit", "Resolution", "Profile", "Auto copy"];
const ADVANCED_ROWS = ["Size", "Floor", "Max FPS", "Audio bitrate", "Speed", "GPU", "Encoder"];
const BALANCE_TIP = "fn8 makes the game, the voices and the music about equally loud in each saved clip.";
const LOUDNESS_TIP = "fn8 sets each saved clip to a common loudness.";
const LOUDNESS_BALANCED_TIP = "Balance already sets the loudness of each clip.";
const MOTION_TIP = "Short moves when a state changes, and Windows reduced motion turns them off.";
const PREVIEW_TIP = "A card plays its clip muted while the pointer rests on it. Motion off stops it.";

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

const rows = (page: Page) => page.locator(".settings-group .setting-name > span:first-child").allTextContents();
const segments = (page: Page, name: string) => page.getByRole("radiogroup", { name, exact: true }).getByRole("radio").allTextContents();
const config = (page: Page) => page.evaluate(() => window.fn8Mock!.readConfig()) as Promise<Config>;
const advancedSwitch = (page: Page) => page.getByRole("switch", { name: "Advanced" });
/** The tooltip of the row `name` of the open section. */
const tooltip = async (page: Page, name: string) =>
  (await page.locator(".setting", { has: page.locator(".setting-name > span:first-child", { hasText: new RegExp(`^${name}$`) }) }).locator(".tip").textContent())?.trim() ?? "";
/** The config without `audio.balance`, as JSON. */
const withoutBalance = (c: Config) => JSON.stringify({ ...c, audio: { ...c.audio, balance: null } });

/** The rows of Settings > Capture; then back to Settings > Clip. The hash keeps the mock backend and its config. */
async function capturedRows(page: Page): Promise<string[]> {
  await page.evaluate(() => (location.hash = "#/settings/capture"));
  await page.locator(".settings-group[aria-label=Capture] .setting").first().waitFor();
  const found = await rows(page);
  await page.evaluate(() => (location.hash = "#/settings/clip"));
  await page.locator(".settings-group[aria-label=Clip] .setting").first().waitFor();
  return found;
}

/** The limit that Settings > Clip shows: the checked value, or the number in the field of Custom. */
async function shownLimit(page: Page): Promise<string> {
  const checked = (await page.getByRole("radiogroup", { name: "Limit", exact: true }).getByRole("radio", { checked: true }).textContent())?.trim() ?? "";
  return checked === "Custom" ? `${await page.getByRole("spinbutton", { name: "Limit in MB" }).inputValue()} MB` : checked;
}

try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  page.on("console", (msg) => {
    if (msg.type() === "error") failures.push(`console: ${msg.text()}`);
  });
  page.on("pageerror", (err) => failures.push(`page error: ${err.message}`));
  await page.goto(`${base}?theme=dark#/settings/clip`);
  await page.locator(".setting").first().waitFor();

  // 1. Advanced off.
  expect(JSON.stringify(await rows(page)) === JSON.stringify(BASIC_ROWS), `Advanced off: rows ${JSON.stringify(await rows(page))}`);
  expect((await advancedSwitch(page).isChecked()) === false, "Advanced is on at the start");
  expect(JSON.stringify(await segments(page, "Limit")) === JSON.stringify(["20 MB", "50 MB", "Custom"]), `Advanced off: Limit ${JSON.stringify(await segments(page, "Limit"))}`);
  expect(JSON.stringify(await segments(page, "Resolution")) === JSON.stringify(["Auto", "720p", "1080p", "1440p", "4K"]), "the values of Resolution");
  const lengthBtn = page.getByRole("button", { name: "Length", exact: true });
  await lengthBtn.click();
  const lengthItems = (await page.getByRole("menu", { name: "Length", exact: true }).getByRole("menuitemradio").allTextContents()).map((s) => s.trim());
  expect(
    JSON.stringify(lengthItems) === JSON.stringify(["15 s", "30 s", "45 s", "60 s", "90 s", "2 min", "3 min", "4 min", "5 min"]),
    `Length options: ${JSON.stringify(lengthItems)}`,
  );
  await page.getByRole("menu", { name: "Length", exact: true }).getByRole("menuitemradio", { name: "5 min" }).click();
  await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).clip.seconds === 300);
  expect((await lengthBtn.textContent())?.trim() === "5 min", `Length shows ${(await lengthBtn.textContent())?.trim()}, expected 5 min`);
  await page.getByRole("menu", { name: "Length", exact: true }).waitFor({ state: "detached" });
  await lengthBtn.click();
  await page.getByRole("menu", { name: "Length", exact: true }).getByRole("menuitemradio", { name: "30 s" }).click();
  await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).clip.seconds === 30);
  await page.getByRole("menu", { name: "Length", exact: true }).waitFor({ state: "detached" });
  const before = await config(page);

  // 4a. 51 MB with Advanced off: the field goes back to 50 MB.
  await page.getByRole("radiogroup", { name: "Limit", exact: true }).getByRole("radio", { name: "Custom" }).click();
  const field = page.getByRole("spinbutton", { name: "Limit in MB" });
  await field.fill("51");
  await field.press("Tab");
  await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).clip.limit_bytes === 50_000_000);
  expect((await field.inputValue()) === "50", `the field shows ${await field.inputValue()} after 51 MB with Advanced off, expected 50`);
  expect((await capturedRows(page)).includes("Max FPS"), "Advanced off: Capture has no Max FPS");

  // 2. Advanced on.
  await advancedSwitch(page).check({ force: true });
  await page.locator(".setting-name", { hasText: "Encoder" }).waitFor();
  expect(JSON.stringify(await rows(page)) === JSON.stringify([...BASIC_ROWS, ...ADVANCED_ROWS]), `Advanced on: rows ${JSON.stringify(await rows(page))}`);
  expect(
    JSON.stringify(await segments(page, "Limit")) === JSON.stringify(["20 MB", "50 MB", "100 MB", "500 MB", "1 GB", "Custom"]),
    `Advanced on: Limit ${JSON.stringify(await segments(page, "Limit"))}`,
  );
  expect(JSON.stringify(await segments(page, "Speed")) === JSON.stringify(["Fast", "Balanced", "Slow"]), `Speed ${JSON.stringify(await segments(page, "Speed"))}`);
  expect(!(await capturedRows(page)).includes("Max FPS"), "Advanced on: Capture still has Max FPS");
  // 4b. 500 MB with Advanced on, then Speed Slow and Size Quality.
  await page.getByRole("radiogroup", { name: "Limit", exact: true }).getByRole("radio", { name: "Custom" }).click();
  await page.getByRole("spinbutton", { name: "Limit in MB" }).fill("500");
  await page.getByRole("spinbutton", { name: "Limit in MB" }).press("Tab");
  await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).clip.limit_bytes === 500_000_000);
  await page.getByRole("radiogroup", { name: "Speed", exact: true }).getByRole("radio", { name: "Slow" }).click();
  await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).advanced.encoder_speed === "slow");
  await page.getByRole("radiogroup", { name: "Size", exact: true }).getByRole("radio", { name: "Quality" }).click();
  await page.locator(".setting-control", { hasText: "No limit" }).waitFor();
  expect((await page.getByRole("radiogroup", { name: "Floor", exact: true }).getAttribute("aria-disabled")) === "true", "Floor applies with Size Quality");
  const on = await config(page);

  // 3. Advanced off again: the old rows; the advanced values stay in the config.
  await advancedSwitch(page).uncheck({ force: true });
  await page.locator(".setting-name", { hasText: "Encoder" }).waitFor({ state: "detached" });
  expect(JSON.stringify(await rows(page)) === JSON.stringify(BASIC_ROWS), `Advanced off again: rows ${JSON.stringify(await rows(page))}`);
  expect(JSON.stringify(await segments(page, "Limit")) === JSON.stringify(["20 MB", "50 MB", "Custom"]), "Advanced off again: Limit has the large values");
  expect((await shownLimit(page)) === "50 MB", `Advanced off again: the limit shows ${await shownLimit(page)}, expected the limit in effect, 50 MB`);
  const off = await config(page);
  expect(JSON.stringify({ ...off.advanced, enabled: true }) === JSON.stringify(on.advanced), "Advanced off changed an advanced value");
  expect(off.clip.limit_bytes === 500_000_000, "Advanced off changed the stored limit");
  expect(JSON.stringify(off.audio) === JSON.stringify(before.audio), "the audio settings changed");
  expect((await capturedRows(page)).includes("Max FPS"), "Advanced off again: Capture has no Max FPS");
  console.log(`settings-check: Advanced off ${BASIC_ROWS.length} rows, on ${BASIC_ROWS.length + ADVANCED_ROWS.length} rows, 51 MB refused, Speed Fast Balanced Slow`);

  // 5. Settings > Audio: the switch Balance.
  await page.evaluate(() => (location.hash = "#/settings/audio"));
  await page.locator(".settings-group[aria-label=Audio] .setting").first().waitFor();
  const audioRows = await rows(page);
  expect(JSON.stringify(audioRows.slice(-2)) === JSON.stringify(["Loudness", "Balance"]), `Audio: rows ${JSON.stringify(audioRows)}`);
  const balance = page.getByRole("switch", { name: "Balance", exact: true });
  const loudness = page.getByRole("switch", { name: "Loudness", exact: true });
  expect((await balance.isChecked()) === false, "Balance is on in the mock settings");
  expect((await tooltip(page, "Balance")) === BALANCE_TIP, `Balance tooltip: ${await tooltip(page, "Balance")}`);
  expect((await tooltip(page, "Loudness")) === LOUDNESS_TIP, `Loudness tooltip: ${await tooltip(page, "Loudness")}`);
  const loudnessOn = await loudness.isChecked();
  const beforeBalance = await config(page);
  await balance.check({ force: true });
  await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).audio.balance === true);
  const balanced = await config(page);
  expect(withoutBalance(balanced) === withoutBalance(beforeBalance), "Balance on changed another value");
  expect(await loudness.isDisabled(), "Balance on: Loudness is enabled");
  expect((await loudness.isChecked()) === loudnessOn, "Balance on: Loudness changed its state");
  expect((await tooltip(page, "Loudness")) === LOUDNESS_BALANCED_TIP, `Balance on: Loudness tooltip ${await tooltip(page, "Loudness")}`);
  await balance.uncheck({ force: true });
  await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).audio.balance === false);
  expect(JSON.stringify(await config(page)) === JSON.stringify(beforeBalance), "Balance off: the config differs from before");
  expect(!(await loudness.isDisabled()), "Balance off: Loudness is disabled");
  expect((await loudness.isChecked()) === loudnessOn, "Balance off: Loudness changed its state");
  expect((await tooltip(page, "Loudness")) === LOUDNESS_TIP, `Balance off: Loudness tooltip ${await tooltip(page, "Loudness")}`);
  // 5e. Source Off and Microphone off: Balance and Loudness are disabled.
  await page.getByRole("radiogroup", { name: "Source", exact: true }).getByRole("radio", { name: "Off" }).click();
  await page.getByRole("switch", { name: "Microphone", exact: true }).uncheck({ force: true });
  await page.waitForFunction(async () => {
    const audio = (await window.fn8Mock!.readConfig()).audio;
    return audio.source === "off" && !audio.microphone;
  });
  expect(await balance.isDisabled(), "audio off: Balance is enabled");
  expect(await loudness.isDisabled(), "audio off: Loudness is enabled");
  console.log(`settings-check: Audio ${audioRows.length} rows, Balance on and off, audio off disables Balance and Loudness`);

  // 6. Settings > App: the switch Motion below Theme.
  await page.evaluate(() => (location.hash = "#/settings/app"));
  await page.locator(".settings-group[aria-label=App] .setting").first().waitFor();
  const appRows = await rows(page);
  const themeIdx = appRows.indexOf("Theme");
  expect(themeIdx >= 0 && appRows[themeIdx + 1] === "Motion", `App: expected Motion directly below Theme, got ${JSON.stringify(appRows)}`);
  const motionSwitch = page.getByRole("switch", { name: "Motion", exact: true });
  expect((await motionSwitch.isChecked()) === true, "Motion is off by default");
  expect((await tooltip(page, "Motion")) === MOTION_TIP, `Motion tooltip: ${await tooltip(page, "Motion")}`);
  expect((await page.evaluate(() => document.documentElement.dataset.motion)) === "on", "data-motion is not 'on' by default");
  await motionSwitch.uncheck({ force: true });
  await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).ui.motion === false);
  expect((await page.evaluate(() => document.documentElement.dataset.motion)) === "off", "Motion off did not set data-motion='off'");
  expect((await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--dur-screen").trim())) === "0ms", "Motion off did not zero --dur-screen");
  await motionSwitch.check({ force: true });
  await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).ui.motion === true);
  expect((await page.evaluate(() => document.documentElement.dataset.motion)) === "on", "Motion on did not restore data-motion='on'");
  expect((await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--dur-screen").trim())) === "180ms", "Motion on did not restore --dur-screen=180ms");
  console.log(`settings-check: App ${appRows.length} rows, Motion below Theme, off/on updates data-motion and tokens immediately`);

  // 7. Settings > App: the switch Preview below Motion (WP-MD3).
  expect(appRows[appRows.indexOf("Motion") + 1] === "Preview", `App: expected Preview directly below Motion, got ${JSON.stringify(appRows)}`);
  const previewSwitch = page.getByRole("switch", { name: "Preview", exact: true });
  expect((await previewSwitch.isChecked()) === true, "Preview is off by default");
  expect((await tooltip(page, "Preview")) === PREVIEW_TIP, `Preview tooltip: ${await tooltip(page, "Preview")}`);
  const beforePreview = await page.evaluate(() => window.fn8Mock!.readConfig());
  await previewSwitch.uncheck({ force: true });
  await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).ui.preview === false);
  const afterPreview = await page.evaluate(() => window.fn8Mock!.readConfig());
  expect(JSON.stringify({ ...afterPreview, ui: { ...afterPreview.ui, preview: true } }) === JSON.stringify(beforePreview), "Preview off changed another key of the config");
  await previewSwitch.check({ force: true });
  await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).ui.preview === true);
  console.log("settings-check: App, Preview below Motion, on by default, off and on write only ui.preview");

  // 8. Settings > Save: one listening key recorder.
  await page.evaluate(() => (location.hash = "#/settings/save"));
  await page.locator(".settings-group[aria-label=Save] .setting").first().waitFor();
  const saveTest = page.getByRole("button", { name: "Test", exact: true });
  const cancels = page.getByRole("button", { name: /^Cancel/ });
  await page.getByRole("button", { name: "Change", exact: true }).click();
  expect((await cancels.count()) === 1, `Key listens: ${await cancels.count()} Cancel buttons`);
  expect((await saveTest.count()) === 0, "Key listens: its Test button shows");
  await page.getByRole("button", { name: "Change long key" }).click();
  expect((await cancels.count()) === 1, `Long key listens: ${await cancels.count()} Cancel buttons`);
  expect((await page.getByRole("button", { name: "Cancel long key" }).count()) === 1, "Long key does not listen");
  expect((await saveTest.count()) === 1, "Key stopped: its Test button is gone");
  const keysBefore = (await config(page)).hotkey;
  await page.keyboard.press("Control+F9");
  await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).hotkey.long_vk === 0x78);
  const keysAfter = (await config(page)).hotkey;
  expect(keysAfter.save_vk === keysBefore.save_vk && keysAfter.save_mods === keysBefore.save_mods, `the press also changed the save key: ${JSON.stringify(keysAfter)}`);
  expect(keysAfter.long_mods === 1, `long key mods ${keysAfter.long_mods}, not Ctrl`);
  expect((await cancels.count()) === 0, "a recorder still listens after the press");
  const memoryTip = await tooltip(page, "Long length");
  expect(/^About \d+ MB of memory at 2 min\./.test(memoryTip), `Long length tooltip: ${memoryTip}`);
  console.log(`settings-check: Save, one key recorder at a time, Ctrl+F9 set only the long key, "${memoryTip.split(".")[0]}"`);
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
console.log("settings-check: 0 failures");

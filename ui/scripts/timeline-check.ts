// The editor timeline in headless Edge (WP-U2F acceptance 2, WP-U3, WP-U9, WP-U12).
//
// 1. Drag the playhead by its line (in the filmstrip, below the square) from
//    0:05 to 0:10. The playhead must end within 1 frame of 0:10, and the start
//    and end handles must not move.
// 2. Remove a split with Delete on the focused split line, and with S when
//    the playhead is on the split.
// 3. A drag of a split moves it (design/v2/spec.md section 6.9 rule 7): from
//    0:10 to 0:20 within 1 frame.
// 4. The lanes of the subtitles (design/v2/spec.md sections 18.6, 18.9, 22.5 and
//    22.7) of the clip of the mockups: U opens the workspace; a click on a bar
//    selects its line and moves the playhead to its start; the end of the
//    selected bar takes Left (0.1 s) and a drag, and stops at the next line of
//    its speaker; a drag of the bar stops at the lines of its speaker around it;
//    the keys Enter, Shift+Enter, J and X work, and Ctrl+Z undoes each step. The
//    handles of the clip do not move.
// 5. The highlights lane (design/v2/spec.md section 20.7) of the clip `3 KILLS`
//    of the mockups: 3 marks, each at its time within 2 px; a click on a mark
//    moves the playhead to it; N and Shift+N go to the next and the previous
//    mark; each line runs from the lane to the bottom edge of the video row.
//    The handles of the clip do not move.
// 6. The workspace of the clip `Team wipe` (design/v2/spec.md section 22): 7
//    speaker lanes; the folded workspace is 252 px high at most and the player
//    160 px high at least at 1280 x 800; a lane folds and unfolds; with the
//    video, the sound lanes and 3 speaker lanes unfolded, the player keeps
//    160 px; the keys 1 to 7, U, J, X, Shift+Enter, H, Shift+H and Ctrl+Z.
//
// The mock video is 8 s long, but the clips are 60 s and 30 s. The page gets a
// video element with the clip length and no real seeking, so that the
// playhead can reach 0:10. Run: bun run timeline-check. Exit code 1 on a failure.

import { resolve } from "node:path";

import { chromium } from "playwright-core";
import { createServer } from "vite";

const ROOT = resolve(import.meta.dir, "..");
const TIME_LIMIT_MS = 240_000;
const MALENIA = "#/editor/" + encodeURIComponent("C:\\Users\\Sam\\Videos\\fn8\\Elden Ring\\Elden Ring 2026-12-03 23-05-41.mp4");
const CLUTCH = "#/editor/" + encodeURIComponent("C:\\Users\\Sam\\Videos\\fn8\\Valorant\\Valorant 2026-12-04 21-30-33.mp4");
const THREE_KILLS = "#/editor/" + encodeURIComponent("C:\\Users\\Sam\\Videos\\fn8\\Highlights\\Valorant 2026-12-04 21-41-33.mp4");
const TEAM_WIPE = "#/editor/" + encodeURIComponent("C:\\Users\\Sam\\Videos\\fn8\\Overwatch 2\\Overwatch 2 2026-12-05 21-14-08.mp4");
const DURATION_MS = 60_000;
const FRAME_MS = 1000 / 60;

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
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  await page.addInitScript((durationS: number) => {
    const times = new WeakMap<HTMLMediaElement, number>();
    Object.defineProperty(HTMLMediaElement.prototype, "duration", { get: () => durationS });
    Object.defineProperty(HTMLMediaElement.prototype, "currentTime", {
      get(this: HTMLMediaElement) {
        return times.get(this) ?? 0;
      },
      set(this: HTMLMediaElement, value: number) {
        times.set(this, value);
      },
    });
  }, DURATION_MS / 1000);
  await page.goto(`${base}?theme=dark${MALENIA}`);
  await page.locator(".size-meter").waitFor();

  const playheadMs = () =>
    page.locator(".playhead-grab").evaluate((element, duration) => {
      const over = element.parentElement!.getBoundingClientRect();
      const line = element.querySelector(".playhead")!.getBoundingClientRect();
      return ((line.left + line.width / 2 - over.left) / over.width) * duration;
    }, DURATION_MS);
  const handles = () =>
    Promise.all(["Clip start", "Clip end"].map((name) => page.getByRole("slider", { name }).getAttribute("aria-valuenow")));

  // 1. The drag by the line.
  for (let i = 0; i < 5; i += 1) await page.keyboard.press("ArrowRight");
  expect(Math.abs((await playheadMs()) - 5_000) <= FRAME_MS, `playhead before the drag: ${await playheadMs()} ms, expected 5000`);
  const before = await handles();
  const timeline = (await page.locator(".tl-over").boundingBox())!;
  const strip = (await page.locator(".filmstrip").boundingBox())!;
  const grab = (await page.locator(".playhead-grab").boundingBox())!;
  expect(grab.width >= 9, `playhead hit area is ${grab.width} px wide, expected 9 or more`);
  expect(grab.y <= strip.y && grab.y + grab.height >= strip.y + strip.height - 1, "playhead hit area does not cover the filmstrip");
  const lineX = grab.x + grab.width / 2 + 3;
  const lineY = strip.y + strip.height * 0.75;
  await page.mouse.move(lineX, lineY);
  const cursor = await page.evaluate(([x, y]) => getComputedStyle(document.elementFromPoint(x, y)!).cursor, [lineX, lineY]);
  expect(cursor === "ew-resize", `cursor on the playhead line: ${cursor}`);
  await page.mouse.down();
  const targetX = timeline.x + (10_000 / DURATION_MS) * timeline.width;
  const startX = timeline.x + (5_000 / DURATION_MS) * timeline.width;
  await page.mouse.move(lineX + (targetX - startX), lineY, { steps: 10 });
  await page.mouse.up();
  const after = await playheadMs();
  expect(Math.abs(after - 10_000) <= FRAME_MS, `playhead after the drag: ${after} ms, expected 10000 within ${FRAME_MS.toFixed(1)} ms`);
  expect(JSON.stringify(await handles()) === JSON.stringify(before), `handles moved: ${before} to ${await handles()}`);

  // 2. Delete on a focused split, then S on a split.
  await page.keyboard.press("s");
  const split = page.locator(".split").first();
  const label = (await split.count()) === 1 ? await split.getAttribute("aria-label") : null;
  expect(label === "Remove split 0:10.0", `split label after S at 0:10: ${label}`);
  await split.focus();
  await page.keyboard.press("Delete");
  expect((await page.locator(".split").count()) === 0, "Delete did not remove the focused split");
  expect(page.url().includes("editor"), "Delete on a split left the editor");
  await page.keyboard.press("s");
  expect((await page.locator(".tools button", { hasText: "Join" }).count()) === 1, "the Split button does not read Join on a split");
  await page.keyboard.press("s");
  expect((await page.locator(".split").count()) === 0, "S on a split did not remove it");

  // 3. The drag of a split.
  await page.keyboard.press("s");
  // The playhead leaves the split, so the pointer takes the split and not the playhead.
  for (let i = 0; i < 3; i += 1) await page.keyboard.press("ArrowRight");
  const line = (await page.locator(".split").boundingBox())!;
  const lineMid = line.x + line.width / 2;
  await page.mouse.move(lineMid, strip.y + strip.height / 2);
  await page.mouse.down();
  await page.mouse.move(lineMid + (10_000 / DURATION_MS) * timeline.width, strip.y + strip.height / 2, { steps: 10 });
  await page.mouse.up();
  const moved = await page.locator(".split").getAttribute("aria-label");
  expect(moved === "Remove split 0:20.0", `split after the drag from 0:10 by 10 s: ${moved}`);
  console.log(`drag 5000 -> ${after.toFixed(1)} ms (limit 10000 +/- ${FRAME_MS.toFixed(1)}), hit area ${grab.width} px, handles ${before.join("/")}, split 0:10 -> ${moved}`);
  await page.close();

  // 4. The subtitle lane of the clip of the mockups (10 lines; line 4 is 0:09.0 to 0:10.8, line 5 starts at 0:12.3).
  const subs = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  await subs.addInitScript((durationS: number) => {
    const times = new WeakMap<HTMLMediaElement, number>();
    Object.defineProperty(HTMLMediaElement.prototype, "duration", { get: () => durationS });
    Object.defineProperty(HTMLMediaElement.prototype, "currentTime", {
      get(this: HTMLMediaElement) {
        return times.get(this) ?? 0;
      },
      set(this: HTMLMediaElement, value: number) {
        times.set(this, value);
      },
    });
  }, 30);
  await subs.goto(`${base}?theme=dark&mock=subtitles${CLUTCH}`);
  await subs.locator(".tl-row--subs").waitFor();
  const clipHandles = () => Promise.all(["Clip start", "Clip end"].map((name) => subs.getByRole("slider", { name }).getAttribute("aria-valuenow")));
  const handlesBefore = await clipHandles();
  const bars = subs.locator(".sub-bar");
  const lineCount = () => bars.count();
  const subsPlayhead = () =>
    subs.locator(".playhead-grab").evaluate((element) => {
      const over = element.parentElement!.getBoundingClientRect();
      const line = element.querySelector(".playhead")!.getBoundingClientRect();
      return ((line.left + line.width / 2 - over.left) / over.width) * 30_000;
    });
  const endOf = async () => Number(await subs.getByRole("slider", { name: "Line end" }).getAttribute("aria-valuenow")) * 1000;
  const startOf = async () => Number(await subs.getByRole("slider", { name: "Line start" }).getAttribute("aria-valuenow")) * 1000;
  /** A change of the speakers goes through the backend: wait until `count` lines show. */
  const linesAre = (count: number) => subs.waitForFunction((n) => document.querySelectorAll(".sub-bar").length === n, count, { timeout: 2_000 }).catch(() => undefined);
  expect((await lineCount()) === 10, `the lane has ${await lineCount()} bars, expected 10`);
  await subs.keyboard.press("u");
  expect((await subs.locator(".panel").getAttribute("aria-label")) === "Subtitles", "U did not show the tab Subtitles");
  await subs.locator(".timeline--workspace").waitFor();
  // In the workspace, line 4 (0:09.0 to 0:10.8) is a line of the owner (Mic); the next line of the owner is line 6 (0:18.8), the one before is line 2 (ends at 0:05.4).
  const four = subs.locator('.sub-bar[data-line="4"]');
  await four.click();
  expect(Math.abs((await subsPlayhead()) - 9_000) <= FRAME_MS, `a click on line 4 put the playhead at ${await subsPlayhead()} ms, expected 9000`);
  expect((await subs.locator('.sub-row[aria-selected="true"]').getAttribute("data-line")) === "4", "the list does not select line 4");
  // The end of the selected bar: Left takes 0.1 s, a drag far to the right stops at the next line of the same speaker.
  const end = subs.getByRole("slider", { name: "Line end" });
  await end.focus();
  await subs.keyboard.press("ArrowLeft");
  expect((await endOf()) === 10_700, `Left on the end of line 4: ${await endOf()} ms, expected 10700`);
  const lane = (await subs.locator('.tl-row--speaker[data-speaker="1"] .tl-body').boundingBox())!;
  const endBox = (await end.boundingBox())!;
  await subs.mouse.move(endBox.x + endBox.width / 2, endBox.y + endBox.height / 2);
  await subs.mouse.down();
  await subs.mouse.move(endBox.x + lane.width * 0.4, endBox.y + endBox.height / 2, { steps: 8 });
  await subs.mouse.up();
  expect((await endOf()) === 18_800, `a drag of the end of line 4 past line 6 of the same speaker: ${await endOf()} ms, expected 18800`);
  // A drag of the bar to the left stops at the end of line 2 of the same speaker (0:05.4), across line 3 of a different speaker.
  const barBox = (await four.boundingBox())!;
  await subs.mouse.move(barBox.x + barBox.width / 2, barBox.y + barBox.height / 2);
  await subs.mouse.down();
  await subs.mouse.move(barBox.x + barBox.width / 2 - lane.width * 0.3, barBox.y + barBox.height / 2, { steps: 8 });
  await subs.mouse.up();
  expect((await startOf()) === 5_400, `a drag of line 4 past line 2: start ${await startOf()} ms, expected 5400`);
  await subs.keyboard.press("Control+z");
  await subs.keyboard.press("Control+z");
  await subs.keyboard.press("Control+z");
  expect((await startOf()) === 9_000 && (await endOf()) === 10_800, `3 Undo: line 4 is ${await startOf()} to ${await endOf()} ms, expected 9000 to 10800`);
  // J joins line 4 with line 6 (the next line of the owner), X removes the selected line, Ctrl+Z brings each back.
  await subs.locator("body").evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await subs.keyboard.press("j");
  expect((await lineCount()) === 9, `J: ${await lineCount()} lines, expected 9`);
  await subs.keyboard.press("Control+z");
  await subs.keyboard.press("x");
  expect((await lineCount()) === 9, `X: ${await lineCount()} lines, expected 9`);
  expect(subs.url().includes("editor"), "X left the editor");
  await subs.keyboard.press("Control+z");
  expect((await lineCount()) === 10, `Undo of X: ${await lineCount()} lines, expected 10`);
  // Shift+Enter splits line 4 at the playhead when it is between 2 words: 0:09.5, before `he` (0:09.7).
  await four.click();
  for (let i = 0; i < 30; i += 1) await subs.keyboard.press(".");
  await subs.keyboard.press("Shift+Enter");
  await linesAre(11);
  expect((await lineCount()) === 11, `Shift+Enter at 0:09.5: ${await lineCount()} lines, expected 11`);
  // Enter starts the typing in the selected line, and Enter ends it.
  await subs.keyboard.press("Enter");
  const typing = await subs.getByRole("textbox", { name: /^Words of line/ }).count();
  expect(typing === 1, `Enter did not start the typing (${typing} fields)`);
  await subs.keyboard.press("Enter");
  expect((await subs.getByRole("textbox", { name: /^Words of line/ }).count()) === 0, "Enter did not end the typing");
  expect(JSON.stringify(await clipHandles()) === JSON.stringify(handlesBefore), `the subtitle lane moved the clip handles: ${handlesBefore} to ${await clipHandles()}`);
  console.log(`subtitles: 10 bars, line 4 end Left -> 10700, drag -> 18800, move -> 5400, J/X/Undo/Shift+Enter/Enter ok`);
  await subs.close();

  // 6. The workspace of the clip `Team wipe` of the mockups of section 22: 7 speaker lanes, the heights at 1280 x 800, a
  // fold and an unfold, the player that keeps 160 px, the keys 1 to 7, U, J, X, Shift+Enter, H, Shift+H and Ctrl+Z.
  const team = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  await team.addInitScript((durationS: number) => {
    const times = new WeakMap<HTMLMediaElement, number>();
    Object.defineProperty(HTMLMediaElement.prototype, "duration", { get: () => durationS });
    Object.defineProperty(HTMLMediaElement.prototype, "currentTime", {
      get(this: HTMLMediaElement) {
        return times.get(this) ?? 0;
      },
      set(this: HTMLMediaElement, value: number) {
        times.set(this, value);
      },
    });
  }, 30);
  await team.goto(`${base}?theme=dark&mock=speakers${TEAM_WIPE}`);
  await team.locator(".tl-row--subs").waitFor();
  const height = async (selector: string) => (await team.locator(selector).first().boundingBox())?.height ?? 0;
  const selectedSpeaker = () => team.locator('.sub-row[aria-selected="true"]').getAttribute("data-speaker");
  const teamLines = () => team.locator(".sub-bar").count();
  const until = (test: () => boolean | Promise<boolean>) => team.waitForFunction(test, null, { timeout: 2_000 }).catch(() => undefined);
  await team.keyboard.press("u");
  await team.locator(".timeline--workspace").waitFor();
  const lanes = await team.locator(".tl-row--speaker").count();
  expect(lanes === 7, `the workspace has ${lanes} speaker lanes, expected 7`);
  expect((await team.locator(".statusbar-mode").textContent())?.trim() === "Subtitles", "the status bar does not say Subtitles in the workspace");
  const folded = await height(".timeline--workspace");
  const playerFolded = await height(".player");
  expect(folded <= 252, `the folded workspace with 7 speakers is ${folded} px high, the limit is 252 px`);
  expect(playerFolded >= 160, `the player is ${playerFolded} px high with 7 folded lanes, the limit is 160 px`);
  // A fold button: the lane of Mira is 44 px unfolded and 24 px folded again.
  await team.getByRole("button", { name: "Unfold Mira" }).click();
  expect(Math.abs((await height('.tl-row--speaker[data-speaker="2"]')) - 44) <= 1, `an unfolded lane is ${await height('.tl-row--speaker[data-speaker="2"]')} px high, expected 44`);
  await team.getByRole("button", { name: "Fold Mira" }).click();
  expect(Math.abs((await height('.tl-row--speaker[data-speaker="2"]')) - 24) <= 1, `a folded lane is ${await height('.tl-row--speaker[data-speaker="2"]')} px high, expected 24`);
  // The video and the sound lanes and 3 speaker lanes unfolded: fn8 folds the lane that the user unfolded first until the player has 160 px.
  await team.getByRole("button", { name: "Unfold video and sound" }).click();
  for (const name of ["Mira", "Jonas", "Speaker 4"]) await team.getByRole("button", { name: `Unfold ${name}` }).click();
  await team.waitForTimeout(100);
  const playerUnfolded = await height(".player");
  const open = await team.locator(".tl-row--speaker.is-unfolded").count();
  expect(playerUnfolded >= 160, `the player is ${playerUnfolded} px high with the video, the sound lanes and ${open} speaker lanes unfolded, the limit is 160 px`);
  expect(open < 3 && (await team.getByRole("button", { name: "Unfold Mira" }).count()) === 1, `the first unfolded lane (Mira) did not fold for the player (${open} lanes unfolded)`);
  await team.getByRole("button", { name: "Fold video and sound" }).click();
  for (const button of await team.getByRole("button", { name: /^Fold / }).all()) await button.click();
  // The keys 1 to 7: line 7 of Mira goes to each speaker, and Ctrl+Z brings it back to Mira each time.
  await team.locator('.sub-row[data-line="7"]').click();
  await team.locator("body").evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  for (const key of ["1", "3", "4", "5", "6", "7"]) {
    await team.keyboard.press(key);
    await until(async () => document.querySelector('.sub-row[aria-selected="true"]')?.getAttribute("data-speaker") !== "2");
    const moved = await selectedSpeaker();
    expect(moved === key, `the key ${key} moved the selected line to speaker ${moved}`);
    await team.keyboard.press("Control+z");
    await until(() => document.querySelector('.sub-row[aria-selected="true"]')?.getAttribute("data-speaker") === "2");
    if ((await selectedSpeaker()) !== "2") {
      expect(false, `Ctrl+Z after the key ${key}: the selected line is a line of speaker ${await selectedSpeaker()}, expected 2`);
      await team.locator('.sub-row[data-line="7"]').click();
    }
  }
  await team.keyboard.press("2");
  expect((await selectedSpeaker()) === "2", "the key of the own speaker moved the line");
  // U leaves the workspace, and U opens it again.
  await team.keyboard.press("u");
  expect((await team.locator(".timeline--workspace").count()) === 0 && (await team.locator(".tl-row--subs").count()) === 1, "U did not leave the workspace");
  await team.keyboard.press("u");
  await team.locator(".timeline--workspace").waitFor();
  // J joins line 2 of Mira with her next line (line 7), across the lines of other speakers. X removes a line. Ctrl+Z brings each back.
  await team.locator('.sub-row[data-line="1"]').click();
  await team.locator("body").evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await team.keyboard.press("j");
  expect((await teamLines()) === 21, `J: ${await teamLines()} lines, expected 21`);
  await team.keyboard.press("Control+z");
  await team.keyboard.press("x");
  expect((await teamLines()) === 21, `X: ${await teamLines()} lines, expected 21`);
  await team.keyboard.press("Control+z");
  expect((await teamLines()) === 22, `Undo of X: ${await teamLines()} lines, expected 22`);
  // Shift+Enter splits line 7 at 0:09.2, before the word that starts at 0:09.3; both lines keep the speaker.
  await team.locator('.sub-row[data-line="7"]').click();
  await team.locator("body").evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  // The click puts the playhead at the start of line 7 (0:08.6): 36 frames to 0:09.2.
  for (let i = 0; i < 36; i += 1) await team.keyboard.press(".");
  await team.keyboard.press("Shift+Enter");
  await until(() => document.querySelectorAll(".sub-bar").length === 23);
  expect((await teamLines()) === 23, `Shift+Enter at 0:09.2: ${await teamLines()} lines, expected 23`);
  expect((await team.locator('.tl-row--speaker[data-speaker="2"] .sub-bar').count()) === 5, "the 2 lines of a split do not keep the speaker");
  await team.keyboard.press("Control+z");
  await until(() => document.querySelectorAll(".sub-bar").length === 22);
  expect((await teamLines()) === 22, `Undo of Shift+Enter: ${await teamLines()} lines, expected 22`);
  // H hides the speaker of the selected line, Shift+H shows only it, a second Shift+H shows each speaker.
  await team.locator('.sub-row[data-line="7"]').click();
  await team.locator("body").evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await team.keyboard.press("h");
  await until(() => document.querySelector('.tl-row--speaker[data-speaker="2"]')?.classList.contains("is-hidden") === true);
  expect((await team.locator(".tl-row--speaker.is-hidden").count()) === 1, "H did not hide the speaker of the line");
  await team.keyboard.press("h");
  await team.keyboard.press("Shift+H");
  await until(() => document.querySelectorAll(".tl-row--speaker.is-hidden").length === 6);
  expect((await team.locator(".tl-row--speaker.is-hidden").count()) === 6, `Shift+H: ${await team.locator(".tl-row--speaker.is-hidden").count()} hidden speakers, expected 6`);
  await team.keyboard.press("Shift+H");
  await until(() => document.querySelectorAll(".tl-row--speaker.is-hidden").length === 0);
  expect((await team.locator(".tl-row--speaker.is-hidden").count()) === 0, "a second Shift+H did not show each speaker");
  console.log(
    `speakers: 7 lanes, folded workspace ${folded} px (limit 252), player ${playerFolded} px folded and ${playerUnfolded} px unfolded (limit 160), keys 1-7, U, J, X, Shift+Enter, H, Shift+H, Ctrl+Z ok`,
  );
  await team.close();

  // 5. The highlights lane of the clip `3 KILLS` (kills at 0:19.0, 0:22.4 and 0:26.0 of 0:30).
  const marks = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  await marks.addInitScript((durationS: number) => {
    const times = new WeakMap<HTMLMediaElement, number>();
    Object.defineProperty(HTMLMediaElement.prototype, "duration", { get: () => durationS });
    Object.defineProperty(HTMLMediaElement.prototype, "currentTime", {
      get(this: HTMLMediaElement) {
        return times.get(this) ?? 0;
      },
      set(this: HTMLMediaElement, value: number) {
        times.set(this, value);
      },
    });
  }, 30);
  await marks.goto(`${base}?theme=dark&mock=highlights${THREE_KILLS}`);
  await marks.locator(".tl-row--highlights .highlight-mark").first().waitFor();
  const markHandles = () => Promise.all(["Clip start", "Clip end"].map((name) => marks.getByRole("slider", { name }).getAttribute("aria-valuenow")));
  const handlesFirst = await markHandles();
  const markPlayhead = () =>
    marks.locator(".playhead-grab").evaluate((element) => {
      const over = element.parentElement!.getBoundingClientRect();
      const line = element.querySelector(".playhead")!.getBoundingClientRect();
      return ((line.left + line.width / 2 - over.left) / over.width) * 30_000;
    });
  const buttons = marks.locator(".highlight-mark");
  const names = await buttons.evaluateAll((all) => all.map((mark) => mark.getAttribute("aria-label")));
  expect(JSON.stringify(names) === JSON.stringify(["Kill at 0:19.0", "Kill at 0:22.4", "Kill at 0:26.0"]), `the marks are ${names.join(", ")}`);
  const body = (await marks.locator(".tl-row--highlights .tl-body").boundingBox())!;
  const video = (await marks.locator(".filmstrip").boundingBox())!;
  const lines = marks.locator(".tl-over .highlight-line");
  expect((await lines.count()) === 3, `${await lines.count()} lines to the video, expected 3`);
  for (const [index, ms] of [19_000, 22_400, 26_000].entries()) {
    const icon = (await buttons.nth(index).locator("svg").boundingBox())!;
    const off = icon.x + icon.width / 2 - (body.x + (ms / 30_000) * body.width);
    expect(Math.abs(off) <= 2, `the mark at ${ms} ms is ${off.toFixed(1)} px from its time, the limit is 2 px`);
    const line = (await lines.nth(index).boundingBox())!;
    expect(Math.abs(line.y + line.height - (video.y + video.height)) <= 2, `the line of the mark at ${ms} ms ends ${(line.y + line.height - video.y - video.height).toFixed(1)} px from the bottom of the video`);
    expect(line.y <= body.y + body.height + 2, `the line of the mark at ${ms} ms starts below the lane`);
  }
  await buttons.nth(1).click();
  expect(Math.abs((await markPlayhead()) - 22_400) <= FRAME_MS, `a click on the mark at 0:22.4 put the playhead at ${await markPlayhead()} ms`);
  await marks.locator("body").evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await marks.keyboard.press("n");
  expect(Math.abs((await markPlayhead()) - 26_000) <= FRAME_MS, `N from 0:22.4 put the playhead at ${await markPlayhead()} ms, expected 26000`);
  await marks.keyboard.press("Shift+N");
  await marks.keyboard.press("Shift+N");
  expect(Math.abs((await markPlayhead()) - 19_000) <= FRAME_MS, `2 Shift+N from 0:26.0 put the playhead at ${await markPlayhead()} ms, expected 19000`);
  expect(JSON.stringify(await markHandles()) === JSON.stringify(handlesFirst), `the highlights lane moved the clip handles: ${handlesFirst} to ${await markHandles()}`);
  console.log(`highlights: 3 marks within 2 px, 3 lines to the video, click 0:22.4, N -> 0:26.0, Shift+N -> 0:19.0`);

  // 7. Debounced size prediction during a trim handle drag (WP-PF3 Finding 7):
  // 30 rapid pointer moves over ~500 ms must trigger <= 15 predictExport calls (not > 150).
  const dragPage = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  await dragPage.goto(`${base}?theme=dark${MALENIA}`);
  await dragPage.locator(".size-meter").waitFor();
  await dragPage.waitForTimeout(300);
  await dragPage.evaluate(() => {
    const mock = window.fn8Mock as unknown as {
      predictExport: (...args: unknown[]) => Promise<unknown>;
      __predictCount?: number;
    };
    const orig = mock.predictExport.bind(mock);
    mock.__predictCount = 0;
    mock.predictExport = (...args: unknown[]) => {
      mock.__predictCount = (mock.__predictCount ?? 0) + 1;
      return orig(...args);
    };
  });
  const endHandle = (await dragPage.locator(".handle--end").boundingBox())!;
  const dragTimeline = (await dragPage.locator(".tl-over").boundingBox())!;
  const predictCalls = await dragPage.evaluate(
    async ({ startX, y, span }) => {
      const handle = document.querySelector<HTMLElement>(".handle--end")!;
      handle.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0, clientX: startX, clientY: y, pointerId: 1 }));
      for (let step = 1; step <= 30; step += 1) {
        const x = startX - (span * step) / 30;
        window.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, clientX: x, clientY: y, pointerId: 1 }));
        await new Promise((resolve) => setTimeout(resolve, 16));
      }
      window.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, clientX: startX - span, clientY: y, pointerId: 1 }));
      await new Promise((resolve) => setTimeout(resolve, 120));
      return (window.fn8Mock as unknown as { __predictCount: number }).__predictCount;
    },
    { startX: endHandle.x + endHandle.width / 2, y: endHandle.y + endHandle.height / 2, span: dragTimeline.width * 0.25 },
  );
  const endAfter = Number(await dragPage.getByRole("slider", { name: "Clip end" }).getAttribute("aria-valuenow"));
  expect(endAfter < 50, `drag did not move Clip end handle: ${endAfter}`);
  expect(predictCalls > 0 && predictCalls <= 15, `30-step handle drag fired ${predictCalls} predictExport calls, expected 1..15`);
  console.log(`drag debounce: 30 handle moves over ~480 ms (end -> ${endAfter}s) -> ${predictCalls} predictExport calls (limit <= 15)`);
  await dragPage.close();
} finally {
  await browser.close();
  await server.close();
  clearTimeout(deadline);
}

if (failures.length > 0) {
  console.error(`${failures.length} failure(s):\n${failures.join("\n")}`);
  process.exit(1);
}
console.log("timeline-check: 0 failures");

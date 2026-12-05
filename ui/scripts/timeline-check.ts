// The editor timeline in headless Edge (WP-U2F acceptance 2, WP-U3).
//
// 1. Drag the playhead by its line (in the filmstrip, below the square) from
//    0:05 to 0:10. The playhead must end within 1 frame of 0:10, and the start
//    and end handles must not move.
// 2. Remove a split with Delete on the focused split line, and with S when
//    the playhead is on the split.
// 3. A drag of a split moves it (design/v2/spec.md section 6.9 rule 7): from
//    0:10 to 0:20 within 1 frame.
//
// The mock video is 8 s long, but the Malenia clip is 60 s. The page gets a
// video element with the clip length and no real seeking, so that the
// playhead can reach 0:10. Run: bun run timeline-check. Exit code 1 on a failure.

import { resolve } from "node:path";

import { chromium } from "playwright-core";
import { createServer } from "vite";

const ROOT = resolve(import.meta.dir, "..");
const TIME_LIMIT_MS = 120_000;
const MALENIA = "#/editor/" + encodeURIComponent("C:\\Users\\Sam\\Videos\\fn8\\Elden Ring\\Elden Ring 2026-12-03 23-05-41.mp4");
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
    page.locator(".playhead-grab").evaluate((element, duration) => (parseFloat((element as HTMLElement).style.left) / 100) * duration, DURATION_MS);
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

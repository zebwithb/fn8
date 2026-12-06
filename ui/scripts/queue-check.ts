// The export queue in headless Edge (WP-X4 acceptance 5).
//
// The scenario `over` has 2 clips over 20 MB: Ace on Mirage and the new Valorant clip. The
// check clicks `Fit 20 MB` on both cards, one after the other. Then:
// 1. The mock queue has 2 jobs: one runs, one waits.
// 2. Both cards show their progress.
// 3. Both jobs finish: each card loses its progress, the library gets 2 new clips
//    `(20 MB)`, and each new clip went to the clipboard of the mock.
// No page error and no console error. Run: bun run scripts/queue-check.ts. Exit code 1 on a failure.

import { resolve } from "node:path";

import { chromium } from "playwright-core";
import { createServer } from "vite";

import type { QueuedExport } from "../src/lib/types";

const ROOT = resolve(import.meta.dir, "..");
const TIME_LIMIT_MS = 60_000;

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
  page.on("console", (msg) => {
    if (msg.type() === "error") failures.push(`console: ${msg.text()}`);
  });
  page.on("pageerror", (err) => failures.push(`page error: ${err.message}`));
  await page.goto(`${base}?mock=over&theme=dark#/library`);
  const fitButtons = page.locator(".clip-card").getByRole("button", { name: "Fit 20 MB" });
  await fitButtons.nth(1).waitFor();
  const before = await page.locator(".clip-card").count();
  expect((await fitButtons.count()) === 2, `${await fitButtons.count()} cards with Fit 20 MB, expected 2`);

  // Each click removes the button of its card, so the first button is the next card.
  await fitButtons.first().click();
  await fitButtons.first().click();
  await page.locator(".card-progress").nth(1).waitFor();
  const jobs = () => page.evaluate(() => window.fn8Mock!.exportJobs()) as Promise<QueuedExport[]>;
  const first = await jobs();
  expect(first.length === 2, `${first.length} jobs after 2 clicks, expected 2`);
  expect(
    first.map((job) => job.state.kind).join(",") === "running,queued",
    `job states after the clicks: ${first.map((job) => job.state.kind).join(",")}, expected running,queued`,
  );

  await page.locator(".card-progress").first().waitFor({ state: "detached", timeout: 20_000 });
  const last = await jobs();
  expect(
    last.map((job) => job.state.kind).join(",") === "done,done",
    `job states at the end: ${last.map((job) => job.state.kind).join(",")}, expected done,done`,
  );
  const made = last.flatMap((job) => (job.state.kind === "done" ? [job.state.clip.path] : []));
  expect(made.every((path) => path.endsWith("(20 MB).mp4")), `new clips: ${made.join(" | ")}`);
  await page.waitForFunction((count) => document.querySelectorAll(".clip-card").length === count, before + 2, { timeout: 5_000 }).catch(() => undefined);
  const after = await page.locator(".clip-card").count();
  expect(after === before + 2, `${after} cards at the end, expected ${before + 2}`);
  const copied = (await page.evaluate(() => window.fn8Mock!.audit.copied)) as string[][];
  expect(JSON.stringify(copied) === JSON.stringify(made.map((path) => [path])), `clipboard: ${JSON.stringify(copied)}`);
  expect((await page.getByText("Export failed").count()) === 0, "the info bar Export failed shows");
  console.log(`queue-check: 2 Fit jobs from the library, ${first.map((job) => job.state.kind).join(" + ")}, then ${last.map((job) => job.state.kind).join(" + ")}`);
} finally {
  await browser.close();
  await server.close();
  clearTimeout(deadline);
}

if (failures.length > 0) {
  console.error(`${failures.length} failure(s):\n${failures.join("\n")}`);
  process.exit(1);
}
console.log("queue-check: 0 failures");

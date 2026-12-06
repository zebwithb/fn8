// The export queue in headless Edge (WP-X4 acceptance 5, WP-U6 acceptance 2).
//
// 1. Fit: the scenario `over` has 2 clips over 20 MB. The check clicks `Fit 20 MB` on both
//    cards. A Fit is a Save (design/v2/spec.md section 16): one job runs and one waits; the
//    waiting card shows `Queued`. Both finish, the library keeps its cards, each card gets the
//    pencil of its edited version, and nothing goes to the clipboard.
// 2. The list: 3 jobs from the editor's queue command, a Cancel of the job that waits, a Retry
//    of the cancelled job (a new job at the end, the old row goes away), the copy rule (only the
//    last job with a copy puts its clip on the clipboard), and Clear at the end.
// 3. Retry of a failed job (scenario `export-failed`).
// 4. Wait for game: the mock recorder records Valorant. With the switch on, a new job waits;
//    the info bar `Waiting` shows; `Run now` starts it; a later job waits again; the end of the
//    game starts it.
// No page error and no console error. Run: bun run queue-check. Exit code 1 on a failure.

import { resolve } from "node:path";

import { chromium, type Page } from "playwright-core";
import { createServer } from "vite";

import type { ClipMeta, QueuedExport } from "../src/lib/types";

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

async function open(scenario: string, hash = "#/library"): Promise<Page> {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  page.on("console", (msg) => {
    if (msg.type() === "error") failures.push(`console (${scenario}): ${msg.text()}`);
  });
  page.on("pageerror", (err) => failures.push(`page error (${scenario}): ${err.message}`));
  await page.goto(`${base}?mock=${scenario}&theme=dark${hash}`);
  await page.locator(".statusbar").waitFor();
  return page;
}

const jobs = (page: Page) => page.evaluate(() => window.fn8Mock!.exportJobs()) as Promise<QueuedExport[]>;
const states = async (page: Page) => (await jobs(page)).map((job) => `${job.id}:${job.state.kind}`).join(",");

/** Add a Fit 20 MB job of the clip `index` of the library with a copy, as the editor does. */
async function add(page: Page, index: number): Promise<number> {
  return page.evaluate(async (i) => {
    const mock = window.fn8Mock!;
    const clip = (await mock.listClips({ game: null, favorites_only: false, query: null, sort: "newest" }))[i] as ClipMeta;
    const edits = { start_ms: 0, end_ms: clip.duration_ms, parts: [{ start_ms: 0, end_ms: clip.duration_ms, removed: false, speed: "1x" as const }], crop_9x16: null, texts: [], tracks: [], mix_gain_db: 0, mix_muted: false, smooth: false };
    return mock.queueExport({ clip_path: clip.path, edits, target: { kind: "fit_20mb" }, copy_to_clipboard: true, keyframe_copy: false });
  }, index);
}

/** The row of job `id` in the open queue. */
const row = (page: Page, id: number) => page.locator(`.queue .job[data-id="${id}"]`);

try {
  // 1. Fit from the library: a Save of each card.
  {
    const page = await open("over");
    const fitButtons = page.locator(".clip-card").getByRole("button", { name: "Fit 20 MB" });
    await fitButtons.nth(1).waitFor();
    const before = await page.locator(".clip-card").count();
    expect((await fitButtons.count()) === 2, `${await fitButtons.count()} cards with Fit 20 MB, expected 2`);
    // Each click removes the button of its card, so the first button is the next card.
    await fitButtons.first().click();
    await fitButtons.first().click();
    await page.locator(".card-progress").nth(1).waitFor();
    const first = await jobs(page);
    expect(first.map((job) => job.state.kind).join(",") === "running,queued", `job states after the clicks: ${await states(page)}, expected running,queued`);
    expect(first.every((job) => job.output === "save"), "a Fit is not a Save");
    expect((await page.locator(".card-foot", { hasText: "Queued" }).count()) === 1, "the card of the job that waits does not show Queued");

    await page.locator(".card-progress").first().waitFor({ state: "detached", timeout: 20_000 });
    const last = await jobs(page);
    expect(last.map((job) => job.state.kind).join(",") === "done,done", `job states at the end: ${await states(page)}, expected done,done`);
    const made = last.flatMap((job) => (job.state.kind === "done" ? [job.state.clip] : []));
    expect(made.every((clip) => clip.edited !== null && clip.edited.path.endsWith(".edit.mp4")), `results: ${made.map((clip) => clip.edited?.path).join(" | ")}`);
    await page.locator(".clip-card .badge-edit").nth(1).waitFor({ timeout: 5_000 });
    expect((await page.locator(".clip-card").count()) === before, `the library has ${await page.locator(".clip-card").count()} cards at the end, expected ${before}`);
    const copied = (await page.evaluate(() => window.fn8Mock!.audit.copied)) as string[][];
    expect(copied.length === 0, `a Fit wrote the clipboard: ${JSON.stringify(copied)}`);
    await page.close();
  }

  // 2. The list: add 3, cancel the one that waits, Retry it, Clear.
  {
    const page = await open("default");
    const ids = [await add(page, 0), await add(page, 2), await add(page, 3)];
    await page.keyboard.press("q");
    await page.locator(".queue").waitFor();
    expect((await page.locator(".queue .job").count()) === 3, `${await page.locator(".queue .job").count()} rows after 3 adds, expected 3`);
    expect((await row(page, ids[0]).getAttribute("data-state")) === "running", "the first job does not run");
    expect((await page.locator(".queue-btn .queue-count").textContent())?.trim() === "3", "the Queue button does not count 3 jobs");
    const cancelledPath = (await jobs(page)).find((job) => job.id === ids[1])!.clip_path;
    await row(page, ids[1]).getByRole("button", { name: /^Cancel/ }).click();
    await page.waitForFunction((id) => document.querySelector(`.queue .job[data-id="${id}"]`)?.getAttribute("data-state") === "cancelled", ids[1]);
    await row(page, ids[1]).getByRole("button", { name: "Retry" }).click();
    await page.waitForFunction((id) => document.querySelector(`.queue .job[data-id="${id}"]`) === null, ids[1]);
    const retried = await jobs(page);
    const newest = retried[retried.length - 1];
    expect(newest.id > ids[2] && newest.clip_path === cancelledPath, `Retry did not add the cancelled export as a new job at the end: ${await states(page)}`);
    expect(!retried.some((job) => job.id === ids[1]), "the cancelled row stays after Retry");
    await page.waitForFunction(() => document.querySelectorAll('.queue .job[data-state="running"], .queue .job[data-state="queued"]').length === 0, undefined, {
      timeout: 20_000,
    });
    expect((await page.locator('.queue .job[data-state="done"]').count()) === 3, `${await page.locator('.queue .job[data-state="done"]').count()} done jobs, expected 3`);
    // The copy rule: only the last job with a copy puts its clip on the clipboard.
    const finished = await jobs(page);
    const flags = finished.map((job) => job.state.kind === "done" && job.state.copied).join(",");
    expect(flags === "false,false,true", `copied flags ${flags}, expected false,false,true`);
    const lastMade = finished.at(-1)?.state;
    const copied = (await page.evaluate(() => window.fn8Mock!.audit.copied)) as string[][];
    expect(lastMade?.kind === "done" && JSON.stringify(copied) === JSON.stringify([[lastMade.clip.path]]), `the copy rule: the clipboard got ${JSON.stringify(copied)}, expected only the last clip`);
    await page.locator(".queue-head").getByRole("button", { name: "Clear" }).click();
    await page.locator(".queue-empty").waitFor();
    expect((await jobs(page)).length === 0, "Clear left jobs in the queue");
    console.log(`queue-check: 3 jobs, Cancel, Retry (new id ${newest.id}), Clear`);
    await page.close();
  }

  // 3. Retry of a failed job.
  {
    const page = await open("export-failed");
    await page.evaluate(() => (window.fn8Mock!.exportMs = 50));
    const id = await add(page, 0);
    await page.waitForFunction(async (jobId) => (await window.fn8Mock!.exportJobs()).some((j) => j.id === jobId && j.state.kind === "failed"), id);
    await page.keyboard.press("q");
    await row(page, id).waitFor();
    expect((await row(page, id).locator(".job-error").textContent())?.trim() === "Export failed", "the failed row does not show Export failed");
    await row(page, id).getByRole("button", { name: "Retry" }).click();
    await page.waitForFunction((jobId) => document.querySelector(`.queue .job[data-id="${jobId}"]`) === null, id);
    expect((await jobs(page)).some((job) => job.id > id), "Retry of a failed job added no job");
    console.log("queue-check: Retry of a failed job");
    await page.close();
  }

  // 4. Wait for game.
  {
    const page = await open("default");
    await page.evaluate(() => (window.fn8Mock!.exportMs = 50));
    await page.keyboard.press("q");
    await page.locator(".queue").waitFor();
    await page.locator(".queue-head .switch").click();
    await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).ui.wait_for_game);
    const first = await add(page, 0);
    await page.waitForTimeout(1_500);
    expect((await jobs(page)).find((job) => job.id === first)?.state.kind === "queued", `a game records and the job does not wait: ${await states(page)}`);
    await page.locator(".queue .infobar", { hasText: "Waiting" }).waitFor();
    expect((await page.locator(".queue-btn").getAttribute("aria-label")) === "Queue: 1 queued, waiting for the game", "the Queue button does not say waiting");
    await page.getByRole("button", { name: "Run now" }).click();
    await page.waitForFunction(async (id) => (await window.fn8Mock!.exportJobs()).some((j) => j.id === id && j.state.kind === "done"), first);
    const second = await add(page, 1);
    await page.waitForTimeout(1_000);
    expect((await jobs(page)).find((job) => job.id === second)?.state.kind === "queued", `a job after Run now does not wait again: ${await states(page)}`);
    // The game ends: the buffer is off.
    await page.evaluate(() => window.fn8Mock!.setBuffer(false));
    await page.waitForFunction(async (id) => (await window.fn8Mock!.exportJobs()).some((j) => j.id === id && j.state.kind === "done"), second, { timeout: 5_000 });
    console.log("queue-check: Wait for game holds a job, Run now starts it, the end of the game starts the next");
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
console.log("queue-check: 0 failures");

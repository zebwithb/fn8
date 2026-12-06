// The clip versions in headless Edge (WP-U7 acceptance 2, design/v2/spec.md section 16).
//
// 1. Save on edits that are not saved makes one card with the pencil, and the mock clipboard
//    does not change. The main button goes from Save to Saved, and Copy then says `edited`.
// 2. With the original on the mock clipboard (the copy of F8), a Save puts the edited
//    version there (the swap), and the snackbar says Copied.
// 3. Ctrl+C on edits that are not saved shows `Copy queued` and the wait of the Copy button,
//    and then the clipboard holds the edited version. 1 job only.
// 4. Original removes the pencil and keeps the edits: Save is on again with the same edits.
// 5. Save as new makes a second card; the clip keeps its pencil.
// 6. Quick cut works as Save copy did: a new clip at once (no encode), the snackbar Saved with
//    the tag New.
// 7. Fit on a card is a Save: no second card, and the card gets the pencil.
// No page error and no console error. Run: bun run versions-check. Exit code 1 on a failure.

import { resolve } from "node:path";

import { chromium, type Page } from "playwright-core";
import { createServer } from "vite";

import type { ClipEdits, ClipMeta, QueuedExport } from "../src/lib/types";

const ROOT = resolve(import.meta.dir, "..");
const TIME_LIMIT_MS = 180_000;
const MALENIA = "C:\\Users\\Sam\\Videos\\fn8\\Elden Ring\\Elden Ring 2026-12-03 23-05-41.mp4";
const MALENIA_EDITED = "C:\\Users\\Sam\\Videos\\fn8\\Elden Ring\\Elden Ring 2026-12-03 23-05-41.edit.mp4";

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

/** A page of the mock app; `exportMs`: the length of one mock encode. */
async function open(hash: string, exportMs = 400, scenario = "default"): Promise<Page> {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  page.on("console", (msg) => {
    if (msg.type() === "error") failures.push(`console (${hash}): ${msg.text()}`);
  });
  page.on("pageerror", (err) => failures.push(`page error (${hash}): ${err.message}`));
  await page.goto(`${base}?mock=${scenario}&theme=dark${hash}`);
  await page.locator(".statusbar").waitFor();
  await page.evaluate((ms) => (window.fn8Mock!.exportMs = ms), exportMs);
  return page;
}

const editor = (path: string) => `#/editor/${encodeURIComponent(path)}`;
const clips = (page: Page) => page.evaluate(() => window.fn8Mock!.listClips({ game: null, favorites_only: false, query: null, sort: "newest" })) as Promise<ClipMeta[]>;
const jobs = (page: Page) => page.evaluate(() => window.fn8Mock!.exportJobs()) as Promise<QueuedExport[]>;
const copied = (page: Page) => page.evaluate(() => window.fn8Mock!.audit.copied) as Promise<string[][]>;
const clipboard = (page: Page) => page.evaluate(() => window.fn8Mock!.clipboardFiles());
const storedEdits = (page: Page, path: string) => page.evaluate((p) => window.fn8Mock!.getClipEdits(p), path) as Promise<ClipEdits | null>;
const saveState = (page: Page) => page.locator(".save-btn").getAttribute("data-state");
const waitSave = (page: Page, state: string) => page.locator(`.save-btn[data-state="${state}"]`).waitFor({ timeout: 10_000 });

/** Wait until each job of the mock queue is done (10 s at most). */
async function jobsDone(page: Page) {
  const end = Date.now() + 10_000;
  while (!(await jobs(page)).every((job) => job.state.kind === "done")) {
    if (Date.now() > end) throw new Error(`the jobs did not end: ${JSON.stringify((await jobs(page)).map((job) => job.state.kind))}`);
    await page.waitForTimeout(50);
  }
}

/** The Malenia clip in the editor, with Fit 20 MB and the selection 0:12 to 0:46 (an edit that is not saved). */
async function malenia(page: Page) {
  await page.locator(".size-meter").waitFor();
  await page.keyboard.press("2");
  const start = page.getByRole("slider", { name: "Clip start" });
  await start.focus();
  for (let i = 0; i < 12; i += 1) await start.press("ArrowRight");
  const end = page.getByRole("slider", { name: "Clip end" });
  await end.focus();
  for (let i = 0; i < 14; i += 1) await end.press("ArrowLeft");
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await waitSave(page, "save");
}

try {
  // 1. Save, and the clipboard does not change. 4. Original keeps the edits.
  {
    const page = await open(editor(MALENIA));
    await malenia(page);
    const cardsBefore = (await clips(page)).length;
    expect((await page.locator(".copy-btn").getAttribute("data-copies")) === "save", "Copy does not say `save` for edits that are not saved");
    expect((await page.locator(".original-btn").isDisabled()) === true, "Original is on for a clip with no edited version");
    await page.keyboard.press("Control+s");
    await waitSave(page, "saved");
    const after = await clips(page);
    const card = after.find((c) => c.path === MALENIA);
    expect(after.length === cardsBefore, `Save made ${after.length - cardsBefore} new cards, expected 0`);
    expect(card?.edited?.path === MALENIA_EDITED, `the card has no edited version after Save: ${JSON.stringify(card?.edited)}`);
    expect((await copied(page)).length === 0, `Save wrote the clipboard: ${JSON.stringify(await copied(page))}`);
    expect((await page.locator(".editor-header .badge-edit").count()) === 1, "the header badge has no pencil after Save");
    expect((await page.locator(".copy-btn").getAttribute("data-copies")) === "edited", "Copy does not say `edited` after Save");
    expect((await page.locator(".original-btn").isDisabled()) === false, "Original is off for a clip with an edited version");
    const saves = (await jobs(page)).filter((job) => job.output === "save");
    expect(saves.length === 1 && saves[0].state.kind === "done" && !saves[0].state.copied, `Save jobs: ${JSON.stringify(saves.map((j) => j.state))}`);

    // 4. Original: the pencil goes, the edits stay, Save is on again.
    const editsBefore = await storedEdits(page, MALENIA);
    await page.locator(".original-btn").click();
    await page.locator(".snackbar", { hasText: "Original" }).waitFor();
    await waitSave(page, "save");
    const reverted = (await clips(page)).find((c) => c.path === MALENIA);
    expect(reverted?.edited === null, "the card keeps an edited version after Original");
    expect((await page.locator(".editor-header .badge-edit").count()) === 0, "the header badge keeps the pencil after Original");
    expect(JSON.stringify(await storedEdits(page, MALENIA)) === JSON.stringify(editsBefore) && editsBefore !== null, "Original changed the stored edits");
    expect((await page.locator(".original-btn").isDisabled()) === true, "Original is on after Original");
    const recycled = (await page.evaluate(() => window.fn8Mock!.audit.recycled)) as string[];
    expect(recycled.includes(MALENIA_EDITED), "Original did not send the edited version to the recycler");
    console.log("versions-check: Save makes the edited version (1 card, no copy), Original keeps the edits");
    await page.close();
  }

  // 2. The original is on the clipboard (F8 copied it): Save swaps it for the edited version.
  {
    const page = await open(editor(MALENIA));
    await page.evaluate((p) => window.fn8Mock!.setClipboard([p]), MALENIA);
    await malenia(page);
    await page.keyboard.press("Control+s");
    await waitSave(page, "saved");
    await page.locator(".snackbar", { hasText: "Copied" }).waitFor();
    expect(JSON.stringify(await clipboard(page)) === JSON.stringify([MALENIA_EDITED]), `the clipboard after Save: ${JSON.stringify(await clipboard(page))}`);
    // A different clip on the clipboard stays.
    const other = (await clips(page)).find((c) => c.path !== MALENIA)!.path;
    await page.evaluate((p) => window.fn8Mock!.setClipboard([p]), other);
    await page.keyboard.press("3");
    await waitSave(page, "save");
    await page.keyboard.press("Control+s");
    await waitSave(page, "saved");
    expect(JSON.stringify(await clipboard(page)) === JSON.stringify([other]), `Save changed a clipboard with another clip: ${JSON.stringify(await clipboard(page))}`);
    console.log("versions-check: the clipboard follows its clip, and only its clip");
    await page.close();
  }

  // 3. Ctrl+C on edits that are not saved: Copy queued, then the edited version on the clipboard.
  {
    const page = await open(editor(MALENIA), 1_500);
    await malenia(page);
    await page.keyboard.press("Control+c");
    await page.locator(".snackbar", { hasText: "Copy queued" }).waitFor();
    await page.locator('.copy-btn[aria-busy="true"]').waitFor();
    const state = await saveState(page);
    expect(state === "queued" || state === "running", `Save is ${state} while Copy waits, expected queued or running`);
    expect((await copied(page)).length === 0, "the clipboard changed before the Save was done");
    await page.locator('.copy-btn[aria-busy="true"]').waitFor({ state: "detached", timeout: 10_000 });
    await page.locator(".snackbar", { hasText: "Copied" }).waitFor();
    expect(JSON.stringify(await clipboard(page)) === JSON.stringify([MALENIA_EDITED]), `the clipboard after the copy: ${JSON.stringify(await clipboard(page))}`);
    expect((await jobs(page)).length === 1, `Ctrl+C made ${(await jobs(page)).length} jobs, expected 1`);
    // Ctrl+C on the saved clip copies at once: no new job.
    await page.keyboard.press("Control+c");
    await page.waitForTimeout(300);
    expect((await jobs(page)).length === 1, "Ctrl+C on a saved clip added a job");
    console.log("versions-check: Ctrl+C saves, then copies the edited version");
    await page.close();
  }

  // 5. Save as new: a second card, and the clip keeps its pencil.
  {
    const page = await open(editor(MALENIA));
    await malenia(page);
    await page.keyboard.press("Control+s");
    await waitSave(page, "saved");
    const before = await clips(page);
    await page.keyboard.press("3");
    await page.keyboard.press("Control+Shift+s");
    await page.locator(".action-row .btn-state", { hasText: "Queued" }).waitFor();
    await jobsDone(page);
    const after = await clips(page);
    const made = after.filter((c) => !before.some((b) => b.path === c.path));
    expect(made.length === 1, `Save as new gave ${made.length} new cards, expected 1 (jobs: ${JSON.stringify((await jobs(page)).map((j) => [j.output, j.state.kind]))})`);
    expect(made[0]?.edited === null, "the new clip of Save as new is not a separate clip with no edited version");
    expect(after.find((c) => c.path === MALENIA)?.edited !== null, "Save as new removed the edited version of the clip");
    console.log("versions-check: Save as new makes a second card");
    await page.close();
  }

  // 6. Quick cut: a new clip at once (no encode), the snackbar Saved with the tag New.
  {
    // A mock encode of 60 s: only a copy with no encode can end within the wait of 5 s.
    const page = await open(editor(MALENIA), 60_000);
    await page.locator(".size-meter").waitFor();
    const start = page.getByRole("slider", { name: "Clip start" });
    await start.focus();
    for (let i = 0; i < 10; i += 1) await start.press("ArrowRight");
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    const before = (await clips(page)).length;
    await page.getByRole("button", { name: "Quick cut", exact: true }).click();
    await page.locator(".snackbar", { hasText: "Saved" }).locator(".kind-tag", { hasText: "New" }).waitFor({ timeout: 5_000 });
    const after = await clips(page);
    expect(after.length === before + 1, `Quick cut gave ${after.length - before} new cards, expected 1`);
    expect(after.some((c) => c.path.endsWith("(trim).mp4")), "Quick cut made no (trim) clip");
    const quickJob = (await jobs(page)).find((j) => j.keyframe_copy);
    expect(quickJob?.output === "save_as_new" && quickJob.target.kind === "original", `the Quick cut job: ${JSON.stringify(quickJob)}`);
    console.log("versions-check: Quick cut makes a new clip at once");
    await page.close();
  }

  // 7. Fit on a card is a Save: no second card, and the card gets the pencil.
  {
    const page = await open("#/library", 400, "over");
    const card = page.locator(".clip-card", { has: page.getByRole("button", { name: "Fit 20 MB" }) }).first();
    await card.waitFor();
    const cardPath = await card.getAttribute("data-path");
    const before = (await clips(page)).length;
    await card.getByRole("button", { name: "Fit 20 MB" }).click();
    await page.waitForTimeout(100);
    await jobsDone(page);
    await page.locator(`.clip-card[data-path="${cardPath?.replace(/\\/g, "\\\\")}"] .badge-edit`).waitFor({ timeout: 5_000 });
    const after = await clips(page);
    expect(after.length === before, `Fit gave ${after.length - before} new cards, expected 0`);
    const fitted = after.find((c) => c.path === cardPath);
    expect(
      fitted !== undefined && fitted.edited !== null && fitted.limit_bytes !== null && fitted.bytes <= fitted.limit_bytes,
      `the card after Fit: ${JSON.stringify(fitted && { bytes: fitted.bytes, limit: fitted.limit_bytes, edited: fitted.edited })}`,
    );
    expect((await jobs(page)).every((j) => j.output === "save"), "Fit added a job that is not a Save");
    expect((await copied(page)).length === 0, "Fit wrote the clipboard");
    console.log("versions-check: Fit on a card is a Save (1 card)");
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
console.log("versions-check: 0 failures");

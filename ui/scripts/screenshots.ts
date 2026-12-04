// Screenshots of the 4 window screens in mock mode, in headless Edge.
// Fails (exit code 1) on a console error, a page error, a failed request,
// or a failed screen check. Output: ../scratch/u1/*.png.
//
// Run: bun run screenshots

import { mkdir } from "node:fs/promises";
import { resolve } from "node:path";

import { chromium, type Page } from "playwright-core";
import { createServer } from "vite";

import clips from "../src/lib/fixtures/clips.json";

const OUT = resolve(import.meta.dir, "../../scratch/u1");
const TIME_LIMIT_MS = 60_000;

const deadline = setTimeout(() => {
  console.error(`Time limit of ${TIME_LIMIT_MS / 1000} s reached.`);
  process.exit(1);
}, TIME_LIMIT_MS);

const errors: string[] = [];
await mkdir(OUT, { recursive: true });

const server = await createServer({
  root: resolve(import.meta.dir, ".."),
  mode: "mock",
  logLevel: "warn",
  server: { port: 0, strictPort: false, host: "127.0.0.1" },
});
await server.listen();
const base = server.resolvedUrls?.local[0];
if (!base) throw new Error("Vite did not report a URL");

const browser = await chromium.launch({ channel: "msedge", headless: true, args: ["--mute-audio"] });
try {
  const page = await browser.newPage({ viewport: { width: 1200, height: 780 } });
  page.on("console", (msg) => {
    if (msg.type() === "error" || msg.type() === "warning") errors.push(`console ${msg.type()}: ${msg.text()} ${msg.location().url}`);
  });
  page.on("pageerror", (err) => errors.push(`page error: ${err.message}`));
  page.on("requestfailed", (req) => {
    // A <video> that moves to a new source cancels its old range request. That is not an error.
    if (req.failure()?.errorText !== "net::ERR_ABORTED") errors.push(`request failed: ${req.url()}`);
  });
  page.on("response", (res) => {
    if (res.status() >= 400) errors.push(`HTTP ${res.status()}: ${res.url()}`);
  });

  async function screen(name: string, hash: string, check: (page: Page) => Promise<void>) {
    await page.goto(`${base}${hash}`);
    try {
      await check(page);
    } catch (err) {
      errors.push(`${name}: ${err instanceof Error ? err.message : String(err)}`);
    }
    await page.screenshot({ path: `${OUT}/${name}.png`, fullPage: true });
    console.log(`${name}.png`);
  }

  await screen("library", "#/library", async (p) => {
    await p.locator(".clip-card").nth(3).waitFor();
    if ((await p.locator(".library-day").count()) !== 2) throw new Error("expected 2 day groups");
    await p.locator(".size-over").first().waitFor();
    await p.getByRole("button", { name: "Delete" }).first().click();
    await p.getByRole("button", { name: "Undo" }).click();
    await p.locator(".clip-card").nth(3).waitFor();
  });

  const firstClip = [...clips].sort((a, b) => b.created_unix_ms - a.created_unix_ms)[0];
  await screen("clip", `#/clip/${encodeURIComponent(firstClip.path)}`, async (p) => {
    await p.locator(".prediction p").first().waitFor();
    await p.getByLabel("Fit 50 MB").check();
    await p.locator(".prediction", { hasText: "/ 50 MB" }).waitFor();
    await p.waitForFunction(() => (document.querySelector("video.player") as HTMLVideoElement | null)?.readyState! >= 1);
    await p.evaluate(() => {
      const video = document.querySelector("video.player") as HTMLVideoElement;
      video.currentTime = 2;
    });
  });

  await screen("settings", "#/settings", async (p) => {
    await p.getByRole("button", { name: "Save settings" }).click();
    await p.getByText("Settings saved.").waitFor();
  });

  await screen("first-run", "#/first-run", async (p) => {
    await p.getByText("The encoder works").waitFor();
  });
} finally {
  await browser.close();
  await server.close();
  clearTimeout(deadline);
}

if (errors.length > 0) {
  console.error(`${errors.length} error(s):\n${errors.join("\n")}`);
  process.exit(1);
}
console.log(`4 screens, 0 console errors. Saved in ${OUT}`);

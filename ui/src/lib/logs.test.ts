// The rows `Last F8` and `Logs` of Settings > App (design/v2/spec.md section 19, WP-U10).

import { describe, expect, test } from "bun:test";

import logExports from "./fixtures/log_exports.json";
import statusFixture from "./fixtures/status.json";
import { LogExporter, type LogExportView, logFailure, type PressMark, type PressState, type PressView, pressTime, pressView, shortPath, zipSize, zipText } from "./logs";
import { MockBackend } from "./mock";
import type { LogExport, PressResult, Status } from "./types";

const status = statusFixture as Status;
/** Friday 4 December 2026, 21:28:41 in the local time zone of the test. */
const PRESS = new Date(2026, 11, 4, 21, 28, 41).getTime();
const NOW = new Date(2026, 11, 4, 22, 0, 0).getTime();
const withResult = (result: PressResult): Status => ({ ...status, last_press: { key: "F8", at_ms: PRESS, buffer_on: true, result } });

describe("the row Last F8 (spec section 19.7)", () => {
  // The table of section 19.7: the state, the mark, the text and the tooltip of each result.
  const table: [PressResult, PressState, PressMark, string, string][] = [
    [{ kind: "saving" }, "saving", "wait", "Saving", "fn8 saw the key and writes the clip now."],
    [{ kind: "saved", path: "C:\\Users\\Sam\\Videos\\fn8\\Valorant\\a.mp4", bytes: 18_420_000 }, "saved", "ok", "Saved", "fn8 saw the key and saved a clip."],
    [{ kind: "buffer_off" }, "buffer-off", "fail", "Buffer off", "fn8 saw the key, but the buffer was off, so there was nothing to save."],
    [{ kind: "save_failed", reason: "Disk full" }, "save-failed", "fail", "Save failed", "fn8 saw the key, but it could not write the clip, and the logs have the reason."],
    [{ kind: "no_frames" }, "no-frames", "fail", "No frames", "fn8 saw the key, but the buffer had no frames, so set the game to borderless mode."],
    [{ kind: "disk_full", free_bytes: 412_000_000 }, "disk-full", "fail", "Disk full", "fn8 saw the key, but the disk had no room, so free some space."],
    [{ kind: "test" }, "test", "info", "Test", "fn8 saw the key during the key test, so it saved no clip."],
  ];
  for (const [result, state, mark, word, tip] of table) {
    test(`${result.kind} reads ${word} with the time of the press`, () => {
      expect(pressView(withResult(result), NOW)).toEqual({ state, mark, word, data: null, time: "21:28:41", tip });
    });
  }

  test("no press, an older recorder and no recorder show no time", () => {
    const none: PressView = { state: "none", mark: null, word: "None", data: null, time: null, tip: "fn8 saw no press since it started, and it cannot see the key if the game runs as administrator." };
    expect(pressView({ ...status, last_press: null }, NOW)).toEqual(none);
    const { last_press: _, ...old } = status;
    expect(pressView(old as Status, NOW)).toEqual(none);
    expect(pressView(null, NOW)).toEqual({ state: "not-running", mark: null, word: "Not running", data: null, time: null, tip: "The recorder is not running, so fn8 cannot see the key." });
  });

  test("a result of a newer recorder shows the mark i and its text as data", () => {
    const view = pressView(withResult({ kind: "too_short" } as unknown as PressResult), NOW);
    expect(view).toMatchObject({ state: "other", mark: "info", word: null, data: "too short", time: "21:28:41" });
  });

  test("the time is local, 24 hours with seconds, and a different day has the day first", () => {
    expect(pressTime(PRESS, NOW)).toBe("21:28:41");
    expect(pressTime(new Date(2026, 11, 4, 7, 5, 9).getTime(), NOW)).toBe("07:05:09");
    expect(pressTime(new Date(2026, 11, 6, 21, 28, 41).getTime(), NOW)).toBe("Sun 6 Dec · 21:28:41");
    // Midnight is the border of the day, in local time.
    expect(pressTime(new Date(2026, 11, 3, 23, 59, 59).getTime(), NOW)).toBe("Thu 3 Dec · 23:59:59");
    expect(pressTime(new Date(2026, 11, 4, 0, 0, 0).getTime(), NOW)).toBe("00:00:00");
  });
});

describe("the row Logs (spec sections 19.4 to 19.6)", () => {
  test("a path of 48 characters shows whole, a longer one its first 15 and last 32", () => {
    const default48 = "C:\\Users\\Sam\\AppData\\Local\\fn8\\logs".padEnd(48, "x");
    expect(shortPath(default48)).toBe(default48);
    expect(shortPath(logExports.folder)).toBe(logExports.folder);
    const long = "E:\\Shared PCs\\Living room\\Sam\\AppData\\Local\\fn8\\logs";
    expect(shortPath(long)).toBe("E:\\Shared PCs\\L… room\\Sam\\AppData\\Local\\fn8\\logs");
    expect(shortPath(long)).toHaveLength(48);
  });

  test("the size of the zip is in whole kB below 1 MB, else MB with 1 decimal", () => {
    expect(zipSize(184_312)).toBe("184 kB");
    expect(zipSize(300)).toBe("1 kB");
    expect(zipSize(999_400)).toBe("999 kB");
    expect(zipSize(999_600)).toBe("1.0 MB");
    expect(zipSize(2_412_000)).toBe("2.4 MB");
    expect(zipText(logExports.exports[0] as LogExport)).toBe("fn8-logs-2026-12-07-213004.zip · 184 kB");
  });

  test("each kind of LogExportError gives the title and the tooltip of its info bar", () => {
    const [diskFull, noAccess, other] = logExports.errors;
    expect(logFailure(diskFull)).toEqual({ title: "Disk full", tip: "The disk of the Downloads folder is full, so make room and try again." });
    expect(logFailure(noAccess)).toEqual({ title: "No access", tip: "fn8 cannot write to the Downloads folder, so check that the folder exists." });
    expect(logFailure(other)).toEqual({ title: "Export failed", tip: (other as { message: string }).message });
    expect(logFailure(new Error("IPC closed"))).toEqual({ title: "Export failed", tip: "IPC closed" });
  });

  test("a second click on Export while the export runs starts no second export", async () => {
    const { promise, resolve } = Promise.withResolvers<LogExport>();
    let calls = 0;
    const views: LogExportView[] = [];
    const done: LogExport[] = [];
    const exporter = new LogExporter(
      () => {
        calls += 1;
        return promise;
      },
      (view) => views.push(view),
      (made) => done.push(made),
    );
    const first = exporter.run();
    expect(exporter.running).toBe(true);
    await exporter.run();
    await exporter.run();
    expect(calls).toBe(1);
    resolve(logExports.exports[0] as LogExport);
    await first;
    expect(done).toEqual([logExports.exports[0] as LogExport]);
    expect(views).toEqual([
      { running: true, failure: null },
      { running: false, failure: null },
    ]);
    // After the end, a click starts a new export: each export makes a new zip.
    await exporter.run();
    expect(calls).toBe(2);
  });

  test("a failed export shows its info bar; Retry and a new section remove it", async () => {
    let views: LogExportView = { running: false, failure: null };
    const mock = new MockBackend("logs-disk-full");
    mock.logExportMs = 1;
    const exporter = new LogExporter(() => mock.exportLogs(), (view) => (views = view), () => {});
    await exporter.run();
    expect(views).toEqual({ running: false, failure: { title: "Disk full", tip: "The disk of the Downloads folder is full, so make room and try again." } });
    // A failed export does not change the clipboard.
    expect(mock.clipboardFiles()).toBeNull();
    const retry = exporter.run();
    expect(views).toEqual({ running: true, failure: null });
    await retry;
    exporter.dismiss();
    expect(views.failure).toBeNull();
  });

  test("the mock puts the zip on its fake clipboard only when copied is true", async () => {
    const copied = new MockBackend();
    copied.logExportMs = 1;
    const made = await copied.exportLogs();
    expect(made).toEqual(logExports.exports[0] as LogExport);
    expect(copied.clipboardFiles()).toEqual([made.path]);
    const saved = new MockBackend("logs-not-copied");
    saved.logExportMs = 1;
    expect((await saved.exportLogs()).copied).toBe(false);
    expect(saved.clipboardFiles()).toBeNull();
  });
});

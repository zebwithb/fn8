import { describe, expect, test } from "bun:test";

import { cardMark, markSpoken, markText, queueState } from "./card_marks";
import type { ExportState, JobKind, QueuedExport } from "./types";

const PATH = "C:\\Users\\Sam\\Videos\\fn8\\Valorant\\Valorant 2026-12-04 21-30-33.mp4";
const OTHER = "C:\\Users\\Sam\\Videos\\fn8\\Valorant\\Valorant 2026-12-04 21-12-33.mp4";

function job(id: number, state: ExportState, path = PATH, kind: JobKind = "export"): QueuedExport {
  return { id, clip_path: path, target: { kind: "fit_20mb" }, keyframe_copy: false, output: "save", state, added_unix_ms: 0, run_now: false, kind };
}

const running = (done: number, total = 34_000): ExportState => ({ kind: "running", done_ms: done, total_ms: total });

describe("queueState", () => {
  test("no job of the clip: no state", () => {
    expect(queueState(PATH, [])).toBeNull();
    expect(queueState(PATH, [job(1, { kind: "queued" }, OTHER)])).toBeNull();
  });

  test("a running export wins over a waiting one, with its part", () => {
    expect(queueState(PATH, [job(1, { kind: "queued" }), job(2, running(13_600))])).toEqual({ kind: "running", part: 0.4 });
  });

  test("a waiting export gives queued", () => {
    expect(queueState(PATH, [job(1, { kind: "queued" })])).toEqual({ kind: "queued" });
  });

  test("ended jobs and subtitles jobs give no state", () => {
    const ended: ExportState[] = [{ kind: "failed", error: "x" }, { kind: "cancelled" }];
    expect(queueState(PATH, ended.map((state, i) => job(i, state)))).toBeNull();
    expect(queueState(PATH, [job(1, running(10_000), PATH, "subtitles"), job(2, { kind: "queued" }, PATH, "auto_subtitles")])).toBeNull();
  });

  test("a running job without a length is at 0", () => {
    expect(queueState(PATH, [job(1, running(0, 0))])).toEqual({ kind: "running", part: 0 });
  });
});

describe("the mark of each state", () => {
  const plain = { broken: false, queue: null, edited: false };

  test("a plain clip has no mark", () => {
    expect(cardMark(plain)).toBeNull();
  });

  test("Queued", () => {
    const mark = cardMark({ ...plain, queue: { kind: "queued" } });
    expect(mark).toEqual({ kind: "queued" });
    expect(markText(mark!)).toBe("Queued");
    expect(markSpoken(mark!)).toBe("export queued");
  });

  test("Export 40%", () => {
    const mark = cardMark({ ...plain, queue: { kind: "running", part: 0.4 } });
    expect(mark).toEqual({ kind: "export", percent: 40 });
    expect(markText(mark!)).toBe("Export 40%");
    expect(markSpoken(mark!)).toBe("export 40 percent done");
  });

  test("Edited", () => {
    const mark = cardMark({ ...plain, edited: true });
    expect(mark).toEqual({ kind: "edited" });
    expect(markText(mark!)).toBe("Edited");
    expect(markSpoken(mark!)).toBe("edited");
  });

  test("Broken", () => {
    const mark = cardMark({ ...plain, broken: true });
    expect(mark).toEqual({ kind: "broken" });
    expect(markText(mark!)).toBe("Broken");
    expect(markSpoken(mark!)).toBe("broken, the file is missing or does not play");
  });

  test("order: Broken, then the running export, then Queued, then Edited", () => {
    expect(cardMark({ broken: true, queue: { kind: "running", part: 0.5 }, edited: true })?.kind).toBe("broken");
    expect(cardMark({ broken: false, queue: { kind: "running", part: 0.5 }, edited: true })?.kind).toBe("export");
    expect(cardMark({ broken: false, queue: { kind: "queued" }, edited: true })?.kind).toBe("queued");
  });

  test("each visible word has 1 to 2 words", () => {
    for (const mark of [cardMark({ ...plain, broken: true }), cardMark({ ...plain, queue: { kind: "running", part: 1 } }), cardMark({ ...plain, queue: { kind: "queued" } }), cardMark({ ...plain, edited: true })]) {
      const words = markText(mark!).split(" ").length;
      expect(words >= 1 && words <= 2).toBe(true);
    }
  });
});

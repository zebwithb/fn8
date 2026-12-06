// The export queue of the browser mock (WP-X4): the same cases as the Rust queue tests
// (crates/fn8-ui/src/export_queue.rs). The mock encodes with real interval timers over
// `exportMs` (its progress reads `performance.now()`), so the tests make `exportMs` short and
// wait for the `exports` events, not for a fixed time.

import { describe, expect, test } from "bun:test";

import { hasAv1, predictExport, profileEncoding } from "./budget";
import { newEdits } from "./edits";
import { followExport } from "./exports";
import { MockBackend } from "./mock";
import type { ClipMeta, Config, ExportRequest, ExportState, QueuedExport } from "./types";

const ALL = { game: null, favorites_only: false, query: null, sort: "newest" } as const;

/** A mock with a short encode, its clips, and every list of the event `exports`. */
async function bench(scenario: string | null = null, exportMs = 60) {
  const mock = new MockBackend(scenario);
  mock.exportMs = exportMs;
  const clips = await mock.listClips(ALL);
  const lists: QueuedExport[][] = [];
  mock.onEvent((event) => {
    if (event.type === "exports") lists.push(event.jobs);
  });
  return { mock, clips, lists };
}

/** A Fit 20 MB export of the whole clip. */
const request = (clip: ClipMeta, smooth = false): ExportRequest => ({
  clip_path: clip.path,
  edits: { ...newEdits(clip.duration_ms), smooth },
  target: { kind: "fit_20mb" },
  copy_to_clipboard: false,
  keyframe_copy: false,
});

/** Resolves when `check` holds for the job list: at once, or at the `exports` event that makes it hold. */
function until(mock: MockBackend, check: (jobs: QueuedExport[]) => boolean): Promise<void> {
  const { promise, resolve } = Promise.withResolvers<void>();
  const stop = mock.onEvent((event) => {
    if (event.type === "exports" && check(event.jobs)) {
      stop();
      resolve();
    }
  });
  void mock.exportJobs().then((jobs) => {
    if (check(jobs)) {
      stop();
      resolve();
    }
  });
  return promise;
}

const allFinished = (jobs: QueuedExport[]) => jobs.every((job) => job.state.kind !== "queued" && job.state.kind !== "running");
const stateOf = (jobs: QueuedExport[], id: number): ExportState | undefined => jobs.find((job) => job.id === id)?.state;

/** The IDs in the order that they started to run. */
const startOrder = (lists: QueuedExport[][]) => [
  ...new Set(lists.flatMap((jobs) => jobs.filter((job) => job.state.kind === "running").map((job) => job.id))),
];

describe("mock export queue", () => {
  test("3 jobs run one at a time, in order", async () => {
    const { mock, clips, lists } = await bench();
    const ids = [];
    for (const clip of clips.slice(0, 3)) ids.push(await mock.queueExport(request(clip)));
    expect(ids).toEqual([1, 2, 3]);
    await until(mock, allFinished);
    expect(startOrder(lists)).toEqual(ids);
    expect(lists.every((list) => list.filter((job) => job.state.kind === "running").length <= 1)).toBe(true);
    expect((await mock.exportJobs()).map((job) => job.state.kind)).toEqual(["done", "done", "done"]);
  });

  test("a cancelled queued job never runs", async () => {
    const { mock, clips, lists } = await bench();
    const first = await mock.queueExport(request(clips[0]));
    const second = await mock.queueExport(request(clips[1]));
    const third = await mock.queueExport(request(clips[2]));
    expect(stateOf(await mock.exportJobs(), second)?.kind).toBe("queued");
    await mock.cancelExportJob(second);
    expect(stateOf(await mock.exportJobs(), second)?.kind).toBe("cancelled");
    await until(mock, allFinished);
    expect(startOrder(lists)).toEqual([first, third]);
    expect(stateOf(await mock.exportJobs(), third)?.kind).toBe("done");
    // A cancel of a finished or an unknown job changes nothing.
    await mock.cancelExportJob(first);
    await mock.cancelExportJob(99);
    expect(stateOf(await mock.exportJobs(), first)?.kind).toBe("done");
  });

  test("a cancelled running job stops within 1 s and the next starts", async () => {
    const { mock, clips } = await bench(null, 10_000);
    const first = await mock.queueExport(request(clips[0]));
    const second = await mock.queueExport(request(clips[1]));
    expect(stateOf(await mock.exportJobs(), first)?.kind).toBe("running");
    const asked = performance.now();
    await mock.cancelExportJob(first);
    await until(mock, (jobs) => stateOf(jobs, second)?.kind === "running");
    expect(performance.now() - asked).toBeLessThanOrEqual(1_000);
    expect(stateOf(await mock.exportJobs(), first)?.kind).toBe("cancelled");
    await mock.cancelExportJob(second);
    await until(mock, allFinished);
  });

  test("a failed job does not stop the queue", async () => {
    const { mock, clips } = await bench("no-smooth");
    const failed = await mock.queueExport(request(clips[0], true));
    const next = await mock.queueExport(request(clips[1]));
    await until(mock, allFinished);
    const jobs = await mock.exportJobs();
    expect(stateOf(jobs, failed)).toEqual({ kind: "failed", error: "Smooth is not available: rife-ncnn-vulkan.exe not found" });
    expect(stateOf(jobs, next)?.kind).toBe("done");
  });

  test("a job keeps the config of its add", async () => {
    const { mock, clips } = await bench();
    const before = await mock.readConfig();
    const status = await mock.status();
    // 47 MB at 1600 x 900: Fit 20 MB gives 1280 x 720 at 60 fps with Fluid (AV1), 1600 x 900 at 30 fps with Classic (H.264).
    const source = clips.find((clip) => clip.title === "Malenia, finally")!;
    const fit = request(source);
    const predicted = (config: Config) => {
      const { width, height, fps } = predictExport(
        {
          source_width: source.width,
          source_height: source.height,
          source_fps: source.fps,
          source_bytes: source.bytes,
          source_duration_ms: source.duration_ms,
          edits: fit.edits,
          target: fit.target,
          audio_bitrate: config.audio.bitrate,
          keyframe_copy: false,
        },
        profileEncoding(config.clip.profile, hasAv1(status)),
      ).output;
      return { width, height, fps };
    };
    const changed: Config = { ...before, clip: { ...before.clip, profile: "classic" }, audio: { ...before.audio, bitrate: 320_000 } };
    // The change must give another result, else the check proves nothing.
    expect(predicted(changed)).not.toEqual(predicted(before));

    await mock.queueExport(request(clips[1]));
    const id = await mock.queueExport(fit);
    expect(stateOf(await mock.exportJobs(), id)?.kind).toBe("queued");
    await mock.writeConfig(changed);
    await until(mock, allFinished);
    const job = stateOf(await mock.exportJobs(), id);
    if (job?.kind !== "done") throw new Error(`the job ended ${job?.kind}`);
    expect({ width: job.clip.width, height: job.clip.height, fps: job.clip.fps }).toEqual(predicted(before));
  });

  test("one job sends at most 101 progress events, one for each whole percent", async () => {
    const { mock, clips, lists } = await bench(null, 400);
    const id = await mock.queueExport(request(clips[0]));
    await until(mock, allFinished);
    const progress = lists.flatMap((list) => {
      const state = stateOf(list, id);
      return state?.kind === "running" ? [state] : [];
    });
    expect(progress.length).toBeLessThanOrEqual(101);
    expect(progress.length).toBeGreaterThanOrEqual(2);
    expect(progress.every((p, i) => i === 0 || p.done_ms > progress[i - 1].done_ms)).toBe(true);
    expect(progress.at(-1)).toEqual({ kind: "running", done_ms: progress[0].total_ms, total_ms: progress[0].total_ms });
  });

  test("clear finished keeps the running and the queued jobs", async () => {
    const { mock, clips } = await bench("no-smooth");
    await mock.queueExport(request(clips[0]));
    await mock.queueExport(request(clips[1], true));
    await until(mock, allFinished);
    mock.exportMs = 10_000;
    const cancelled = await mock.queueExport(request(clips[2]));
    const running = await mock.queueExport(request(clips[3]));
    const queued = await mock.queueExport(request(clips[4]));
    await mock.cancelExportJob(cancelled);
    await until(mock, (jobs) => stateOf(jobs, running)?.kind === "running");
    await mock.clearFinishedExports();
    expect((await mock.exportJobs()).map((job) => [job.id, job.state.kind])).toEqual([
      [running, "running"],
      [queued, "queued"],
    ]);
    await mock.cancelExportJob(queued);
    await mock.cancelExportJob(running);
  });

  test("followExport gives the new clip, the error text, or cancelled", async () => {
    const { mock, clips } = await bench();
    const seen: number[] = [];
    const ok = await followExport(mock, request(clips[0]), (doneMs) => seen.push(doneMs));
    expect((await ok.done).path).toContain("(20 MB)");
    expect(seen.length).toBeGreaterThanOrEqual(1);
    mock.exportMs = 10_000;
    const slow = await followExport(mock, request(clips[1]));
    await mock.cancelExportJob(slow.id);
    await expect(slow.done).rejects.toThrow("cancelled");
    await expect(followExport(mock, { ...request(clips[2]), keyframe_copy: true })).rejects.toThrow("Original target");
  });
});

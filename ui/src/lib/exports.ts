// Follow one job of the export queue (WP-X4). The library (Fit) and the editor (Save copy)
// add a job with `followExport` and wait for the new clip; they show its end themselves.

import type { Backend } from "./backend";
import type { ClipMeta, ExportRequest, QueuedExport } from "./types";

/**
 * The clip with the facts of its original (WP-L2): a card shows its current version, and the
 * editor and the exports work on the original.
 */
export function originalOf(clip: ClipMeta): ClipMeta {
  return clip.edited === null ? clip : { ...clip, ...clip.edited.original };
}

/** A job of the export queue that a screen follows until it ends. */
export interface FollowedExport {
  /** The job ID, for `cancelExportJob`. */
  id: number;
  /** The card of the result. Rejects with the error text of the job, or with `cancelled`. */
  done: Promise<ClipMeta>;
}

/**
 * Adds `request` to the export queue. `onProgress` gets the encoded and the total length in
 * milliseconds while the job runs. Rejects at once when the request fails its check.
 */
export async function followExport(
  backend: Backend,
  request: ExportRequest,
  onProgress?: (doneMs: number, totalMs: number) => void,
): Promise<FollowedExport> {
  const { promise, resolve, reject } = Promise.withResolvers<ClipMeta>();
  // The job can end before the caller awaits `done`: that is not an unhandled rejection.
  promise.catch(() => undefined);
  let id: number | null = null;
  /** The last list of an event before the ID was known. */
  let early = null as QueuedExport[] | null;
  /** True after a list with the job: a later answer of `exportJobs` can be older. */
  let seen = false;
  let ended = false;
  const apply = (jobs: QueuedExport[]) => {
    if (id === null) {
      early = jobs;
      return;
    }
    if (ended) return;
    const job = jobs.find((j) => j.id === id);
    if (!job) {
      // A newer Save of the same clip replaced the waiting job (WP-L2): it never runs.
      if (seen) {
        ended = true;
        stop();
        reject(new Error("cancelled"));
      }
      return;
    }
    seen = true;
    const state = job.state;
    if (state.kind === "running") onProgress?.(state.done_ms, state.total_ms);
    else if (state.kind !== "queued") {
      ended = true;
      stop();
      if (state.kind === "done") resolve(state.clip);
      else reject(new Error(state.kind === "failed" ? state.error : "cancelled"));
    }
  };
  // Listen before the add, so no change of the new job is lost.
  const stop = backend.onEvent((event) => {
    if (event.type === "exports") apply(event.jobs);
  });
  try {
    id = await backend.queueExport(request);
  } catch (err) {
    stop();
    throw err;
  }
  if (early !== null) apply(early);
  if (!seen) {
    const jobs = await backend.exportJobs();
    if (!seen) apply(jobs);
  }
  return { id, done: promise };
}

// The status mark of a clip card (WP-MD3): 1 word in a corner of the picture, from state that
// the app has. `Broken` comes from the error event of the video of the card. No mark for a
// plain clip.

import type { QueuedExport } from "./types";

/** The export of a card in the export queue: it waits, or `part` of it is done (0 to 1). */
export type QueueState = { kind: "queued" } | { kind: "running"; part: number };

/** The status mark of a card. */
export type CardMark = { kind: "broken" } | { kind: "export"; percent: number } | { kind: "queued" } | { kind: "edited" };

/**
 * The export of the clip `path` in the queue: the running job first, else a waiting job. Only
 * export jobs (not subtitles jobs).
 */
export function queueState(path: string, jobs: QueuedExport[]): QueueState | null {
  let queued = false;
  for (const job of jobs) {
    if (job.clip_path !== path || job.kind !== "export") continue;
    const state = job.state;
    if (state.kind === "running") return { kind: "running", part: state.total_ms > 0 ? Math.min(1, state.done_ms / state.total_ms) : 0 };
    if (state.kind === "queued") queued = true;
  }
  return queued ? { kind: "queued" } : null;
}

/** The mark of a card. Order: `Broken`, the export that runs, the export that waits, `Edited`. */
export function cardMark(facts: { broken: boolean; queue: QueueState | null; edited: boolean }): CardMark | null {
  if (facts.broken) return { kind: "broken" };
  if (facts.queue?.kind === "running") return { kind: "export", percent: Math.round(facts.queue.part * 100) };
  if (facts.queue?.kind === "queued") return { kind: "queued" };
  if (facts.edited) return { kind: "edited" };
  return null;
}

/** The visible word of a mark: `Queued`, `Export 40%`, `Edited`, `Broken`. */
export function markText(mark: CardMark): string {
  switch (mark.kind) {
    case "broken":
      return "Broken";
    case "export":
      return `Export ${mark.percent}%`;
    case "queued":
      return "Queued";
    case "edited":
      return "Edited";
  }
}

/** The text of a mark for a screen reader. */
export function markSpoken(mark: CardMark): string {
  switch (mark.kind) {
    case "broken":
      return "broken, the file is missing or does not play";
    case "export":
      return `export ${mark.percent} percent done`;
    case "queued":
      return "export queued";
    case "edited":
      return "edited";
  }
}

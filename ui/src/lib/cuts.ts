import type { Segment } from "./types";

// The cuts of the editor (WP-X1, WP-U2F): split points divide the clip into
// parts, and each part is kept or removed. Pure functions, so `bun test` covers
// the rules without a page.

/** The splits and the removed parts of one clip. */
export interface Cuts {
  /** Split points in ms, ascending. */
  splits: number[];
  /** The start of each removed part. */
  removed: number[];
}

/** One part between 2 splits. */
export interface Part extends Segment {
  removed: boolean;
}

/** The shortest part that a split makes. */
export const MIN_PART_MS = 100;

/** The parts between the splits, from 0 to `durationMs`. */
export function partsOf(cuts: Cuts, durationMs: number): Part[] {
  const bounds = [0, ...cuts.splits, durationMs];
  return bounds.slice(0, -1).map((start, index) => ({ start_ms: start, end_ms: bounds[index + 1], removed: cuts.removed.includes(start) }));
}

/** The kept parts inside the selection, joined where they touch: what the export gets. */
export function keptSegments(parts: Part[], startMs: number, endMs: number): Segment[] {
  const kept: Segment[] = [];
  for (const part of parts) {
    if (part.removed) continue;
    const start = Math.max(part.start_ms, startMs);
    const end = Math.min(part.end_ms, endMs);
    if (end <= start) continue;
    const last = kept[kept.length - 1];
    if (last && last.end_ms === start) last.end_ms = end;
    else kept.push({ start_ms: start, end_ms: end });
  }
  return kept;
}

/** Split at `ms`. A split inside a removed part keeps both halves removed. Returns `cuts` when no split fits. */
export function addSplit(cuts: Cuts, ms: number, durationMs: number): Cuts {
  const at = Math.round(ms);
  if (at < MIN_PART_MS || at > durationMs - MIN_PART_MS || cuts.splits.some((s) => Math.abs(s - at) < MIN_PART_MS)) return cuts;
  const owner = partsOf(cuts, durationMs).find((part) => at > part.start_ms && at < part.end_ms);
  return {
    splits: [...cuts.splits, at].sort((a, b) => a - b),
    removed: owner?.removed ? [...cuts.removed, at] : cuts.removed,
  };
}

/**
 * Remove the split at `at` and join its 2 parts. The joined part is removed
 * only when both parts were removed, else it is kept.
 */
export function removeSplit(cuts: Cuts, at: number): Cuts {
  const index = cuts.splits.indexOf(at);
  if (index < 0) return cuts;
  const left = index === 0 ? 0 : cuts.splits[index - 1];
  const both = cuts.removed.includes(left) && cuts.removed.includes(at);
  return {
    splits: cuts.splits.filter((s) => s !== at),
    removed: cuts.removed.filter((start) => start !== at && (both || start !== left)),
  };
}

/** The split within 1 frame of `ms`, or `null`. */
export function splitNear(cuts: Cuts, ms: number, frameMs: number): number | null {
  return cuts.splits.find((s) => Math.abs(s - ms) <= frameMs) ?? null;
}

/** The `S` key: join the split under the playhead, or split there when there is none. */
export function splitOrJoin(cuts: Cuts, playheadMs: number, frameMs: number, durationMs: number): Cuts {
  const near = splitNear(cuts, playheadMs, frameMs);
  return near === null ? addSplit(cuts, playheadMs, durationMs) : removeSplit(cuts, near);
}

/** A key on a focused split line: `Delete` and `Backspace` join it. Returns `null` for other keys. */
export function splitLineKey(cuts: Cuts, at: number, key: string): Cuts | null {
  return key === "Delete" || key === "Backspace" ? removeSplit(cuts, at) : null;
}

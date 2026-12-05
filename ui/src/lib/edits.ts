// The edits of one clip in the editor (design/v2/spec.md sections 6.8 to 6.12):
// a port of fn8_types::edit::ClipEdits and the operations of the edit tools.
// Each operation returns a new value, or the same object when nothing changes,
// so the undo history is a list of values and `bun test` covers every rule.
// All times are clip times in ms: the time in the source file, before any speed.

import type { ClipEdits, Part, Segment, Speed, TextItem, TrackId, TrackMix } from "./types";

/** The shortest part that a split makes (fn8_types::edit::MIN_PART_MS). */
export const MIN_PART_MS = 100;
/** The shortest text item (fn8_types::edit::MIN_TEXT_MS). */
export const MIN_TEXT_MS = 500;
/** The length of a new text item (spec section 6.12 rule 1). */
export const TEXT_MS = 3_000;
/** The volume range of a lane in dB (fn8_types::edit::GAIN_DB_MIN and GAIN_DB_MAX). */
export const GAIN_DB_MIN = -24;
export const GAIN_DB_MAX = 12;
/** The speeds of the tools row, slow to fast. */
export const SPEEDS: Speed[] = ["0.5x", "1x", "2x", "4x"];
/** The play speed of each `Speed`. */
export const SPEED_FACTOR: Record<Speed, number> = { "0.5x": 0.5, "1x": 1, "2x": 2, "4x": 4 };
/** The text height as a part of the export picture height (fn8_types::edit::TextSize). */
export const TEXT_HEIGHT = { s: 0.05, m: 0.08, l: 0.12 } as const;

/** fn8_types::edit::KeptSegment: one range of clip time that the export keeps, with its speed. */
export interface KeptSegment extends Segment {
  speed: Speed;
}

/** A kept segment with its place in the export: `out_start_ms` to `out_end_ms`. */
export interface OutputSegment extends KeptSegment {
  out_start_ms: number;
  out_end_ms: number;
}

/** No edits: the whole clip, one part at 1x, no crop, no text, each track as recorded. */
export function newEdits(durationMs: number, tracks: TrackId[] = []): ClipEdits {
  return {
    start_ms: 0,
    end_ms: durationMs,
    parts: [{ start_ms: 0, end_ms: durationMs, removed: false, speed: "1x" }],
    crop_9x16: null,
    texts: [],
    tracks: tracks.map((id) => ({ id, gain_db: 0, muted: false })),
    mix_gain_db: 0,
    mix_muted: false,
    smooth: false,
  };
}

/** The length in the export of `clipMs` of clip time at `speed` (fn8_types::edit::Speed::output_ms). */
export function speedOutputMs(speed: Speed, clipMs: number): number {
  return Math.round(clipMs / SPEED_FACTOR[speed]);
}

/** ClipEdits::kept_segments: each part that is not removed, cut to the handles; neighbors with the same speed join. */
export function keptSegments(edits: ClipEdits): KeptSegment[] {
  const kept: KeptSegment[] = [];
  for (const part of edits.parts) {
    if (part.removed) continue;
    const start = Math.max(part.start_ms, edits.start_ms);
    const end = Math.min(part.end_ms, edits.end_ms);
    if (start >= end) continue;
    const last = kept[kept.length - 1];
    if (last && last.end_ms === start && last.speed === part.speed) last.end_ms = end;
    else kept.push({ start_ms: start, end_ms: end, speed: part.speed });
  }
  return kept;
}

/** ClipEdits::output_ms: the length of the export after cuts and speed. */
export function outputMs(edits: ClipEdits): number {
  return keptSegments(edits).reduce((sum, s) => sum + speedOutputMs(s.speed, s.end_ms - s.start_ms), 0);
}

/** ClipEdits::is_cuts_only: the edits that Save copy (a keyframe copy) can make. */
export function isCutsOnly(edits: ClipEdits): boolean {
  return (
    keptSegments(edits).every((s) => s.speed === "1x") &&
    edits.crop_9x16 === null &&
    edits.texts.length === 0 &&
    edits.tracks.every((t) => t.gain_db === 0 && !t.muted) &&
    edits.mix_gain_db === 0 &&
    !edits.mix_muted &&
    !edits.smooth
  );
}

/** True when the clip has an edit (spec section 6.8): anything other than `newEdits`. */
export function hasEdits(edits: ClipEdits, durationMs: number): boolean {
  const [first] = edits.parts;
  return !(
    edits.parts.length === 1 &&
    !first.removed &&
    first.speed === "1x" &&
    edits.start_ms === 0 &&
    edits.end_ms === durationMs &&
    isCutsOnly(edits)
  );
}

/** ClipEdits::validate: the error text of the first broken rule, or `null`. The texts are the Rust texts. */
export function validateEdits(edits: ClipEdits, durationMs: number): string | null {
  let at = 0;
  for (const part of edits.parts) {
    if (part.start_ms !== at || part.end_ms <= part.start_ms) return `the parts do not cover the clip from 0 to ${durationMs} ms without gaps`;
    if (part.end_ms - part.start_ms < MIN_PART_MS && edits.parts.length > 1) return `a part is shorter than ${MIN_PART_MS} ms`;
    at = part.end_ms;
  }
  if (at !== durationMs) return `the parts do not cover the clip from 0 to ${durationMs} ms without gaps`;
  if (edits.start_ms >= edits.end_ms || edits.end_ms > durationMs) return "the start and end handles are outside the clip or in the wrong order";
  if (keptSegments(edits).length === 0) return "the export keeps nothing";
  if (edits.crop_9x16 !== null && !(edits.crop_9x16 >= 0 && edits.crop_9x16 <= 1)) return "the crop position is outside 0.0 to 1.0";
  let previousEnd = 0;
  for (const [index, text] of edits.texts.entries()) {
    const fail = (reason: string) => `text item ${index}: ${reason}`;
    if (text.end_ms > durationMs || text.end_ms < text.start_ms + MIN_TEXT_MS) return fail("its time is outside the clip or shorter than 0.5 s");
    if (index > 0 && text.start_ms < previousEnd) return fail("it overlaps the text item before it");
    if (!(text.x >= 0 && text.x <= 1) || !(text.y >= 0 && text.y <= 1)) return fail("its position is outside the picture");
    if (text.text.trim() === "" || text.text.includes("\n")) return fail("it has no text or more than one line");
    previousEnd = text.end_ms;
  }
  const gainOk = (gain: number) => gain >= GAIN_DB_MIN && gain <= GAIN_DB_MAX;
  if (!gainOk(edits.mix_gain_db) || edits.tracks.some((t) => !gainOk(t.gain_db))) return `a volume is outside ${GAIN_DB_MIN} to ${GAIN_DB_MAX} dB`;
  for (const [index, track] of edits.tracks.entries()) {
    if (edits.tracks.slice(0, index).some((t) => t.id === track.id)) {
      return `track ${track.id[0].toUpperCase()}${track.id.slice(1)} appears twice`;
    }
  }
  return null;
}

/** The edits that the export and the library get: a text item without text (the user types it now) is left out. */
export function forExport(edits: ClipEdits): ClipEdits {
  const texts = edits.texts.filter((t) => t.text.trim() !== "");
  return texts.length === edits.texts.length ? edits : { ...edits, texts };
}

/** The part at `ms`: the part that contains it, the part at the right on a split, the last part at the end. */
export function partIndexAt(edits: ClipEdits, ms: number): number {
  const index = edits.parts.findIndex((p) => ms >= p.start_ms && ms < p.end_ms);
  return index < 0 ? (ms < 0 ? 0 : edits.parts.length - 1) : index;
}

/** The split points: the start of each part after the first. */
export function splitsOf(edits: ClipEdits): number[] {
  return edits.parts.slice(1).map((p) => p.start_ms);
}

/** The split within 1 frame of `ms` (half a ms of rounding allowed), or `null`. */
export function splitNear(edits: ClipEdits, ms: number, frameMs: number): number | null {
  return splitsOf(edits).find((s) => Math.abs(s - ms) <= frameMs + 0.5) ?? null;
}

function withParts(edits: ClipEdits, parts: Part[]): ClipEdits {
  return { ...edits, parts };
}

/**
 * Split at `ms` (spec section 6.9 rule 1). Both halves keep the speed and the state of the part.
 * Nothing changes at less than 1 frame (and 100 ms) from a split, or at less than 1 frame from a handle.
 */
export function splitAt(edits: ClipEdits, ms: number, frameMs: number): ClipEdits {
  const at = Math.round(ms);
  const index = partIndexAt(edits, at);
  const part = edits.parts[index];
  const gap = Math.max(MIN_PART_MS, frameMs);
  if (at - part.start_ms < gap || part.end_ms - at < gap) return edits;
  if (Math.abs(at - edits.start_ms) < frameMs || Math.abs(at - edits.end_ms) < frameMs) return edits;
  const parts = [...edits.parts];
  parts.splice(index, 1, { ...part, end_ms: at }, { ...part, start_ms: at });
  return withParts(edits, parts);
}

/**
 * Remove the split at `at` (WP-U2F): the 2 parts join with the speed of the left part.
 * The joined part is removed only when both parts were removed.
 */
export function joinSplit(edits: ClipEdits, at: number): ClipEdits {
  const index = edits.parts.findIndex((p, i) => i > 0 && p.start_ms === at);
  if (index < 0) return edits;
  const left = edits.parts[index - 1];
  const right = edits.parts[index];
  const parts = [...edits.parts];
  parts.splice(index - 1, 2, { start_ms: left.start_ms, end_ms: right.end_ms, removed: left.removed && right.removed, speed: left.speed });
  return withParts(edits, parts);
}

/** The key S: join the split at the playhead, or split there. */
export function splitOrJoin(edits: ClipEdits, ms: number, frameMs: number): ClipEdits {
  const near = splitNear(edits, ms, frameMs);
  return near === null ? splitAt(edits, ms, frameMs) : joinSplit(edits, near);
}

/** A drag of the split at `at` to `to` (spec section 6.9 rule 7): it stays between its neighbor splits. */
export function moveSplit(edits: ClipEdits, at: number, to: number, frameMs: number): ClipEdits {
  const index = edits.parts.findIndex((p, i) => i > 0 && p.start_ms === at);
  if (index < 0) return edits;
  const gap = Math.max(MIN_PART_MS, frameMs);
  const left = edits.parts[index - 1];
  const right = edits.parts[index];
  const ms = Math.round(Math.min(Math.max(to, left.start_ms + gap), right.end_ms - gap));
  if (ms === at || ms - left.start_ms < MIN_PART_MS || right.end_ms - ms < MIN_PART_MS) return edits;
  const parts = [...edits.parts];
  parts.splice(index - 1, 2, { ...left, end_ms: ms }, { ...right, start_ms: ms });
  return withParts(edits, parts);
}

/** True when Remove or Restore applies to the part at `ms`: Restore always, Remove when the export still keeps something. */
export function canToggleRemove(edits: ClipEdits, ms: number): boolean {
  const index = partIndexAt(edits, ms);
  if (edits.parts.length < 2) return false;
  if (edits.parts[index].removed) return true;
  return keptSegments(withParts(edits, edits.parts.map((p, i) => (i === index ? { ...p, removed: true } : p)))).length > 0;
}

/** Remove the part at `ms`, or restore it (spec section 6.9 rules 2 to 4). */
export function toggleRemove(edits: ClipEdits, ms: number): ClipEdits {
  if (!canToggleRemove(edits, ms)) return edits;
  const index = partIndexAt(edits, ms);
  return withParts(edits, edits.parts.map((p, i) => (i === index ? { ...p, removed: !p.removed } : p)));
}

/** Set the speed of the part at `ms` (spec section 6.10). A removed part keeps its speed. */
export function setSpeed(edits: ClipEdits, ms: number, speed: Speed): ClipEdits {
  const index = partIndexAt(edits, ms);
  const part = edits.parts[index];
  if (part.removed || part.speed === speed) return edits;
  return withParts(edits, edits.parts.map((p, i) => (i === index ? { ...p, speed } : p)));
}

/** The keys [ and ]: the next slower (-1) or faster (+1) speed for the part at `ms`. */
export function stepSpeed(edits: ClipEdits, ms: number, step: -1 | 1): ClipEdits {
  const current = edits.parts[partIndexAt(edits, ms)].speed;
  const next = SPEEDS[Math.min(Math.max(SPEEDS.indexOf(current) + step, 0), SPEEDS.length - 1)];
  return setSpeed(edits, ms, next);
}

/** Move the handles. Nothing changes when the export would keep nothing. */
export function setHandles(edits: ClipEdits, startMs: number, endMs: number): ClipEdits {
  const start = Math.round(startMs);
  const end = Math.round(endMs);
  if (start === edits.start_ms && end === edits.end_ms) return edits;
  const next = { ...edits, start_ms: start, end_ms: end };
  return start < end && keptSegments(next).length > 0 ? next : edits;
}

/** The width of the 9:16 crop of a `width` x `height` picture (fn8_ui::crop_9x16_width). */
export function cropWidth(width: number, height: number): number {
  return Math.min(Math.max(Math.round((height * 9) / 16 / 2) * 2, 2), width);
}

/** The crop frame as parts of the picture width: the left edge and the width. */
export function cropFrame(crop: number, width: number, height: number): { left: number; width: number } {
  const part = cropWidth(width, height) / width;
  return { left: crop * (1 - part), width: part };
}

/**
 * Turn the crop on at `crop` (0 left, 1 right of the free width), move it, or turn it off (`null`).
 * A text item outside the frame moves to the nearest place inside (spec section 6.11 rule 7):
 * `halfWidth(index)` is half the width of text item `index` as a part of the picture width.
 */
export function setCrop(edits: ClipEdits, crop: number | null, width: number, height: number, halfWidth: (index: number) => number = () => 0): ClipEdits {
  const value = crop === null ? null : Math.min(Math.max(crop, 0), 1);
  if (value === edits.crop_9x16) return edits;
  if (value === null) return { ...edits, crop_9x16: null };
  const frame = cropFrame(value, width, height);
  const texts = edits.texts.map((text, index) => {
    const half = Math.min(halfWidth(index), frame.width / 2);
    const x = Math.min(Math.max(text.x, frame.left + half), frame.left + frame.width - half);
    return x === text.x ? text : { ...text, x };
  });
  return { ...edits, crop_9x16: value, texts };
}

/**
 * Add a text item at `ms` (spec section 6.12 rule 1): 3.0 s long, or up to the end handle or the
 * next text item; at the center (of the crop frame with a crop), at 70% of the height, size M.
 * `null` when a text item is at `ms` or less than 0.5 s is free.
 */
export function addText(edits: ClipEdits, ms: number, width: number, height: number, durationMs: number): { edits: ClipEdits; index: number } | null {
  const at = Math.round(ms);
  if (edits.texts.some((t) => at >= t.start_ms && at < t.end_ms)) return null;
  const next = edits.texts.find((t) => t.start_ms > at);
  const end = Math.min(at + TEXT_MS, at < edits.end_ms ? edits.end_ms : durationMs, next?.start_ms ?? durationMs, durationMs);
  if (end - at < MIN_TEXT_MS) return null;
  const frame = edits.crop_9x16 === null ? null : cropFrame(edits.crop_9x16, width, height);
  const text: TextItem = { start_ms: at, end_ms: end, text: "", x: frame ? frame.left + frame.width / 2 : 0.5, y: 0.7, size: "m" };
  const texts = [...edits.texts, text].sort((a, b) => a.start_ms - b.start_ms);
  return { edits: { ...edits, texts }, index: texts.indexOf(text) };
}

/** Change text item `index`. */
export function setText(edits: ClipEdits, index: number, patch: Partial<Pick<TextItem, "text" | "x" | "y" | "size">>): ClipEdits {
  const text = edits.texts[index];
  if (!text || Object.entries(patch).every(([key, value]) => text[key as keyof TextItem] === value)) return edits;
  const next = { ...text, ...patch, x: Math.min(Math.max(patch.x ?? text.x, 0), 1), y: Math.min(Math.max(patch.y ?? text.y, 0), 1) };
  return { ...edits, texts: edits.texts.map((t, i) => (i === index ? next : t)) };
}

/** Remove text item `index`. */
export function removeText(edits: ClipEdits, index: number): ClipEdits {
  if (!edits.texts[index]) return edits;
  return { ...edits, texts: edits.texts.filter((_, i) => i !== index) };
}

/**
 * A drag in the text lane (spec section 6.12 rules 9 and 11): `start` moves the start, `end` the
 * end, `move` the whole bar to `ms`. The text item stays between its neighbors and 0.5 s long or longer.
 */
export function moveTextTime(edits: ClipEdits, index: number, mode: "start" | "end" | "move", ms: number, durationMs: number): ClipEdits {
  const text = edits.texts[index];
  if (!text) return edits;
  const low = index > 0 ? edits.texts[index - 1].end_ms : 0;
  const high = index < edits.texts.length - 1 ? edits.texts[index + 1].start_ms : durationMs;
  const at = Math.round(ms);
  let { start_ms, end_ms } = text;
  if (mode === "start") start_ms = Math.min(Math.max(at, low), end_ms - MIN_TEXT_MS);
  else if (mode === "end") end_ms = Math.max(Math.min(at, high), start_ms + MIN_TEXT_MS);
  else {
    const length = end_ms - start_ms;
    start_ms = Math.min(Math.max(at, low), high - length);
    end_ms = start_ms + length;
  }
  if (start_ms === text.start_ms && end_ms === text.end_ms) return edits;
  return { ...edits, texts: edits.texts.map((t, i) => (i === index ? { ...t, start_ms, end_ms } : t)) };
}

/** The volume and mute of the lane of track `id`. */
export function trackMix(edits: ClipEdits, id: TrackId): TrackMix {
  return edits.tracks.find((t) => t.id === id) ?? { id, gain_db: 0, muted: false };
}

const clampGain = (gain: number) => Math.min(Math.max(Math.round(gain), GAIN_DB_MIN), GAIN_DB_MAX);

/** Change the volume or the mute of the lane of track `id` (spec section 6.13). */
export function setTrack(edits: ClipEdits, id: TrackId, patch: Partial<Pick<TrackMix, "gain_db" | "muted">>): ClipEdits {
  const current = trackMix(edits, id);
  const next = { ...current, ...patch, gain_db: clampGain(patch.gain_db ?? current.gain_db) };
  if (next.gain_db === current.gain_db && next.muted === current.muted && edits.tracks.some((t) => t.id === id)) return edits;
  const tracks = edits.tracks.some((t) => t.id === id) ? edits.tracks.map((t) => (t.id === id ? next : t)) : [...edits.tracks, next];
  return { ...edits, tracks };
}

/** Change the volume or the mute of the `Mix` lane of an old clip (spec section 6.14). */
export function setMix(edits: ClipEdits, patch: { gain_db?: number; muted?: boolean }): ClipEdits {
  const gain = clampGain(patch.gain_db ?? edits.mix_gain_db);
  const muted = patch.muted ?? edits.mix_muted;
  if (gain === edits.mix_gain_db && muted === edits.mix_muted) return edits;
  return { ...edits, mix_gain_db: gain, mix_muted: muted };
}

/** The kept segments with their place in the export. */
export function outputSegments(edits: ClipEdits): OutputSegment[] {
  let at = 0;
  return keptSegments(edits).map((s) => {
    const out = { ...s, out_start_ms: at, out_end_ms: at + speedOutputMs(s.speed, s.end_ms - s.start_ms) };
    at = out.out_end_ms;
    return out;
  });
}

/** The time in the export of clip time `ms`. A dropped time gives the start of the next kept segment. */
export function clipToOutput(edits: ClipEdits, ms: number): number {
  const segments = outputSegments(edits);
  for (const s of segments) {
    if (ms < s.start_ms) return s.out_start_ms;
    if (ms < s.end_ms) return s.out_start_ms + (ms - s.start_ms) / SPEED_FACTOR[s.speed];
  }
  return segments.at(-1)?.out_end_ms ?? 0;
}

/** The clip time and the speed at export time `outMs`, or `null` at the end of the export. */
export function outputToClip(edits: ClipEdits, outMs: number): { ms: number; speed: Speed } | null {
  for (const s of outputSegments(edits)) {
    if (outMs < s.out_end_ms) {
      const ms = s.start_ms + Math.max(outMs - s.out_start_ms, 0) * SPEED_FACTOR[s.speed];
      return { ms: Math.min(ms, s.end_ms), speed: s.speed };
    }
  }
  return null;
}

/** True when the export keeps clip time `ms`. */
export function isKept(edits: ClipEdits, ms: number): boolean {
  return keptSegments(edits).some((s) => ms >= s.start_ms && ms < s.end_ms);
}

/** The index of the text item that the picture shows at `ms`, or -1 (spec section 6.12 rule 12). */
export function textIndexAt(edits: ClipEdits, ms: number): number {
  if (!isKept(edits, ms)) return -1;
  return edits.texts.findIndex((t) => ms >= t.start_ms && ms < t.end_ms);
}

/** The edits with the end handle moved so that the export is `ms` long or shorter. */
export function truncateOutput(edits: ClipEdits, ms: number): ClipEdits {
  if (outputMs(edits) <= ms) return edits;
  for (const s of outputSegments(edits)) {
    if (ms < s.out_end_ms) {
      const end = Math.round(s.start_ms + Math.max(ms - s.out_start_ms, 0) * SPEED_FACTOR[s.speed]);
      return { ...edits, end_ms: Math.max(end, edits.start_ms + 1) };
    }
  }
  return edits;
}

/**
 * Edits of a clip of `durationMs` that keep exactly `segments` at 1x (for the size of a
 * keyframe copy): the handles at the first start and the last end, a removed part for each gap.
 */
export function editsOfSegments(segments: Segment[], durationMs: number): ClipEdits {
  const parts: Part[] = [];
  let at = 0;
  for (const [index, s] of segments.entries()) {
    if (index > 0) {
      parts.push({ start_ms: at, end_ms: s.start_ms, removed: true, speed: "1x" });
      at = s.start_ms;
    }
    const end = index === segments.length - 1 ? durationMs : s.end_ms;
    parts.push({ start_ms: at, end_ms: end, removed: false, speed: "1x" });
    at = end;
  }
  return { ...newEdits(durationMs), start_ms: segments[0]?.start_ms ?? 0, end_ms: segments.at(-1)?.end_ms ?? durationMs, parts };
}

/** The length of the removed parts inside the selection. */
export function removedMs(edits: ClipEdits): number {
  return edits.parts
    .filter((p) => p.removed)
    .reduce((sum, p) => sum + Math.max(0, Math.min(p.end_ms, edits.end_ms) - Math.max(p.start_ms, edits.start_ms)), 0);
}

/** The kept parts inside the selection with a speed other than 1x. */
export function speedParts(edits: ClipEdits): Part[] {
  return edits.parts.filter((p) => !p.removed && p.speed !== "1x" && p.end_ms > edits.start_ms && p.start_ms < edits.end_ms);
}

/**
 * The undo history of the open clip (spec section 6.8 rule 4): Ctrl+Z and Ctrl+Y. Changes with the
 * same `key` within `mergeMs` (a drag, a slider, typing) make one step.
 */
export class EditHistory {
  private past: ClipEdits[] = [];
  private future: ClipEdits[] = [];
  private lastKey: string | null = null;
  private lastAt = 0;

  constructor(private readonly mergeMs = 800) {}

  /** Record that `before` becomes the next value. */
  push(before: ClipEdits, key: string | null = null, now = Date.now()) {
    const merge = key !== null && key === this.lastKey && now - this.lastAt <= this.mergeMs;
    if (!merge) this.past.push(before);
    this.future = [];
    this.lastKey = key;
    this.lastAt = now;
  }

  /** The value before `current`, or `null`. */
  undo(current: ClipEdits): ClipEdits | null {
    const before = this.past.pop();
    if (!before) return null;
    this.future.push(current);
    this.lastKey = null;
    return before;
  }

  /** The value that `undo` took back, or `null`. */
  redo(current: ClipEdits): ClipEdits | null {
    const after = this.future.pop();
    if (!after) return null;
    this.past.push(current);
    this.lastKey = null;
    return after;
  }

  get canUndo(): boolean {
    return this.past.length > 0;
  }

  get canRedo(): boolean {
    return this.future.length > 0;
  }
}

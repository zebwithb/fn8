// The waveform of a sound lane (design/v2/spec.md section 6.13): the levels of
// each column, the SVG shape of steps, and the peak level of the kept parts.

import type { LevelColumn, Segment, TrackAudio } from "./types";

/** A level at or below this has no height in a lane: the center line. */
export const WAVE_FLOOR_DB = -48;
/** The lowest level reading (fn8_types::tracks::LEVEL_FLOOR_DB). Silence reads as this value. */
export const LEVEL_FLOOR_DB = -96;
/** One waveform column for each 3 px of a lane. */
export const COLUMN_PX = 3;

/**
 * The levels of `audio` in `columns` equal parts of `spanMs` from the clip time zero: for each
 * part the peak and the RMS over all channels in dB, not below LEVEL_FLOOR_DB.
 * The same rules as the levels of fn8_media::track_levels.
 */
export function levelsOf(audio: TrackAudio, spanMs: number, columns: number): LevelColumn[] {
  const channels = Math.max(audio.channels, 1);
  const spanFrames = Math.max(Math.floor((spanMs * audio.sampleRate) / 1000), 1);
  const startFrame = Math.trunc((audio.startMs * audio.sampleRate) / 1000);
  const peak = new Float64Array(columns);
  const sumSq = new Float64Array(columns);
  const count = new Float64Array(columns);
  const frames = Math.floor(audio.samples.length / channels);
  for (let frame = 0; frame < frames; frame += 1) {
    const at = startFrame + frame;
    if (at < 0) continue;
    const column = Math.min(Math.floor((at * columns) / spanFrames), columns - 1);
    for (let c = 0; c < channels; c += 1) {
      const sample = audio.samples[frame * channels + c];
      const a = Math.abs(sample);
      if (a > peak[column]) peak[column] = a;
      sumSq[column] += sample * sample;
    }
    count[column] += channels;
  }
  const toDb = (linear: number) => (linear > 0 ? Math.max(20 * Math.log10(linear), LEVEL_FLOOR_DB) : LEVEL_FLOOR_DB);
  return Array.from({ length: columns }, (_, c): LevelColumn => [toDb(peak[c]), toDb(count[c] > 0 ? Math.sqrt(sumSq[c] / count[c]) : 0)]);
}

/**
 * The shape of steps for levels in dB, mirrored around the center line of a box of
 * `levels.length` x 100 units: the edge is 0 dB, the center WAVE_FLOOR_DB. Straight lines only.
 */
export function wavePath(levels: number[]): string {
  const halves = levels.map((level) => Math.min(Math.max((level - WAVE_FLOOR_DB) / -WAVE_FLOOR_DB, 0), 1) * 48);
  const number = (value: number) => String(Math.round(value * 10) / 10);
  let path = "M0 50";
  halves.forEach((half, index) => (path += `V${number(50 - half)}H${index + 1}`));
  path += "V50";
  for (let index = halves.length - 1; index >= 0; index -= 1) path += `V${number(50 + halves[index])}H${index}`;
  return `${path}Z`;
}

/**
 * The peak level of the kept parts (spec section 6.13 rule 5): the highest column peak whose
 * center is in a kept segment, plus `gainDb`. `null` when no column is kept.
 */
export function keptPeakDb(levels: LevelColumn[], durationMs: number, kept: Segment[], gainDb: number): number | null {
  let best: number | null = null;
  levels.forEach(([peak], index) => {
    const at = ((index + 0.5) / levels.length) * durationMs;
    if (peak <= LEVEL_FLOOR_DB || !kept.some((s) => at >= s.start_ms && at < s.end_ms)) return;
    best = Math.max(best ?? -Infinity, peak + gainDb);
  });
  return best;
}

/** A level with a sign and 1 decimal: "-3.1 dB", "+2.9 dB". */
export function dbText(db: number): string {
  const rounded = Math.round(db * 10) / 10;
  return `${rounded >= 0 ? "+" : "-"}${Math.abs(rounded).toFixed(1)} dB`;
}

/** A volume in whole dB with a sign: "+0 dB", "-6 dB". */
export function gainText(gainDb: number): string {
  return `${gainDb >= 0 ? "+" : "-"}${Math.abs(gainDb)} dB`;
}

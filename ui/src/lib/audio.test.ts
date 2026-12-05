import { describe, expect, test } from "bun:test";

import { deinterleave, laneGain, stretch } from "./audio";
import { mockTrackAudio } from "./mock";
import type { TrackAudio } from "./types";
import { LEVEL_FLOOR_DB, dbText, gainText, keptPeakDb, levelsOf, wavePath } from "./waveform";

const RATE = 8_000;

/** A sine of `hz` at `level` for `seconds`. */
function tone(hz: number, seconds: number, level = 0.5): Float32Array {
  return Float32Array.from({ length: Math.round(seconds * RATE) }, (_, i) => level * Math.sin((2 * Math.PI * hz * i) / RATE));
}

/** The strongest of `candidates` (Hz) in `samples`: the Goertzel power of each. */
function strongest(samples: Float32Array, candidates: number[]): number {
  const power = (hz: number) => {
    const k = 2 * Math.cos((2 * Math.PI * hz) / RATE);
    let s1 = 0;
    let s2 = 0;
    for (const x of samples) [s1, s2] = [x + k * s1 - s2, s1];
    return s1 * s1 + s2 * s2 - k * s1 * s2;
  };
  return candidates.reduce((best, hz) => (power(hz) > power(best) ? hz : best));
}

describe("waveform", () => {
  test("levels split the span into columns from time zero, like fn8_media::track_levels", () => {
    // 1 s mono at half level that starts 0.5 s after time zero, in a 2 s span.
    const samples = new Float32Array(RATE);
    samples.fill(0.5, 0, RATE / 2);
    const audio: TrackAudio = { sampleRate: RATE, channels: 1, startMs: 500, gainDb: 0, samples };
    const columns = levelsOf(audio, 2_000, 4);
    const half = 20 * Math.log10(0.5);
    expect(columns[0]).toEqual([LEVEL_FLOOR_DB, LEVEL_FLOOR_DB]);
    expect(columns[1][0]).toBeCloseTo(half, 4);
    expect(columns[1][1]).toBeCloseTo(half, 4);
    expect(columns[2]).toEqual([LEVEL_FLOOR_DB, LEVEL_FLOOR_DB]);
  });

  test("the shape is steps of straight lines around the center: 0 dB at the edge, -48 dB at the center", () => {
    expect(wavePath([0, -48, -24])).toBe("M0 50V2H1V50H2V26H3V50V74H2V50H1V98H0Z");
  });

  test("the peak level counts only the kept parts, after the volume", () => {
    const columns: [number, number][] = [
      [-3, -9],
      [-1, -6],
      [-20, -30],
      [LEVEL_FLOOR_DB, LEVEL_FLOOR_DB],
    ];
    expect(keptPeakDb(columns, 40_000, [{ start_ms: 20_000, end_ms: 40_000 }], 0)).toBe(-20);
    expect(keptPeakDb(columns, 40_000, [{ start_ms: 0, end_ms: 40_000 }], 6)).toBe(5);
    expect(keptPeakDb(columns, 40_000, [{ start_ms: 30_000, end_ms: 40_000 }], 0)).toBeNull();
    expect([dbText(-3.14), dbText(2.94), gainText(0), gainText(-6)]).toEqual(["-3.1 dB", "+2.9 dB", "+0 dB", "-6 dB"]);
  });

  test("the mock tracks are loud in the fights and silent between the words", () => {
    const game = levelsOf(mockTrackAudio("game", 60_000), 60_000, 240);
    const mic = levelsOf(mockTrackAudio("mic", 60_000), 60_000, 240);
    expect(game[Math.round(0.635 * 240)][1]).toBeGreaterThan(game[Math.round(0.1 * 240)][1] + 12);
    expect(mic[Math.round(0.1 * 240)][0]).toBe(LEVEL_FLOOR_DB);
    expect(mic[Math.round(0.65 * 240)][1]).toBeGreaterThan(-30);
  });
});

describe("sound of the player", () => {
  test("a part at 2x lasts half as long and keeps its pitch", () => {
    const [fast] = stretch([tone(500, 2)], 2, RATE);
    expect(fast.length).toBe(RATE);
    expect(strongest(fast.subarray(800, 7200), [250, 500, 1000])).toBe(500);
    const [slow] = stretch([tone(500, 1)], 0.5, RATE);
    expect(slow.length).toBe(2 * RATE);
    expect(strongest(slow.subarray(800, 15200), [250, 500, 1000])).toBe(500);
  });

  test("a lane gain is the file gain, then the lane volume; mute is silence", () => {
    expect(laneGain({ fileGainDb: 0, gainDb: 0, muted: false })).toBe(1);
    expect(laneGain({ fileGainDb: 3, gainDb: -9, muted: false })).toBeCloseTo(0.5012, 3);
    expect(laneGain({ fileGainDb: 3, gainDb: 0, muted: true })).toBe(0);
  });

  test("interleaved samples split into channels", () => {
    const audio: TrackAudio = { sampleRate: RATE, channels: 2, startMs: 0, gainDb: 0, samples: new Float32Array([1, 2, 3, 4]) };
    expect(deinterleave(audio).map((c) => [...c])).toEqual([
      [1, 3],
      [2, 4],
    ]);
  });
});

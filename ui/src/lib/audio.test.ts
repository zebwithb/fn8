import { describe, expect, test } from "bun:test";

import { deinterleave, laneGain, parseTrackAudio, stretch } from "./audio";
import { newEdits } from "./edits";
import { mockTrackAudio } from "./mock";
import { Player } from "./player";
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

  test("parseTrackAudio parses 30 s of 48 kHz stereo in under 1 ms with exact header and samples", () => {
    const sampleRate = 48_000;
    const channels = 2;
    const sampleCount = sampleRate * channels * 30;
    const buffer = new ArrayBuffer(24 + sampleCount * 4);
    const view = new DataView(buffer);
    view.setUint32(0, sampleRate, true);
    view.setUint32(4, channels, true);
    view.setFloat64(8, 125.5, true);
    view.setFloat64(16, -3.25, true);
    const expected = new Float32Array(buffer, 24, sampleCount);
    expected[0] = 0.25;
    expected[1] = -0.5;
    expected[sampleCount - 1] = 0.75;

    // Warmup then measure average over 5 parses.
    parseTrackAudio(buffer);
    const t0 = performance.now();
    let parsed!: TrackAudio;
    for (let i = 0; i < 5; i += 1) parsed = parseTrackAudio(buffer);
    const avgMs = (performance.now() - t0) / 5;

    expect(parsed.sampleRate).toBe(sampleRate);
    expect(parsed.channels).toBe(channels);
    expect(parsed.startMs).toBe(125.5);
    expect(parsed.gainDb).toBe(-3.25);
    expect(parsed.samples.length).toBe(sampleCount);
    expect(parsed.samples[0]).toBe(0.25);
    expect(parsed.samples[1]).toBe(-0.5);
    expect(parsed.samples[sampleCount - 1]).toBe(0.75);
    expect(avgMs).toBeLessThan(1.0);
  });

  test("Player pauses when document becomes hidden and throttles onTime to video fps", async () => {
    const prevDocument = globalThis.document;
    const prevRaf = globalThis.requestAnimationFrame;
    const prevCaf = globalThis.cancelAnimationFrame;
    const prevGainNode = (globalThis as Record<string, unknown>).GainNode;
    const prevCompNode = (globalThis as Record<string, unknown>).DynamicsCompressorNode;

    const listeners = new Map<string, Set<() => void>>();
    let hidden = false;
    const fakeDocument = {
      get hidden() {
        return hidden;
      },
      addEventListener(type: string, fn: () => void) {
        if (!listeners.has(type)) listeners.set(type, new Set());
        listeners.get(type)!.add(fn);
      },
      removeEventListener(type: string, fn: () => void) {
        listeners.get(type)?.delete(fn);
      },
    };
    const rafQueue: ((now: number) => void)[] = [];
    let rafId = 0;

    class FakeParam {
      value = 1;
      setValueAtTime(v: number) {
        this.value = v;
      }
    }
    class FakeNode {
      gain = new FakeParam();
      connect() {}
      disconnect() {}
    }
    const fakeContext = {
      currentTime: 0,
      destination: new FakeNode(),
      async resume() {},
      async close() {},
      createMediaElementSource() {
        return new FakeNode();
      },
    } as unknown as AudioContext;

    let pausedCount = 0;
    const fakeVideo = {
      currentTime: 0,
      playbackRate: 1,
      muted: false,
      async play() {},
      pause() {
        pausedCount += 1;
      },
    } as unknown as HTMLVideoElement;

    Object.assign(globalThis, {
      document: fakeDocument,
      requestAnimationFrame: (cb: (now: number) => void) => {
        rafQueue.push(cb);
        return ++rafId;
      },
      cancelAnimationFrame: () => {
        rafQueue.length = 0;
      },
      GainNode: FakeNode,
      DynamicsCompressorNode: FakeNode,
    });

    try {
      const times: number[] = [];
      const states: boolean[] = [];
      const player = new Player(
        fakeVideo,
        newEdits(10_000),
        { kind: "mix", gainDb: 0, muted: false },
        (ms) => times.push(ms),
        (on) => states.push(on),
        () => fakeContext,
        30,
      );
      await player.play(0);
      expect(player.playing).toBe(true);

      // Simulate 1 second of 240 Hz rAF ticks (240 ticks, 4.167 ms apart) on a 30 fps clip.
      for (let i = 0; i < 240; i += 1) {
        const now = i * (1000 / 240);
        fakeVideo.currentTime = now / 1000;
        const cb = rafQueue.shift();
        if (cb) cb(now);
      }
      expect(times.length).toBeGreaterThanOrEqual(25);
      expect(times.length).toBeLessThanOrEqual(35);

      // Hiding the page pauses playback immediately.
      hidden = true;
      for (const fn of listeners.get("visibilitychange") ?? []) fn();
      expect(player.playing).toBe(false);
      expect(pausedCount).toBe(1);
      expect(states).toEqual([true, false]);
      player.destroy();
    } finally {
      Object.assign(globalThis, {
        document: prevDocument,
        requestAnimationFrame: prevRaf,
        cancelAnimationFrame: prevCaf,
        GainNode: prevGainNode,
        DynamicsCompressorNode: prevCompNode,
      });
    }
  });
});

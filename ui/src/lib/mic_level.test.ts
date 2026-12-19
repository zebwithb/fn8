import { describe, expect, test } from "bun:test";

import { cellsLit, MIC_CELLS, MIC_FLOOR_DB, MIC_HOLD, MicBallistics, micState, micView, TIP_MIC_HELD, TIP_MIC_LIVE, TIP_MIC_LOUD } from "./mic_level";

/** The bar and the peak mark after each reading. */
function run(peaks: number[]): [number, number][] {
  const bar = new MicBallistics();
  return peaks.map((value) => {
    const frame = bar.push(value);
    return [frame.shown, frame.peak];
  });
}

describe("the scale of the bar (spec section 25.5)", () => {
  test("cell k is lit above -60 + 2 (k - 1) dB", () => {
    expect(cellsLit(-60)).toBe(0);
    expect(cellsLit(-61)).toBe(0);
    expect(cellsLit(-59)).toBe(1);
    expect(cellsLit(-58)).toBe(1);
    expect(cellsLit(-57)).toBe(2);
    expect(cellsLit(-14)).toBe(23);
    expect(cellsLit(-6)).toBe(27);
    expect(cellsLit(-2)).toBe(29);
    expect(cellsLit(-1)).toBe(30);
    expect(cellsLit(0)).toBe(MIC_CELLS);
  });
});

describe("the motion (spec section 25.7)", () => {
  test("1 word, then silence, as the sheet of components-mic.html", () => {
    // MIC_WORD of design/v2/build.py: the frames at 0.0, 0.1, 0.2, 0.3, 0.5, 0.8, 1.2 and 2.2 s.
    const frames = run([-57, -20, -9, -12, -15, ...Array<number>(25).fill(-57)]);
    expect(frames[0]).toEqual([-57, -57]);
    expect(frames[1]).toEqual([-20, -20]);
    expect(frames[2]).toEqual([-9, -9]);
    expect(frames[3]).toEqual([-12, -9]);
    expect(frames[5]).toEqual([-19, -9]);
    expect(frames[8]).toEqual([-31, -9]);
    expect(frames[12]).toEqual([-47, -9]);
    expect(frames[22]).toEqual([-57, -57]);
  });

  test("the bar rises at once and falls at most 4 dB in 1 update", () => {
    const frames = run([-10, -60, -60, -60]);
    expect(frames.map(([shown]) => shown)).toEqual([-10, -14, -18, -22]);
  });

  test("the peak mark holds 20 updates, then goes to the bar, not lower than the bar", () => {
    const frames = run([-5, ...Array<number>(MIC_HOLD).fill(-30)]);
    expect(frames[MIC_HOLD - 1][1]).toBe(-5);
    expect(frames[MIC_HOLD]).toEqual([-30, -30]);
    // A higher level takes the mark at once.
    expect(run([-30, -20])[1]).toEqual([-20, -20]);
  });

  test("a reset starts again at -60 dB", () => {
    const bar = new MicBallistics();
    bar.push(-3);
    expect(bar.reset()).toEqual({ shown: MIC_FLOOR_DB, peak: MIC_FLOOR_DB });
    expect(bar.push(-50)).toEqual({ shown: -50, peak: -50 });
  });
});

describe("the states (spec section 25.6, way 2)", () => {
  test("Microphone off is Off; the stream of the app gives the rest", () => {
    expect(micState(false, "open")).toBe("off");
    expect(micState(true, null)).toBe("reconnecting");
    expect(micState(true, "reopening")).toBe("reconnecting");
    expect(micState(true, "failed")).toBe("failed");
    expect(micState(true, "muted")).toBe("muted");
    expect(micState(true, "open")).toBe("live");
  });

  test("push-to-talk with its key up is Held while the stream is open; a fault shows over it; Microphone off stays Off (WP-MD5)", () => {
    expect(micState(true, "open", true)).toBe("held");
    expect(micState(true, "muted", true)).toBe("muted");
    expect(micState(true, "failed", true)).toBe("failed");
    expect(micState(true, "reopening", true)).toBe("reconnecting");
    expect(micState(true, null, true)).toBe("reconnecting");
    expect(micState(false, "open", true)).toBe("off");
    expect(micState(true, "open", false)).toBe("live");
    expect(micView("held", { shown: -14, peak: -9 })).toMatchObject({ lit: 0, readout: null, valueText: "Held", word: "Held", mark: null, tip: TIP_MIC_HELD });
  });

  test("live: lit cells, the peak mark, the readout and the value of the meter", () => {
    const view = micView("live", { shown: -14, peak: -9 });
    expect(view).toMatchObject({ lit: 23, peakCell: 26, readout: "-9 dB", loud: false, valueNow: -9, valueText: "-9 dB", word: "", mark: null, tip: TIP_MIC_LIVE });
  });

  test("Loud shows exactly while the peak mark is in the top cell", () => {
    expect(micView("live", { shown: -3, peak: -1 })).toMatchObject({ loud: true, valueText: "-1 dB, loud", tip: TIP_MIC_LOUD, peakCell: 30 });
    expect(micView("live", { shown: -3, peak: -2 })).toMatchObject({ loud: false, valueText: "-2 dB", tip: TIP_MIC_LIVE });
  });

  test("silence before Muted reads -60 dB with no lit cell and no peak mark", () => {
    expect(micView("live", { shown: -60, peak: -60 })).toMatchObject({ lit: 0, peakCell: 0, readout: "-60 dB", valueNow: -60, valueText: "-60 dB" });
  });

  test("each state with no sound: no cell, no readout, no Loud, the value -60 and the word", () => {
    const words = { muted: ["Muted", "warning"], reconnecting: ["Reconnecting", "wait"], failed: ["Cannot open", "fail"], held: ["Held", null], off: ["Off", null] } as const;
    for (const [state, [word, mark]] of Object.entries(words)) {
      const view = micView(state as keyof typeof words, { shown: -3, peak: -1 });
      expect(view).toMatchObject({ lit: 0, peakCell: 0, readout: null, loud: false, valueNow: -60, valueText: word, word, mark });
    }
  });
});

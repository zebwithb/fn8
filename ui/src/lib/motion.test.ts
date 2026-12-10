import { describe, expect, test } from "bun:test";

import { cubicBezier, easeIn, easeOut, parseCssMs, QUICK_DURATIONS } from "./motion";

describe("motion helper", () => {
  test("Quick variant durations match spec section 23.1", () => {
    expect(QUICK_DURATIONS).toEqual({
      fast: 100,
      enter: 130,
      exit: 100,
      move: 150,
      screen: 180,
    });
  });

  test("parseCssMs parses ms, s, and 0", () => {
    expect(parseCssMs("0ms")).toBe(0);
    expect(parseCssMs("0s")).toBe(0);
    expect(parseCssMs("0")).toBe(0);
    expect(parseCssMs("130ms")).toBe(130);
    expect(parseCssMs("0.18s")).toBe(180);
    expect(parseCssMs(" 100ms ")).toBe(100);
    expect(parseCssMs("")).toBeNull();
  });

  test("easeOut and easeIn stay monotonic inside [0, 1] with zero overshoot", () => {
    for (const fn of [easeOut, easeIn, cubicBezier(0.2, 0, 0, 1)]) {
      expect(fn(0)).toBe(0);
      expect(fn(1)).toBe(1);
      let prev = 0;
      for (let i = 1; i <= 100; i++) {
        const y = fn(i / 100);
        expect(y).toBeGreaterThanOrEqual(prev - 1e-6);
        expect(y).toBeGreaterThanOrEqual(0);
        expect(y).toBeLessThanOrEqual(1);
        prev = y;
      }
    }
    // Ease-out decelerates (above linear at midpoint); ease-in accelerates (below linear at midpoint).
    expect(easeOut(0.5)).toBeGreaterThan(0.75);
    expect(easeIn(0.5)).toBeLessThan(0.35);
  });
});

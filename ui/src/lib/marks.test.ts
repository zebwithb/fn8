// B and Shift+B of the editor (WP-MD6): the playhead goes to the next or the previous press of the mark key.

import { describe, expect, test } from "bun:test";

import { stepMark } from "./marks";

describe("next and previous mark", () => {
  const marks = [21_000, 8_500, 47_300];

  test("B goes to the next mark, Shift+B to the previous one", () => {
    expect(stepMark(marks, 0, 1)).toBe(8_500);
    expect(stepMark(marks, 10_000, 1)).toBe(21_000);
    expect(stepMark(marks, 10_000, -1)).toBe(8_500);
    expect(stepMark(marks, 60_000, -1)).toBe(47_300);
  });

  test("a playhead on a mark goes on to the mark after or before it", () => {
    expect(stepMark(marks, 21_000, 1)).toBe(47_300);
    expect(stepMark(marks, 21_000, -1)).toBe(8_500);
    // The seek of the player can land a little off the mark.
    expect(stepMark(marks, 21_000.6, 1)).toBe(47_300);
    expect(stepMark(marks, 20_999.4, -1)).toBe(8_500);
  });

  test("past the last or before the first mark, and no mark, give nothing", () => {
    expect(stepMark(marks, 47_300, 1)).toBeUndefined();
    expect(stepMark(marks, 8_500, -1)).toBeUndefined();
    expect(stepMark([], 5_000, 1)).toBeUndefined();
    expect(stepMark([], 5_000, -1)).toBeUndefined();
  });
});

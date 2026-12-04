import { describe, expect, test } from "bun:test";

import { addSplit, keptSegments, partsOf, removeSplit, splitLineKey, splitOrJoin, type Cuts } from "./cuts";

const DURATION = 30_000;
const FRAME = 1000 / 60;
/** Splits at 10 s and 20 s, so 3 parts start at 0, 10 000 and 20 000. */
const three = (removed: number[]): Cuts => ({ splits: [10_000, 20_000], removed });

describe("join rule", () => {
  test("kept + kept gives a kept part", () => {
    expect(removeSplit(three([]), 10_000)).toEqual({ splits: [20_000], removed: [] });
  });

  test("kept + removed gives a kept part, both orders", () => {
    expect(removeSplit(three([10_000]), 10_000)).toEqual({ splits: [20_000], removed: [] });
    expect(removeSplit(three([0]), 10_000)).toEqual({ splits: [20_000], removed: [] });
    expect(removeSplit(three([10_000]), 20_000)).toEqual({ splits: [10_000], removed: [] });
  });

  test("removed + removed gives a removed part", () => {
    expect(removeSplit(three([10_000, 20_000]), 20_000)).toEqual({ splits: [10_000], removed: [10_000] });
    expect(removeSplit(three([0, 10_000]), 10_000)).toEqual({ splits: [20_000], removed: [0] });
  });

  test("other removed parts stay removed", () => {
    expect(removeSplit(three([0, 20_000]), 10_000)).toEqual({ splits: [20_000], removed: [20_000] });
  });
});

describe("keys", () => {
  test("S on a split joins, within 1 frame", () => {
    const joined = splitOrJoin(three([10_000]), 10_000 + FRAME, FRAME, DURATION);
    expect(joined).toEqual({ splits: [20_000], removed: [] });
  });

  test("S away from a split splits", () => {
    expect(splitOrJoin(three([]), 15_000, FRAME, DURATION).splits).toEqual([10_000, 15_000, 20_000]);
    expect(splitOrJoin(three([]), 10_000 + 6 * FRAME, FRAME, DURATION).splits).toEqual([10_000, 10_100, 20_000]);
  });

  test("Delete and Backspace on a focused split join, other keys do nothing", () => {
    expect(splitLineKey(three([0, 10_000]), 10_000, "Delete")).toEqual({ splits: [20_000], removed: [0] });
    expect(splitLineKey(three([]), 20_000, "Backspace")).toEqual({ splits: [10_000], removed: [] });
    expect(splitLineKey(three([]), 20_000, "Enter")).toBeNull();
  });
});

describe("segments", () => {
  test("a join of a kept and a removed part exports the joined range", () => {
    const before = three([10_000]);
    expect(keptSegments(partsOf(before, DURATION), 0, DURATION)).toEqual([
      { start_ms: 0, end_ms: 10_000 },
      { start_ms: 20_000, end_ms: 30_000 },
    ]);
    const after = removeSplit(before, 20_000);
    expect(keptSegments(partsOf(after, DURATION), 0, DURATION)).toEqual([{ start_ms: 0, end_ms: 30_000 }]);
  });

  test("a join of 2 removed parts keeps them out of the export", () => {
    const after = removeSplit(three([10_000, 20_000]), 20_000);
    expect(keptSegments(partsOf(after, DURATION), 5_000, 25_000)).toEqual([{ start_ms: 5_000, end_ms: 10_000 }]);
  });

  test("a split inside a removed part keeps both halves removed", () => {
    const cuts = addSplit(three([10_000]), 15_000, DURATION);
    expect(cuts.removed.sort()).toEqual([10_000, 15_000]);
  });
});

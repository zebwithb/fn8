// Unit tests for Library <-> Editor navigation helpers (WP-NV1, spec section 24).

import { describe, expect, test } from "bun:test";

import { defaultLibraryView, neighborPath, resolveReturnFocus } from "./navigation";

describe("editor Prev/Next navigation", () => {
  const order = ["clips/a.mp4", "clips/b.mp4", "clips/c.mp4", "clips/d.mp4"];

  test("steps to previous and next clip without wrapping", () => {
    expect(neighborPath(order, 0, -1)).toBeNull();
    expect(neighborPath(order, 0, 1)).toBe("clips/b.mp4");
    expect(neighborPath(order, 2, -1)).toBe("clips/b.mp4");
    expect(neighborPath(order, 2, 1)).toBe("clips/d.mp4");
    expect(neighborPath(order, 3, -1)).toBe("clips/c.mp4");
    expect(neighborPath(order, 3, 1)).toBeNull();
  });

  test("disables both when opened without a list or out of bounds", () => {
    expect(neighborPath([], -1, -1)).toBeNull();
    expect(neighborPath([], -1, 1)).toBeNull();
    expect(neighborPath(order, -1, 1)).toBeNull();
    expect(neighborPath(order, 4, -1)).toBeNull();
    expect(neighborPath(["clips/only.mp4"], 0, -1)).toBeNull();
    expect(neighborPath(["clips/only.mp4"], 0, 1)).toBeNull();
  });
});

describe("return focus restoration", () => {
  const list = ["clips/1.mp4", "clips/2.mp4", "clips/3.mp4", "clips/4.mp4"];

  test("focuses the open clip when it is still present", () => {
    expect(resolveReturnFocus(list, "clips/3.mp4", 2)).toBe("clips/3.mp4");
    // Even if its index shifted (e.g. a new clip arrived at index 0), match by path first.
    expect(resolveReturnFocus(["clips/0.mp4", ...list], "clips/3.mp4", 2)).toBe("clips/3.mp4");
  });

  test("falls back to old index when clip was deleted or expired", () => {
    const afterDeleteMiddle = ["clips/1.mp4", "clips/2.mp4", "clips/4.mp4"];
    expect(resolveReturnFocus(afterDeleteMiddle, "clips/3.mp4", 2)).toBe("clips/4.mp4");
  });

  test("falls back to the last card when the last clip left the list", () => {
    const afterDeleteLast = ["clips/1.mp4", "clips/2.mp4", "clips/3.mp4"];
    expect(resolveReturnFocus(afterDeleteLast, "clips/4.mp4", 3)).toBe("clips/3.mp4");
    // Even if multiple clips expired.
    expect(resolveReturnFocus(["clips/1.mp4"], "clips/4.mp4", 3)).toBe("clips/1.mp4");
  });

  test("returns null for an empty list and first item when index is unknown", () => {
    expect(resolveReturnFocus([], "clips/1.mp4", 0)).toBeNull();
    expect(resolveReturnFocus(list, "clips/missing.mp4", -1)).toBe("clips/1.mp4");
  });

  test("defaults to Clips list with newest sort and no list order", () => {
    const view = defaultLibraryView();
    expect(view.list).toBe("clips");
    expect(view.sort).toBe("newest");
    expect(view.editorOrder).toEqual([]);
    expect(view.editorIndex).toBe(-1);
  });
});

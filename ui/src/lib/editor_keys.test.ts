// The key table of the editor (WP-U9 acceptance 4): the keys of the subtitles (U, Up/Down,
// Enter, Shift+Enter, J) are in the Keys list after T, and no key has 2 meanings in the editor,
// with the keys of the window (App.svelte) included.

import { describe, expect, test } from "bun:test";

import { EDITOR_KEYS, keysOf, WORKSPACE_KEYS } from "./editor_keys";

/** The keys of the window that work on each screen (App.svelte): they must not get a second meaning in the editor. */
const WINDOW_KEYS: [string, string][] = [
  ["Ctrl+1", "Library"],
  ["Ctrl+,", "Settings"],
  ["?", "Keys"],
];

describe("the key table of the editor", () => {
  test("a row splits into its single keys", () => {
    expect(keysOf("I/O")).toEqual(["i", "o"]);
    expect(keysOf("Shift+1-3")).toEqual(["Shift+1", "Shift+2", "Shift+3"]);
    expect(keysOf(",/.")).toEqual([",", "."]);
    expect(keysOf("[/]")).toEqual(["[", "]"]);
    expect(keysOf("Ctrl+Shift+S")).toEqual(["Ctrl+Shift+s"]);
    expect(keysOf("Shift+Enter")).toEqual(["Shift+Enter"]);
  });

  test("no key has 2 meanings", () => {
    const owner = new Map<string, string>();
    for (const [label, action] of [...EDITOR_KEYS, ...WINDOW_KEYS]) {
      for (const key of keysOf(label)) {
        expect(owner.get(key) ?? action).toBe(action);
        owner.set(key, action);
      }
    }
    // The keys of the subtitles (spec section 18.15), Prev/Next (section 24) and the keys that they must not take.
    for (const key of ["u", "Up", "Down", "Enter", "Shift+Enter", "j", "x", "s", "i", "o", "PageUp", "PageDown", "Ctrl+Enter"]) {
      if (key === "Ctrl+Enter") expect(owner.has(key)).toBe(false);
      else expect(owner.has(key)).toBe(true);
    }
    expect(owner.get("x")).toBe("Remove");
    expect(owner.get("s")).toBe("Split");
    expect(owner.get("PageUp")).toBe("Prev/Next");
    expect(owner.get("PageDown")).toBe("Prev/Next");
    // The marks of the mark key (WP-MD6): B, because M is Mute player.
    expect(owner.get("b")).toBe("Next mark");
    expect(owner.get("Shift+b")).toBe("Previous mark");
    expect(owner.get("m")).toBe("Mute player");
  });

  test("the 5 rows of the subtitles follow the row of T", () => {
    const labels = EDITOR_KEYS.map(([label]) => label);
    const t = labels.indexOf("T");
    expect(EDITOR_KEYS.slice(t + 1, t + 6)).toEqual([
      ["U", "Subtitles"],
      ["Up/Down", "Line"],
      ["Enter", "Edit line"],
      ["Shift+Enter", "Split line"],
      ["J", "Join lines"],
    ]);
  });

  test("the workspace Subtitles: 1-7 are the speakers, and H and Shift+H follow J (spec section 22.14)", () => {
    const owner = new Map<string, string>();
    for (const [label, action] of [...WORKSPACE_KEYS, ...WINDOW_KEYS]) {
      for (const key of keysOf(label)) {
        expect(owner.get(key) ?? action).toBe(action);
        owner.set(key, action);
      }
    }
    for (const key of ["1", "4", "7"]) expect(owner.get(key)).toBe("Speaker");
    expect(WORKSPACE_KEYS.some(([label]) => label === "1-4")).toBe(false);
    const j = WORKSPACE_KEYS.findIndex(([label]) => label === "J");
    expect(WORKSPACE_KEYS.slice(j + 1, j + 3)).toEqual([
      ["H", "Hide speaker"],
      ["Shift+H", "Show only"],
    ]);
  });
});
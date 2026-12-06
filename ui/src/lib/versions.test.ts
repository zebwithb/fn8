import { describe, expect, test } from "bun:test";

import { newEdits, setHandles } from "./edits";
import type { ExportTarget } from "./types";
import { copiesFor, renderKey, saveState, type SaveFacts } from "./versions";

const DURATION = 60_000;
const FIT20: ExportTarget = { kind: "fit_20mb" };
const FIT50: ExportTarget = { kind: "fit_50mb" };
const cut = setHandles(newEdits(DURATION), 12_000, 46_000);
const key = renderKey(cut, DURATION, FIT20);
const facts = (change: Partial<SaveFacts>): SaveFacts => ({ current: key, pending: null, rendered: null, hasVersion: false, edited: true, asIs: false, ...change });

describe("the state of Save (design/v2/spec.md section 16.4)", () => {
  test("a render key changes with the edits and the target, and edits that keep the clip are no edits", () => {
    expect(renderKey(cut, DURATION, FIT50)).not.toBe(key);
    expect(renderKey(newEdits(DURATION), DURATION, FIT20)).toBe(renderKey(null, DURATION, FIT20));
    expect(renderKey(structuredClone(cut), DURATION, { ...FIT20 })).toBe(key);
  });

  test("a Save job of these edits and this target waits or runs; an older job of other edits does not count", () => {
    expect(saveState(facts({ pending: { state: "queued", key } }))).toBe("queued");
    expect(saveState(facts({ pending: { state: "running", key } }))).toBe("running");
    expect(saveState(facts({ pending: { state: "running", key: renderKey(cut, DURATION, FIT50) } }))).toBe("save");
  });

  test("saved needs the edited version of exactly these edits and this target", () => {
    expect(saveState(facts({ hasVersion: true, rendered: key }))).toBe("saved");
    expect(saveState(facts({ hasVersion: true, rendered: renderKey(cut, DURATION, FIT50) }))).toBe("save");
    expect(saveState(facts({ hasVersion: false, rendered: key }))).toBe("save");
  });

  test("nothing to save only for a clip with no edit, no edited version and a target that gives it as it is", () => {
    expect(saveState(facts({ edited: false, asIs: true }))).toBe("none");
    expect(saveState(facts({ edited: false, asIs: true, hasVersion: true }))).toBe("save");
    expect(saveState(facts({ edited: false, asIs: false }))).toBe("save");
  });

  test("Copy gives the edited version when saved, the original when there is nothing to save, else a Save with a copy", () => {
    expect(copiesFor("saved")).toBe("edited");
    expect(copiesFor("none")).toBe("original");
    expect(["save", "queued", "running"].map((state) => copiesFor(state as "save"))).toEqual(["save", "save", "save"]);
  });
});

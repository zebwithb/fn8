import { describe, expect, test } from "bun:test";

import pcCheckFixture from "./fixtures/pc_check.json";
import { MockBackend } from "./mock";
import { countFindings, DETAIL_LIMIT, findingAction, firstRunLine, LEVELS, NAME_LIMIT, shorten, sortFindings } from "./pc_check";
import type { PcCheck, PcFinding } from "./types";

const ORDER = LEVELS.map((entry) => entry.level);

/** A finding of `level` with the name `name` (the other fields do not matter here). */
function at(level: PcFinding["level"], name: string, id = name.toLowerCase()): PcFinding {
  return { id, group: "pc_state", level, name, detail: "", fix: null };
}

// WP-U11 acceptance 4 (design/v2/spec.md sections 21.3 and 21.4).
describe("the list of the findings", () => {
  test("the most severe level first, and inside a level the order of the engine", () => {
    const engine = [at("info", "A"), at("may_affect", "B"), at("blocks", "C"), at("may_affect", "D"), at("info", "E"), at("blocks", "F")];
    expect(sortFindings(engine).map((f) => f.name)).toEqual(["C", "F", "B", "D", "A", "E"]);
    expect(engine.map((f) => f.name)).toEqual(["A", "B", "C", "D", "E", "F"]);
  });

  test("the counts of Found equal the list, for each level, also on the findings of the Rust fixture", async () => {
    for (const check of [pcCheckFixture.check as PcCheck, (await new MockBackend().lastPcCheck())!, (await new MockBackend("pc-check-long").lastPcCheck())!]) {
      const list = sortFindings(check.findings);
      const counts = countFindings(list);
      expect(counts.reduce((sum, count) => sum + count, 0)).toBe(list.length);
      for (const [index, level] of ORDER.entries()) expect(counts[index]).toBe(list.filter((f) => f.level === level).length);
      expect(list.map((f) => ORDER.indexOf(f.level))).toEqual(list.map((f) => ORDER.indexOf(f.level)).sort());
    }
    expect(countFindings([])).toEqual([0, 0, 0]);
  });

  test("a long name and a long detail show their first characters and …; a short text shows whole", () => {
    const name = "The Elder Scrolls V: Skyrim Special Edition";
    expect(shorten(name, NAME_LIMIT)).toBe("The Elder Scrolls V: …");
    expect([...shorten(name, NAME_LIMIT)].length).toBe(NAME_LIMIT);
    expect(shorten("Exclusive fullscreen on monitor 2, 2560 x 1440", DETAIL_LIMIT)).toBe("Exclusive fullscreen on monit…");
    expect(shorten("Xbox Game Bar", NAME_LIMIT)).toBe("Xbox Game Bar");
    expect(shorten("x".repeat(NAME_LIMIT), NAME_LIMIT)).toBe("x".repeat(NAME_LIMIT));
  });

  test("only the key finding and the Game Bar finding have a button", () => {
    expect(findingAction(at("may_affect", "F8", "save_key_taken"))?.label).toBe("Change key");
    const open = findingAction(at("may_affect", "Xbox Game Bar", "xbox_game_bar"));
    expect(open?.kind === "windows" && open.page).toBe("gaming_captures");
    expect(findingAction(at("may_affect", "Medal", "medal"))).toBeNull();
  });
});

describe("the line PC check of the first run (spec section 21.5)", () => {
  test("no result yet: the line waits", () => {
    expect(firstRunLine(null)).toEqual({ state: "running", shown: [], count: 0 });
    expect(firstRunLine(undefined).state).toBe("running");
  });

  test("no Info finding and no encoder finding; at most 5 findings, and the count is that of each of them", () => {
    const findings = [at("info", "Vanguard"), at("blocks", "Encoder", "encoder"), ...["A", "B", "C", "D", "E", "F"].map((n) => at("may_affect", n)), at("blocks", "Disk")];
    const line = firstRunLine({ at_ms: 0, findings });
    expect(line.shown.map((f) => f.name)).toEqual(["Disk", "A", "B", "C", "D"]);
    expect(line.count).toBe(7);
  });

  test("the first run of the mockups: 3 found, Blocks first", async () => {
    const line = firstRunLine(await new MockBackend("first-run-pc").lastPcCheck());
    expect([line.count, line.shown[0].level]).toEqual([3, "blocks"]);
    expect(firstRunLine(await new MockBackend("first-run-pc-clear").lastPcCheck())).toEqual({ state: "done", shown: [], count: 0 });
  });
});

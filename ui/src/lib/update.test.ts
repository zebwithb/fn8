// The texts of the in-app update (WP-UP1): the notes of `Update ready` in
// 5 lines or fewer, and the version of Settings > App. The check by click
// (WP-UP2): its states and its hourly timer.

import { describe, expect, test } from "bun:test";

import updateInfo from "./fixtures/update_info.json";
import { NOTE_LINES, noteLines, versionText } from "./format";
import { MockBackend } from "./mock";
import type { UpdateInfo } from "./types";
import { type CheckState, checkButton, UPDATE_CHECK_MS, UpdateChecker } from "./update_check";

describe("update notes", () => {
  test("never show more than 5 lines and keep every note up to 5", () => {
    for (let count = 1; count <= 12; count++) {
      const notes = Array.from({ length: count }, (_, i) => `Merge WP-${i}: change ${i}`);
      const lines = noteLines(notes);
      expect(lines.length).toBeLessThanOrEqual(NOTE_LINES);
      if (count <= NOTE_LINES) expect(lines).toEqual(notes);
      else expect(lines.at(-1)).toBe(`+${count - (NOTE_LINES - 1)} more`);
    }
    expect(noteLines([])).toEqual(["No notes"]);
  });

  test("the six notes of the fixture are four notes and +2 more", () => {
    expect(noteLines(updateInfo.notes)).toEqual([...updateInfo.notes.slice(0, 4), "+2 more"]);
  });
});

describe("version text", () => {
  test("shows the commit of an installed build", () => {
    expect(versionText("0.1.412", "fc74e60")).toBe("0.1.412 · fc74e60");
    expect(versionText("0.1.0", null)).toBe("0.1.0");
  });
});

describe("mock update scenarios", () => {
  test("update offers the fixture release; updated returns the version once", async () => {
    expect(await new MockBackend("default").checkUpdate(false)).toBeNull();
    const offer = new MockBackend("update");
    expect(await offer.checkUpdate(false)).toEqual(updateInfo);
    await offer.installUpdate(updateInfo);
    expect(offer.audit.updatesInstalled).toBe(1);

    const done = new MockBackend("updated");
    expect(await done.takeUpdated()).toBe(updateInfo.version);
    expect(await done.takeUpdated()).toBeNull();
    expect((await done.appInfo()).version).toBe(updateInfo.version);
  });

  test("an online release downloads with progress; Cancel stops it and installs nothing", async () => {
    expect(updateInfo.package).toBeNull();
    const mock = new MockBackend("update");
    const progress: Array<[number, number]> = [];
    mock.onEvent((event) => {
      if (event.type === "update_progress") progress.push([event.done_bytes, event.total_bytes]);
    });
    await mock.installUpdate(updateInfo);
    expect(progress.length).toBeGreaterThan(2);
    const total = progress[0][1];
    expect(progress.at(-1)).toEqual([total, total]);
    expect(progress.every(([done], i) => i === 0 || done >= progress[i - 1][0])).toBe(true);

    const slow = new MockBackend("update-slow");
    const started = Promise.withResolvers<void>();
    slow.onEvent((event) => event.type === "update_progress" && started.resolve());
    const install = slow.installUpdate(updateInfo);
    await started.promise;
    await slow.cancelUpdate();
    expect(install).rejects.toThrow("cancelled");
    await install.catch(() => {});
    expect(slow.audit.updatesInstalled).toBe(0);
  });
});

describe("update check by click (WP-UP2)", () => {
  /** A fake hour: `fire` runs the interval that is set now. */
  function fakeTimers() {
    let next = 1;
    const live = new Map<number, { run: () => Promise<void>; ms: number }>();
    return {
      live,
      timers: {
        set: (run: () => Promise<void>, ms: number) => {
          live.set(next, { run, ms });
          return next++;
        },
        clear: (id: number) => void live.delete(id),
      },
    };
  }

  function record() {
    const states: CheckState[] = [];
    let update: UpdateInfo | null = null;
    return {
      states,
      get update() {
        return update;
      },
      report: (value: UpdateInfo | null, state: CheckState) => {
        if (state.kind !== "checking") update = value;
        states.push(state);
      },
    };
  }

  test("each state: checking, up to date, update ready, failed", async () => {
    const results: Array<() => Promise<UpdateInfo | null>> = [
      async () => null,
      async () => structuredClone(updateInfo) as UpdateInfo,
      async () => {
        throw new Error("no internet connection (refused)");
      },
    ];
    let call = 0;
    const seen = record();
    const { timers } = fakeTimers();
    const checker = new UpdateChecker(() => results[call++](), seen.report, timers);
    await checker.start();
    await checker.checkNow();
    expect(seen.update?.version).toBe(updateInfo.version);
    await checker.checkNow();
    expect(seen.states).toEqual([
      { kind: "checking" },
      { kind: "none" },
      { kind: "checking" },
      { kind: "ready" },
      { kind: "checking" },
      { kind: "failed", error: "no internet connection (refused)" },
    ]);
    expect(seen.update).toBeNull();
  });

  test("checks once an hour, and a click restarts the hour", async () => {
    expect(UPDATE_CHECK_MS).toBe(3_600_000);
    const { live, timers } = fakeTimers();
    let checks = 0;
    const checker = new UpdateChecker(async () => (checks++, null), () => {}, timers);
    await checker.start();
    expect(checks).toBe(1);
    expect([...live.values()].map((t) => t.ms)).toEqual([UPDATE_CHECK_MS]);
    const first = [...live.keys()][0];
    await checker.checkNow();
    expect(checks).toBe(2);
    expect(live.has(first)).toBe(false);
    expect(live.size).toBe(1);
    [...live.values()][0].run();
    await Promise.resolve();
    expect(checks).toBe(3);
    checker.stop();
    expect(live.size).toBe(0);
  });

  test("only a click is manual: the start and the hourly check are not", async () => {
    const { live, timers } = fakeTimers();
    const manual: boolean[] = [];
    const checker = new UpdateChecker(async (m) => (manual.push(m), null), () => {}, timers);
    await checker.start();
    await [...live.values()][0].run();
    await [...live.values()][0].run();
    await checker.checkNow();
    expect(manual).toEqual([false, false, false, true]);
  });

  test("a click during a click check starts no second check; during an automatic one it runs after it", async () => {
    const { timers } = fakeTimers();
    const manual: boolean[] = [];
    let gate = Promise.withResolvers<null>();
    const checker = new UpdateChecker((m) => (manual.push(m), gate.promise), () => {}, timers);
    const a = checker.checkNow();
    const b = checker.checkNow();
    gate.resolve(null);
    await Promise.all([a, b]);
    expect(manual).toEqual([true]);

    gate = Promise.withResolvers<null>();
    const c = checker.start();
    const d = checker.checkNow();
    gate.resolve(null);
    await Promise.all([c, d]);
    expect(manual).toEqual([true, false, true]);
  });

  test("Online check off: no online check at the start or each hour; a click still goes online", async () => {
    const mock = new MockBackend("update");
    const config = await mock.readConfig();
    expect(config.updates.check_online).toBe(true);
    config.updates.check_online = false;
    await mock.writeConfig(config);
    const { live, timers } = fakeTimers();
    const seen = record();
    const checker = new UpdateChecker((m) => mock.checkUpdate(m), seen.report, timers);
    await checker.start();
    for (let hour = 0; hour < 3; hour++) await [...live.values()][0].run();
    expect(mock.audit.updateChecks).toBe(4);
    expect(mock.audit.onlineChecks).toBe(0);
    expect(seen.update).toBeNull();
    await checker.checkNow();
    expect(mock.audit.onlineChecks).toBe(1);
    expect(seen.update?.version).toBe(updateInfo.version);
    checker.stop();
  });

  test("mock scenarios: none, ready after a click, error, development build", async () => {
    expect(await new MockBackend("update-none").checkUpdate(false)).toBeNull();
    const ready = new MockBackend("update-ready");
    expect(await ready.checkUpdate(false)).toBeNull();
    expect(await ready.checkUpdate(true)).toEqual(updateInfo);
    expect(new MockBackend("update-error").checkUpdate(true)).rejects.toThrow("no internet connection");
    expect((await new MockBackend("update-dev").appInfo()).sha).toBeNull();
  });
});

describe("Check button", () => {
  test("reads Checking and is disabled during a check; disabled in a development build", () => {
    expect(checkButton("fc74e60", { kind: "idle" })).toEqual({ label: "Check", disabled: false, tip: "Look for a new version now." });
    expect(checkButton("fc74e60", { kind: "checking" })).toEqual({ label: "Checking", disabled: true, tip: "Look for a new version now." });
    expect(checkButton("fc74e60", { kind: "none" }).disabled).toBe(false);
    expect(checkButton(null, { kind: "idle" })).toEqual({ label: "Check", disabled: true, tip: "Only the installed fn8 updates." });
  });
});

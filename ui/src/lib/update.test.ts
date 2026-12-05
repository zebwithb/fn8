// The texts of the in-app update (WP-UP1): the notes of `Update ready` in
// 5 lines or fewer, and the version of Settings > App.

import { describe, expect, test } from "bun:test";

import updateInfo from "./fixtures/update_info.json";
import { NOTE_LINES, noteLines, versionText } from "./format";
import { MockBackend } from "./mock";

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
  test("update offers the fixture package; updated returns the version once", async () => {
    expect(await new MockBackend("default").checkUpdate()).toBeNull();
    const offer = new MockBackend("update");
    expect(await offer.checkUpdate()).toEqual(updateInfo);
    await offer.installUpdate();
    expect(offer.audit.updatesInstalled).toBe(1);

    const done = new MockBackend("updated");
    expect(await done.takeUpdated()).toBe(updateInfo.version);
    expect(await done.takeUpdated()).toBeNull();
    expect((await done.appInfo()).version).toBe(updateInfo.version);
  });
});

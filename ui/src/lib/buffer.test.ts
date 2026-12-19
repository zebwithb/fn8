import { describe, expect, test } from "bun:test";

import { bufferView, MODES, noVideoView, nowView, TEXT_AUTO, TEXT_OFF } from "./buffer";
import bufferTable from "./fixtures/buffer_table.json";
import { clipLength } from "./format";
import { MockBackend } from "./mock";
import type { BufferMode, Status } from "./types";

const VALORANT = "C:\\Riot Games\\VALORANT\\live\\ShooterGame\\Binaries\\Win64\\VALORANT-Win64-Shipping.exe";

/** The top bar for the status of the mock: the selected cell, the state, the source and the health. */
async function bar(mock: MockBackend) {
  const view = bufferView(await mock.status(), await mock.readConfig());
  return `${view.mode}|${view.state}|${view.source}|${view.health}`;
}

// WP-U11 acceptance 2, the table of design/v2/spec.md section 21.9: the Rust test
// `control::tests::the_table_of_section_21_9_selects_the_same_cell_in_the_tray_and_the_window`
// writes each row with the bullet of the tray menu. The top bar must select the same cell and
// show the status of its row.
describe("one state in the tray and in the window (spec section 21.9)", () => {
  const TOP_BAR: Record<string, string> = {
    auto: "auto|null|null",
    auto_game: "buffering|game|null",
    on_game: "buffering|game|null",
    on_desktop: "buffering|desktop|null",
    auto_desktop: "buffering|desktop|null",
    off: "off|null|null",
    saving: "saving|game|null",
    restarting: "buffering|game|restarting",
    error_on: "error|null|stalled",
    error_auto: "error|null|stalled",
  };

  test("the Rust fixture has each row of the table", () => {
    expect(bufferTable.map((row) => row.row).sort()).toEqual(Object.keys(TOP_BAR).sort());
  });

  for (const row of bufferTable) {
    test(`${row.row}: the top bar selects the bullet of the tray (${row.bullet})`, () => {
      const view = bufferView(row.status as Status, null);
      expect(view.mode).toBe(row.bullet as BufferMode);
      expect(`${view.state}|${view.source}|${view.health}`).toBe(TOP_BAR[row.row]);
    });
  }

  test("the 3 cells are Off, Auto and On, in this order, as the tray menu", () => {
    expect(MODES.map((mode) => mode.label)).toEqual(["Off", "Auto", "On"]);
  });
});

// The mode follows the request, never a guess of the app (spec section 21.9 rule 2), on the rules of the mock recorder.
describe("the 3 cells select the mode", () => {
  test("Auto: a game records and Auto stays selected; Off holds until Auto or On", async () => {
    const mock = new MockBackend("auto");
    expect(await bar(mock)).toBe("auto|auto|null|null");
    mock.gameStarts("Valorant", VALORANT);
    expect(await bar(mock)).toBe("auto|buffering|game|null");
    await mock.setBufferMode("off");
    expect(await bar(mock)).toBe("off|off|null|null");
    // The game closes and starts again: Off stays.
    mock.gameEnds();
    mock.gameStarts("Valorant", VALORANT);
    expect(await bar(mock)).toBe("off|off|null|null");
    // Auto arms the game in front at once.
    await mock.setBufferMode("auto");
    expect(await bar(mock)).toBe("auto|buffering|game|null");
    mock.gameEnds();
    expect(await bar(mock)).toBe("auto|auto|null|null");
  });

  test("On records the desktop, a game takes its place, and the desktop comes back after it", async () => {
    const mock = new MockBackend("auto");
    await mock.setBufferMode("on");
    expect(await bar(mock)).toBe("on|buffering|desktop|null");
    mock.gameStarts("Valorant", VALORANT);
    expect(await bar(mock)).toBe("on|buffering|game|null");
    mock.gameEnds();
    expect(await bar(mock)).toBe("on|buffering|desktop|null");
    await mock.setBufferMode("off");
    expect(await bar(mock)).toBe("off|off|null|null");
  });

  test("On after Off records the same game again, also when the app has the focus", async () => {
    const mock = new MockBackend("default");
    expect(await bar(mock)).toBe("auto|buffering|game|null");
    await mock.setBufferMode("off");
    await mock.setBufferMode("on");
    expect(await bar(mock)).toBe("on|buffering|game|null");
  });

  test("Desktop on: Auto records the desktop between games, and Auto stays selected", async () => {
    const mock = new MockBackend("desktop");
    expect(await bar(mock)).toBe("auto|buffering|desktop|null");
    mock.gameStarts("Valorant", VALORANT);
    expect((await mock.status())?.game).toBe("Valorant");
    mock.gameEnds();
    expect(await bar(mock)).toBe("auto|buffering|desktop|null");
  });

  test("a mode that is selected already changes nothing; in the error state it is the retry", async () => {
    const mock = new MockBackend("buffer-no-video");
    expect(await bar(mock)).toBe("on|error|null|stalled");
    await mock.setBufferMode("on");
    expect(await bar(mock)).toBe("on|buffering|game|null");
    const before = await mock.status();
    expect(await mock.setBufferMode("on")).toEqual(before!);
  });
});

describe("the status text", () => {
  test("Off and Auto say what starts the buffer", async () => {
    expect(bufferView(await new MockBackend("buffer-off").status(), null).full).toBe(TEXT_OFF);
    expect(bufferView(await new MockBackend("auto").status(), null).full).toBe(TEXT_AUTO);
  });

  test("the desktop has the tag and no name, a game has its name and no tag", async () => {
    const desktop = bufferView(await new MockBackend("desktop").status(), null);
    expect([desktop.desktopTag, desktop.text, desktop.full]).toEqual([true, "30 s · 20 MB", "Buffering: the desktop, 30 s, 20 MB"]);
    const game = bufferView(await new MockBackend("default").status(), null);
    expect([game.desktopTag, game.text, game.full]).toEqual([false, "Valorant · 30 s · 20 MB", "Buffering: Valorant, 30 s, 20 MB"]);
  });

  test("Restarting has the waiting mark and says no video; the error after it names the game", async () => {
    const restarting = bufferView(await new MockBackend("buffer-restarting").status(), null);
    expect([restarting.icon, restarting.text, restarting.full]).toEqual([null, "Restarting", "No video from Valorant for 5 s. fn8 restarts the buffer."]);
    const stalled = bufferView(await new MockBackend("buffer-no-video").status(), null);
    expect([stalled.text, stalled.full, stalled.mode]).toEqual(["No video", "Error: No video from Valorant", "on"]);
  });

  test("the info bar No video shows only for an error of the watchdog", async () => {
    expect(noVideoView(await new MockBackend("buffer-no-video").status(), "21:44")).toEqual({
      title: "No video",
      detail: "Valorant · 21:44",
      tip: "Valorant gave no picture for 5 s and a restart did not help, so run the PC check.",
    });
    expect(noVideoView(await new MockBackend("encoder-error").status(), "21:44")).toBeNull();
    expect(noVideoView(await new MockBackend("buffer-restarting").status(), "21:44")).toBeNull();
  });

  test("no recorder: no state, and no cell is selected", () => {
    const view = bufferView(null, null);
    expect([view.state, view.mode]).toEqual([null, null]);
  });

  test("the row Now has 4 states", async () => {
    expect(nowView(await new MockBackend("default").status()).kind).toBe("game");
    expect(nowView(await new MockBackend("desktop").status()).kind).toBe("desktop");
    expect(nowView(await new MockBackend("auto").status()).kind).toBe("auto");
    expect(nowView(await new MockBackend("buffer-off").status()).kind).toBe("off");
    expect(nowView(await new MockBackend("no-games").status()).kind).toBe("auto");
  });

  test("clip lengths format as minutes from 2 min on", async () => {
    expect([15, 30, 45, 60, 90, 120, 150, 180, 240, 300].map(clipLength)).toEqual([
      "15 s",
      "30 s",
      "45 s",
      "60 s",
      "90 s",
      "2 min",
      "150 s",
      "3 min",
      "4 min",
      "5 min",
    ]);
    const mock = new MockBackend("default");
    const cfg = await mock.readConfig();
    await mock.writeConfig({ ...cfg, clip: { ...cfg.clip, seconds: 300 } });
    const view = bufferView(await mock.status(), await mock.readConfig());
    expect([view.text, view.full]).toEqual(["Valorant · 5 min · 20 MB", "Buffering: Valorant, 5 min, 20 MB"]);
  });
});

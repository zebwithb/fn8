// The rules of the screens of Highlights that repeat an engine rule (WP-AC8 acceptance 3), each
// against the answers of Rust in fixtures/highlights.json (crates/fn8-ui/tests/contract.rs),
// and the mock of the list (acceptance 5): `highlight_saved` adds a card, removes a replaced
// card, and changes the count and the meter.

import { describe, expect, test } from "bun:test";

import type { HighlightsShapes } from "./contract.test";
import configFixture from "./fixtures/config.json";
import fixture from "./fixtures/highlights.json";
import statusFixture from "./fixtures/status.json";
import { capMeter, expiresRoom, expiringOf, gameRows, kindRows, labelText, LOST_TIPS, lostBar, statusSign, tabsShown, turnOff } from "./highlights";
import { MockBackend } from "./mock";
import { highlightsStatus } from "./mock_highlights";
import type { Config, HighlightsConfig, Status, UiEvent } from "./types";

const rust = fixture as HighlightsShapes;
const config = configFixture as Config;
const on: HighlightsConfig = { ...config.highlights, enabled: true };

/** A status of the recorder that records `game` (`null`: nothing records) with the answer `highlights`. */
function recording(game: string | null, highlights: Status["highlights"]): Status {
  return { ...(statusFixture as Status), state: game === null ? "off" : "buffering", game, highlights };
}

describe("the rules of the screens against the engine", () => {
  test("the fixture has each label, each list, marks and clips that expire next", () => {
    const labels = new Set(rust.cards.map((card) => card.highlight?.label?.kind));
    expect(labels).toEqual(new Set(["kills", "ace", "clutch", "kill", "death"]));
    expect(rust.cards.some((card) => card.highlight?.listed)).toBe(true);
    expect(rust.cards.some((card) => card.highlight?.kept)).toBe(true);
    expect(rust.cards.some((card) => card.highlight && !card.highlight.listed && !card.highlight.kept)).toBe(true);
    expect(rust.cards.every((card) => (card.highlight?.marks.length ?? 0) > 0)).toBe(true);
    expect(rust.usage.expiring.length).toBeGreaterThan(0);
  });

  test("the text of each label is HighlightLabel::text", () => {
    for (const { label, text } of rust.labels) expect(labelText(label)).toBe(text);
  });

  test("the rows of the kinds follow the detectors: 3 rows in this build, 5 in the mock", () => {
    expect(kindRows(rust.games.real)).toEqual(["kill", "multi_kill", "death"]);
    expect(kindRows(rust.games.mock)).toEqual(["kill", "multi_kill", "ace", "clutch", "death"]);
    expect(kindRows([])).toEqual([]);
  });

  test("Expires next is Library::expiring_highlights for each cap and room", () => {
    const list = rust.cards
      .filter((card) => card.highlight?.listed)
      .sort((a, b) => a.created_unix_ms - b.created_unix_ms)
      .map(({ path, bytes }) => ({ path, bytes }));
    expect(list.length).toBe(rust.usage.clip_count);
    for (const { cap_bytes, room_bytes, expiring } of rust.expiry) expect(expiringOf(list, cap_bytes, room_bytes)).toEqual(expiring);
    // highlights_usage: the room of 5 clips of a limit of 183.88 MB with Advanced on.
    const advanced: Config = { ...config, clip: { ...config.clip, limit_bytes: 183_880_000 }, advanced: { ...config.advanced, enabled: true } };
    const newest = list[list.length - 1].bytes;
    expect(expiringOf(list, rust.usage.cap_bytes, expiresRoom(advanced, newest))).toEqual(rust.usage.expiring);
    expect(rust.usage.used_bytes).toBe(list.reduce((sum, clip) => sum + clip.bytes, 0));
  });

  test("the room of Expires next is expires_room: 5 limits, or 5 newest clips with no size limit", () => {
    for (const room of rust.rooms) {
      const settings: Config = {
        ...config,
        clip: { ...config.clip, limit_bytes: room.limit_bytes },
        advanced: room.size_mode === null ? { ...config.advanced, enabled: false } : { ...config.advanced, enabled: true, size_mode: room.size_mode },
      };
      expect(expiresRoom(settings, room.newest_bytes)).toBe(room.room_bytes);
    }
  });

  test("the cap meter: the figure, and the bar within 2% of it", () => {
    const meter = capMeter(rust.usage.used_bytes, rust.usage.cap_bytes);
    expect(meter.text).toBe("0.1/1 GB");
    expect(Math.abs(meter.percent - (rust.usage.used_bytes / rust.usage.cap_bytes) * 100)).toBeLessThan(0.01);
    expect(capMeter(3_010_000_000, 10_000_000_000).text).toBe("3.0/10 GB");
    expect(capMeter(9_952_000_000, 10_000_000_000).text).toBe("10.0/10 GB");
    expect(capMeter(12_000_000_000, 10_000_000_000).percent).toBe(100);
  });

  test("the mock gives the answer of fn8_highlights::watch_state for each case", () => {
    for (const { config: settings, game, state } of rust.states) expect(highlightsStatus(settings, game, null, rust.games.real).state).toBe(state);
  });

  test("the state of each row of a game follows the answer of the engine", () => {
    const rowsOf = (index: number) => {
      const { config: settings, game, state } = rust.states[index];
      return gameRows(rust.games.real, recording(game, { state, lost: null }), settings).map((row) => [row.name, row.detect, row.records, row.on, row.locked]);
    };
    // Each state of the fixture, in its order: off, idle, unsupported, game_off, watching, idle with no kind on.
    expect(rust.states.map((s) => s.state)).toEqual(["off", "idle", "unsupported", "game_off", "watching", "idle"]);
    expect(rowsOf(1)).toEqual([
      ["VALORANT", "ready", false, true, false],
      ["Overwatch", "ready", false, true, false],
    ]);
    expect(rowsOf(2)).toEqual([
      ["ELDEN RING", "unsupported", true, false, true],
      ["VALORANT", "ready", false, true, false],
      ["Overwatch", "ready", false, true, false],
    ]);
    expect(rowsOf(3)).toEqual([
      ["VALORANT", "off", false, false, false],
      ["Overwatch", "ready", false, true, false],
    ]);
    expect(rowsOf(4)).toEqual([
      ["VALORANT", "watching", true, true, false],
      ["Overwatch", "ready", false, true, false],
    ]);
    // `idle` with a game that records shows as Ready.
    expect(rowsOf(5)).toEqual([
      ["VALORANT", "ready", false, true, false],
      ["Overwatch", "ready", false, true, false],
    ]);
  });

  test("No detection: the row, the sign of the top bar, and the info bar with the tooltip of its reason", () => {
    const [watching, shape, bars, closed] = rust.statuses;
    expect(statusSign(recording("VALORANT", watching))).toEqual({ detect: "watching", suffix: ", highlights on" });
    expect(statusSign(recording("VALORANT", shape))).toEqual({ detect: "lost", suffix: ", no highlight detection" });
    expect(statusSign(recording(null, closed))).toBeNull();
    expect(statusSign({ ...recording("VALORANT", watching), state: "saving" })).toBeNull();
    expect(gameRows(rust.games.real, recording("VALORANT", shape), on)[0].detect).toBe("lost");
    expect(lostBar(shape, on)?.tip).toBe(LOST_TIPS.picture_shape);
    expect(lostBar(bars, on)?.tip).toBe(LOST_TIPS.black_bars);
    // The bar stays after the game closed, and goes with Save highlights off.
    expect(lostBar(closed, on)?.detail).toMatch(/^VALORANT · \d\d:\d\d$/);
    expect(lostBar(closed, config.highlights)).toBeNull();
    expect(lostBar(watching, on)).toBeNull();
    // Turn off: the game joins games_off once, and the engine then says game_off.
    const off = turnOff(turnOff(on, "VALORANT"), "valorant");
    expect(off.games_off).toEqual(["VALORANT"]);
    expect(highlightsStatus(off, "VALORANT", null, rust.games.real).state).toBe("game_off");
  });

  test("Save highlights off and an empty list: no tabs", () => {
    expect(tabsShown(config.highlights, 0)).toBe(false);
    expect(tabsShown(config.highlights, 1)).toBe(true);
    expect(tabsShown(on, 0)).toBe(true);
  });
});

describe("the mock of the list Highlights", () => {
  test("the mockups: 163 clips of 3.0 GB, and 536 clips of 10.0 GB with 3 that expire next", async () => {
    const mock = new MockBackend("highlights");
    const usage = await mock.highlightsUsage();
    expect([usage.clip_count, capMeter(usage.used_bytes, usage.cap_bytes).text, usage.expiring.length]).toEqual([163, "3.0/10 GB", 0]);
    const listed = await mock.listClips({ game: null, favorites_only: false, query: null, sort: "newest", list: "highlights" });
    expect(listed.map((c) => c.game).filter((g) => g === "Valorant").length).toBe(139);
    const full = await new MockBackend("highlights-full").highlightsUsage();
    expect([full.clip_count, capMeter(full.used_bytes, full.cap_bytes).text, full.expiring.length]).toEqual([536, "10.0/10 GB", 3]);
    expect(full.expiring.map((path) => path.slice(-23))).toEqual(["2026-11-26 22-47-33.mp4", "2026-11-27 19-58-33.mp4", "2026-11-27 20-05-33.mp4"]);
    // The search finds the label: `ace` finds each clip `ACE`.
    const aces = await mock.listClips({ game: null, favorites_only: false, query: "ace", sort: "newest", list: "highlights" });
    expect(aces.length).toBeGreaterThan(0);
    expect(aces.every((c) => c.highlight?.label?.kind === "ace")).toBe(true);
  });

  test("highlight_saved: a new card, a replaced card goes away, the count and the meter follow", async () => {
    const mock = new MockBackend("highlights");
    const events: UiEvent[] = [];
    mock.onEvent((event) => events.push(event));
    const all = { game: null, favorites_only: false, query: null, sort: "newest" as const, list: "highlights" as const };
    const [newest] = await mock.listClips(all);
    const before = await mock.highlightsUsage();
    const made = mock.saveHighlight({ kind: "kills", count: 4 }, 19_500_000, [newest.path]);
    const after = await mock.highlightsUsage();
    const paths = (await mock.listClips(all)).map((c) => c.path);
    expect(paths[0]).toBe(made.path);
    expect(paths).not.toContain(newest.path);
    expect(after.clip_count).toBe(before.clip_count);
    expect(after.used_bytes).toBe(before.used_bytes - newest.bytes + 19_500_000);
    expect(events.filter((e) => e.type === "highlight_saved")).toEqual([
      { type: "highlight_saved", path: made.path, bytes: 19_500_000, replaced: [newest.path], expired: 0 },
    ]);
  });

  test("a touched clip is never replaced, and the cap skips the clip of the editor", async () => {
    const mock = new MockBackend("highlights-full");
    const all = { game: null, favorites_only: false, query: null, sort: "oldest" as const, list: "highlights" as const };
    const [oldest, second] = await mock.listClips(all);
    const [newest] = await mock.listClips({ ...all, sort: "newest" });
    await mock.touchClip(newest.path);
    await mock.holdClip(oldest.path);
    const made = mock.saveHighlight({ kind: "kill" }, 60_000_000, [newest.path]);
    const paths = (await mock.listClips(all)).map((c) => c.path);
    expect(paths).toContain(newest.path);
    expect(paths).toContain(oldest.path);
    expect(paths).not.toContain(second.path);
    expect(paths).toContain(made.path);
    expect(mock.audit.recycled).toEqual([second.path]);
  });

  test("Keep moves the clip to the list Clips with its label, and Undo moves it back", async () => {
    const mock = new MockBackend("highlights");
    const all = { game: null, favorites_only: false, query: null, sort: "newest" as const };
    const [newest] = await mock.listClips({ ...all, list: "highlights" });
    const clipsBefore = (await mock.storageUsage()).clip_count;
    const kept = await mock.keepClip(newest.path);
    expect(kept.path).toBe(newest.path.replace("\\Highlights\\", "\\Valorant\\"));
    expect(kept.highlight).toEqual({ ...newest.highlight!, listed: false, kept: true });
    expect((await mock.storageUsage()).clip_count).toBe(clipsBefore + 1);
    expect((await mock.highlightsUsage()).clip_count).toBe(162);
    const back = await mock.unkeepClip(kept.path);
    expect(back.path).toBe(newest.path);
    expect((await mock.highlightsUsage()).clip_count).toBe(163);
  });
});

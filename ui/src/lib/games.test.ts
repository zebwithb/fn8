// The list logic of Settings > Games (games.ts) against design/v2/spec.md sections 14.4 to
// 14.6, the path rules of fn8_games (fixtures/game_paths.json, written by
// crates/fn8-ui/tests/contract.rs) and the old-settings steps (fixtures/game_steps.json).

import { describe, expect, test } from "bun:test";

import pathCases from "./fixtures/game_paths.json";
import gameSteps from "./fixtures/game_steps.json";
import {
  addFolder,
  addGame,
  ADDED,
  entryFits,
  ignore,
  indexRows,
  isWithin,
  listsOf,
  matches,
  newGamesIn,
  NO_OVERRIDE,
  normalize,
  overrideOf,
  removeEntry,
  removeFolder,
  restore,
  setEntry,
  setGame,
  setOverride,
} from "./games";
import type { GameScan, GamesConfig, ScanGame } from "./types";

const STEAM = "D:\\SteamLibrary\\steamapps\\common";
const game = (id: string, name: string, folder: string, source: ScanGame["source"] = "steam"): ScanGame => ({ id, name, source, folder });
const HADES = game("steam:1145350", "Hades II", `${STEAM}\\Hades II`);
const CELESTE = game("folder:d:\\games\\celeste", "Celeste", "D:\\Games\\Celeste", "folder");
const VALORANT = game("riot:valorant.live", "Valorant", "C:\\Riot Games\\Valorant", "riot");
const SCAN: GameScan = { games: [CELESTE, HADES, VALORANT], missing_folders: [] };
const BASE: GamesConfig = { auto_arm: true, allow: ["osu!.exe"], deny: ["blender.exe"], folders: ["D:\\Games"], overrides: {} };
const config = (change: Partial<GamesConfig> = {}): GamesConfig => ({ ...BASE, ...change });
/** Each other entry is as it was: only `changed` differs. */
const onlyChanged = (before: GamesConfig, after: GamesConfig, changed: (keyof GamesConfig)[]) => {
  for (const key of ["auto_arm", "allow", "deny", "folders", "overrides"] as const) {
    if (!changed.includes(key)) expect({ key, value: after[key] }).toEqual({ key, value: before[key] });
  }
};

describe("the path rules of fn8_games (fixtures/game_paths.json)", () => {
  test("has at least 30 cases", () => {
    expect(pathCases.normalize.length + pathCases.within.length + pathCases.fits.length).toBeGreaterThanOrEqual(30);
  });
  test("normalize gives the compare form of Rust", () => {
    for (const [path, want] of pathCases.normalize as [string, string][]) expect({ path, got: normalize(path) }).toEqual({ path, got: want });
  });
  test("isWithin matches only at a folder border, as in Rust", () => {
    for (const [path, folder, want] of pathCases.within as [string, string, boolean][]) {
      expect({ path, folder, got: isWithin(normalize(path), normalize(folder)) }).toEqual({ path, folder, got: want });
    }
  });
  test("an entry fits a program as in Rust", () => {
    for (const [entry, program, want] of pathCases.fits as [string, string, boolean][]) {
      expect({ entry, program, got: entryFits(entry, program) }).toEqual({ entry, program, got: want });
    }
  });
});

describe("the rows of the index (spec 14.4)", () => {
  test("one row for each scan game, each allow entry and each deny entry that is not a game folder", () => {
    const rows = indexRows(config({ deny: ["blender.exe", HADES.folder] }), SCAN);
    expect(rows.map((row) => [row.name, row.source, row.on])).toEqual([
      ["blender.exe", ADDED, false],
      ["Celeste", "Folder", true],
      ["Hades II", "Steam", false],
      ["osu!.exe", ADDED, true],
      ["Valorant", "Riot", true],
    ]);
  });
  test("the title is the folder of a scan game and the entry of an added program", () => {
    const rows = indexRows(config({ allow: ["D:/Games/osu!/osu!.exe"] }), SCAN);
    expect(rows.find((row) => row.name === "Hades II")?.title).toBe(HADES.folder);
    expect(rows.find((row) => row.name === "osu!.exe")?.title).toBe("D:/Games/osu!/osu!.exe");
  });
  test("an entry in allow and in deny is one row that is off", () => {
    const rows = indexRows(config({ allow: ["cs2.exe"], deny: ["CS2.EXE"] }), SCAN);
    const cs2 = rows.filter((row) => row.name.toLowerCase() === "cs2.exe");
    expect(cs2.length).toBe(1);
    expect(cs2[0].on).toBe(false);
  });
  test("a deny entry with another case or separator of a game folder is the state of that game", () => {
    const rows = indexRows(config({ deny: ["d:/steamlibrary/steamapps/common/hades ii/"] }), SCAN);
    expect(rows.length).toBe(4);
    expect(rows.find((row) => row.name === "Hades II")?.on).toBe(false);
  });
  test("a deny entry below a missing folder has no row while the folder is missing", () => {
    const games = config({ folders: ["D:\\Games", "E:\\Itch"], deny: ["E:\\Itch\\Among Us"] });
    expect(indexRows(games, { ...SCAN, missing_folders: ["E:\\Itch"] }).some((row) => row.name === "Among Us")).toBe(false);
    expect(indexRows(games, SCAN).find((row) => row.name === "Among Us")?.source).toBe(ADDED);
  });
  test("the order is the name with no case, and Remove is only for added programs", () => {
    const rows = indexRows(config({ allow: ["osu!.exe", "Zeta.exe", "alpha.exe"] }), SCAN);
    expect(rows.map((row) => row.name)).toEqual(["alpha.exe", "blender.exe", "Celeste", "Hades II", "osu!.exe", "Valorant", "Zeta.exe"]);
    expect(rows.filter((row) => row.entry !== null).map((row) => row.name)).toEqual(["alpha.exe", "blender.exe", "osu!.exe", "Zeta.exe"]);
  });
  test("while Auto start is off, the switch of each scan game is disabled and an added program keeps its switch", () => {
    const rows = indexRows(config({ auto_arm: false }), SCAN);
    expect(rows.filter((row) => row.locked).map((row) => row.name)).toEqual(["Celeste", "Hades II", "Valorant"]);
  });
});

describe("the controls (spec 14.5)", () => {
  test("a scan game that goes off and on again leaves each other entry as it was", () => {
    const before = config({ deny: ["blender.exe", "obs64.exe"] });
    const off = setGame(before, HADES, false);
    expect(off.deny).toEqual(["blender.exe", "obs64.exe", HADES.folder]);
    onlyChanged(before, off, ["deny"]);
    const on = setGame(off, HADES, true);
    expect(on).toEqual(before);
  });
  test("the switch of a scan game to on removes each deny entry equal to its folder", () => {
    const games = config({ deny: [HADES.folder, "blender.exe", `${HADES.folder.toUpperCase()}\\`] });
    expect(setGame(games, HADES, true).deny).toEqual(["blender.exe"]);
  });
  test("the switch of an added program moves the same text between the lists", () => {
    const off = setEntry(BASE, "osu!.exe", false);
    expect([off.allow, off.deny]).toEqual([[], ["blender.exe", "osu!.exe"]]);
    const on = setEntry(BASE, "blender.exe", true);
    expect([on.allow, on.deny]).toEqual([["osu!.exe", "blender.exe"], []]);
    onlyChanged(BASE, on, ["allow", "deny"]);
  });
  test("Remove of an added program takes the entry out of both lists", () => {
    const games = config({ allow: ["osu!.exe", "cs2.exe"], deny: ["cs2.exe", "blender.exe"] });
    const removed = removeEntry(games, "CS2.exe");
    expect([removed.allow, removed.deny]).toEqual([["osu!.exe"], ["blender.exe"]]);
  });
  test("Add game appends the full path to allow", () => {
    const poe = "C:\\Program Files (x86)\\Grinding Gear Games\\Path of Exile\\PathOfExile.exe";
    const change = addGame(BASE, SCAN, poe);
    expect(change.games.allow).toEqual(["osu!.exe", poe]);
    expect(change.row).toBe(`entry:${normalize(poe)}`);
    onlyChanged(BASE, change.games, ["allow"]);
  });
  test("Add game for a program below a scan game that is off removes the deny entry and adds no allow entry", () => {
    const games = setGame(BASE, HADES, false);
    const change = addGame(games, SCAN, `${HADES.folder}\\Hades2.exe`);
    expect(change.games.deny).toEqual(["blender.exe"]);
    expect(change.games.allow).toEqual(["osu!.exe"]);
    expect(change.row).toBe(`game:${HADES.id}`);
  });
  test("Add game removes each deny entry that fits, by file name, path or folder", () => {
    const program = "D:\\Tools\\Bench\\bench.exe";
    const games = config({ deny: ["bench.exe", "D:\\Tools", "blender.exe", "d:/tools/bench/bench.exe"] });
    const change = addGame(games, SCAN, program);
    expect(change.games.deny).toEqual(["blender.exe"]);
    expect(change.games.allow).toEqual(["osu!.exe", program]);
  });
  test("Add game while Auto start is off adds the path, also below a scan game", () => {
    const program = `${HADES.folder}\\Hades2.exe`;
    const change = addGame(config({ auto_arm: false }), SCAN, program);
    expect(change.games.allow).toEqual(["osu!.exe", program]);
    expect(change.games.auto_arm).toBe(false);
  });
  test("Add game adds nothing when an allow entry fits", () => {
    const change = addGame(BASE, SCAN, "C:\\Games\\osu!\\osu!.exe");
    expect(change.games).toEqual(BASE);
    expect(change.row).toBe("entry:osu!.exe");
  });
  test("Add folder appends once; Remove of a folder keeps the deny entries", () => {
    const added = addFolder(BASE, "E:\\Itch");
    expect(added?.folders).toEqual(["D:\\Games", "E:\\Itch"]);
    expect(addFolder(BASE, "d:/games/")).toBeNull();
    const games = config({ folders: ["D:\\Games", "E:\\Itch"], deny: ["E:\\Itch\\Among Us"] });
    const removed = removeFolder(games, "e:\\itch\\");
    expect([removed.folders, removed.deny]).toEqual([["D:\\Games"], ["E:\\Itch\\Among Us"]]);
  });
  test("the count of Folder added is the new games below the folder", () => {
    const itch = game("folder:e:\\itch\\among us", "Among Us", "E:\\Itch\\Among Us", "folder");
    expect(newGamesIn(SCAN, { ...SCAN, games: [...SCAN.games, itch] }, "E:\\Itch")).toEqual([itch]);
  });
});

describe("Ignore (spec 14.6) and Undo", () => {
  test("rule 1: a program below the folder of a scan game turns that game off", () => {
    const change = ignore(BASE, SCAN, "C:\\Riot Games\\VALORANT\\live\\ShooterGame\\Binaries\\Win64\\VALORANT-Win64-Shipping.exe");
    expect(change.games.deny).toEqual(["blender.exe", VALORANT.folder]);
    expect([change.row, change.name]).toEqual([`game:${VALORANT.id}`, "Valorant"]);
    onlyChanged(BASE, change.games, ["deny"]);
  });
  test("rule 2: an allow entry that fits moves to deny", () => {
    const change = ignore(BASE, SCAN, "C:\\Games\\osu!\\osu!.exe");
    expect([change.games.allow, change.games.deny]).toEqual([[], ["blender.exe", "osu!.exe"]]);
    expect(change.name).toBe("osu!.exe");
  });
  test("rule 3: else the full path goes to deny and is a row that is off", () => {
    const sharex = "C:\\Program Files\\ShareX\\ShareX.exe";
    const change = ignore(BASE, SCAN, sharex);
    expect(change.games.deny).toEqual(["blender.exe", sharex]);
    const row = indexRows(change.games, SCAN).find((item) => item.key === change.row);
    expect([row?.name, row?.source, row?.on]).toEqual(["ShareX.exe", ADDED, false]);
  });
  test("Undo gives the 3 lists of before", () => {
    const before = config({ folders: ["D:\\Games", "E:\\Itch"] });
    const lists = listsOf(before);
    let games = ignore(before, SCAN, "C:\\Program Files\\ShareX\\ShareX.exe").games;
    games = removeFolder(setEntry(games, "osu!.exe", false), "E:\\Itch");
    games = { ...games, auto_arm: false };
    expect(restore(games, lists)).toEqual({ ...before, auto_arm: false });
  });
});

describe("search", () => {
  test("looks in the name, the source and the entry, with no case", () => {
    const rows = indexRows(config({ allow: ["D:\\Tools\\Tetris\\Tetris.exe"] }), SCAN);
    expect(rows.filter((row) => matches(row, "HA")).map((row) => row.name)).toEqual(["Hades II"]);
    expect(rows.filter((row) => matches(row, "riot")).map((row) => row.name)).toEqual(["Valorant"]);
    expect(rows.filter((row) => matches(row, "tools")).map((row) => row.name)).toEqual(["Tetris.exe"]);
    expect(rows.filter((row) => matches(row, "added")).length).toBe(2);
  });
});

describe("old settings of fn8 0.1.172 (fixtures/game_steps.json)", () => {
  test("a switch, Add game and Ignore give the lists that Rust writes and checks", () => {
    const { scan, steps } = gameSteps as { scan: GameScan; steps: { action: string; target: string; games: GamesConfig }[] };
    let games = gameSteps.games as GamesConfig;
    for (const step of steps) {
      if (step.action === "switch") {
        const target = scan.games.find((item) => item.id === step.target);
        if (!target) throw new Error(`no scan game ${step.target}`);
        games = setGame(games, target, false);
      } else if (step.action === "add_game") games = addGame(games, scan, step.target).games;
      else games = ignore(games, scan, step.target).games;
      expect({ action: step.action, games }).toEqual({ action: step.action, games: step.games });
    }
  });
});

describe("the settings of one game (WP-MD7)", () => {
  const rowOf = (games: GamesConfig, name: string) => {
    const row = indexRows(games, SCAN).find((item) => item.name === name);
    if (!row) throw new Error(`no row ${name}`);
    return row;
  };

  test("a row finds its override by the path compare: the folder of a scan game, the entry of an added program", () => {
    const games = config({
      overrides: {
        "d:/steamlibrary/steamapps/common/hades ii/": { ...NO_OVERRIDE, clip_seconds: 90 },
        "OSU!.EXE": { ...NO_OVERRIDE, microphone: false },
      },
    });
    expect(overrideOf(games, rowOf(games, "Hades II"))?.clip_seconds).toBe(90);
    expect(overrideOf(games, rowOf(games, "osu!.exe"))?.microphone).toBe(false);
    expect(overrideOf(games, rowOf(games, "Celeste"))).toBeNull();
    const empty = config({ overrides: { "D:\\Games\\Celeste": NO_OVERRIDE } });
    expect(overrideOf(empty, rowOf(empty, "Celeste"))).toBeNull();
  });

  test("the panel writes only the override, keeps the other games and replaces a key in another form", () => {
    const before = config({ overrides: { "D:\\Games\\Celeste": { ...NO_OVERRIDE, profile: "sharp" }, "hades ii": { ...NO_OVERRIDE, clip_seconds: 15 } } });
    const hadesKey = `${STEAM}\\Hades II`;
    const lower = config({ ...before, overrides: { ...before.overrides, [hadesKey.toLowerCase()]: { ...NO_OVERRIDE, clip_seconds: 15 } } });
    const after = setOverride(lower, rowOf(lower, "Hades II"), { ...NO_OVERRIDE, clip_seconds: 60, discord_voice: false });
    onlyChanged(lower, after, ["overrides"]);
    expect(after.overrides).toEqual({
      "D:\\Games\\Celeste": { ...NO_OVERRIDE, profile: "sharp" },
      "hades ii": { ...NO_OVERRIDE, clip_seconds: 15 },
      [hadesKey]: { ...NO_OVERRIDE, clip_seconds: 60, discord_voice: false },
    });
    expect(lower.overrides[hadesKey.toLowerCase()]).toEqual({ ...NO_OVERRIDE, clip_seconds: 15 });
  });

  test("Reset, or each field back to Default, removes the key", () => {
    const games = config({ overrides: { "osu!.exe": { ...NO_OVERRIDE, microphone: false } } });
    const reset = setOverride(games, rowOf(games, "osu!.exe"), NO_OVERRIDE);
    onlyChanged(games, reset, ["overrides"]);
    expect(reset.overrides).toEqual({});
  });

  test("Remove of an added program removes its override, and Undo gives it back", () => {
    const games = config({ overrides: { "OSU!.EXE": { ...NO_OVERRIDE, microphone: false }, "D:\\Games\\Celeste": { ...NO_OVERRIDE, clip_seconds: 90 } } });
    const lists = listsOf(games);
    const removed = removeEntry(games, "osu!.exe");
    expect(removed.overrides).toEqual({ "D:\\Games\\Celeste": { ...NO_OVERRIDE, clip_seconds: 90 } });
    expect(restore(removed, lists)).toEqual(games);
  });
});

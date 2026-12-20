// The list Highlights of the browser mock backend (WP-AC8, design/v2/spec.md section 20): the
// clips of the mockups, the rule of the detection state (fn8_highlights::watch_state), and a
// stand-in for the recorder that saves, replaces and expires clips (the event
// `highlight_saved`). The data is invented: the user Sam, games that everybody knows.

import { expiringOf, gameIsOff, sameGame } from "./highlights";
import type { ClipMeta, HighlightGame, HighlightLabel, HighlightMark, HighlightsConfig, HighlightsStatus, LostDetection, TrackInfo } from "./types";

/** The games with a detector of the mock and of the mockups: fn8_ui::backend::mock_highlight_games. */
export const MOCK_HIGHLIGHT_GAMES: HighlightGame[] = [
  { game: "Valorant", kinds: ["kill", "ace", "clutch", "death"] },
  { game: "Overwatch 2", kinds: ["kill", "ace", "clutch", "death"] },
];

/** The scenarios of section 20 (`?mock=highlights…`). */
export type HighlightScenario = "highlights" | "highlights-full" | "highlights-empty" | "highlights-first" | "highlights-unsupported" | "highlights-lost";

/** The lost detection of `highlights-lost`: Valorant, since 21:44 on 4 December 2026 in Amsterdam. */
export const MOCK_LOST: LostDetection = { game: "Valorant", since_ms: Date.UTC(2026, 11, 4, 20, 44, 0), reason: "picture_shape" };

/** The tracks of a clip of the list: Game, Discord and Mic (editor-highlights.html). */
const TRACKS: TrackInfo[] = [
  { id: "game", title: "Game", channels: 2 },
  { id: "discord", title: "Discord", channels: 2 },
  { id: "mic", title: "Mic", channels: 1 },
];

/** One clip of a seed: the time in Amsterdam (UTC+1), the game, the label, the size. */
type Seed = [stamp: string, game: string, label: HighlightLabel, bytes: number];

const KILLS = (count: number): HighlightLabel => ({ kind: "kills", count });
const KILL: HighlightLabel = { kind: "kill" };
const DEATH: HighlightLabel = { kind: "death" };

/** The 12 newest clips of library-highlights.html: today 8, yesterday 4. */
const NEWEST: Seed[] = [
  ["2026-12-04 21-41-33", "Valorant", KILLS(3), 18_552_000],
  ["2026-12-04 21-39-33", "Valorant", DEATH, 17_852_000],
  ["2026-12-04 21-36-33", "Valorant", KILL, 18_152_000],
  ["2026-12-04 21-30-33", "Valorant", { kind: "ace" }, 19_052_000],
  ["2026-12-04 21-22-33", "Valorant", { kind: "clutch" }, 18_752_000],
  ["2026-12-04 21-15-33", "Valorant", KILLS(2), 18_352_000],
  ["2026-12-04 21-09-33", "Valorant", KILL, 17_952_000],
  ["2026-12-04 21-02-33", "Valorant", DEATH, 17_652_000],
  ["2026-12-03 23-12-33", "Valorant", KILLS(4), 19_252_000],
  ["2026-12-03 22-40-33", "Overwatch 2", KILL, 18_852_000],
  ["2026-12-03 22-31-33", "Overwatch 2", KILLS(2), 18_952_000],
  ["2026-12-03 21-58-33", "Valorant", DEATH, 17_452_000],
];

/** The 3 oldest clips of library-highlights-full.html: they expire next (57 MB). */
const OLDEST: Seed[] = [
  ["2026-11-27 20-05-33", "Valorant", KILL, 19_052_000],
  ["2026-11-27 19-58-33", "Valorant", DEATH, 18_752_000],
  ["2026-11-26 22-47-33", "Valorant", KILLS(2), 19_352_000],
];

/** The labels of the older clips, in turn. */
const FILLER_LABELS: HighlightLabel[] = [KILL, KILLS(2), DEATH, KILL, KILLS(3), KILL, DEATH, KILLS(2)];

/** The F8 clips of the list `Clips` that have a label in library-highlights-clips.html. */
const CLIP_LABELS: Record<string, HighlightLabel> = { "Clutch 1v3 on Ascent": { kind: "clutch" }, "Widow 4k": KILLS(4), Flick: KILL };

/** Unix milliseconds of a stamp `YYYY-MM-DD HH-MM-SS` in Amsterdam in December (UTC+1). */
function unixOf(stamp: string): number {
  const [date, time] = stamp.split(" ");
  const [y, mo, d] = date.split("-").map(Number);
  const [h, mi, s] = time.split("-").map(Number);
  return Date.UTC(y, mo - 1, d, h - 1, mi, s);
}

/** The stamp of a time, in Amsterdam (UTC+1), as the recorder names its files. */
export function stampOf(unixMs: number): string {
  const local = new Date(unixMs + 3_600_000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${local.getUTCFullYear()}-${pad(local.getUTCMonth() + 1)}-${pad(local.getUTCDate())} ${pad(local.getUTCHours())}-${pad(local.getUTCMinutes())}-${pad(local.getUTCSeconds())}`;
}

/**
 * The marks that a clip of `label` shows: the last highlight of the group is at 0:26 of the
 * clip (spec section 20.3, rule 2). The clip `3 KILLS` of the editor mockup has 0:19.0, 0:22.4
 * and 0:26.0.
 */
export function marksOf(label: HighlightLabel): HighlightMark[] {
  switch (label.kind) {
    case "kills": {
      const times = label.count === 3 ? [19_000, 22_400, 26_000] : Array.from({ length: label.count }, (_, i) => 26_000 - (label.count - 1 - i) * 4_000);
      return times.map((at_ms) => ({ kind: "kill", at_ms }));
    }
    case "ace":
      return [...[8_000, 13_000, 18_000, 22_000].map((at_ms): HighlightMark => ({ kind: "kill", at_ms })), { kind: "ace", at_ms: 26_000 }];
    case "clutch":
      return [{ kind: "kill", at_ms: 17_000 }, { kind: "clutch", at_ms: 26_000 }];
    case "kill":
      return [{ kind: "kill", at_ms: 26_000 }];
    case "death":
      return [{ kind: "death", at_ms: 26_000 }];
  }
}

/** A clip of the list `Highlights` in `<root>\Highlights`. */
export function listedClip(root: string, stampOrMs: string | number, game: string, label: HighlightLabel, bytes: number): ClipMeta {
  const created = typeof stampOrMs === "number" ? stampOrMs : unixOf(stampOrMs);
  const stamp = typeof stampOrMs === "number" ? stampOf(stampOrMs) : stampOrMs;
  return {
    path: `${root}\\Highlights\\${game} ${stamp}.mp4`,
    game,
    created_unix_ms: created,
    duration_ms: 30_000,
    bytes,
    limit_bytes: 20_000_000,
    width: 1600,
    height: 900,
    fps: 60,
    favorite: false,
    title: null,
    tracks: structuredClone(TRACKS),
    bookmarks: [],
    edited: null,
    last_target: null,
    highlight: { label, marks: marksOf(label), listed: true, kept: false },
  };
}

/**
 * The older clips between the newest and the oldest seeds: `count` clips, `overwatch` of them
 * of Overwatch 2, with a total of `bytes`, spread evenly in time.
 */
function fillers(root: string, count: number, overwatch: number, bytes: number, from: number, to: number): ClipMeta[] {
  const each = Math.floor(bytes / count / 1000) * 1000;
  const step = (to - from) / (count + 1);
  const every = overwatch > 0 ? count / overwatch : Infinity;
  return Array.from({ length: count }, (_, index) => {
    const game = Math.floor((index + 1) / every) > Math.floor(index / every) ? "Overwatch 2" : "Valorant";
    // The last clip takes the rest, so the total is exact.
    const size = index === count - 1 ? bytes - each * (count - 1) : each;
    return listedClip(root, Math.round(to - step * (index + 1)), game, FILLER_LABELS[index % FILLER_LABELS.length], size);
  });
}

/**
 * The clips of the list of a scenario, newest first: 163 clips of 3.0 GB (library-highlights.html,
 * 139 Valorant, 24 Overwatch 2), or 536 clips of 9.952 GB under the cap of 10 GB with the 3
 * oldest clips that expire next (library-highlights-full.html, 462 and 74).
 */
export function seedList(scenario: HighlightScenario, root: string): ClipMeta[] {
  if (scenario !== "highlights" && scenario !== "highlights-full" && scenario !== "highlights-lost") return [];
  const newest = NEWEST.map(([stamp, game, label, bytes]) => listedClip(root, stamp, game, label, bytes));
  const sum = (clips: ClipMeta[]) => clips.reduce((total, clip) => total + clip.bytes, 0);
  // The older clips end on 2 December: the mockups show 4 clips of yesterday.
  const before = unixOf("2026-12-02 23-30-33");
  if (scenario === "highlights-full") {
    const oldest = OLDEST.map(([stamp, game, label, bytes]) => listedClip(root, stamp, game, label, bytes));
    const total = 9_952_000_000;
    const middle = fillers(root, 536 - 15, 74 - 2, total - sum(newest) - sum(oldest), oldest[0].created_unix_ms, before);
    return [...newest, ...middle, ...oldest];
  }
  const start = unixOf("2026-11-14 20-00-33");
  return [...newest, ...fillers(root, 163 - 12, 24 - 2, 3_010_000_000 - sum(newest), start, before)];
}

/** The labels of the F8 clips of the list `Clips` in the scenarios of section 20. */
export function labelClips(clips: ClipMeta[]) {
  for (const clip of clips) {
    const label = clip.title ? CLIP_LABELS[clip.title] : undefined;
    if (label) clip.highlight = { label, marks: marksOf(label), listed: false, kept: false };
  }
}

/** The settings of a scenario: on with the 5 kinds (the mockups), or the first use (the defaults). */
export function seedConfig(scenario: HighlightScenario, config: HighlightsConfig) {
  if (scenario === "highlights-first") return;
  Object.assign(config, { enabled: true, kill: true, multi_kill: true, ace: true, clutch: true, death: true });
}

/**
 * fn8_highlights::watch_state for the game that records (`null`: none), and `lost` in the
 * place of `watching` while the detection of that game stopped (the recorder). `lost` stays
 * after the game closes, and goes when the user turns the game or the highlights off.
 */
export function highlightsStatus(config: HighlightsConfig, game: string | null, lost: LostDetection | null, games: HighlightGame[] = MOCK_HIGHLIGHT_GAMES): HighlightsStatus {
  if (!config.enabled) return { state: "off", lost: null };
  const kept = lost && !gameIsOff(config, lost.game) ? lost : null;
  if (game === null) return { state: "idle", lost: kept };
  const detector = games.find((g) => sameGame(g.game, game));
  if (!detector) return { state: "unsupported", lost: kept };
  if (gameIsOff(config, game)) return { state: "game_off", lost: kept };
  const counts = (kind: string) =>
    kind === "kill" ? config.kill || config.multi_kill : kind === "ace" ? config.ace || config.kill || config.multi_kill : kind === "clutch" ? config.clutch : config.death;
  if (!detector.kinds.some(counts)) return { state: "idle", lost: kept };
  return kept && sameGame(kept.game, game) ? { state: "lost", lost: kept } : { state: "watching", lost: kept };
}

/** The clips of the list, oldest first, for the cap. */
export function listOldestFirst(clips: ClipMeta[]): ClipMeta[] {
  return clips.filter((clip) => clip.highlight?.listed).sort((a, b) => a.created_unix_ms - b.created_unix_ms || (a.path < b.path ? -1 : 1));
}

/** The cap of the recorder (fn8_library::Library::enforce_highlights_cap): the oldest clips that are not held go, until the list is at the cap. */
export function capVictims(clips: ClipMeta[], capBytes: number, held: (path: string) => boolean): string[] {
  const list = listOldestFirst(clips);
  let total = list.reduce((sum, clip) => sum + clip.bytes, 0);
  const gone: string[] = [];
  for (const clip of list) {
    if (total <= capBytes) break;
    if (held(clip.path)) continue;
    gone.push(clip.path);
    total -= clip.bytes;
  }
  return gone;
}

/** The expiring clips of the list (fn8_library::Library::expiring_highlights). */
export function expiringClips(clips: ClipMeta[], capBytes: number, roomBytes: number): string[] {
  return expiringOf(listOldestFirst(clips), capBytes, roomBytes);
}

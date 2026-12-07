// The rules of the screens of Highlights (design/v2/spec.md section 20): the label of a card,
// the rows of Settings > Highlights, the sign of the top bar, the info bar `No detection`, the
// cap meter and `Expires next`. The engine gives the data (fn8_library, fn8_highlights); this
// file only turns it into what the screens show. highlights.test.ts checks each rule that
// repeats an engine rule against the answers of Rust (fixtures/highlights.json).

import { clipEncode } from "./budget";
import { limitMb, timeOfDay } from "./format";
import type { ClipMeta, Config, HighlightGame, HighlightLabel, HighlightsConfig, HighlightsStatus, LostReason, Status } from "./types";

/** `Expires next` marks the clips that the cap takes when this many more clips arrive (fn8_ui::highlights::EXPIRES_ROOM_CLIPS). */
export const EXPIRES_ROOM_CLIPS = 5;

/** fn8_types::highlight::HighlightLabel::text: `Ace`, `Clutch`, `3 kills`, `Kill`, `Death`. The card shows it in capitals. */
export function labelText(label: HighlightLabel): string {
  switch (label.kind) {
    case "ace":
      return "Ace";
    case "clutch":
      return "Clutch";
    case "kills":
      return `${label.count} kills`;
    case "kill":
      return "Kill";
    case "death":
      return "Death";
  }
}

/** The label of a card, or `null` for a clip with no label. */
export function cardLabel(clip: ClipMeta): string | null {
  const label = clip.highlight?.label;
  return label ? labelText(label) : null;
}

/** True for a clip of the list `Highlights`. */
export function isListed(clip: ClipMeta): boolean {
  return clip.highlight?.listed === true;
}

/** A switch of a kind of Settings > Highlights: its config field. */
export type KindRow = "kill" | "multi_kill" | "ace" | "clutch" | "death";

/** The rows of the kinds, in the order of the section (spec section 20.4), with the tooltip of each (section 20.10). */
export const KIND_ROWS: { key: KindRow; name: string; tip: string }[] = [
  { key: "kill", name: "Kill", tip: "Each kill of yours is in a clip." },
  { key: "multi_kill", name: "Multi-kill", tip: "2 or more kills in the length of 1 clip: fn8 keeps 1 clip that counts them." },
  { key: "ace", name: "Ace", tip: "You kill each of the 5 enemies in one round." },
  { key: "clutch", name: "Clutch", tip: "You win a round as the last player of your team who is alive." },
  { key: "death", name: "Death", tip: "Your own death, so that you can see how it happened." },
];

/**
 * The kinds that show (the brief of WP-AC8, decision 1): a row shows only if the detector of a
 * game gives that kind. A kill gives `Kill` and `Multi-kill`, a death `Death`, an ace `Ace`, a
 * clutch `Clutch`. A kind with no row keeps its value in the settings.
 */
export function kindRows(games: HighlightGame[]): KindRow[] {
  const kinds = new Set(games.flatMap((game) => game.kinds));
  return KIND_ROWS.map((row) => row.key).filter((key) => (key === "multi_kill" ? kinds.has("kill") : kinds.has(key)));
}

/** The state of a row of the list `Games` (`data-detect`, spec section 20.4). */
export type Detect = "ready" | "watching" | "lost" | "unsupported" | "off";

/** One row of the list `Games`. */
export interface GameRow {
  /** The name as the recorder knows it. */
  name: string;
  detect: Detect;
  /** The game records now: the symbol of Buffering. */
  records: boolean;
  /** The switch is on. */
  on: boolean;
  /** A game with no detector: the switch is off and takes no click. */
  locked: boolean;
  /** The `title` of the row. */
  title: string;
}

/** The compare of game names ignores case, as `HighlightsConfig::game_is_off`. */
export function sameGame(a: string, b: string): boolean {
  return a.toLowerCase() === b.toLowerCase();
}

/** The game of `games_off` names `game`. */
export function gameIsOff(config: HighlightsConfig, game: string): boolean {
  return config.games_off.some((off) => sameGame(off, game));
}

/** The `title` of a row with no detection, for each reason of step 1. */
const LOST_TITLES: Record<LostReason, (game: string) => string> = {
  picture_shape: (game) => `fn8 reads the kill feed of ${game} only in a 16:9 picture`,
  black_bars: (game) => `The picture of ${game} has black bars`,
};

/** The tooltip of the info bar `No detection` (the brief of WP-AC8, decision 2: no game update in step 1). */
export const LOST_TIPS: Record<LostReason, string> = {
  picture_shape: "fn8 reads the kill feed only in a 16:9 picture, so it saves no highlights now, but F8 works.",
  black_bars: "The picture has black bars, so fn8 cannot read the kill feed and saves no highlights, but F8 works.",
};

/**
 * The rows of the list `Games` (spec section 20.4). `status.highlights.state` is the answer of
 * the recorder for the game that records (`fn8_highlights::watch_state`, or `lost`). A game
 * with no detector that records is the first row. `idle` with a game that records is `Ready`.
 */
export function gameRows(games: HighlightGame[], status: Status | null | undefined, config: HighlightsConfig): GameRow[] {
  const state = status?.highlights.state ?? "off";
  const recording = status && (status.state === "buffering" || status.state === "saving") ? status.game : null;
  const rows: GameRow[] = [];
  if (state === "unsupported" && recording) {
    rows.push({ name: recording, detect: "unsupported", records: true, on: false, locked: true, title: `fn8 finds no highlights in ${recording}, and F8 still saves a clip` });
  }
  for (const { game } of games) {
    const now = recording !== null && sameGame(game, recording);
    const lost = status?.highlights.lost;
    if (now && state === "watching") {
      rows.push({ name: game, detect: "watching", records: true, on: true, locked: false, title: `The detection works in ${game} now` });
    } else if (now && state === "lost" && lost) {
      rows.push({ name: game, detect: "lost", records: true, on: true, locked: false, title: LOST_TITLES[lost.reason](game) });
    } else if (gameIsOff(config, game)) {
      rows.push({ name: game, detect: "off", records: false, on: false, locked: false, title: `Highlights are off for ${game}` });
    } else {
      rows.push({ name: game, detect: "ready", records: false, on: true, locked: false, title: `fn8 looks for highlights when ${game} records` });
    }
  }
  return rows;
}

/** The words of a state of a row: the mark and the text (spec section 20.4). */
export const DETECT_WORDS: Record<Detect, { mark: "ok" | "warning" | "info" | null; text: string }> = {
  ready: { mark: null, text: "Ready" },
  watching: { mark: "ok", text: "Watching" },
  lost: { mark: "warning", text: "No detection" },
  unsupported: { mark: "info", text: "Not supported" },
  off: { mark: null, text: "" },
};

/** The sign of the highlights in the recorder status of the top bar (spec section 20.6). */
export interface StatusSign {
  detect: "watching" | "lost";
  /** The end of the full text of the status. */
  suffix: string;
}

/** The tag `HIGHLIGHTS` or `NO DETECTION`: only while a game records (never with Auto, Off, Saving or the desktop). */
export function statusSign(status: Status | null | undefined): StatusSign | null {
  if (!status || status.state !== "buffering" || !status.game) return null;
  if (status.highlights.state === "watching") return { detect: "watching", suffix: ", highlights on" };
  if (status.highlights.state === "lost") return { detect: "lost", suffix: ", no highlight detection" };
  return null;
}

/** The data of the info bar `No detection`: it shows while `status.highlights.lost` is not null, also after the game closed. */
export interface LostBar {
  game: string;
  /** `Valorant · 21:44`. */
  detail: string;
  tip: string;
}

export function lostBar(highlights: HighlightsStatus | undefined, config: HighlightsConfig | undefined): LostBar | null {
  const lost = highlights?.lost;
  if (!lost || !config?.enabled) return null;
  return { game: lost.game, detail: `${lost.game} · ${timeOfDay(lost.since_ms)}`, tip: LOST_TIPS[lost.reason] };
}

/** `Turn off` of the info bar: the game joins `games_off`. */
export function turnOff(config: HighlightsConfig, game: string): HighlightsConfig {
  return gameIsOff(config, game) ? config : { ...config, games_off: [...config.games_off, game] };
}

/** A switch of a game in the list `Games`. */
export function setGame(config: HighlightsConfig, game: string, on: boolean): HighlightsConfig {
  const rest = config.games_off.filter((off) => !sameGame(off, game));
  return { ...config, games_off: on ? rest : [...rest, game] };
}

/** The cap meter: the figure `3.0/10 GB` and the part of the bar in percent. */
export function capMeter(usedBytes: number, capBytes: number): { text: string; percent: number } {
  const percent = capBytes > 0 ? Math.min(100, (usedBytes / capBytes) * 100) : 0;
  return { text: `${(usedBytes / 1_000_000_000).toFixed(1)}/${limitMb(capBytes / 1000)} GB`, percent };
}

/** fn8_ui::highlights::expires_room: 5 times the limit, or 5 times the newest clip with no size limit. */
export function expiresRoom(config: Config, newestBytes: number): number {
  const size = clipEncode(config).size;
  return (size.kind === "limit" ? size.bytes : newestBytes) * EXPIRES_ROOM_CLIPS;
}

/** fn8_library::Library::expiring_highlights for a list oldest first: the clips that the cap takes when `roomBytes` more arrive. */
export function expiringOf(oldestFirst: { path: string; bytes: number }[], capBytes: number, roomBytes: number): string[] {
  const total = oldestFirst.reduce((sum, clip) => sum + clip.bytes, 0);
  const need = Math.max(0, total + roomBytes - capBytes);
  const expiring: string[] = [];
  let freed = 0;
  if (need === 0) return expiring;
  for (const clip of oldestFirst) {
    expiring.push(clip.path);
    freed += clip.bytes;
    if (freed >= need) break;
  }
  return expiring;
}

/** The library shows the 2 tabs while `Save highlights` is on or the list has a clip (spec section 20.5). */
export function tabsShown(config: HighlightsConfig | undefined, listCount: number): boolean {
  return config?.enabled === true || listCount > 0;
}

/** The names of the games in a text: `Valorant`, `Valorant or Overwatch 2`, `A, B or C`. */
export function gamesText(games: HighlightGame[]): string {
  const names = games.map((game) => game.game);
  if (names.length <= 1) return names[0] ?? "";
  return `${names.slice(0, -1).join(", ")} or ${names[names.length - 1]}`;
}

/** The tooltip of the empty list (spec section 20.10, with the games of the backend: decision 4). */
export function emptyTip(games: HighlightGame[]): string {
  return `fn8 saves a clip here when a highlight happens in ${gamesText(games)}, and F8 saves to Clips.`;
}

/** The tooltips of the section and the library (spec section 20.10). */
export const TIPS = {
  save: "fn8 saves a clip by itself when a highlight happens in a supported game, and F8 works as before.",
  reads: "fn8 looks only at its own recording, so it reads no game memory and puts nothing in the game.",
  cap: "Over the cap, the oldest clips go to the Recycle Bin: empty it to free the disk space.",
  capMeter: "Over the cap, the oldest clips go to the Recycle Bin, but never a clip that you kept.",
  sound: "fn8 plays the save sound when it saves a highlight, at the volume of the section Save.",
  games: "fn8 finds highlights only in these games, and each row shows if the detection works.",
  expire: "The list is over this cap, so the next save moves its oldest clips to the Recycle Bin.",
};

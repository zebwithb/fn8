// The list logic of Settings > Games (design/v2/spec.md sections 14.4 to 14.6): the rows of
// the index from the settings and the scan, and the new `games` settings for each control.
// The recorder decides what records (fn8_games::GameIndex); this module only edits the 3 lists
// `games.allow`, `games.deny` and `games.folders`. The Tauri app and the browser mock use it.
//
// The path compares are a second implementation of fn8_games::paths and of the entry rule of
// fn8_games (docs/games.md). The fixture fixtures/game_paths.json, which Rust writes with the
// answers of fn8_games, keeps the 2 equal (games.test.ts).

import type { GameOverride, GameScan, GameSource, GamesConfig, ScanGame } from "./types";

/** The source of a row that comes from `games.allow` or `games.deny`. */
export const ADDED = "Added";

/** The label of each source of the scan (fn8_games::Source::label). */
export const SOURCE_LABELS: Record<GameSource, string> = {
  steam: "Steam",
  epic: "Epic",
  riot: "Riot",
  battle_net: "Battle.net",
  ubisoft: "Ubisoft",
  ea: "EA",
  gog: "GOG",
  xbox: "Xbox",
  folder: "Folder",
};

/** Removes a `\\?\` or `\\?\UNC\` prefix. The input has `\` separators. */
function stripVerbatim(path: string): string {
  if (path.startsWith("\\\\?\\UNC\\")) return `\\\\${path.slice(8)}`;
  if (path.startsWith("\\\\?\\")) return path.slice(4);
  return path;
}

/**
 * The compare form of a Windows path (fn8_games::paths::normalize): lowercase, `\`
 * separators, no `\\?\` prefix, no quotes, no repeated and no trailing `\`. A drive root
 * becomes `c:`. An empty path gives "".
 */
export function normalize(path: string): string {
  const plain = stripVerbatim(path.trim().replace(/^"+|"+$/g, "").replaceAll("/", "\\"));
  const unc = plain.startsWith("\\\\");
  let out = unc ? "\\\\" : "";
  let afterSeparator = unc;
  for (const ch of unc ? plain.slice(2) : plain) {
    if (ch === "\\") {
      if (!afterSeparator) out += "\\";
      afterSeparator = true;
    } else {
      out += ch.toLowerCase();
      afterSeparator = false;
    }
  }
  const keep = unc ? 2 : 0;
  while (out.length > keep && out.endsWith("\\")) out = out.slice(0, -1);
  return out === "\\\\" ? "" : out;
}

/** True if the normalized `path` is the normalized `folder` or below it, at a folder border. */
export function isWithin(path: string, folder: string): boolean {
  return folder !== "" && path.startsWith(folder) && (path.length === folder.length || path[folder.length] === "\\");
}

/** True for an absolute path: `C:\...`, `C:/...` or a network path `\\server\...`. */
export function isAbsolute(path: string): boolean {
  const plain = stripVerbatim(path.trim().replaceAll("/", "\\"));
  return plain.startsWith("\\\\") || /^[A-Za-z]:\\/.test(plain);
}

/** The last part of a path (`C:\Games\Celeste` gives `Celeste`), with `\` or `/` separators. */
export function lastPart(path: string): string {
  const parts = path.trim().replace(/[\\/]+$/, "").split(/[\\/]/);
  return parts[parts.length - 1] ?? "";
}

/**
 * True if an entry of `games.allow` or `games.deny` fits the program at `program`: a file name
 * fits each program with that file name, an absolute path fits the program or each program
 * below that folder. Another entry fits nothing.
 */
export function entryFits(entry: string, program: string): boolean {
  const raw = entry.trim();
  if (raw === "") return false;
  const path = normalize(program);
  if (!/[\\/]/.test(raw)) return raw.toLowerCase() === lastPart(path);
  return isAbsolute(raw) && isWithin(path, normalize(raw));
}

/** One row of the index (spec 14.4). */
export interface Row {
  /** `game:<id>` for a scan game, `entry:<normalized entry>` for an added program. */
  key: string;
  name: string;
  /** `Steam`, `Folder`, `Added`, ... */
  source: string;
  /** The folder of a scan game, or the entry as it is in the config. */
  title: string;
  /** The game starts the buffer (spec 14.4 "Switch is on"). */
  on: boolean;
  /** The entry of an added program, as it is in the config. `null` for a scan game. */
  entry: string | null;
  /** The scan game. `null` for an added program. */
  game: ScanGame | null;
  /** The switch is disabled: a scan game while `Auto start` is off. */
  locked: boolean;
}

/** The 3 lists that the section edits, and the settings of each game, that `Undo` sets back. */
export type Lists = Pick<GamesConfig, "allow" | "deny" | "folders" | "overrides">;

const sameEntry = (a: string, b: string) => normalize(a) === normalize(b);
const without = (list: string[], text: string) => list.filter((entry) => !sameEntry(entry, text));
/** Adds `text` at the end, only if the list does not have it. */
const append = (list: string[], text: string) => (list.some((entry) => sameEntry(entry, text)) ? [...list] : [...list, text]);

/** The row key of an entry. */
export const entryKey = (entry: string) => `entry:${normalize(entry)}`;
/** The row key of a scan game. */
export const gameKey = (game: ScanGame) => `game:${game.id}`;

/** The rows of the index, in the order of the name (spec 14.4). */
export function indexRows(games: GamesConfig, scan: GameScan): Row[] {
  const deny = new Set(games.deny.map(normalize));
  const allow = new Set(games.allow.map(normalize));
  const gameFolders = new Set(scan.games.map((game) => normalize(game.folder)));
  const missing = scan.missing_folders.map(normalize);
  const rows: Row[] = scan.games.map((game) => ({
    key: gameKey(game),
    name: game.name,
    source: SOURCE_LABELS[game.source],
    title: game.folder,
    on: !deny.has(normalize(game.folder)),
    entry: null,
    game,
    locked: !games.auto_arm,
  }));
  const seen = new Set<string>();
  const added = (entry: string) => {
    const key = normalize(entry);
    if (key === "" || seen.has(key)) return;
    seen.add(key);
    rows.push({ key: entryKey(entry), name: lastPart(entry), source: ADDED, title: entry, on: allow.has(key) && !deny.has(key), entry, game: null, locked: false });
  };
  games.allow.forEach(added);
  for (const entry of games.deny) {
    const key = normalize(entry);
    // The folder of a scan game is the state of its row. Below a missing folder: no row.
    if (gameFolders.has(key) || missing.some((folder) => isWithin(key, folder))) continue;
    added(entry);
  }
  const order = (row: Row) => `${row.name.toLowerCase()}\u0000${row.key}`;
  return rows.sort((a, b) => (order(a) < order(b) ? -1 : order(a) > order(b) ? 1 : 0));
}

/** The scan game whose folder holds the program (the deepest), or `null`. */
export function scanGameOf(scan: GameScan, program: string): ScanGame | null {
  const path = normalize(program);
  let found: ScanGame | null = null;
  for (const game of scan.games) {
    const folder = normalize(game.folder);
    if (isWithin(path, folder) && (found === null || folder.length > normalize(found.folder).length)) found = game;
  }
  return found;
}

/** The switch of a scan game (spec 14.5). */
export function setGame(games: GamesConfig, game: ScanGame, on: boolean): GamesConfig {
  return { ...games, deny: on ? without(games.deny, game.folder) : append(games.deny, game.folder) };
}

/** The switch of an added program (spec 14.5). */
export function setEntry(games: GamesConfig, entry: string, on: boolean): GamesConfig {
  return on
    ? { ...games, deny: without(games.deny, entry), allow: append(games.allow, entry) }
    : { ...games, allow: without(games.allow, entry), deny: append(games.deny, entry) };
}

/**
 * Remove (cross) of an added program: the entry leaves `games.allow` and `games.deny`, and its
 * settings (`games.overrides`) go with it.
 */
export function removeEntry(games: GamesConfig, entry: string): GamesConfig {
  const overrides = Object.fromEntries(Object.entries(games.overrides).filter(([key]) => !sameEntry(key, entry)));
  return { ...games, allow: without(games.allow, entry), deny: without(games.deny, entry), overrides };
}

/** A change of the lists and the row that shows it. */
export interface Change {
  games: GamesConfig;
  /** The key of the row that gets the frame. */
  row: string;
  /** The name of that row. */
  name: string;
}

/**
 * `Add game` with the program at `program` (spec 14.5). Step 1: remove each entry of
 * `games.deny` that fits the program. Step 2: append the full path to `games.allow`, unless an
 * entry of `games.allow` fits the program, or the program is below the folder of a scan game
 * and `Auto start` is on.
 */
export function addGame(games: GamesConfig, scan: GameScan, program: string): Change {
  const deny = games.deny.filter((entry) => !entryFits(entry, program));
  const game = scanGameOf(scan, program);
  const fitting = games.allow.find((entry) => entryFits(entry, program));
  const next = { ...games, deny };
  if (game !== null && games.auto_arm) return { games: { ...next, allow: [...games.allow] }, row: gameKey(game), name: game.name };
  if (fitting !== undefined) return { games: { ...next, allow: [...games.allow] }, row: entryKey(fitting), name: lastPart(fitting) };
  return { games: { ...next, allow: append(games.allow, program) }, row: entryKey(program), name: lastPart(program) };
}

/**
 * `Ignore` of the program at `program`, which fn8 records now (spec 14.6). The first rule that
 * fits: 1. below the folder of a scan game: that switch to off. 2. an entry of `games.allow`
 * fits: that switch to off. 3. else: append the full path to `games.deny`.
 */
export function ignore(games: GamesConfig, scan: GameScan, program: string): Change {
  const game = scanGameOf(scan, program);
  if (game !== null) return { games: setGame(games, game, false), row: gameKey(game), name: game.name };
  const fitting = games.allow.find((entry) => entryFits(entry, program));
  if (fitting !== undefined) return { games: setEntry(games, fitting, false), row: entryKey(fitting), name: lastPart(fitting) };
  return { games: { ...games, deny: append(games.deny, program) }, row: entryKey(program), name: lastPart(program) };
}

/** `Add folder`: `null` when the list has the folder (its cell gets the focus instead). */
export function addFolder(games: GamesConfig, folder: string): GamesConfig | null {
  return games.folders.some((known) => sameEntry(known, folder)) ? null : { ...games, folders: [...games.folders, folder] };
}

/** Remove (cross) of a folder. The entries of `games.deny` stay. */
export function removeFolder(games: GamesConfig, folder: string): GamesConfig {
  return { ...games, folders: without(games.folders, folder) };
}

/** A copy of the 3 lists and of the settings of each game, for `Undo`. */
export function listsOf(games: GamesConfig): Lists {
  const overrides = Object.fromEntries(Object.entries(games.overrides).map(([key, own]) => [key, { ...own }]));
  return { allow: [...games.allow], deny: [...games.deny], folders: [...games.folders], overrides };
}

/** `Undo` and Ctrl+Z: the 3 lists and the settings of each game of before. `Auto start` keeps its value. */
export function restore(games: GamesConfig, lists: Lists): GamesConfig {
  return { ...games, ...listsOf({ ...games, ...lists }) };
}

/** Search (spec 14.9 rule 4): the name, the source and the entry of an added program, no case. */
export function matches(row: Row, query: string): boolean {
  const text = query.trim().toLowerCase();
  if (text === "") return true;
  return [row.name, row.source, row.entry ?? ""].some((part) => part.toLowerCase().includes(text));
}

/** The games of `after` below `folder` that `before` does not have: the count of `Folder added`. */
export function newGamesIn(before: GameScan, after: GameScan, folder: string): ScanGame[] {
  const known = new Set(before.games.map((game) => game.id));
  const root = normalize(folder);
  return after.games.filter((game) => !known.has(game.id) && isWithin(normalize(game.folder), root));
}

/** An override with each field at the global setting (`Default`). */
export const NO_OVERRIDE: GameOverride = { clip_seconds: null, profile: null, microphone: null, discord_voice: null };

/** True when the override changes no setting. */
export function isEmptyOverride(own: GameOverride): boolean {
  return own.clip_seconds === null && own.profile === null && own.microphone === null && own.discord_voice === null;
}

/**
 * The settings of the game of `row` (WP-MD7): the entry of `games.overrides` whose key is the
 * key of the row (`Row.title`: the folder of a scan game, the entry of an added program) by the
 * path compare, or `null`. An entry that changes no setting is `null` too: no tag, no Reset.
 * The recorder fits the key to a program by the rule of an entry (fn8::settings::game_override).
 */
export function overrideOf(games: GamesConfig, row: Row): GameOverride | null {
  const key = normalize(row.title);
  const found = Object.entries(games.overrides).find(([entry, own]) => normalize(entry) === key && !isEmptyOverride(own));
  return found ? found[1] : null;
}

/**
 * `own` as the settings of the game of `row`. Only `games.overrides` changes: a key of the row
 * in another form goes, and an override that changes nothing (Reset) leaves no key.
 */
export function setOverride(games: GamesConfig, row: Row, own: GameOverride): GamesConfig {
  const key = normalize(row.title);
  const overrides = Object.fromEntries(Object.entries(games.overrides).filter(([entry]) => normalize(entry) !== key));
  if (!isEmptyOverride(own)) overrides[row.title] = { ...own };
  return { ...games, overrides };
}

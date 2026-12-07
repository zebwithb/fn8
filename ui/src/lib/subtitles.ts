// The subtitles of one clip in the editor (design/v2/spec.md sections 18 and 22, WP-U9 and
// WP-U12): the rules of the picture that repeat a rule of the engine (the state of fn8_export
// text.rs; the 2 slots are in speakers.ts), and the operations of the tab `Subtitles`. Each
// operation returns new edits, or the same object when nothing changes, so each change is 1
// step of `Undo` (section 18.3 rule 8). All times are clip times in ms.

import { lineSpeaker, MAX_SPEAKER_NAME, MAX_SPEAKERS, nextOfSpeaker, previousOfSpeaker, speakersOf } from "./speakers";
import type { ClipEdits, ClipMeta, ModelState, SubtitleKind, SubtitleLine, SubtitlePosition, Subtitles, SubtitleSize, SubtitleStyle, SubtitleWord, VoiceTrack } from "./types";

/** The shortest line (fn8_types::edit::MIN_LINE_MS). */
export const MIN_LINE_MS = 500;
/** The font of new subtitles, and the font of a font that is not on this PC (section 18.8 rule 10). */
export const DEFAULT_FONT = "Cascadia Mono";
/** The 6 colors of a palette (section 18.8 rule 1). */
export const PALETTE: { name: string; hex: string }[] = [
  { name: "White", hex: "#FFFFFF" },
  { name: "Yellow", hex: "#FFE600" },
  { name: "Green", hex: "#5CFF5C" },
  { name: "Cyan", hex: "#33E0FF" },
  { name: "Pink", hex: "#FF5CCD" },
  { name: "Red", hex: "#FF4D4D" },
];
/** The 6 default values of section 18.8 (fn8_types::edit::SubtitleStyle::default). */
export const DEFAULT_STYLE: SubtitleStyle = { kind: "line", size: "m", font: DEFAULT_FONT, color: "#FFFFFF", highlight: "#FFE600", position: null };
/** The text height as a part of the export picture height (fn8_types::edit::SubtitleSize::height_fraction). */
export const SUB_HEIGHT: Record<SubtitleKind, Record<SubtitleSize, number>> = {
  line: { s: 0.04, m: 0.055, l: 0.07 },
  pop: { s: 0.08, m: 0.11, l: 0.14 },
};
/** The default position of each style (fn8_types::edit::SubtitleKind::default_position). */
export const DEFAULT_POSITION: Record<SubtitleKind, SubtitlePosition> = { line: { x: 0.5, y: 0.92 }, pop: { x: 0.5, y: 0.72 } };
/** The block goes to the center line within this distance (section 18.8 rule 6). */
export const SNAP = 0.02;
/** The widest block: a part of the width of the export picture or of the crop frame (section 18.7). */
export const WIDTH_LIMIT = 0.9;
/** The most words of a group of Word pop (section 18.7 rule 1). */
const GROUP_WORDS = 3;

/** fn8_types::edit::parse_hex_color: true for `#RRGGBB`. */
export function isHex(text: string): boolean {
  return /^#[0-9A-Fa-f]{6}$/.test(text);
}

/** The block position of a style: the one that the user set, else the default of its kind (SubtitleStyle::block_position). */
export function blockPosition(style: SubtitleStyle): SubtitlePosition {
  return style.position ?? DEFAULT_POSITION[style.kind];
}

/** A dark text color (a luma below 50%) gets a white edge (section 18.7 rule 3). */
export function isDark(hex: string): boolean {
  if (!isHex(hex)) return false;
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  return 0.299 * r + 0.587 * g + 0.114 * b < 128;
}

/** The words of a line with 1 space between them (SubtitleLine::text). */
export function lineText(line: SubtitleLine): string {
  return line.words.map((w) => w.text).join(" ");
}

/** ClipEdits::track_muted: the `Mix` lane of an old clip, or the lane of the `Mic` or `Discord` track. */
export function trackMuted(edits: ClipEdits, track: VoiceTrack): boolean {
  if (track === "mix") return edits.mix_muted;
  return edits.tracks.some((t) => t.id === track && t.muted);
}

/** The voice tracks of a clip (fn8_subtitles::voice_sources): `Mic` and `Discord`, or `Mix` for an old clip; empty: no voice track. */
export function voicesOf(clip: ClipMeta): VoiceTrack[] {
  if (clip.tracks.length === 0) return ["mix"];
  return (["mic", "discord"] as const).filter((id) => clip.tracks.some((t) => t.id === id));
}

/**
 * The current word of `line` at `ms` (fn8_export text.rs `state_at`): the last word that started
 * at or before `ms`, else the first word. Between 2 words, the word before stays (section 18.7 rule 2).
 */
export function currentWord(line: SubtitleLine, ms: number): number {
  let current = 0;
  line.words.forEach((word, index) => {
    if (word.start_ms <= ms) current = index;
  });
  return current;
}

/**
 * The pieces of a line (fn8_export text.rs `pieces`): for `line` the rows (each at most
 * `maxWidth` wide) `rowsAtOnce` at a time (2, or 1 for a line that shares its time with a
 * different line, section 22.8 rule 7), for `pop` groups of up to 3 words that fit `maxWidth`. A
 * piece is a list of rows, each a list of word indexes. `width(i)` is the width of word `i`.
 */
export function pieces(kind: SubtitleKind, count: number, width: (index: number) => number, space: number, maxWidth: number, rowsAtOnce = 2): number[][][] {
  const groups: number[][][] = [];
  if (kind === "line") {
    const rows: number[][] = [];
    let rowWidth = 0;
    for (let w = 0; w < count; w += 1) {
      const row = rows.at(-1);
      if (row && rowWidth + space + width(w) <= maxWidth) {
        row.push(w);
        rowWidth += space + width(w);
      } else {
        rows.push([w]);
        rowWidth = width(w);
      }
    }
    for (let i = 0; i < rows.length; i += rowsAtOnce) groups.push(rows.slice(i, i + rowsAtOnce));
    return groups;
  }
  let group: number[] = [];
  let groupWidth = 0;
  for (let w = 0; w < count; w += 1) {
    if (group.length > 0 && (group.length === GROUP_WORDS || groupWidth + space + width(w) > maxWidth)) {
      groups.push([group]);
      group = [];
    }
    groupWidth = group.length === 0 ? width(w) : groupWidth + space + width(w);
    group.push(w);
  }
  if (group.length > 0) groups.push([group]);
  return groups;
}

/** The piece of `line` that shows at `ms`: a piece starts at its first word, the first piece at the line start. */
export function pieceAt(line: SubtitleLine, list: number[][][], ms: number): number[][] {
  let at = 0;
  list.forEach((piece, index) => {
    if (index === 0 || line.words[piece[0][0]].start_ms <= ms) at = index;
  });
  return list[at] ?? [];
}

/** fn8_types::edit::validate_lines, validate_speakers and the style rules of ClipEdits::validate: the Rust text of the first broken rule, or `null`. */
export function validateSubtitles(subtitles: Subtitles, durationMs: number): string | null {
  let previousStart = 0;
  const speakerEnd = new Array<number>(MAX_SPEAKERS).fill(0);
  for (const [index, line] of subtitles.lines.entries()) {
    const fail = (reason: string) => `subtitle line ${index}: ${reason}`;
    if (line.end_ms > durationMs || line.end_ms < line.start_ms + MIN_LINE_MS) return fail("its time is outside the clip or shorter than 0.5 s");
    if (line.start_ms < previousStart) return fail("it starts before the line before it");
    const speaker = lineSpeaker(line);
    if (line.start_ms < speakerEnd[speaker - 1]) return fail("it overlaps a line of its speaker");
    if (line.words.length === 0) return fail("it has no words");
    let wordStart = line.start_ms;
    for (const word of line.words) {
      if (word.text.trim() === "" || /\s/.test(word.text)) return fail("a word is empty or has a space");
      if (word.start_ms < wordStart || word.end_ms < word.start_ms || word.end_ms > line.end_ms) return fail("a word is outside its line or before the word before it");
      wordStart = word.start_ms;
    }
    speakerEnd[speaker - 1] = line.end_ms;
    previousStart = line.start_ms;
  }
  if (subtitles.lines.length === 0) return "the subtitle style: subtitles without lines";
  let previous = 0;
  for (const speaker of speakersOf(subtitles)) {
    if (!(speaker.number >= 1 && speaker.number <= MAX_SPEAKERS) || speaker.number <= previous) return "a speaker: the numbers are not 1 to 7 in order";
    if (!isHex(speaker.color)) return "a speaker: a color is not #RRGGBB";
    const name = speaker.name;
    if (name !== undefined && (name.trim() === "" || name.trim() !== name || [...name].length > MAX_SPEAKER_NAME)) return "a speaker: a name is empty or longer than 24";
    previous = speaker.number;
  }
  const numbers = speakersOf(subtitles).map((s) => s.number);
  const orphan = subtitles.lines.findIndex((line) => numbers.length > 0 && !numbers.includes(lineSpeaker(line)));
  if (orphan >= 0) return `subtitle line ${orphan}: its speaker is not in the list`;
  const style = subtitles.style;
  if (!isHex(style.color) || !isHex(style.highlight)) return "the subtitle style: a color is not #RRGGBB";
  if (style.font.trim() === "") return "the subtitle style: no font";
  if (style.position && !(style.position.x >= 0 && style.position.x <= 1 && style.position.y >= 0 && style.position.y <= 1)) {
    return "the subtitle style: the position is outside the picture";
  }
  return null;
}

/** The edits with `subtitles`; `null` removes the key, as Rust skips `None`. */
export function withSubtitles(edits: ClipEdits, subtitles: Subtitles | null): ClipEdits {
  const { subtitles: _old, ...rest } = edits;
  return subtitles === null ? rest : { ...rest, subtitles };
}

function withLines(edits: ClipEdits, lines: SubtitleLine[]): ClipEdits {
  const subtitles = edits.subtitles;
  if (!subtitles) return edits;
  return lines.length === 0 ? withSubtitles(edits, null) : { ...edits, subtitles: { ...subtitles, lines } };
}

/** Change the style (section 18.8). A new `kind` keeps a position that the user set (rule 7). */
export function setStyle(edits: ClipEdits, patch: Partial<SubtitleStyle>): ClipEdits {
  const subtitles = edits.subtitles;
  if (!subtitles) return edits;
  const style = { ...subtitles.style, ...patch };
  if (JSON.stringify(style) === JSON.stringify(subtitles.style)) return edits;
  return { ...edits, subtitles: { ...subtitles, style } };
}

/**
 * Move the block to `x`, `y`: parts of the export picture, which is the crop frame with a crop
 * (section 18.8 rule 6). It goes to the center line within 2%, and it stays inside the picture.
 */
export function placeBlock(x: number, y: number): SubtitlePosition {
  const snapped = Math.abs(x - 0.5) <= SNAP ? 0.5 : x;
  const round = (n: number) => Math.round(Math.min(Math.max(n, 0), 1) * 1000) / 1000;
  return { x: round(snapped), y: round(y) };
}

/**
 * New words for line `index` from the typed `text` (section 18.9 rule 3). A word that did not
 * change keeps its times. A new or changed word gets a part of the time between the words around
 * it, by its number of characters. No word: the line goes away (rule `X` while the user types).
 */
export function setWords(edits: ClipEdits, index: number, text: string): ClipEdits {
  const lines = edits.subtitles?.lines;
  const line = lines?.[index];
  if (!lines || !line) return edits;
  const texts = text.split(/\s+/).filter((w) => w !== "");
  if (texts.join(" ") === lineText(line)) return edits;
  if (texts.length === 0) return withLines(edits, lines.filter((_, i) => i !== index));
  const words = retime(line, texts);
  return withLines(
    edits,
    lines.map((l, i) => (i === index ? { ...l, words } : l)),
  );
}

/** The words `texts` in `line`: the longest run of kept words keeps its times, the others share the gaps by characters. */
function retime(line: SubtitleLine, texts: string[]): SubtitleWord[] {
  const old = line.words;
  // The longest common subsequence of the old and the new words.
  const table = Array.from({ length: old.length + 1 }, () => new Array<number>(texts.length + 1).fill(0));
  for (let i = old.length - 1; i >= 0; i -= 1) {
    for (let j = texts.length - 1; j >= 0; j -= 1) {
      table[i][j] = old[i].text === texts[j] ? table[i + 1][j + 1] + 1 : Math.max(table[i + 1][j], table[i][j + 1]);
    }
  }
  const kept = new Map<number, SubtitleWord>();
  for (let i = 0, j = 0; i < old.length && j < texts.length; ) {
    if (old[i].text === texts[j]) {
      kept.set(j, old[i]);
      i += 1;
      j += 1;
    } else if (table[i + 1][j] >= table[i][j + 1]) i += 1;
    else j += 1;
  }
  const words: SubtitleWord[] = [];
  for (let j = 0; j < texts.length; ) {
    const same = kept.get(j);
    if (same) {
      words.push({ ...same });
      j += 1;
      continue;
    }
    let end = j;
    while (end < texts.length && !kept.has(end)) end += 1;
    // The gap between the word before (or the line start) and the next kept word (or the line end).
    const to = kept.get(end)?.start_ms ?? line.end_ms;
    const previous = words.at(-1);
    const from = Math.min(Math.max(previous?.end_ms ?? line.start_ms, previous?.start_ms ?? line.start_ms), to);
    const run = texts.slice(j, end);
    const chars = run.reduce((sum, w) => sum + w.length, 0);
    let at = from;
    let used = 0;
    for (const word of run) {
      used += word.length;
      const stop = Math.round(from + ((to - from) * used) / chars);
      words.push({ text: word, start_ms: at, end_ms: stop });
      at = stop;
    }
    j = end;
  }
  return words;
}

/** The word of line `index` before which a split at the playhead `ms` cuts: the playhead is between 2 words. `null` else. */
export function splitWordAt(line: SubtitleLine, ms: number): number | null {
  const at = line.words.findIndex((w) => w.start_ms > ms);
  return at > 0 && ms >= line.start_ms ? at : null;
}

/** True when a split before word `at` leaves 0.5 s of the line on each side (fn8_subtitles::speakers::split_line). */
export function canSplitAt(line: SubtitleLine, at: number | null): boolean {
  if (at === null || at <= 0 || at >= line.words.length) return false;
  const cut = line.words[at].start_ms;
  return cut - line.start_ms >= MIN_LINE_MS && line.end_ms - cut >= MIN_LINE_MS;
}

/**
 * Join line `index` with the next line of its speaker (J, section 22.7): 1 line from the start of
 * the first to the end of the second. `null` when the speaker has no later line.
 */
export function joinLines(edits: ClipEdits, index: number): ClipEdits | null {
  const lines = edits.subtitles?.lines;
  const line = lines?.[index];
  const at = nextOfSpeaker(edits.subtitles, index);
  if (!lines || !line || at === null) return null;
  const next = lines[at];
  const joined = { ...line, end_ms: next.end_ms, words: [...line.words, ...next.words] };
  return withLines(
    edits,
    lines.flatMap((l, i) => (i === index ? [joined] : i === at ? [] : [l])),
  );
}

/** Remove line `index` (X). The last line removes the subtitles. */
export function removeLine(edits: ClipEdits, index: number): ClipEdits {
  const lines = edits.subtitles?.lines;
  if (!lines?.[index]) return edits;
  return withLines(
    edits,
    lines.filter((_, i) => i !== index),
  );
}

/**
 * A drag in a subtitle lane, or a key on an end of the selected bar (section 18.6 rules 7 to 9):
 * `start` moves the start, `end` the end, `move` the whole line to start at `ms`. The line stops
 * at the lines of its speaker before and after it, and at 0.5 s; its words scale to the new
 * length. The lines stay in the order of their start: `index` is the new place of the line.
 */
export function moveLineTime(edits: ClipEdits, index: number, mode: "start" | "end" | "move", ms: number, durationMs: number): { edits: ClipEdits; index: number } {
  const lines = edits.subtitles?.lines;
  const line = lines?.[index];
  if (!lines || !line) return { edits, index };
  const before = previousOfSpeaker(edits.subtitles, index);
  const after = nextOfSpeaker(edits.subtitles, index);
  const low = before === null ? 0 : lines[before].end_ms;
  const high = after === null ? durationMs : lines[after].start_ms;
  const length = line.end_ms - line.start_ms;
  let start = line.start_ms;
  let end = line.end_ms;
  if (mode === "start") start = Math.min(Math.max(Math.round(ms), low), end - MIN_LINE_MS);
  else if (mode === "end") end = Math.max(Math.min(Math.round(ms), high), start + MIN_LINE_MS);
  else {
    start = Math.min(Math.max(Math.round(ms), low), high - length);
    end = start + length;
  }
  if (start === line.start_ms && end === line.end_ms) return { edits, index };
  const scale = (t: number) => Math.round(start + ((t - line.start_ms) * (end - start)) / length);
  const words = line.words.map((w) => ({ ...w, start_ms: Math.min(scale(w.start_ms), end), end_ms: Math.min(scale(w.end_ms), end) }));
  const moved = { ...line, start_ms: start, end_ms: end, words };
  const order = lines.map((l, i) => (i === index ? moved : l)).sort((a, b) => a.start_ms - b.start_ms || lineSpeaker(a) - lineSpeaker(b));
  return { edits: withLines(edits, order), index: order.indexOf(moved) };
}

/** The bytes of the model state for a progress bar or a size: done and total of a download, or the size on the disk. */
export function modelBytes(model: ModelState): { done: number; total: number } {
  switch (model.state) {
    case "downloading":
      return { done: model.done_bytes, total: model.total_bytes };
    case "ready":
      return { done: model.disk_bytes, total: model.disk_bytes };
    default:
      return { done: 0, total: model.download_bytes };
  }
}

/** The percent of a download, 0 to 100. */
export function downloadPercent(model: ModelState): number {
  const { done, total } = modelBytes(model);
  return model.state === "downloading" && total > 0 ? Math.floor((done / total) * 100) : 0;
}

/** The tooltip of `Download failed` for each reason (section 18.14). */
export const FAILED_TIPS: Record<"network" | "check" | "disk_full", string> = {
  network: "fn8 cannot get the speech model, so check the network and try again.",
  check: "The file did not pass its check, so fn8 deleted it.",
  disk_full: "The disk has less than 0.6 GB free, so make room and try again.",
};

/** The tooltip of `Subtitles failed`, in the tab and in the queue (section 18.14). */
export const SUBTITLES_FAILED = "The speech model stopped with an error, and the clip did not change.";

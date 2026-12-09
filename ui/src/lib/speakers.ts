// The speakers of the subtitles (design/v2/spec.md section 22, WP-U12): a port of the rules of the
// engine that the screens repeat. The 2 slots of the picture (fn8_types::edit::ClipEdits::placed_lines),
// the rule for stored edits of earlier builds (Subtitles::complete_speakers), and the changes of the
// editor (fn8_subtitles::speakers, the command `edit_speakers`). The browser mock answers
// `edit_speakers` with `applySpeakerChange`; `bun test` compares each rule with the answers of the
// engine in speaker_rules.json and speakers.json. All times are clip times in ms.

import { keptSegments } from "./edits";
import type { ClipEdits, Slot, Speaker, SpeakerChange, SubtitleLine, Subtitles, SubtitleStyle, Transcript, VoiceTrack } from "./types";

/** The most speakers of a clip: the owner and 6 voices of a party (fn8_types::edit::MAX_SPEAKERS). */
export const MAX_SPEAKERS = 7;
/** The longest name of a speaker, in characters (fn8_types::edit::MAX_SPEAKER_NAME). */
export const MAX_SPEAKER_NAME = 24;
/** The shortest line (fn8_types::edit::MIN_LINE_MS). */
const MIN_LINE_MS = 500;
/** The upper slot is this many text heights above the lower slot (section 22.8 rule 2). */
export const SLOT_GAP_EM = 1.6;
/** The color of each speaker number at the start (section 22.9, fn8_types::edit::speaker_color). */
export const SPEAKER_COLORS: { name: string; hex: string }[] = [
  { name: "White", hex: "#FFFFFF" },
  { name: "Cyan", hex: "#33E0FF" },
  { name: "Green", hex: "#5CFF5C" },
  { name: "Pink", hex: "#FF5CCD" },
  { name: "Orange", hex: "#FF9A3D" },
  { name: "Violet", hex: "#B8A1FF" },
  { name: "Red", hex: "#FF4D4D" },
];

/** The start color of the speaker `number` (1 to 7). */
export function speakerColor(number: number): string {
  return SPEAKER_COLORS[Math.min(Math.max(number, 1), MAX_SPEAKERS) - 1].hex;
}

/** fn8_types::edit::default_speaker: the speaker of a line with no speaker (section 22.3 rule 5). */
export function defaultSpeaker(track: VoiceTrack): number {
  return track === "discord" ? 2 : 1;
}

/** The speaker number of a line: its speaker, or the speaker of its track for data of earlier builds. */
export function lineSpeaker(line: SubtitleLine): number {
  const number = line.speaker ?? 0;
  return number >= 1 && number <= MAX_SPEAKERS ? number : defaultSpeaker(line.track);
}

/** Speaker::new: no name, no voice, the start color of its number. */
export function newSpeaker(number: number, source: VoiceTrack): Speaker {
  return { number, color: speakerColor(number), hidden: false, source, recognized: false };
}

/** Speaker::is_owner: speaker 1 of the `Mic` track. */
export function isOwner(speaker: Speaker): boolean {
  return speaker.number === 1 && speaker.source === "mic";
}

/** Speaker::label: the name, else `ownName` for the owner, else `Speaker` and the number (section 22.3 rule 3). */
export function speakerLabel(speaker: Speaker, ownName: string): string {
  if (speaker.name !== undefined) return speaker.name;
  return isOwner(speaker) ? ownName : `Speaker ${speaker.number}`;
}

/** The speakers of `subtitles`, in the order of their numbers. */
export function speakersOf(subtitles: Subtitles | undefined): Speaker[] {
  return subtitles?.speakers ?? [];
}

/** Subtitles::speaker. */
export function speakerOf(subtitles: Subtitles | undefined, number: number): Speaker | undefined {
  return speakersOf(subtitles).find((s) => s.number === number);
}

/** Subtitles::color_of: the color of the speaker, else `style.color`. */
export function colorOf(subtitles: Subtitles, number: number): string {
  return speakerOf(subtitles, number)?.color ?? subtitles.style.color;
}

/** Subtitles::is_hidden. */
export function isHidden(subtitles: Subtitles, number: number): boolean {
  return speakerOf(subtitles, number)?.hidden ?? false;
}

/** The speakers with a lane: a speaker with no line has none (section 22.5 rule 2). */
export function laneSpeakers(subtitles: Subtitles | undefined): Speaker[] {
  if (!subtitles) return [];
  const used = new Set(subtitles.lines.map(lineSpeaker));
  return speakersOf(subtitles).filter((s) => used.has(s.number));
}

/** fn8_subtitles::speakers::first_free: the first number that no speaker has, or `null` with 7 speakers. */
export function firstFree(subtitles: Subtitles | undefined): number | null {
  for (let n = 1; n <= MAX_SPEAKERS; n += 1) if (!speakerOf(subtitles, n)) return n;
  return null;
}

/** Subtitles::sort: the lines by start then speaker number (a stable sort), the speakers by number. */
function sorted(subtitles: Subtitles): Subtitles {
  const lines = [...subtitles.lines].sort((a, b) => a.start_ms - b.start_ms || lineSpeaker(a) - lineSpeaker(b));
  const speakers = [...speakersOf(subtitles)].sort((a, b) => a.number - b.number);
  return { ...subtitles, lines, speakers };
}

/**
 * Subtitles::complete_speakers: the rule for stored edits of earlier builds (section 22.3 rule 5).
 * A line with no speaker gets the speaker of its track, and each speaker that a line names and the
 * list lacks gets an entry; with no list at all, that entry has the color `style.color`, so the
 * picture does not change. Returns the same object when nothing changes.
 */
export function completeSpeakers(subtitles: Subtitles): Subtitles {
  const legacy = speakersOf(subtitles).length === 0;
  const lines = subtitles.lines.map((line) => (line.speaker === lineSpeaker(line) ? line : { ...line, speaker: lineSpeaker(line) }));
  const speakers = [...speakersOf(subtitles)];
  for (const line of lines) {
    if (speakers.some((s) => s.number === line.speaker)) continue;
    const speaker = newSpeaker(line.speaker!, line.track);
    if (legacy) speaker.color = subtitles.style.color;
    speakers.push(speaker);
  }
  const next = sorted({ ...subtitles, lines, speakers });
  return JSON.stringify(next) === JSON.stringify(subtitles) ? subtitles : next;
}

/** The edits with `completeSpeakers` applied to their subtitles (the load of the engine). */
export function withCompleteSpeakers(edits: ClipEdits): ClipEdits {
  if (!edits.subtitles) return edits;
  const subtitles = completeSpeakers(edits.subtitles);
  return subtitles === edits.subtitles ? edits : { ...edits, subtitles };
}

/** Subtitles::prune_speakers: each speaker with no line goes away, except the owner (the editor closed the clip). */
export function pruneSpeakers(subtitles: Subtitles): Subtitles {
  const used = new Set(subtitles.lines.map(lineSpeaker));
  const speakers = speakersOf(subtitles).filter((s) => isOwner(s) || used.has(s.number));
  return speakers.length === speakersOf(subtitles).length ? subtitles : { ...subtitles, speakers };
}

/**
 * Transcript::speakers: the speakers of new subtitles, one for each speaker of a line, and the
 * owner of a `Mic` track also with no line. A recognized speaker gets the name, the color and the
 * voice of its stored voice; each other speaker the color of its number.
 */
export function transcriptSpeakers(transcript: Transcript): Speaker[] {
  const speakers: Speaker[] = [];
  const found = transcript.split?.speakers ?? [];
  const add = (number: number, track: VoiceTrack) => {
    if (speakers.some((s) => s.number === number)) return;
    let speaker = newSpeaker(number, track);
    const split = found.find((f) => f.number === number);
    if (split) {
      speaker = { ...speaker, source: split.track, found: [number] };
      if (split.voice) {
        const owner = isOwner(speaker);
        speaker = { ...speaker, color: split.voice.color, voice: split.voice.id, recognized: !owner };
        if (!owner) speaker.name = split.voice.name;
      }
    }
    speakers.push(speaker);
  };
  if (transcript.tracks.includes("mic")) add(1, "mic");
  for (const line of transcript.lines) add(lineSpeaker(line), line.track);
  return speakers.sort((a, b) => a.number - b.number);
}

/** Transcript::subtitles: the subtitles of `transcript` with `style` and its speakers, or `undefined` with no line. */
export function transcriptSubtitles(transcript: Transcript, style: SubtitleStyle): Subtitles | undefined {
  if (transcript.lines.length === 0) return undefined;
  return sorted({ style, lines: structuredClone(transcript.lines), speakers: transcriptSpeakers(transcript) });
}

/** ClipEdits::track_muted. */
function trackMuted(edits: ClipEdits, track: VoiceTrack): boolean {
  if (track === "mix") return edits.mix_muted;
  return edits.tracks.some((t) => t.id === track && t.muted);
}

/** fn8_types::edit::PlacedLine: a line that the picture shows, with its slot and its time on the picture. */
export interface PlacedLine {
  /** The index of the line in `subtitles.lines`. */
  line: number;
  slot: Slot;
  /** When it shows: the start of the line, or later for a third line that waited for a free slot. */
  start_ms: number;
  end_ms: number;
  /** It shares its time with a different placed line: `Line` shows 1 row at a time (section 22.8 rule 7). */
  shared: boolean;
}

/**
 * ClipEdits::placed_lines (section 22.8), the rule of the export and the player. Only a line of a
 * track that is not muted, of a speaker that is not hidden, with a time in a kept range takes a
 * slot. In the order of the start, then of the speaker number: a line that starts while no line
 * shows takes the lower slot, while 1 line shows the free slot, and keeps it until it ends. A
 * third line waits for the slot that frees first (the lower slot when both free together), and
 * does not show if less than 0.5 s of it is left then.
 */
export function placedLines(edits: ClipEdits): PlacedLine[] {
  const subtitles = edits.subtitles;
  if (!subtitles) return [];
  const kept = keptSegments(edits);
  const order = subtitles.lines
    .map((line, index) => ({ line, index }))
    .filter(({ line }) => !trackMuted(edits, line.track) && !isHidden(subtitles, lineSpeaker(line)) && kept.some((k) => k.start_ms < line.end_ms && line.start_ms < k.end_ms))
    .sort((a, b) => a.line.start_ms - b.line.start_ms || lineSpeaker(a.line) - lineSpeaker(b.line) || a.index - b.index);
  const busy = [0, 0];
  const placed: PlacedLine[] = [];
  for (const { line, index } of order) {
    let slot: number;
    let start: number;
    if (busy[0] <= line.start_ms) [slot, start] = [0, line.start_ms];
    else if (busy[1] <= line.start_ms) [slot, start] = [1, line.start_ms];
    else {
      slot = busy[1] < busy[0] ? 1 : 0;
      start = busy[slot];
    }
    if (start + MIN_LINE_MS > line.end_ms) continue;
    busy[slot] = line.end_ms;
    placed.push({ line: index, slot: slot === 0 ? "lower" : "upper", start_ms: start, end_ms: line.end_ms, shared: false });
  }
  for (const [i, p] of placed.entries()) p.shared = placed.some((q, j) => j !== i && q.start_ms < p.end_ms && p.start_ms < q.end_ms);
  return placed.sort((a, b) => a.start_ms - b.start_ms || Number(a.slot === "upper") - Number(b.slot === "upper"));
}

/** One line that the picture shows at one time (the cases of speaker_rules.json). */
export interface ShownLine {
  line: number;
  slot: Slot;
  shared: boolean;
  start_ms: number;
  /** The color of the speaker. */
  color: string;
  /** `Word pop` only: the index of the current word of the line. */
  current_word: number | null;
  /** `Word pop` only: the color of the current word: the highlight color, or white for a speaker in the highlight color (section 22.9 rule 5). */
  word_color: string | null;
}

/** The lines that the picture shows at clip time `ms`, the lower slot first: the answer of the engine for the player. */
export function shownAt(
  edits: ClipEdits,
  ms: number,
  placed: PlacedLine[] = placedLines(edits),
  kept: { start_ms: number; end_ms: number }[] = keptSegments(edits),
): ShownLine[] {
  const subtitles = edits.subtitles;
  if (!subtitles || !kept.some((s) => ms >= s.start_ms && ms < s.end_ms)) return [];
  const pop = subtitles.style.kind === "pop";
  const highlight = subtitles.style.highlight;
  return placed
    .filter((p) => ms >= p.start_ms && ms < p.end_ms)
    .map((p) => {
      const line = subtitles.lines[p.line];
      const color = colorOf(subtitles, lineSpeaker(line));
      let current = 0;
      line.words.forEach((word, index) => {
        if (word.start_ms <= ms) current = index;
      });
      return {
        line: p.line,
        slot: p.slot,
        shared: p.shared,
        start_ms: p.start_ms,
        color,
        current_word: pop ? current : null,
        word_color: pop ? (color.toUpperCase() === highlight.toUpperCase() ? "#FFFFFF" : highlight) : null,
      };
    })
    .sort((a, b) => Number(a.slot === "upper") - Number(b.slot === "upper"));
}

/** fn8_ui::SpeakerEdit: the new edits and the line to select. */
export interface SpeakerResult {
  edits: ClipEdits;
  line: number | null;
}

/** The voices of the engine that a rename uses (fn8_subtitles::VoiceStore), for the browser mock. */
export interface VoiceBook {
  /** The ID of the stored voice of that name (a new voice when none has it). */
  voiceFor(name: string, color: string): string;
  /** The name of the stored voice `id`, or `undefined`. */
  nameOf(id: string): string | undefined;
  /** `subtitles.remember_voices`. */
  remember: boolean;
  /** True when the split found a voice print for one of the `found` speakers of the voice split. */
  hasPrint(found: number[]): boolean;
  /** A rename of the owner: `subtitles.own_name` and the name of the voice of the owner. */
  renameOwner(name: string): void;
}

/** A line with its mark: the lines of the result that `marked` had (fn8_subtitles::speakers::sort_marked). */
type Marked = { line: SubtitleLine; mark: boolean };

function sortMarked(subtitles: Subtitles, marked: Marked[]): { subtitles: Subtitles; found: number[] } {
  const order = [...marked].sort((a, b) => a.line.start_ms - b.line.start_ms || lineSpeaker(a.line) - lineSpeaker(b.line));
  const found = order.flatMap((m, i) => (m.mark ? [i] : []));
  return { subtitles: { ...subtitles, lines: order.map((m) => m.line), speakers: [...speakersOf(subtitles)].sort((a, b) => a.number - b.number) }, found };
}

/** fn8_subtitles::speakers::fix_overlaps: the lines of one speaker do not overlap (section 22.7 rule 4). */
function fixOverlaps(marked: Marked[], number: number): Marked[] {
  const list = marked.map((m) => ({ line: { ...m.line, words: [...m.line.words] }, mark: m.mark }));
  for (;;) {
    const order = list
      .map((_, i) => i)
      .filter((i) => lineSpeaker(list[i].line) === number)
      .sort((a, b) => list[a].line.start_ms - list[b].line.start_ms);
    let pair: [number, number] | null = null;
    for (let k = 0; k + 1 < order.length; k += 1) {
      if (list[order[k]].line.end_ms > list[order[k + 1]].line.start_ms) {
        pair = [order[k], order[k + 1]];
        break;
      }
    }
    if (pair === null) return list;
    const [a, b] = pair;
    const cut = list[b].line.start_ms;
    const first = list[a].line;
    const fits = cut >= first.start_ms + MIN_LINE_MS && first.words.every((w) => w.start_ms < cut);
    if (fits) {
      list[a].line = { ...first, end_ms: cut, words: first.words.map((w) => ({ ...w, end_ms: Math.min(w.end_ms, cut) })) };
    } else {
      const [second] = list.splice(b, 1);
      const at = b < a ? a - 1 : a;
      const kept = list[at].line;
      const words = [...kept.words, ...second.line.words].sort((x, y) => x.start_ms - y.start_ms);
      const { unsure: _unsure, ...rest } = kept;
      list[at] = { line: { ...rest, end_ms: Math.max(kept.end_ms, second.line.end_ms), words }, mark: list[at].mark || second.mark };
    }
  }
}

/** The speaker list with `speaker` in the place of its number. */
function withSpeaker(subtitles: Subtitles, speaker: Speaker): Subtitles {
  return { ...subtitles, speakers: speakersOf(subtitles).map((s) => (s.number === speaker.number ? speaker : s)) };
}

/** A speaker without the keys that Rust skips when they are empty. */
function tidy(speaker: Speaker): Speaker {
  const next = { ...speaker };
  if (next.name === undefined) delete next.name;
  if (next.voice === undefined) delete next.voice;
  if (!next.not_voices?.length) delete next.not_voices;
  if (!next.found?.length) delete next.found;
  return next;
}

/** fn8_subtitles::speakers::clean_name: trimmed, `undefined` when empty. Throws over 24 characters. */
export function cleanName(name: string): string | undefined {
  const trimmed = name.trim();
  if ([...trimmed].length > MAX_SPEAKER_NAME) throw new Error("invalid input: a name has 24 characters at most");
  return trimmed === "" ? undefined : trimmed;
}

/** fn8_types::edit::parse_hex_color, upper case: `#RRGGBB`, or `null`. */
function hexColor(text: string): string | null {
  return /^#[0-9A-Fa-f]{6}$/.test(text) ? text.toUpperCase() : null;
}

/**
 * One change of the speakers (fn8_ui::speakers::edit_speakers with fn8_subtitles::speakers).
 * Returns the new edits and the line to select. Throws the error of the engine for a change that
 * cannot be made. `voices` gives the voices for `rename` and `take_voice`.
 */
export function applySpeakerChange(edits: ClipEdits, change: SpeakerChange, voices: VoiceBook): SpeakerResult {
  const start = edits.subtitles;
  if (!start) throw new Error("invalid input: the clip has no subtitles");
  let subtitles: Subtitles = start;
  const need = (number: number): Speaker => {
    const speaker = speakerOf(subtitles, number);
    if (!speaker) throw new Error(`invalid input: speaker ${number} does not exist`);
    return speaker;
  };
  const checkLines = (lines: number[]) => {
    const bad = lines.find((i) => i >= subtitles.lines.length);
    if (bad !== undefined) throw new Error(`invalid input: line ${bad} does not exist`);
  };
  const done = (next: Subtitles, line: number | null): SpeakerResult => ({ edits: { ...edits, subtitles: { ...next, speakers: speakersOf(next).map(tidy) } }, line });
  const moveLines = (lines: number[], number: number): number => {
    checkLines(lines);
    if (lines.length === 0) throw new Error("invalid input: line 0 does not exist");
    if (!speakerOf(subtitles, number)) {
      if (firstFree(subtitles) !== number) throw new Error(`invalid input: ${number} is not a speaker and not the first free number`);
      subtitles = { ...subtitles, speakers: [...speakersOf(subtitles), newSpeaker(number, subtitles.lines[lines[0]].track)] };
    }
    const marked: Marked[] = subtitles.lines.map((line, i) => {
      if (!lines.includes(i)) return { line, mark: false };
      const { unsure: _unsure, ...rest } = line;
      return { line: { ...rest, speaker: number }, mark: true };
    });
    const sortedResult = sortMarked(subtitles, fixOverlaps(marked, number));
    subtitles = sortedResult.subtitles;
    return sortedResult.found[0];
  };
  switch (change.kind) {
    case "move_lines": {
      const line = moveLines(change.lines, change.speaker);
      return done(subtitles, line);
    }
    case "new_speaker": {
      const free = firstFree(subtitles);
      if (free === null) throw new Error("invalid input: a clip has 7 speakers at most");
      const line = moveLines(change.lines, free);
      return done(subtitles, line);
    }
    case "merge": {
      if (change.from === change.into) throw new Error("invalid input: a speaker cannot merge into itself");
      const from = need(change.from);
      if (isOwner(from)) throw new Error("invalid input: the owner cannot merge into a different speaker");
      const into = need(change.into);
      const found = [...(into.found ?? [])];
      for (const f of from.found ?? []) if (!found.includes(f)) found.push(f);
      subtitles = withSpeaker(subtitles, { ...into, found });
      const marked: Marked[] = subtitles.lines.map((line) => {
        if (lineSpeaker(line) !== change.from) return { line, mark: false };
        const { unsure: _unsure, ...rest } = line;
        return { line: { ...rest, speaker: change.into }, mark: false };
      });
      subtitles = { ...subtitles, speakers: speakersOf(subtitles).filter((s) => s.number !== change.from) };
      return done(sortMarked(subtitles, fixOverlaps(marked, change.into)).subtitles, null);
    }
    case "split_line": {
      checkLines([change.line]);
      const line = subtitles.lines[change.line];
      const at = line.words[change.word]?.start_ms;
      if (at === undefined || change.word === 0 || at < line.start_ms + MIN_LINE_MS || line.end_ms < at + MIN_LINE_MS) {
        throw new Error("invalid input: a split needs 0.5 s of the line on each side of the word");
      }
      const first = { ...line, end_ms: at, words: line.words.slice(0, change.word).map((w) => ({ ...w, end_ms: Math.min(w.end_ms, at) })) };
      const second = { ...line, start_ms: at, words: line.words.slice(change.word) };
      const marked: Marked[] = subtitles.lines.flatMap((l, i) =>
        i === change.line
          ? [
              { line: first, mark: false },
              { line: second, mark: true },
            ]
          : [{ line: l, mark: false }],
      );
      const result = sortMarked(subtitles, marked);
      return done(result.subtitles, result.found[0]);
    }
    case "rename": {
      const speaker = need(change.speaker);
      const clean = cleanName(change.name);
      if (isOwner(speaker)) {
        voices.renameOwner(clean ?? "You");
        return done(subtitles, null);
      }
      const voice = clean !== undefined && voices.remember && voices.hasPrint(speaker.found ?? []) ? voices.voiceFor(clean, speaker.color) : undefined;
      return done(withSpeaker(subtitles, { ...speaker, name: clean, voice: clean === undefined ? undefined : voice, recognized: false }), null);
    }
    case "take_voice": {
      const speaker = need(change.speaker);
      const name = voices.nameOf(change.voice);
      if (name === undefined) throw new Error(`invalid input: no voice ${change.voice}`);
      return done(withSpeaker(subtitles, { ...speaker, name: cleanName(name), voice: change.voice, recognized: false }), null);
    }
    case "not_voice": {
      const speaker = need(change.speaker);
      const notVoices = [...(speaker.not_voices ?? [])];
      if (speaker.voice !== undefined && !notVoices.includes(speaker.voice)) notVoices.push(speaker.voice);
      return done(withSpeaker(subtitles, { ...speaker, name: undefined, voice: undefined, recognized: false, not_voices: notVoices }), null);
    }
    case "hide":
      return done(withSpeaker(subtitles, { ...need(change.speaker), hidden: change.hidden }), null);
    case "show_only": {
      need(change.speaker);
      const othersHidden = speakersOf(subtitles)
        .filter((s) => s.number !== change.speaker)
        .every((s) => s.hidden);
      return done({ ...subtitles, speakers: speakersOf(subtitles).map((s) => ({ ...s, hidden: !othersHidden && s.number !== change.speaker })) }, null);
    }
    case "color": {
      const color = hexColor(change.color);
      if (color === null) throw new Error("invalid input: a color is not #RRGGBB");
      return done(withSpeaker(subtitles, { ...need(change.speaker), color }), null);
    }
  }
}

/** The lines that the list shows: `all`, `unsure`, or the number of a speaker (section 22.12). */
export type LineFilter = "all" | "unsure" | number;

/** The indexes of the lines that the filter shows. */
export function filteredLines(subtitles: Subtitles | undefined, filter: LineFilter): number[] {
  const lines = subtitles?.lines ?? [];
  return lines.flatMap((line, index) => (filter === "all" || (filter === "unsure" && line.unsure !== undefined) || lineSpeaker(line) === filter ? [index] : []));
}

/** The next line of the same speaker after line `index`, or `null` (the rule of `Join`, section 22.7). */
export function nextOfSpeaker(subtitles: Subtitles | undefined, index: number): number | null {
  const lines = subtitles?.lines ?? [];
  const line = lines[index];
  if (!line) return null;
  const at = lines.findIndex((other, i) => i > index && lineSpeaker(other) === lineSpeaker(line));
  return at < 0 ? null : at;
}

/** The line of the same speaker before line `index`, or `null`. */
export function previousOfSpeaker(subtitles: Subtitles | undefined, index: number): number | null {
  const lines = subtitles?.lines ?? [];
  const line = lines[index];
  if (!line) return null;
  const at = lines.findLastIndex((other, i) => i < index && lineSpeaker(other) === lineSpeaker(line));
  return at < 0 ? null : at;
}

/** True when the clip has a line from a voice over the limit of 7 (the info bar `Speaker limit`, section 22.11 rule 2). */
export function overLimit(subtitles: Subtitles | undefined): boolean {
  return (subtitles?.lines ?? []).some((line) => line.unsure === "limit");
}

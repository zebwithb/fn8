// The rules of the tab `Subtitles` (WP-U9, WP-U12). The rules that repeat a rule of the engine (a
// muted track hides its lines, a line in a removed part hides, the current word of Word pop) read
// the answers of the engine from subtitle_rules.json, which crates/fn8-ui/tests/contract.rs writes.

import { describe, expect, test } from "bun:test";

import { newEdits, validateEdits } from "./edits";
import { MockBackend } from "./mock";
import { mockVoiceBook } from "./mock_speakers";
import subtitleRules from "./fixtures/subtitle_rules.json";
import { applySpeakerChange, shownAt } from "./speakers";
import {
  canSplitAt,
  currentWord,
  DEFAULT_STYLE,
  isDark,
  joinLines,
  lineText,
  moveLineTime,
  pieceAt,
  pieces,
  placeBlock,
  removeLine,
  setStyle,
  setWords,
  splitWordAt,
  withSubtitles,
} from "./subtitles";
import type { ClipEdits, ClipFilter, QueuedExport, SubtitleLine } from "./types";

type RuleCase = { name: string; edits: ClipEdits; at_ms: number; line: number | null; current_word: number | null };
const cases = subtitleRules as RuleCase[];

describe("the picture shows what the export draws (the answers of the engine)", () => {
  test("the fixture has each of the 3 rules", () => {
    const names = cases.map((c) => c.name).join(" | ");
    for (const rule of ["muted", "removed part", "Word pop"]) expect(names).toContain(rule);
    expect(cases.some((c) => c.line === null)).toBe(true);
    expect(cases.some((c) => c.current_word !== null && c.current_word > 0)).toBe(true);
  });

  for (const c of cases) {
    test(c.name, () => {
      expect<number | null>(shownAt(c.edits, c.at_ms)[0]?.line ?? null).toEqual(c.line);
      const line = c.line === null ? null : c.edits.subtitles!.lines[c.line];
      const pop = c.edits.subtitles!.style.kind === "pop";
      expect(line && pop ? currentWord(line, c.at_ms) : null).toBe(c.current_word);
    });
  }
});

/** A line of `texts`, 1 word each 300 ms from `start`, 250 ms long; the line ends 300 ms after its last word. */
function line(texts: string, start: number, track: SubtitleLine["track"] = "mic"): SubtitleLine {
  const words = texts.split(" ").map((text, i) => ({ text, start_ms: start + 300 * i, end_ms: start + 300 * i + 250 }));
  return { start_ms: start, end_ms: words.at(-1)!.end_ms + 300, words, track };
}

const DURATION = 30_000;
const base = (lines: SubtitleLine[]) => withSubtitles(newEdits(DURATION, ["game", "discord", "mic"]), { style: { ...DEFAULT_STYLE }, lines });
const subs = (edits: ClipEdits | null) => edits?.subtitles?.lines ?? [];

describe("the actions of a line (section 18.9)", () => {
  const edits = base([line("he is low he is one shot", 9_000), line("last one on site", 12_300)]);

  test("a changed word gets the time of the old word, unchanged words keep theirs", () => {
    const next = setWords(edits, 0, "he is low he is one shot now");
    const [l] = subs(next);
    expect(lineText(l)).toBe("he is low he is one shot now");
    expect(l.words.slice(0, 7)).toEqual(subs(edits)[0].words);
    expect(l.words[7].start_ms).toBeGreaterThanOrEqual(l.words[6].end_ms);
    expect(l.words[7].end_ms).toBeLessThanOrEqual(l.end_ms);
    expect(validateEdits(next, DURATION)).toBeNull();
    const changed = subs(setWords(edits, 0, "she is low he is one shot"))[0];
    expect(changed.words[0].start_ms).toBe(9_000);
    expect(changed.words.slice(1)).toEqual(subs(edits)[0].words.slice(1));
  });

  test("new words share their gap by characters, and the edits stay valid", () => {
    const next = setWords(edits, 0, "he is low, really really low, he is one shot");
    expect(validateEdits(next, DURATION)).toBeNull();
    const words = subs(next)[0].words;
    const really = words.filter((w) => w.text === "really");
    expect(really[0].end_ms - really[0].start_ms).toBe(really[1].end_ms - really[1].start_ms);
  });

  test("no words remove the line, and the same words change nothing", () => {
    expect(subs(setWords(edits, 0, "   "))).toHaveLength(1);
    expect(setWords(edits, 0, "he is low he is one shot")).toBe(edits);
  });

  test("Split cuts at the start of a word and needs 0.5 s on each side", () => {
    const split = applySpeakerChange(edits, { kind: "split_line", line: 0, word: 3 }, mockVoiceBook([], null, false, () => {}));
    const [a, b] = subs(split.edits);
    expect(split.line).toBe(1);
    expect(lineText(a)).toBe("he is low");
    expect(lineText(b)).toBe("he is one shot");
    expect(a.end_ms).toBe(b.start_ms);
    expect(b.start_ms).toBe(9_900);
    expect(validateEdits(split.edits, DURATION)).toBeNull();
    expect(canSplitAt(subs(edits)[0], 3)).toBe(true);
    expect(canSplitAt(subs(edits)[0], 1)).toBe(false);
    expect(canSplitAt(subs(edits)[0], 0)).toBe(false);
    expect(splitWordAt(subs(edits)[0], 9_950)).toBe(4);
    expect(splitWordAt(subs(edits)[0], 8_000)).toBeNull();
  });

  test("Join makes 1 line of 2, and the last line has no Join", () => {
    const next = joinLines(edits, 0)!;
    expect(subs(next)).toHaveLength(1);
    expect(subs(next)[0].end_ms).toBe(subs(edits)[1].end_ms);
    expect(validateEdits(next, DURATION)).toBeNull();
    expect(joinLines(edits, 1)).toBeNull();
  });

  test("Remove of the last line removes the subtitles", () => {
    const one = removeLine(edits, 0);
    expect(subs(one)).toHaveLength(1);
    const none = removeLine(one, 0);
    expect("subtitles" in none).toBe(false);
  });

  test("the ends stop at the next line of the speaker and at 0.5 s, and the words scale", () => {
    const [first, second] = subs(edits);
    expect(subs(moveLineTime(edits, 0, "end", 20_000, DURATION).edits)[0].end_ms).toBe(second.start_ms);
    expect(subs(moveLineTime(edits, 1, "start", 0, DURATION).edits)[1].start_ms).toBe(first.end_ms);
    expect(subs(moveLineTime(edits, 0, "start", 20_000, DURATION).edits)[0].start_ms).toBe(first.end_ms - 500);
    const moved = moveLineTime(edits, 0, "move", 0, DURATION).edits;
    expect(subs(moved)[0].start_ms).toBe(0);
    expect(subs(moved)[0].words[0].start_ms).toBe(0);
    // 2350 ms to 2820 ms: each word time grows by 1.2.
    const longer = moveLineTime(edits, 0, "end", first.end_ms + 470, DURATION).edits;
    expect(validateEdits(longer, DURATION)).toBeNull();
    expect(subs(longer)[0].words[1].start_ms - subs(longer)[0].start_ms).toBe(360);
  });
});

describe("the style and the block (section 18.8)", () => {
  const edits = base([line("gg", 1_000)]);

  test("a new style keeps a position that the user set", () => {
    const placed = setStyle(edits, { position: { x: 0.3, y: 0.5 } });
    expect(setStyle(placed, { kind: "pop" }).subtitles!.style.position).toEqual({ x: 0.3, y: 0.5 });
    expect(setStyle(edits, { kind: "line" })).toBe(edits);
  });

  test("the block goes to the center line within 2% and stays inside the crop frame", () => {
    expect(placeBlock(0.515, 0.5).x).toBe(0.5);
    expect(placeBlock(0.53, 0.5).x).toBe(0.53);
    expect(placeBlock(1.3, 1.4)).toEqual({ x: 1, y: 1 });
  });

  test("a dark text color gets a white edge", () => {
    expect(isDark("#FFFFFF")).toBe(false);
    expect(isDark("#FFE600")).toBe(false);
    expect(isDark("#202020")).toBe(true);
  });
});

describe("the pieces of a line (fn8_export text.rs pieces)", () => {
  const widths = [3, 2, 5, 4, 2];
  test("Word pop: 3 words, or fewer when 3 do not fit", () => {
    expect(pieces("pop", 5, (i) => widths[i], 1, 100)).toEqual([[[0, 1, 2]], [[3, 4]]]);
    expect(pieces("pop", 5, (i) => widths[i], 1, 8)).toEqual([[[0, 1]], [[2]], [[3, 4]]]);
  });
  test("Line: rows of the width limit, 2 rows at a time", () => {
    expect(pieces("line", 5, (i) => widths[i], 1, 7)).toEqual([[[0, 1], [2]], [[3, 4]]]);
    const l = line("a b c d e", 0);
    const list = pieces("line", 5, (i) => widths[i], 1, 7);
    expect(pieceAt(l, list, 0)).toEqual([[0, 1], [2]]);
    expect(pieceAt(l, list, l.words[3].start_ms)).toEqual([[3, 4]]);
  });
});

/** Resolves when every job of the mock queue ended. */
async function untilFinished(mock: MockBackend) {
  const { promise, resolve } = Promise.withResolvers<void>();
  const finished = (list: QueuedExport[]) => list.every((job) => job.state.kind !== "queued" && job.state.kind !== "running");
  const stop = mock.onEvent((event) => {
    if (event.type === "exports" && finished(event.jobs)) resolve();
  });
  if (finished(await mock.exportJobs())) resolve();
  await promise;
  stop();
}

const ALL: ClipFilter = { game: null, favorites_only: false, query: null, sort: "newest" };

describe("subtitles jobs in the browser mock (the rules of the Rust queue)", () => {
  test("a job writes its lines and keeps each other edit; Start after Remove subtitles runs no job", async () => {
    const mock = new MockBackend();
    mock.exportMs = 20;
    const clip = (await mock.listClips(ALL)).find((c) => c.title === "Malenia, finally")!;
    const old: ClipEdits = { ...newEdits(clip.duration_ms, ["game", "discord", "music", "mic"]), crop_9x16: 0.25, smooth: true };
    old.tracks = old.tracks.map((t) => (t.id === "game" ? { ...t, gain_db: -6 } : t));
    await mock.setClipEdits(clip.path, old);
    const start = await mock.startSubtitles({ clip_path: clip.path });
    expect(start.kind).toBe("queued");
    await untilFinished(mock);
    const job = (await mock.exportJobs()).at(-1)!;
    expect(job.kind).toBe("subtitles");
    expect(job.state.kind === "transcribed" && job.state.written && job.state.lines > 0).toBe(true);
    const stored = (await mock.getClipEdits(clip.path))!;
    expect(withSubtitles(stored, null)).toEqual(old);
    expect(validateEdits(stored, clip.duration_ms)).toBeNull();
    // Remove subtitles, then Start: the transcript gives the lines back with no job.
    await mock.setClipEdits(clip.path, old);
    const jobs = (await mock.exportJobs()).length;
    const again = await mock.startSubtitles({ clip_path: clip.path });
    expect(again.kind).toBe("transcript");
    expect((await mock.exportJobs()).length).toBe(jobs);
    expect(again.kind === "transcript" && again.edits.subtitles?.lines).toEqual(stored.subtitles!.lines);
  });

  test("a job needs the model and a voice track", async () => {
    const none = new MockBackend("subtitles-model");
    const clips = await none.listClips(ALL);
    await expect(none.startSubtitles({ clip_path: clips[0].path })).rejects.toThrow("speech model");
    expect((await none.downloadSubtitleModel()).state).toBe("downloading");
    await none.cancelSubtitleModelDownload();
    expect((await none.subtitleModel()).state).toBe("none");
    const gameOnly = clips.find((c) => c.title === "Ace on Mirage")!;
    await expect(new MockBackend().startSubtitles({ clip_path: gameOnly.path })).rejects.toThrow("no Mic track");
  });

  test("an automatic job waits while a game records, also with Wait for game off", async () => {
    const mock = new MockBackend();
    mock.exportMs = 20;
    const config = await mock.readConfig();
    await mock.writeConfig({ ...config, subtitles: { auto: true }, ui: { ...config.ui, wait_for_game: false } });
    const clip = (await mock.listClips(ALL)).find((c) => c.title === "Malenia, finally")!;
    // The mock recorder records Valorant.
    mock.clipSaved(clip.path);
    const job = (await mock.exportJobs()).at(-1)!;
    expect(job.kind).toBe("auto_subtitles");
    expect(job.state.kind).toBe("queued");
    mock.gameEnds();
    await untilFinished(mock);
    expect((await mock.exportJobs()).at(-1)!.state.kind).toBe("transcribed");
  });

  test("Remove turns Auto subtitles off, and Undo turns it on again", async () => {
    const mock = new MockBackend();
    const config = await mock.readConfig();
    await mock.writeConfig({ ...config, subtitles: { auto: true } });
    expect((await mock.removeSubtitleModel()).state).toBe("none");
    expect((await mock.readConfig()).subtitles.auto).toBe(false);
    expect((await mock.undoRemoveSubtitleModel()).state).toBe("ready");
    expect((await mock.readConfig()).subtitles.auto).toBe(true);
  });
});

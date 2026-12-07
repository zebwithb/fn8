// The rules of the speakers (WP-U12, design/v2/spec.md section 22). The rules that repeat a rule
// of the engine read the answers of the engine: speaker_rules.json (the 2 slots of the picture)
// and speakers.json (the changes of `edit_speakers`), which crates/fn8-ui/tests/contract.rs writes.

import { describe, expect, test } from "bun:test";

import { newEdits, validateEdits } from "./edits";
import { MockBackend } from "./mock";
import { mockVoiceBook } from "./mock_speakers";
import speakerRules from "./fixtures/speaker_rules.json";
import speakersFixture from "./fixtures/speakers.json";
import { applySpeakerChange, completeSpeakers, filteredLines, laneSpeakers, shownAt, type ShownLine } from "./speakers";
import { joinLines, moveLineTime } from "./subtitles";
import type { ClipEdits, ClipFilter, SpeakerChange, SpeakerEdit, SubtitleLine, Transcript, VoiceInfo } from "./types";

type RuleCase = { name: string; edits: ClipEdits; at_ms: number; shows: ShownLine[] };

describe("the player puts each line in the slot of the export (speaker_rules.json)", () => {
  const cases = speakerRules as RuleCase[];
  test("the fixture has the rules of section 22.8", () => {
    const names = cases.map((c) => c.name).join(" | ");
    for (const rule of ["lower slot", "upper", "third line waits", "hidden speaker", "muted track", "removed part", "Word pop"]) expect(names).toContain(rule);
  });
  for (const c of cases) {
    test(c.name, () => {
      expect(shownAt(c.edits, c.at_ms)).toEqual(c.shows);
    });
  }
});

type ChangeCase = { name: string; change: SpeakerChange; result: SpeakerEdit };

describe("the changes of the speakers give the edits of the engine (speakers.json)", () => {
  const fixture = speakersFixture as unknown as { edits: ClipEdits; transcript: Transcript; voices: VoiceInfo[]; changes: ChangeCase[] };
  test("the fixture has each kind of change", () => {
    const kinds = new Set(fixture.changes.map((c) => c.change.kind));
    for (const kind of ["move_lines", "new_speaker", "merge", "split_line", "rename", "take_voice", "not_voice", "hide", "show_only", "color"]) expect(kinds.has(kind as SpeakerChange["kind"])).toBe(true);
  });
  for (const c of fixture.changes) {
    test(c.name, () => {
      const book = mockVoiceBook(structuredClone(fixture.voices), fixture.transcript, true, () => {});
      const result = applySpeakerChange(structuredClone(fixture.edits), c.change, book);
      expect(result.line).toBe(c.result.line);
      expect(result.edits).toEqual(c.result.edits);
      expect(validateEdits(result.edits, 60_000)).toBeNull();
    });
  }
  test("a key that is not a speaker and not the first free number does nothing", () => {
    const book = mockVoiceBook(structuredClone(fixture.voices), fixture.transcript, true, () => {});
    expect(() => applySpeakerChange(fixture.edits, { kind: "move_lines", lines: [0], speaker: 7 }, book)).toThrow("not the first free number");
  });
});

/** A line of `texts` of speaker `speaker`, 1 word each 300 ms from `start`. */
function line(texts: string, start: number, speaker: number): SubtitleLine {
  const words = texts.split(" ").map((text, i) => ({ text, start_ms: start + 300 * i, end_ms: start + 300 * i + 250 }));
  return { start_ms: start, end_ms: words.at(-1)!.end_ms + 300, words, track: speaker === 1 ? "mic" : "discord", speaker };
}

describe("the lines of several speakers (section 22.7)", () => {
  const edits: ClipEdits = {
    ...newEdits(30_000, ["game", "discord", "mic"]),
    subtitles: completeSpeakers({
      style: { kind: "line", size: "m", font: "Cascadia Mono", color: "#FFFFFF", highlight: "#FFE600", position: null },
      lines: [line("push now", 1_000, 2), line("i got him", 1_400, 1), line("nice", 3_000, 3), line("go go go", 5_000, 2)],
    }),
  };

  test("Join takes the next line of the same speaker, across the lines of other speakers", () => {
    const joined = joinLines(edits, 0)!;
    const lines = joined.subtitles!.lines;
    expect(lines).toHaveLength(3);
    expect(lines[0].end_ms).toBe(edits.subtitles!.lines[3].end_ms);
    expect(validateEdits(joined, 30_000)).toBeNull();
    expect(joinLines(edits, 1)).toBeNull();
  });

  test("an end stops at the lines of its speaker only, and the lines stay in the order of their start", () => {
    const longer = moveLineTime(edits, 0, "end", 20_000, 30_000);
    expect(longer.edits.subtitles!.lines[longer.index].end_ms).toBe(5_000);
    const later = moveLineTime(edits, 2, "move", 10_000, 30_000);
    expect(later.index).toBe(3);
    expect(later.edits.subtitles!.lines[3].start_ms).toBe(10_000);
    expect(validateEdits(later.edits, 30_000)).toBeNull();
  });

  test("the filter shows the lines of one speaker, and a speaker with no line has no lane", () => {
    expect(filteredLines(edits.subtitles, 2)).toEqual([0, 3]);
    expect(laneSpeakers(edits.subtitles).map((s) => s.number)).toEqual([1, 2, 3]);
    const moved = applySpeakerChange(edits, { kind: "move_lines", lines: [2], speaker: 1 }, mockVoiceBook([], null, false, () => {}));
    expect(laneSpeakers(moved.edits.subtitles).map((s) => s.number)).toEqual([1, 2]);
    expect(moved.edits.subtitles!.speakers!.map((s) => s.number)).toEqual([1, 2, 3]);
  });
});

const ALL: ClipFilter = { game: null, favorites_only: false, query: null, sort: "newest" };

describe("the first write of speakers keeps each older edit (section 22.18, decision 5)", () => {
  test("stored edits of an earlier build: 1 speaker change, a save and a new load keep every value", async () => {
    const mock = new MockBackend();
    const clip = (await mock.listClips(ALL)).find((c) => c.title === "Clutch 1v3 on Ascent")!;
    // The stored edits of an earlier build: no speakers, subtitles in Cyan, cuts, a speed, a crop, a text item, track volumes.
    const old = {
      start_ms: 1_000,
      end_ms: 28_000,
      parts: [
        { start_ms: 0, end_ms: 6_000, removed: false, speed: "1x" },
        { start_ms: 6_000, end_ms: 9_000, removed: true, speed: "1x" },
        { start_ms: 9_000, end_ms: 15_000, removed: false, speed: "2x" },
        { start_ms: 15_000, end_ms: 30_000, removed: false, speed: "1x" },
      ],
      crop_9x16: 0.4,
      texts: [{ text: "ace", start_ms: 2_000, end_ms: 5_000, x: 0.5, y: 0.2, size: "l" }],
      tracks: [
        { id: "game", gain_db: -6, muted: false },
        { id: "discord", gain_db: 3, muted: false },
        { id: "music", gain_db: 0, muted: true },
        { id: "mic", gain_db: 2, muted: false },
      ],
      mix_gain_db: 0,
      mix_muted: false,
      smooth: true,
      subtitles: {
        style: { kind: "pop", size: "l", font: "Impact", color: "#33E0FF", highlight: "#FF4D4D", position: { x: 0.5, y: 0.6 } },
        lines: [
          { start_ms: 1_500, end_ms: 2_700, words: [{ text: "push", start_ms: 1_500, end_ms: 2_000 }], track: "discord" },
          { start_ms: 4_500, end_ms: 5_400, words: [{ text: "one", start_ms: 4_500, end_ms: 5_000 }], track: "mic" },
          { start_ms: 16_000, end_ms: 17_000, words: [{ text: "gg", start_ms: 16_000, end_ms: 16_500 }], track: "discord" },
        ],
      },
    } as unknown as ClipEdits;
    mock.storeOldEdits(clip.path, old);
    const loaded = (await mock.getClipEdits(clip.path))!;
    // The rule of section 22.3 rule 5: each line gets the speaker of its track, each speaker the color of the style.
    expect(loaded.subtitles!.speakers!.map((s) => [s.number, s.color, s.source])).toEqual([
      [1, "#33E0FF", "mic"],
      [2, "#33E0FF", "discord"],
    ]);
    const changed = await mock.editSpeakers(clip.path, loaded, { kind: "hide", speaker: 2, hidden: true });
    await mock.setClipEdits(clip.path, changed.edits);
    const again = (await mock.getClipEdits(clip.path))!;
    const { subtitles: oldSubtitles, ...oldRest } = old;
    const { subtitles: newSubtitles, ...newRest } = again;
    expect(newRest).toEqual(oldRest);
    expect(newSubtitles!.style).toEqual(oldSubtitles!.style);
    expect(newSubtitles!.lines.map(({ speaker: _speaker, ...rest }) => rest)).toEqual(oldSubtitles!.lines);
    expect(newSubtitles!.lines.map((l) => l.speaker)).toEqual([2, 1, 2]);
    expect(newSubtitles!.speakers!.map((s) => [s.number, s.color, s.hidden])).toEqual([
      [1, "#33E0FF", false],
      [2, "#33E0FF", true],
    ]);
  });
});

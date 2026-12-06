import { describe, expect, test } from "bun:test";

import { predictExport } from "./budget";
import {
  EditHistory,
  addText,
  canToggleRemove,
  clipToOutput,
  cropFrame,
  cropWidth,
  forExport,
  hasEdits,
  isCutsOnly,
  joinSplit,
  keptSegments,
  moveSplit,
  moveTextTime,
  newEdits,
  outputMs,
  outputToClip,
  removeText,
  setCrop,
  setHandles,
  setMix,
  setSpeed,
  setText,
  setTrack,
  splitAt,
  splitOrJoin,
  splitsOf,
  stepSpeed,
  textIndexAt,
  toggleRemove,
  truncateOutput,
  validateEdits,
} from "./edits";
import { followExport } from "./exports";
import { MockBackend } from "./mock";
import type { ClipEdits } from "./types";

const DURATION = 60_000;
const FRAME = 1000 / 60;
const W = 1600;
const H = 900;
const fresh = () => newEdits(DURATION, ["game", "discord", "mic"]);
/** Every value must keep the rules of ClipEdits::validate. */
const valid = (edits: ClipEdits) => {
  expect(validateEdits(forExport(edits), DURATION)).toBeNull();
  return edits;
};

describe("cuts", () => {
  test("split makes 2 parts that keep the speed and the state, and a split alone keeps the whole clip", () => {
    const slow = setSpeed(fresh(), 0, "0.5x");
    const split = valid(splitAt(slow, 20_000, FRAME));
    expect(split.parts.map((p) => [p.start_ms, p.end_ms, p.speed])).toEqual([
      [0, 20_000, "0.5x"],
      [20_000, 60_000, "0.5x"],
    ]);
    expect(keptSegments(split)).toEqual([{ start_ms: 0, end_ms: 60_000, speed: "0.5x" }]);
  });

  test("split does nothing within 1 frame (and 100 ms) of a split or a handle", () => {
    const one = splitAt(fresh(), 20_000, FRAME);
    expect(splitAt(one, 20_050, FRAME)).toBe(one);
    const trimmed = setHandles(fresh(), 10_000, 50_000);
    expect(splitAt(trimmed, 10_010, FRAME)).toBe(trimmed);
    expect(splitAt(fresh(), 50, FRAME).parts.length).toBe(1);
  });

  test("S on a split joins it; the join keeps the part unless both were removed (WP-U2F)", () => {
    let e = splitAt(splitAt(fresh(), 20_000, FRAME), 26_000, FRAME);
    e = valid(toggleRemove(e, 23_000));
    expect(outputMs(e)).toBe(54_000);
    const joinedKept = valid(splitOrJoin(e, 20_000 + FRAME, FRAME));
    expect(splitsOf(joinedKept)).toEqual([26_000]);
    expect(joinedKept.parts[0].removed).toBe(false);
    const both = toggleRemove(e, 30_000);
    expect(joinSplit(both, 26_000).parts.map((p) => p.removed)).toEqual([false, true]);
  });

  test("remove needs a kept part left, and restore brings it back", () => {
    expect(canToggleRemove(fresh(), 1_000)).toBe(false);
    const e = splitAt(fresh(), 30_000, FRAME);
    const removed = valid(toggleRemove(e, 10_000));
    expect(canToggleRemove(removed, 40_000)).toBe(false);
    expect(toggleRemove(removed, 40_000)).toBe(removed);
    expect(valid(toggleRemove(removed, 10_000))).toEqual(e);
  });

  test("a drag moves a split between its neighbors", () => {
    const e = splitAt(splitAt(fresh(), 20_000, FRAME), 40_000, FRAME);
    expect(splitsOf(valid(moveSplit(e, 20_000, 30_000, FRAME)))).toEqual([30_000, 40_000]);
    expect(splitsOf(valid(moveSplit(e, 20_000, 45_000, FRAME)))).toEqual([39_900, 40_000]);
  });

  test("handles never leave the export empty", () => {
    const e = toggleRemove(splitAt(fresh(), 30_000, FRAME), 40_000);
    expect(setHandles(e, 35_000, 50_000)).toBe(e);
    expect(valid(setHandles(e, 12_000, 46_000)).start_ms).toBe(12_000);
  });
});

describe("speed", () => {
  test("the export length follows the speed of each part (spec section 6.5 examples)", () => {
    // editor-speed.html: selection 0:08 to 0:52, 6.0 s removed, 6.0 s at 2x, 6.0 s at 0.5x.
    let e = setHandles(fresh(), 8_000, 52_000);
    for (const at of [14_000, 20_000, 26_000, 34_000, 40_000]) e = splitAt(e, at, FRAME);
    e = toggleRemove(e, 21_000);
    e = setSpeed(e, 10_000, "2x");
    e = setSpeed(e, 35_000, "0.5x");
    valid(e);
    expect(outputMs(e)).toBe(41_000);
    expect(isCutsOnly(e)).toBe(false);
  });

  test("[ and ] step the speed, a removed part keeps it", () => {
    expect(stepSpeed(fresh(), 0, -1).parts[0].speed).toBe("0.5x");
    expect(stepSpeed(stepSpeed(fresh(), 0, 1), 0, 1).parts[0].speed).toBe("4x");
    expect(stepSpeed(setSpeed(fresh(), 0, "4x"), 0, 1).parts[0].speed).toBe("4x");
    const removed = toggleRemove(splitAt(fresh(), 30_000, FRAME), 0);
    expect(setSpeed(removed, 0, "2x")).toBe(removed);
  });

  test("the time line of the export maps both ways and a 2x part plays in half the time", () => {
    let e = splitAt(splitAt(fresh(), 10_000, FRAME), 20_000, FRAME);
    e = setSpeed(e, 15_000, "2x");
    expect(clipToOutput(e, 20_000)).toBe(15_000);
    expect(outputToClip(e, 15_000)).toEqual({ ms: 20_000, speed: "1x" });
    expect(outputToClip(e, 12_500)).toEqual({ ms: 15_000, speed: "2x" });
    expect(outputToClip(e, outputMs(e))).toBeNull();
    expect(valid(truncateOutput(e, 12_500)).end_ms).toBe(15_000);
  });
});

describe("crop and text", () => {
  test("the 9:16 frame of 1600 x 900 is 506 px wide, in the center by default", () => {
    expect(cropWidth(W, H)).toBe(506);
    const frame = cropFrame(0.5, W, H);
    expect(frame.width).toBeCloseTo(506 / 1600, 6);
    // The export keeps the even columns 548 to 1054 (fn8_export::crop_area).
    expect(frame.left).toBeCloseTo(548 / 1600, 6);
  });

  test("a new text item is 3 s long at 70% of the height, and stops at the next one and the end handle", () => {
    const first = addText(fresh(), 36_000, W, H, DURATION)!;
    expect(first.edits.texts[0]).toEqual({ start_ms: 36_000, end_ms: 39_000, text: "", x: 0.5, y: 0.7, size: "m" });
    expect(validateEdits(first.edits, DURATION)).toContain("no text");
    expect(forExport(first.edits).texts).toEqual([]);
    const typed = valid(setText(first.edits, 0, { text: "FINALLY" }));
    const before = addText(typed, 34_000, W, H, DURATION)!;
    expect(before.edits.texts[before.index]).toMatchObject({ start_ms: 34_000, end_ms: 36_000 });
    expect(addText(typed, 37_000, W, H, DURATION)).toBeNull();
    const trimmed = setHandles(typed, 0, 50_000);
    expect(addText(trimmed, 48_000, W, H, DURATION)!.edits.texts[1].end_ms).toBe(50_000);
    expect(textIndexAt(typed, 37_000)).toBe(0);
    expect(textIndexAt(typed, 40_000)).toBe(-1);
  });

  test("text times stay 0.5 s or longer and do not overlap; size, place and remove", () => {
    let e = setText(addText(fresh(), 10_000, W, H, DURATION)!.edits, 0, { text: "A" });
    e = setText(addText(e, 20_000, W, H, DURATION)!.edits, 1, { text: "B" });
    expect(valid(moveTextTime(e, 0, "end", 25_000, DURATION)).texts[0].end_ms).toBe(20_000);
    expect(valid(moveTextTime(e, 0, "start", 12_900, DURATION)).texts[0].start_ms).toBe(12_500);
    expect(valid(moveTextTime(e, 1, "move", 5_000, DURATION)).texts[1]).toMatchObject({ start_ms: 13_000, end_ms: 16_000 });
    expect(valid(setText(e, 1, { size: "l", x: 1.4 })).texts[1]).toMatchObject({ size: "l", x: 1 });
    expect(valid(removeText(e, 0)).texts.map((t) => t.text)).toEqual(["B"]);
  });

  test("turning the crop on moves a text item into the frame", () => {
    let e = setText(addText(fresh(), 1_000, W, H, DURATION)!.edits, 0, { text: "EDGE", x: 0.05 });
    e = valid(setCrop(e, 0.5, W, H, () => 0.02));
    const frame = cropFrame(0.5, W, H);
    expect(e.texts[0].x).toBeCloseTo(frame.left + 0.02, 6);
    expect(isCutsOnly(e)).toBe(false);
    expect(setCrop(e, null, W, H).crop_9x16).toBeNull();
  });
});

describe("track mix", () => {
  test("volume and mute per lane, clamped to -24 to +12 dB", () => {
    let e = valid(setTrack(fresh(), "discord", { gain_db: -6 }));
    e = valid(setTrack(e, "mic", { muted: true }));
    e = valid(setTrack(e, "game", { gain_db: 40 }));
    expect(e.tracks).toEqual([
      { id: "game", gain_db: 12, muted: false },
      { id: "discord", gain_db: -6, muted: false },
      { id: "mic", gain_db: 0, muted: true },
    ]);
    expect(isCutsOnly(e)).toBe(false);
    expect(hasEdits(fresh(), DURATION)).toBe(false);
    expect(hasEdits(e, DURATION)).toBe(true);
  });

  test("an old clip has the Mix lane", () => {
    const e = valid(setMix(newEdits(DURATION), { gain_db: -30, muted: true }));
    expect([e.mix_gain_db, e.mix_muted]).toEqual([-24, true]);
  });
});

describe("undo and redo", () => {
  test("each edit is one step, a drag is one step, redo goes forward again", () => {
    const history = new EditHistory(800);
    const a = fresh();
    const b = splitAt(a, 20_000, FRAME);
    history.push(a, null, 0);
    const c = setTrack(b, "game", { gain_db: -1 });
    history.push(b, "gain-0", 100);
    const d = setTrack(c, "game", { gain_db: -2 });
    history.push(c, "gain-0", 200);
    expect(history.undo(d)).toBe(b);
    expect(history.undo(b)).toBe(a);
    expect(history.undo(a)).toBeNull();
    expect(history.redo(a)).toBe(b);
    expect(history.redo(b)).toBe(d);
    expect(history.canRedo).toBe(false);
  });
});

describe("export request", () => {
  test("the export gets the edits, and the prediction length is the export length", async () => {
    const mock = new MockBackend();
    const source = (await mock.listClips({ game: null, favorites_only: false, query: null, sort: "newest" })).find((c) => c.duration_ms === DURATION)!;
    let e = newEdits(DURATION, ["game", "discord", "mic"]);
    e = setSpeed(splitAt(e, 30_000, FRAME), 40_000, "0.5x");
    e = setCrop(e, 0.5, source.width, source.height);
    const request = {
      source_width: source.width,
      source_height: source.height,
      source_fps: source.fps,
      source_bytes: source.bytes,
      source_duration_ms: DURATION,
      keyframe_copy: false,
      edits: e,
      target: { kind: "original" as const },
      audio_bitrate: 128_000,
    };
    const prediction = predictExport(request);
    expect(prediction.output_ms).toBe(outputMs(e));
    expect(prediction.output.width).toBe(cropWidth(source.width, source.height));
    mock.exportMs = 20;
    const made = await (await followExport(mock, { clip_path: source.path, edits: e, target: { kind: "fit_50mb" }, copy_to_clipboard: false, keyframe_copy: false })).done;
    expect(made.duration_ms).toBe(90_000);
    await expect(followExport(mock, { clip_path: source.path, edits: { ...e, end_ms: 0 }, target: { kind: "fit_50mb" }, copy_to_clipboard: false, keyframe_copy: false })).rejects.toThrow("handles");
  });
});

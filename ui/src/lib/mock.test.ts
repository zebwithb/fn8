import { describe, expect, test } from "bun:test";

import { coalesceListClips } from "./backend";
import { predictExport } from "./budget";
import { newEdits } from "./edits";
import { followExport } from "./exports";
import { chordLabel, clock, codeToVk, dayLabel, eventMods, isModifierCode, keyClash, mb, mouseButtonToVk, sizeBadge, storageText, vkLabel } from "./format";
import { MockBackend } from "./mock";
import type { ClipFilter, ExportRequest } from "./types";

const all: ClipFilter = { game: null, favorites_only: false, query: null, sort: "newest" };

/** One export through the mock export queue, with a short mock encode: the new clip. */
async function exportClip(mock: MockBackend, request: ExportRequest) {
  mock.exportMs = 20;
  return (await followExport(mock, request)).done;
}

describe("browser mock backend", () => {
  test("lists, filters, searches and sorts like the Rust backend", async () => {
    const mock = new MockBackend();
    const clips = await mock.listClips(all);
    expect(clips.length).toBe(15);
    expect(clips.map((c) => c.created_unix_ms)).toEqual([...clips.map((c) => c.created_unix_ms)].sort((a, b) => b - a));
    expect((await mock.listClips({ ...all, game: "valorant" })).length).toBe(4);
    expect((await mock.listClips({ ...all, query: "MIRAGE" }))[0].game).toBe("Counter-Strike 2");
    expect((await mock.listClips({ ...all, query: "shot" })).length).toBe(4);
    const largest = await mock.listClips({ ...all, sort: "largest" });
    expect(largest[0].title).toBe("Malenia, finally");
    const smallest = await mock.listClips({ ...all, sort: "smallest" });
    expect(smallest[0].bytes).toBeLessThanOrEqual(smallest[1].bytes);
    const oldest = await mock.listClips({ ...all, sort: "oldest" });
    expect(oldest[0].path).toBe(clips[clips.length - 1].path);
  });

  test("delete records the recycle and undo restores", async () => {
    const mock = new MockBackend();
    const [first] = await mock.listClips(all);
    await mock.deleteClip(first.path);
    expect(mock.audit.recycled).toEqual([first.path]);
    expect((await mock.listClips(all)).length).toBe(14);
    await mock.undoDelete(first.path);
    expect(mock.audit.restored).toEqual([first.path]);
    expect((await mock.listClips(all))[0].path).toBe(first.path);
  });

  test("a scenario changes the recorder state and the clips", async () => {
    expect(await new MockBackend("no-recorder").status()).toBeNull();
    await expect(new MockBackend("no-recorder").setBufferMode("on")).rejects.toThrow("not running");
    expect((await new MockBackend("encoder-error").status())?.error).toBe("Encoder stopped");
    expect((await new MockBackend("empty").listClips(all)).length).toBe(0);
    expect(await new MockBackend("first-run").isFirstRun()).toBe(true);
  });

  test("rename rejects Windows-forbidden names", async () => {
    const mock = new MockBackend();
    const [first] = await mock.listClips(all);
    await expect(mock.renameClip(first.path, "a:b")).rejects.toThrow("forbidden");
    const renamed = await mock.renameClip(first.path, " best ");
    expect(renamed.path.endsWith("\\best.mp4")).toBe(true);
  });

  test("save copy snaps to whole seconds and needs the Original target", async () => {
    const mock = new MockBackend();
    const source = (await mock.listClips(all))[1];
    const edits = { ...newEdits(source.duration_ms), start_ms: 1_400, end_ms: 9_200 };
    const request = { clip_path: source.path, edits, copy_to_clipboard: true };
    const copy = await exportClip(mock, { ...request, target: { kind: "original" }, keyframe_copy: true });
    expect(copy.duration_ms).toBe(9_000);
    expect(mock.audit.copied).toEqual([[copy.path]]);
    await expect(exportClip(mock, { ...request, target: { kind: "fit_20mb" }, keyframe_copy: true })).rejects.toThrow();
  });

  test("a save copy with cuts snaps each part and joins parts that then touch", async () => {
    const mock = new MockBackend();
    const source = (await mock.listClips(all))[1];
    // Kept: 1.4 to 4.2 s, 4.8 to 9.2 s and 15.0 to 20.5 s.
    const edits = {
      ...newEdits(source.duration_ms),
      start_ms: 1_400,
      end_ms: 20_500,
      parts: [
        { start_ms: 0, end_ms: 4_200, removed: false, speed: "1x" as const },
        { start_ms: 4_200, end_ms: 4_800, removed: true, speed: "1x" as const },
        { start_ms: 4_800, end_ms: 9_200, removed: false, speed: "1x" as const },
        { start_ms: 9_200, end_ms: 15_000, removed: true, speed: "1x" as const },
        { start_ms: 15_000, end_ms: source.duration_ms, removed: false, speed: "1x" as const },
      ],
    };
    const copy = await exportClip(mock, { clip_path: source.path, edits, target: { kind: "original" }, copy_to_clipboard: false, keyframe_copy: true });
    expect(copy.duration_ms).toBe(9_000 + 6_000);
  });

  test("save copy refuses speed, and an export applies the speed to the length", async () => {
    const mock = new MockBackend();
    const source = (await mock.listClips(all))[1];
    const edits = newEdits(source.duration_ms);
    edits.parts[0].speed = "2x";
    const request = { clip_path: source.path, edits, copy_to_clipboard: false };
    await expect(exportClip(mock, { ...request, target: { kind: "original" }, keyframe_copy: true })).rejects.toThrow("Save copy");
    expect((await exportClip(mock, { ...request, target: { kind: "original" }, keyframe_copy: false })).duration_ms).toBe(source.duration_ms / 2);
  });

  test("edits are stored with the clip and checked", async () => {
    const mock = new MockBackend();
    const source = (await mock.listClips(all))[0];
    expect(await mock.getClipEdits(source.path)).toBeNull();
    const edits = { ...newEdits(source.duration_ms, ["game"]), crop_9x16: 0.5 };
    await mock.setClipEdits(source.path, edits);
    expect(await mock.getClipEdits(source.path)).toEqual(edits);
    await expect(mock.setClipEdits(source.path, { ...edits, end_ms: source.duration_ms + 1 })).rejects.toThrow("handles");
    await mock.setClipEdits(source.path, null);
    expect(await mock.getClipEdits(source.path)).toBeNull();
  });

  test("a prediction rejects invalid edits, and Save copy of a crop", () => {
    const edits = newEdits(30_000);
    const request = {
      source_width: 1600,
      source_height: 900,
      source_fps: 60,
      source_bytes: 20_000_000,
      source_duration_ms: 30_000,
      edits: { ...edits, start_ms: 7_000, end_ms: 7_000 },
      target: { kind: "fit_20mb" as const },
      audio_bitrate: 128_000,
      keyframe_copy: false,
    };
    expect(() => predictExport(request)).toThrow("invalid input");
    const crop = { ...request, edits: { ...edits, crop_9x16: 0.5 } };
    expect(predictExport(crop).output.width).toBe(506);
    expect(() => predictExport({ ...crop, target: { kind: "original" }, keyframe_copy: true })).toThrow("Save copy");
  });

  test("getClip fetches a single clip card or null", async () => {
    const mock = new MockBackend();
    const first = (await mock.listClips(all))[0];
    expect(await mock.getClip(first.path)).toEqual(first);
    expect(await mock.getClip("C:\\Users\\Sam\\Videos\\fn8\\missing.mp4")).toBeNull();
  });

  test("startup listClips coalesces identical in-tick queries into 1 IPC call instead of 3", async () => {
    const mock = new MockBackend();
    let ipcCalls = 0;
    const listClips = coalesceListClips(async (filter) => {
      ipcCalls += 1;
      return mock.listClips(filter);
    });
    // Library startup calls filter() and unfiltered in Promise.all with identical arguments;
    // watchExports no longer issues an extra readClipNames() call at startup.
    const initialFilter: ClipFilter = { game: null, favorites_only: false, query: null, sort: "newest", list: "clips" };
    const [found, everything] = await Promise.all([listClips(initialFilter), listClips({ ...initialFilter })]);
    expect(ipcCalls).toBe(1);
    expect(found).toEqual(everything);
    // A subsequent call in a later microtask queries fresh data.
    await listClips(initialFilter);
    expect(ipcCalls).toBe(2);
  });
});

describe("formats", () => {
  test("size badge rounds up and flags clips over the limit", () => {
    expect(sizeBadge(18_352_000, 20_000_000)).toEqual({ text: "18.4/20 MB", over: false });
    expect(sizeBadge(19_990_000, 20_000_000)).toEqual({ text: "20.0/20 MB", over: false });
    expect(sizeBadge(20_001_000, 20_000_000)).toEqual({ text: "20.1/20 MB", over: true });
    expect(sizeBadge(1_240_000_000, 20_000_000).text).toBe("1.24 GB/20 MB");
    expect(mb(46_200_000)).toBe("46.2");
    expect(storageText(3_200_000_000, 50_000_000_000)).toBe("3.2/50 GB");
    expect(storageText(0, null)).toBe("0.0 GB");
  });

  test("times and day headers", () => {
    expect(clock(23_400)).toBe("0:23.4");
    expect(clock(60_000)).toBe("1:00.0");
    const now = new Date(2026, 11, 4, 22, 0).getTime();
    expect(dayLabel(new Date(2026, 11, 4, 9, 0).getTime(), now)).toBe("Today");
    expect(dayLabel(new Date(2026, 11, 3, 23, 0).getTime(), now)).toBe("Yesterday");
    expect(dayLabel(new Date(2026, 11, 2, 20, 0).getTime(), now)).toBe("Wed 2 Dec");
    expect(dayLabel(new Date(2025, 11, 2, 20, 0).getTime(), now)).toBe("Tue 2 Dec 2025");
  });

  test("save key labels match the Rust table", () => {
    expect(vkLabel(0x77)).toBe("F8");
    expect(codeToVk("F8")).toBe(0x77);
    expect(vkLabel(codeToVk("KeyQ") ?? 0)).toBe("Q");
    expect(codeToVk("ShiftLeft")).toBeNull();
    expect(codeToVk("Space")).toBeNull();
  });

  test("key chords match KeyChord::label of the Rust side", () => {
    // The same labels as the test `chords_have_labels_and_drop_unknown_modifier_bits` of fn8_types::config.
    expect(chordLabel(0x77, 1)).toBe("Ctrl+F8");
    expect(chordLabel(0x06, 0)).toBe("Mouse 5");
    expect(chordLabel(0x41, 15)).toBe("Ctrl+Alt+Shift+Win+A");
    expect(chordLabel(0x05, 4)).toBe("Shift+Mouse 4");
    expect(eventMods({ ctrlKey: true, altKey: false, shiftKey: true, metaKey: false })).toBe(5);
    expect([isModifierCode("ControlRight"), isModifierCode("MetaLeft"), isModifierCode("F8")]).toEqual([true, true, false]);
    expect([mouseButtonToVk(3), mouseButtonToVk(4), mouseButtonToVk(0), mouseButtonToVk(2)]).toEqual([0x05, 0x06, null, null]);
  });

  test("the clash check of the 4 keys: same chord for save, long and mark, same main key for push to talk (WP-MD5, WP-MD6)", () => {
    const keys = { save: { vk: 0x77, mods: 0 }, long: { vk: 0x77, mods: 1 }, talk: { vk: 0x05, mods: 0 }, bookmark: { vk: 0x78, mods: 4 } };
    // Save and long: only the same chord clashes.
    expect(keyClash("long", { vk: 0x77, mods: 0 }, keys)).toBe("save");
    expect(keyClash("long", { vk: 0x77, mods: 4 }, keys)).toBeNull();
    expect(keyClash("save", { vk: 0x77, mods: 1 }, keys)).toBe("long");
    // Push to talk: the same main key clashes whatever the modifiers (fn8_input ignores such a key).
    expect(keyClash("talk", { vk: 0x77, mods: 4 }, keys)).toBe("save");
    expect(keyClash("talk", { vk: 0x79, mods: 0 }, keys)).toBeNull();
    expect(keyClash("save", { vk: 0x05, mods: 2 }, keys)).toBe("talk");
    expect(keyClash("long", { vk: 0x05, mods: 0 }, keys)).toBe("talk");
    // The mark key: the same chord as save or long, and the main key of push to talk.
    expect(keyClash("bookmark", { vk: 0x77, mods: 1 }, keys)).toBe("long");
    expect(keyClash("bookmark", { vk: 0x77, mods: 2 }, keys)).toBeNull();
    expect(keyClash("bookmark", { vk: 0x05, mods: 8 }, keys)).toBe("talk");
    expect(keyClash("talk", { vk: 0x78, mods: 0 }, keys)).toBe("bookmark");
    expect(keyClash("save", { vk: 0x78, mods: 4 }, keys)).toBe("bookmark");
    // A key that is not set clashes with nothing; a key never clashes with itself.
    expect(keyClash("talk", { vk: 0x79, mods: 0 }, { ...keys, long: { vk: 0x79, mods: 0 } })).toBe("long");
    expect(keyClash("long", { vk: 0, mods: 0 }, { ...keys, long: { vk: 0, mods: 0 }, talk: { vk: 0, mods: 0 } })).toBeNull();
    expect(keyClash("talk", { vk: 0x05, mods: 1 }, keys)).toBeNull();
  });
});

describe("push to talk in the mock recorder (WP-MD5)", () => {
  test("the status holds the microphone while a key is set and up", async () => {
    const mock = new MockBackend("talk-held");
    expect((await mock.status())?.mic_held).toBe(true);
    mock.setTalkKey(true);
    expect((await mock.status())?.mic_held).toBe(false);
    mock.setTalkKey(false);
    const config = await mock.readConfig();
    expect([config.audio.push_to_talk_vk, config.audio.push_to_talk_mods]).toEqual([0x56, 0]);
    // A key on the main key of the save key: the recorder ignores it, so the mic is not held.
    await mock.writeConfig({ ...config, audio: { ...config.audio, push_to_talk_vk: config.hotkey.save_vk, push_to_talk_mods: 1 } });
    expect((await mock.status())?.mic_held).toBe(false);
    await mock.writeConfig({ ...config, audio: { ...config.audio, push_to_talk_vk: 0 } });
    expect((await mock.status())?.mic_held).toBe(false);
    await expect(mock.testHotkey("talk")).rejects.toThrow("no push-to-talk key is set");
  });
});

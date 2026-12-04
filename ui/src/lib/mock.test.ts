import { describe, expect, test } from "bun:test";

import { mb, sizeBadge, vkLabel, codeToVk } from "./format";
import { MockBackend } from "./mock";

const all = { game: null, favorites_only: false, query: null };

describe("browser mock backend", () => {
  test("lists newest first and filters like the Rust mock", async () => {
    const mock = new MockBackend();
    const clips = await mock.listClips(all);
    expect(clips.length).toBe(4);
    expect(clips.map((c) => c.created_unix_ms)).toEqual([...clips.map((c) => c.created_unix_ms)].sort((a, b) => b - a));
    expect((await mock.listClips({ ...all, game: "valorant" })).length).toBe(2);
    expect((await mock.listClips({ ...all, query: "awp" }))[0].game).toBe("Counter-Strike 2");
  });

  test("delete records the recycle and undo restores", async () => {
    const mock = new MockBackend();
    const [first] = await mock.listClips(all);
    await mock.deleteClip(first.path);
    expect(mock.audit.recycled).toEqual([first.path]);
    expect((await mock.listClips(all)).length).toBe(3);
    await mock.undoDelete(first.path);
    expect((await mock.listClips(all))[0].path).toBe(first.path);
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
    const request = { clip_path: source.path, start_ms: 1_400, end_ms: 9_200, copy_to_clipboard: true };
    const copy = await mock.exportClip({ ...request, target: { kind: "original" }, keyframe_copy: true });
    expect(copy.duration_ms).toBe(9_000);
    expect(mock.audit.copied).toEqual([copy.path]);
    await expect(mock.exportClip({ ...request, target: { kind: "fit_20mb" }, keyframe_copy: true })).rejects.toThrow();
    const fit = await mock.exportClip({ ...request, target: { kind: "custom", limit_bytes: 2_000_000 }, keyframe_copy: false });
    expect(fit.bytes).toBeLessThanOrEqual(2_000_000);
  });
});

describe("formats", () => {
  test("size badge rounds down and flags clips over the limit", () => {
    expect(sizeBadge(18_400_000, 20_000_000)).toEqual({ text: "18.4 / 20 MB", over: false });
    expect(sizeBadge(19_999_999, 20_000_000).text).toBe("19.9 / 20 MB");
    expect(sizeBadge(21_600_000, 20_000_000)).toEqual({ text: "21.6 / 20 MB", over: true });
    expect(mb(46_200_000)).toBe("46.2");
  });

  test("save key labels match the Rust table", () => {
    expect(vkLabel(0x77)).toBe("F8");
    expect(codeToVk("F8")).toBe(0x77);
    expect(vkLabel(codeToVk("KeyQ") ?? 0)).toBe("Q");
    expect(codeToVk("ShiftLeft")).toBeNull();
  });
});

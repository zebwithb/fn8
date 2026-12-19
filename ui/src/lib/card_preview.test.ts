import { describe, expect, test } from "bun:test";

import { CardPreview, PREVIEW_DELAY_MS, releaseMedia, type PreviewTimers } from "./card_preview";

/** Fake timers: `advance(ms)` runs each timer that is due. */
function fakeTimers() {
  let now = 0;
  let next = 1;
  const due = new Map<number, { at: number; run: () => void }>();
  const timers: PreviewTimers = {
    set: (run, ms) => {
      due.set(next, { at: now + ms, run });
      return next++;
    },
    clear: (id) => due.delete(id),
  };
  const advance = (ms: number) => {
    now += ms;
    for (const [id, timer] of [...due].sort((a, b) => a[1].at - b[1].at)) {
      if (timer.at > now) continue;
      due.delete(id);
      timer.run();
    }
  };
  return { timers, advance, pending: () => due.size };
}

function setup(allowed = () => true) {
  const clock = fakeTimers();
  const preview = new CardPreview(allowed, clock.timers);
  const played: (string | null)[] = [];
  preview.subscribe((key) => played.push(key));
  return { ...clock, preview, played };
}

describe("hover timer", () => {
  test("the preview plays only after the pointer rests 400 ms", () => {
    const { preview, advance, played } = setup();
    expect(PREVIEW_DELAY_MS).toBe(400);
    preview.enter("a");
    advance(399);
    expect(preview.playing).toBeNull();
    advance(1);
    expect(preview.playing).toBe("a");
    expect(played).toEqual(["a"]);
  });

  test("a leave before the delay cancels the preview", () => {
    const { preview, advance, played, pending } = setup();
    preview.enter("a");
    advance(300);
    preview.leave("a");
    expect(pending()).toBe(0);
    advance(1000);
    expect(preview.playing).toBeNull();
    expect(played).toEqual([]);
  });

  test("no preview when it is not allowed at the enter or at the end of the delay", () => {
    let allowed = false;
    const { preview, advance, played } = setup(() => allowed);
    preview.enter("a");
    advance(500);
    expect(preview.playing).toBeNull();
    allowed = true;
    preview.enter("b");
    allowed = false;
    advance(500);
    expect(preview.playing).toBeNull();
    expect(played).toEqual([]);
  });

  test("the leave and the stop end a preview that plays", () => {
    const { preview, advance, played } = setup();
    preview.enter("a");
    advance(400);
    preview.leave("a");
    expect(preview.playing).toBeNull();
    preview.enter("b");
    advance(400);
    preview.stop();
    expect(preview.playing).toBeNull();
    expect(played).toEqual(["a", null, "b", null]);
  });

  test("the stop cancels a preview that waits", () => {
    const { preview, advance, pending } = setup();
    preview.enter("a");
    preview.stop();
    expect(pending()).toBe(0);
    advance(1000);
    expect(preview.playing).toBeNull();
  });
});

describe("single player rule", () => {
  test("a new card that starts stops the card that plays", () => {
    const { preview, advance, played } = setup();
    preview.enter("a");
    advance(400);
    // The pointer goes to card b without a leave event of card a (a scroll under the pointer).
    preview.enter("b");
    expect(preview.playing).toBe("a");
    advance(400);
    expect(preview.playing).toBe("b");
    expect(played).toEqual(["a", "b"]);
  });

  test("only the last card that the pointer enters waits", () => {
    const { preview, advance, pending } = setup();
    preview.enter("a");
    advance(200);
    preview.enter("b");
    advance(200);
    expect(pending()).toBe(1);
    expect(preview.playing).toBeNull();
    advance(200);
    expect(preview.playing).toBe("b");
  });

  test("the leave of another card does not stop the card that plays", () => {
    const { preview, advance } = setup();
    preview.enter("a");
    advance(400);
    preview.leave("b");
    expect(preview.playing).toBe("a");
  });

  test("an enter of the card that plays does not restart it", () => {
    const { preview, advance, played, pending } = setup();
    preview.enter("a");
    advance(400);
    preview.enter("a");
    expect(pending()).toBe(0);
    advance(400);
    expect(played).toEqual(["a"]);
  });
});

describe("release of the source", () => {
  test("pause, remove src, then load, so the file goes away at once", () => {
    const calls: string[] = [];
    const attrs = new Map([["src", "clip.mp4"]]);
    releaseMedia({
      pause: () => calls.push("pause"),
      removeAttribute: (name: string) => {
        calls.push(`remove ${name}`);
        attrs.delete(name);
      },
      load: () => calls.push(`load ${attrs.has("src") ? "with src" : "without src"}`),
    });
    expect(calls).toEqual(["pause", "remove src", "load without src"]);
  });
});

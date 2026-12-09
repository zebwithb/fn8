// The pictures of the events against list answers that are older than the events (WP-U14).

import { expect, test } from "bun:test";

import clipsFixture from "./fixtures/clips.json";
import { ReadyThumbs } from "./thumbs";
import type { ClipMeta } from "./types";

const [first, second] = clipsFixture as ClipMeta[];
const answer = (...clips: ClipMeta[]) => clips.map((clip) => structuredClone(clip));

test("a list answer that is older than the event gets the picture of the event", () => {
  const ready = new ReadyThumbs();
  ready.add(first.path, "a.jpg");
  const [found, everything] = [answer(first, second), answer(first)];
  ready.fill(found, everything);
  expect(found.map((clip) => clip.thumb)).toEqual(["a.jpg", undefined]);
  expect(everything[0].thumb).toBe("a.jpg");
});

test("the picture of a list answer wins, also for the other answer of the same refresh", () => {
  const ready = new ReadyThumbs();
  ready.add(first.path, "old.jpg");
  const [found, everything] = [answer(first), answer({ ...first, thumb: "new.jpg" })];
  ready.fill(found, everything);
  expect(found[0].thumb).toBe("new.jpg");
  expect(everything[0].thumb).toBe("new.jpg");
});

test("after a list answer with a picture, the event is done: a changed clip gets no old picture", () => {
  const ready = new ReadyThumbs();
  ready.add(first.path, "old.jpg");
  ready.fill(answer({ ...first, thumb: "old.jpg" }));
  // The file of the clip changed (an edited version): fn8-ui has no picture of it yet.
  const later = answer(first);
  ready.fill(later);
  expect(later[0].thumb).toBeUndefined();
});

// The pictures of the clip cards that arrive as `thumb_ready` events (WP-U14).
//
// A list answer can be older than an event: the library asks for its lists after a save,
// fn8-ui makes the picture of the new clip, and the event arrives before the answer. That
// answer has no `thumb` for the clip. `ReadyThumbs` keeps the picture of each event until a
// list answer has one for its clip.

import type { ClipMeta } from "./types";

export class ReadyThumbs {
  private ready = new Map<string, string>();

  /** The event `thumb_ready`: the clip `path` has the picture `thumb`. */
  add(path: string, thumb: string) {
    this.ready.set(path, thumb);
  }

  /**
   * `lists`: the answers of one refresh. A clip without a `thumb` gets the picture of another
   * answer, else the picture of its event. An event whose clip has a picture in an answer is
   * done: the answers of fn8-ui win from then on.
   */
  fill(...lists: ClipMeta[][]) {
    const answered = new Map<string, string>();
    for (const list of lists) for (const clip of list) if (clip.thumb !== undefined) answered.set(clip.path, clip.thumb);
    for (const list of lists) {
      for (const clip of list) {
        if (clip.thumb !== undefined) continue;
        const thumb = answered.get(clip.path) ?? this.ready.get(clip.path);
        if (thumb !== undefined) clip.thumb = thumb;
      }
    }
    for (const path of answered.keys()) this.ready.delete(path);
  }
}

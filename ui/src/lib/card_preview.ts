// The hover preview of the clip cards (WP-MD3). When the pointer rests on a card for
// `PREVIEW_DELAY_MS`, its picture plays the clip muted, from the start, in a loop. Only 1 card
// plays at a time. The card creates its playing <video> only while it plays, and
// `releaseMedia` frees the source after the leave, so a large library loads no extra video.

/** The pointer rests this long on a card before its preview plays. */
export const PREVIEW_DELAY_MS = 400;

/** The timer functions of the preview; the tests give fake ones. */
export interface PreviewTimers {
  set: (run: () => void, ms: number) => number;
  clear: (id: number) => void;
}

const WINDOW_TIMERS: PreviewTimers = {
  set: (run, ms) => window.setTimeout(run, ms),
  clear: (id) => window.clearTimeout(id),
};

/**
 * The one card that plays. The cards are keys (the clip path). `allowed` tells if a preview may
 * play now (`Preview` on, motion on, the window has focus): the controller asks at the enter and
 * again when the delay ends.
 */
export class CardPreview {
  private current: string | null = null;
  private waiting: { key: string; timer: number } | null = null;
  private listeners = new Set<(key: string | null) => void>();

  constructor(
    private readonly allowed: () => boolean,
    private readonly timers: PreviewTimers = WINDOW_TIMERS,
    private readonly delayMs = PREVIEW_DELAY_MS,
  ) {}

  /** The key of the card that plays, or `null`. */
  get playing(): string | null {
    return this.current;
  }

  /** The pointer enters the card `key`: its preview plays after the delay, if the pointer stays. */
  enter(key: string) {
    this.cancelWait();
    if (this.current === key || !this.allowed()) return;
    const timer = this.timers.set(() => {
      this.waiting = null;
      if (this.allowed()) this.show(key);
    }, this.delayMs);
    this.waiting = { key, timer };
  }

  /** The pointer leaves the card `key`, or its video fails: no preview of it waits or plays. */
  leave(key: string) {
    if (this.waiting?.key === key) this.cancelWait();
    if (this.current === key) this.show(null);
  }

  /** No preview waits or plays: the window lost focus, `Preview` or motion went off, the library closes. */
  stop() {
    this.cancelWait();
    this.show(null);
  }

  /** `listener` gets the key of each new card that plays (`null`: none). Returns the unsubscribe. */
  subscribe(listener: (key: string | null) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private cancelWait() {
    if (this.waiting === null) return;
    this.timers.clear(this.waiting.timer);
    this.waiting = null;
  }

  private show(key: string | null) {
    if (this.current === key) return;
    this.current = key;
    for (const listener of this.listeners) listener(key);
  }
}

/** The parts of a media element that `releaseMedia` uses. */
export type ReleasableMedia = Pick<HTMLMediaElement, "pause" | "removeAttribute" | "load">;

/**
 * Frees the source of a <video> before it leaves the page: pause, remove `src`, then `load()`,
 * so the decoder and the file go away at once and not at a later garbage collection.
 */
export function releaseMedia(media: ReleasableMedia) {
  media.pause();
  media.removeAttribute("src");
  media.load();
}

// The mic meter of the browser mock (WP-U15): `watchMic` of the mock backend. While the page asks,
// it sends 1 invented reading each 100 ms: a word, then the noise of a quiet room, again and again.
// It reads no microphone. The headless checks stop the feed (`paused`) and send their own readings.

import type { MicHealth, UiEvent } from "./types";

/** The stream closes this long after the last ask, as `fn8_ui::mic_level::MIC_LEASE`. */
export const MOCK_MIC_LEASE_MS = 15_000;
/** 1 reading for each window of 100 ms, as `fn8_audio::METER_WINDOW`. */
export const MOCK_MIC_WINDOW_MS = 100;
/** A word, then 2.5 s of a quiet room (MIC_WORD of design/v2/build.py). */
const WORD = [-57, -20, -9, -12, -15, ...Array<number>(25).fill(-57)];

export class MockMic {
  /** Each `watchMic(on)` of the page, in order. */
  readonly asks: boolean[] = [];
  /** True: the feed sends nothing (the checks send with `send`). */
  paused = false;
  /** Stops the open mock stream; `null` while no stream is open. */
  private stopFeed: (() => void) | null = null;
  private until = 0;
  private step = 0;

  constructor(private readonly emit: (event: UiEvent) => void) {}

  /** An ask of the page. `microphone`: `audio.microphone` of the config; off opens no stream. */
  watch(on: boolean, microphone: boolean, now = Date.now()) {
    this.asks.push(on);
    if (!on || !microphone) {
      this.stop();
      return;
    }
    this.until = now + MOCK_MIC_LEASE_MS;
    if (this.stopFeed === null) {
      this.step = 0;
      const timer = setInterval(() => this.tick(), MOCK_MIC_WINDOW_MS);
      this.stopFeed = () => clearInterval(timer);
    }
  }

  /** True while the mock stream is open. */
  get open(): boolean {
    return this.stopFeed !== null;
  }

  /** One reading, as the app sends it. */
  send(health: MicHealth, peakDb: number) {
    this.emit({ type: "mic_level", health, peak_db: peakDb });
  }

  stop() {
    this.stopFeed?.();
    this.stopFeed = null;
  }

  private tick() {
    if (Date.now() >= this.until) {
      this.stop();
      return;
    }
    if (this.paused) return;
    // The first reading after an open is the open itself: no packet yet.
    this.send(this.step === 0 ? "reopening" : "open", WORD[this.step % WORD.length]);
    this.step += 1;
  }
}

// The row `Mic level` of Settings > Audio (design/v2/spec.md section 25, WP-U15, way 2: the app
// reads the microphone while the page is open). The pure parts: the scale of the bar, its motion,
// the states and their words. `components/MicLevel.svelte` shows them.

import type { MicHealth } from "./types";

/** The bar: 30 cells of 2 dB, from -60 dB at the left to 0 dB at the right (section 25.5). */
export const MIC_CELLS = 30;
export const MIC_STEP_DB = 2;
export const MIC_FLOOR_DB = -60;
/** The last 3 cells (above -6 dB) are hatched while they are not lit: near the limit. */
export const MIC_HOT = 3;
/** The bar rises at once and falls at most this many dB in 1 update (section 25.7 rule 3). */
export const MIC_FALL_DB = 4;
/** The peak mark holds the highest level for this many updates (2 s), then it goes to the bar. */
export const MIC_HOLD = 20;
/** The page asks for the level this often while it shows; the app closes the stream 15 s after the last ask. */
export const MIC_ASK_MS = 5_000;

/** The tooltip of `Microphone` with way 2 (section 25.3). */
export const TIP_MICROPHONE = "Adds the microphone, which fn8 opens while the buffer is on or while this page is open.";
/** The tooltip of `Mic level` while the bar moves, way 2 (section 25.6). */
export const TIP_MIC_LIVE = "The sound of this microphone, also with the buffer off, while this page is open.";
export const TIP_MIC_LOUD = "The voice is near the limit and can distort, so lower the gain of the microphone.";

/** The marks of the states (a part of `MarkKind` of `components/Mark.svelte`). */
export type MicMark = "warning" | "wait" | "fail";

/** The states of the row with way 2 (section 25.6): `live` is the bar that moves. `held`: push-to-talk is set and its key is up (WP-MD5). */
export type MicState = "live" | "muted" | "reconnecting" | "failed" | "held" | "off";

/** The tooltip of `Mic level` while push-to-talk holds the microphone (WP-MD5). */
export const TIP_MIC_HELD = "Push to talk is set, so clips get the microphone only while its key is held.";

/** The word, the mark and the tooltip of each state. `live` has no word. */
export const MIC_STATES: Record<MicState, { word: string; mark: MicMark | null; tip: string }> = {
  live: { word: "", mark: null, tip: TIP_MIC_LIVE },
  muted: { word: "Muted", mark: "warning", tip: "The microphone sends only silence for 10 s, so check its mute button and the microphone access of Windows." },
  reconnecting: { word: "Reconnecting", mark: "wait", tip: "The microphone stopped, so fn8 opens it again, and clips have no voice until then." },
  failed: { word: "Cannot open", mark: "fail", tip: "fn8 cannot open a microphone and tries again every 2 s, so check the cable and Mic device." },
  held: { word: "Held", mark: null, tip: TIP_MIC_HELD },
  off: { word: "Off", mark: null, tip: "Microphone is off, so clips have no voice." },
};

/**
 * The state of the row: `off` while `Microphone` is off; else the state of the stream of the app, where an open stream
 * reads `held` while push-to-talk is set and its key is up (`held`, the `mic_held` of the recorder). A fault of the stream
 * (`muted`, `reconnecting`, `failed`) shows over `held`. `null`: no reading since the page asked (the first open), so
 * `reconnecting`.
 */
export function micState(microphone: boolean, health: MicHealth | null, held = false): MicState {
  if (!microphone) return "off";
  switch (health) {
    case "open":
      return held ? "held" : "live";
    case "muted":
      return "muted";
    case "failed":
      return "failed";
    case "reopening":
    case null:
      return "reconnecting";
  }
}

/** The count of the lit cells for a level in dB: cell k is lit above -60 + 2 (k - 1) dB. */
export function cellsLit(db: number): number {
  if (db <= MIC_FLOOR_DB) return 0;
  return Math.min(MIC_CELLS, Math.ceil((db - MIC_FLOOR_DB) / MIC_STEP_DB));
}

/** The bar and the peak mark in dB after one update. */
export interface MicFrame {
  /** The level of the bar. */
  shown: number;
  /** The peak mark: the highest level of the last 2 s, never below the bar. */
  peak: number;
}

/**
 * The motion of the bar (section 25.7, `mic_ballistics` of design/v2/build.py): the bar rises at
 * once and falls at most 4 dB in 1 update; the peak mark takes each higher level at once, holds it
 * for 20 updates, then goes to the bar.
 */
export class MicBallistics {
  private shown = MIC_FLOOR_DB;
  private peak = MIC_FLOOR_DB;
  private age = 0;

  /** One reading of the app (the peak of 100 ms in dB). */
  push(value: number): MicFrame {
    this.shown = Math.max(value, this.shown - MIC_FALL_DB, MIC_FLOOR_DB);
    if (value >= this.peak) {
      this.peak = value;
      this.age = 0;
    } else {
      this.age += 1;
      if (this.age >= MIC_HOLD) {
        this.peak = this.shown;
        this.age = 0;
      }
    }
    return { shown: this.shown, peak: Math.max(this.peak, this.shown) };
  }

  /** No sound: the bar starts again at -60 dB. */
  reset(): MicFrame {
    this.shown = MIC_FLOOR_DB;
    this.peak = MIC_FLOOR_DB;
    this.age = 0;
    return { shown: this.shown, peak: this.peak };
  }
}

/** What the row shows for a state and a frame (sections 25.5, 25.6 and 25.8). */
export interface MicView {
  state: MicState;
  /** The lit cells from the left (0 to 30). */
  lit: number;
  /** The cell of the peak mark (1 to 30), or 0 for none. It is lit like the others when the bar reaches it. */
  peakCell: number;
  /** The readout `-9 dB`, or `null` with no sound. */
  readout: string | null;
  /** The inverse cell `Loud`: the peak mark is in the top cell. */
  loud: boolean;
  /** `aria-valuenow`: the peak mark, -60 with no sound. */
  valueNow: number;
  /** `aria-valuetext`: `-9 dB`, `-1 dB, loud`, or the word of the state. */
  valueText: string;
  word: string;
  mark: MicMark | null;
  tip: string;
}

export function micView(state: MicState, frame: MicFrame): MicView {
  const { word, mark, tip } = MIC_STATES[state];
  if (state !== "live") {
    return { state, lit: 0, peakCell: 0, readout: null, loud: false, valueNow: MIC_FLOOR_DB, valueText: word, word, mark, tip };
  }
  const lit = cellsLit(frame.shown);
  const peakCell = cellsLit(frame.peak);
  const loud = peakCell === MIC_CELLS;
  const readout = `${frame.peak} dB`;
  return {
    state,
    lit,
    peakCell,
    readout,
    loud,
    valueNow: frame.peak,
    valueText: loud ? `${readout}, loud` : readout,
    word,
    mark,
    tip: loud ? TIP_MIC_LOUD : tip,
  };
}

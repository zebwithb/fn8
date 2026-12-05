// The update check of the window (WP-UP2): at the start, then once an hour,
// and at each click on `Check` in Settings > App. A click restarts the hour.

import type { UpdateInfo } from "./types";

/** How often the open window looks in the local update folder: once an hour. */
export const UPDATE_CHECK_MS = 3_600_000;

/** The state of the last check. `idle`: no check yet. */
export type CheckState =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "none" }
  | { kind: "ready" }
  | { kind: "failed"; error: string };

/** The timer functions of the checker, so that tests can drive the hour. */
export interface Timers {
  set(run: () => void, ms: number): number;
  clear(id: number): void;
}

/** Runs the checks and reports each result. One check at a time. */
export class UpdateChecker {
  private timer: number | undefined;
  private running: Promise<void> | null = null;

  /**
   * `check`: the backend check. `report`: receives the package (or `null`) and the state.
   * `timers`: `setInterval` and `clearInterval` of the window by default.
   * During `checking` the package is `null` and means "not known yet": keep the old one.
   */
  constructor(
    private readonly check: () => Promise<UpdateInfo | null>,
    private readonly report: (update: UpdateInfo | null, state: CheckState) => void,
    private readonly timers: Timers = {
      set: (run, ms) => window.setInterval(run, ms),
      clear: (id) => window.clearInterval(id),
    },
  ) {}

  /** Check now and then once an hour. */
  start(): Promise<void> {
    return this.checkNow();
  }

  /** Stop the hourly check. */
  stop() {
    if (this.timer !== undefined) this.timers.clear(this.timer);
    this.timer = undefined;
  }

  /** Check now and restart the hour. A check that runs already is not started twice. */
  checkNow(): Promise<void> {
    this.stop();
    this.timer = this.timers.set(() => void this.run(), UPDATE_CHECK_MS);
    return this.run();
  }

  private run(): Promise<void> {
    if (this.running) return this.running;
    this.running = this.runOnce().finally(() => (this.running = null));
    return this.running;
  }

  private async runOnce() {
    this.report(null, { kind: "checking" });
    try {
      const update = await this.check();
      this.report(update, update ? { kind: "ready" } : { kind: "none" });
    } catch (err) {
      this.report(null, { kind: "failed", error: err instanceof Error ? err.message : String(err) });
    }
  }
}

/** The `Check` button of Settings > App. */
export interface CheckButton {
  label: "Check" | "Checking";
  disabled: boolean;
  tip: string;
}

/** The `Check` button for the commit of the build (`null`: a development build) and the check state. */
export function checkButton(sha: string | null, state: CheckState): CheckButton {
  const checking = state.kind === "checking";
  return {
    label: checking ? "Checking" : "Check",
    disabled: sha === null || checking,
    tip: sha === null ? "Only the installed fn8 updates." : "Look in the update folder now.",
  };
}

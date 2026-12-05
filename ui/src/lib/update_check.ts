// The update check of the window (WP-UP2, WP-UP3): at the start, then once an hour,
// and at each click on `Check` in Settings > App. A click restarts the hour.
// The start and the hourly check go online only when Settings > App > `Online check`
// is on (the backend decides with `manual` false); a click always goes online.

import type { UpdateInfo } from "./types";

/** How often the open window checks: once an hour. */
export const UPDATE_CHECK_MS = 3_600_000;

/** The state of the last check. `idle`: no check yet. */
export type CheckState =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "none" }
  | { kind: "ready" }
  | { kind: "failed"; error: string };

/** The timer functions of the checker, so that tests can drive the hour. `run` returns the check. */
export interface Timers {
  set(run: () => Promise<void>, ms: number): number;
  clear(id: number): void;
}

/** Runs the checks and reports each result. One check at a time. */
export class UpdateChecker {
  private timer: number | undefined;
  private running: Promise<void> | null = null;
  private runningManual = false;

  /**
   * `check`: the backend check; `manual` is true only for a click. `report`: receives the
   * update (or `null`) and the state. `timers`: `setInterval` and `clearInterval` of the
   * window by default. During `checking` the update is `null` and means "not known yet":
   * keep the old one.
   */
  constructor(
    private readonly check: (manual: boolean) => Promise<UpdateInfo | null>,
    private readonly report: (update: UpdateInfo | null, state: CheckState) => void,
    private readonly timers: Timers = {
      set: (run, ms) => window.setInterval(run, ms),
      clear: (id) => window.clearInterval(id),
    },
  ) {}

  /** Check now and then once an hour. */
  start(): Promise<void> {
    this.restartHour();
    return this.run(false);
  }

  /** Stop the hourly check. */
  stop() {
    if (this.timer !== undefined) this.timers.clear(this.timer);
    this.timer = undefined;
  }

  /**
   * A click on `Check`: check now (online) and restart the hour. A click during a click check
   * starts no second check; a click during an automatic check runs once after it.
   */
  checkNow(): Promise<void> {
    this.restartHour();
    return this.run(true);
  }

  private restartHour() {
    this.stop();
    this.timer = this.timers.set(() => this.run(false), UPDATE_CHECK_MS);
  }

  private run(manual: boolean): Promise<void> {
    if (this.running) {
      if (!manual || this.runningManual) return this.running;
      return this.running.then(() => this.run(true));
    }
    this.runningManual = manual;
    this.running = this.runOnce(manual).finally(() => (this.running = null));
    return this.running;
  }

  private async runOnce(manual: boolean) {
    this.report(null, { kind: "checking" });
    try {
      const update = await this.check(manual);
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
    tip: sha === null ? "Only the installed fn8 updates." : "Look for a new version now.",
  };
}

/** The download of `Install`: `null` before it starts. */
export interface DownloadState {
  doneBytes: number;
  totalBytes: number;
}

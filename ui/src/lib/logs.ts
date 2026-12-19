// The rows `Last F8` and `Logs` of Settings > App (design/v2/spec.md section 19): the rules of
// the screen as pure functions, so that `bun test` checks them without a window.

import { dateText, fileName } from "./format";
import type { LogExport, PressResult, Status } from "./types";

/** A path of this many characters or fewer shows whole (spec section 19.4). */
export const PATH_LIMIT = 48;
/** The characters that stay at the start of a longer path. The other 32 stay at the end. */
const PATH_HEAD = 15;

/** The log folder as the row shows it: whole up to 48 characters, else its first 15, `…` and its last 32. */
export function shortPath(path: string): string {
  if (path.length <= PATH_LIMIT) return path;
  return `${path.slice(0, PATH_HEAD)}…${path.slice(path.length - (PATH_LIMIT - PATH_HEAD - 1))}`;
}

/** The size of the zip: below 1 MB in whole kB (at least `1 kB`), from 1 MB in MB with 1 decimal. 1 kB = 1,000 bytes. */
export function zipSize(bytes: number): string {
  const kb = Math.max(1, Math.round(bytes / 1_000));
  if (kb < 1_000) return `${kb} kB`;
  return `${(bytes / 1_000_000).toFixed(1)} MB`;
}

/** The data of the snackbar: the file name, a middle dot, the size. */
export function zipText(made: LogExport): string {
  return `${fileName(made.path)} · ${zipSize(made.bytes)}`;
}

/** The title of the button `Folder` of the snackbar. */
export const FOLDER_TITLE = "Show the zip in Downloads";

/** The tooltip of the row `Logs`: the privacy rule. Visible text does not say it. */
export const LOGS_TIP = "fn8 replaces your user name and PC name in the zip, but game and app names stay.";

/** The info bar below the row `Logs` after a failed export (spec section 19.6). */
export interface LogFailure {
  title: string;
  tip: string;
}

/**
 * The info bar of a rejection of `export_logs`. The command rejects with a `LogExportError`;
 * each other value (for example a broken IPC) reads as `Export failed` with its text.
 */
export function logFailure(err: unknown): LogFailure {
  const kind = typeof err === "object" && err !== null && "kind" in err ? err.kind : undefined;
  if (kind === "disk_full") return { title: "Disk full", tip: "The disk of the Downloads folder is full, so make room and try again." };
  if (kind === "no_access") return { title: "No access", tip: "fn8 cannot write to the Downloads folder, so check that the folder exists." };
  if (kind === "other" && typeof err === "object" && err !== null && "message" in err) return { title: "Export failed", tip: String(err.message) };
  return { title: "Export failed", tip: err instanceof Error ? err.message : String(err) };
}

/** The states of the row `Last F8` (`data-press`). `other`: a result that this version does not know. */
export type PressState = "none" | "saving" | "saved" | "buffer-off" | "save-failed" | "no-frames" | "disk-full" | "test" | "not-running" | "other";

/** The mark of a state: the kinds of `Mark.svelte`. */
export type PressMark = "ok" | "fail" | "wait" | "info";

/** What the row `Last F8` shows. */
export interface PressView {
  state: PressState;
  /** `null`: no mark. */
  mark: PressMark | null;
  /** The result as UI text. `null` for `other`: the row then shows the result of the recorder as data. */
  word: string | null;
  /** The result text of the recorder, only for `other`. */
  data: string | null;
  /** The time of the press (`21:28:41`), or `null` when no press exists. */
  time: string | null;
  tip: string;
}

/** The results of spec section 19.7: the mark, the word and the tooltip of each kind. */
export const PRESS_RESULTS: Record<PressResult["kind"], { state: PressState; mark: PressMark; word: string; tip: string }> = {
  saving: { state: "saving", mark: "wait", word: "Saving", tip: "fn8 saw the key and writes the clip now." },
  saved: { state: "saved", mark: "ok", word: "Saved", tip: "fn8 saw the key and saved a clip." },
  buffer_off: { state: "buffer-off", mark: "fail", word: "Buffer off", tip: "fn8 saw the key, but the buffer was off, so there was nothing to save." },
  save_failed: { state: "save-failed", mark: "fail", word: "Save failed", tip: "fn8 saw the key, but it could not write the clip, and the logs have the reason." },
  no_frames: { state: "no-frames", mark: "fail", word: "No frames", tip: "fn8 saw the key, but the buffer had no frames, so set the game to borderless mode." },
  disk_full: { state: "disk-full", mark: "fail", word: "Disk full", tip: "fn8 saw the key, but the disk had no room, so free some space." },
  test: { state: "test", mark: "info", word: "Test", tip: "fn8 saw the key during the key test, so it saved no clip." },
};

const NO_PRESS_TIP = "fn8 saw no press since it started, and it cannot see the key if the game runs as administrator.";
const NOT_RUNNING_TIP = "The recorder is not running, so fn8 cannot see the key.";

const pad = (n: number) => String(n).padStart(2, "0");

/** The local time of a press with seconds, 24 hours: `21:28:41`. A press of a different day: `Sun 6 Dec · 21:28:41`. */
export function pressTime(atMs: number, nowMs: number = Date.now()): string {
  const at = new Date(atMs);
  const now = new Date(nowMs);
  const time = `${pad(at.getHours())}:${pad(at.getMinutes())}:${pad(at.getSeconds())}`;
  const sameDay = at.getFullYear() === now.getFullYear() && at.getMonth() === now.getMonth() && at.getDate() === now.getDate();
  return sameDay ? time : `${dateText(atMs, nowMs)} · ${time}`;
}

/**
 * The row `Last F8` for the status of the recorder: `null` is a recorder that does not run.
 * A status with no press (also from an older recorder) shows `None`.
 */
export function pressView(status: Status | null | undefined, nowMs: number = Date.now()): PressView {
  if (status === null) return { state: "not-running", mark: null, word: "Not running", data: null, time: null, tip: NOT_RUNNING_TIP };
  const press = status?.last_press ?? null;
  if (press === null) return { state: "none", mark: null, word: "None", data: null, time: null, tip: NO_PRESS_TIP };
  const time = pressTime(press.at_ms, nowMs);
  const known = PRESS_RESULTS[press.result.kind] as (typeof PRESS_RESULTS)[PressResult["kind"]] | undefined;
  if (known === undefined) {
    const text = String(press.result.kind).replaceAll("_", " ");
    return { state: "other", mark: "info", word: null, data: text, time, tip: text };
  }
  return { state: known.state, mark: known.mark, word: known.word, data: null, time, tip: known.tip };
}

/** The state of the row `Logs` for the screen. */
export interface LogExportView {
  /** True from the click to the reply of `export_logs`: the button reads `Exporting`. */
  running: boolean;
  /** The info bar of the last export, or `null`. */
  failure: LogFailure | null;
}

/**
 * `Export` and `Retry` of the row `Logs`: one export at a time. A click while the export runs
 * does nothing (spec section 19.4 rule 1). An export that starts removes the info bar.
 */
export class LogExporter {
  private view: LogExportView = { running: false, failure: null };

  constructor(
    private readonly exportLogs: () => Promise<LogExport>,
    private readonly onChange: (view: LogExportView) => void,
    private readonly onDone: (made: LogExport) => void,
  ) {}

  get running(): boolean {
    return this.view.running;
  }

  /** Starts an export, or does nothing while one runs. Resolves when the export ends. */
  async run(): Promise<void> {
    if (this.view.running) return;
    this.set({ running: true, failure: null });
    try {
      const made = await this.exportLogs();
      this.set({ running: false, failure: null });
      this.onDone(made);
    } catch (err) {
      console.warn("log export failed:", err);
      this.set({ running: false, failure: logFailure(err) });
    }
  }

  /** The user opened a different section: the info bar goes away. */
  dismiss() {
    if (this.view.failure !== null) this.set({ ...this.view, failure: null });
  }

  private set(view: LogExportView) {
    this.view = view;
    this.onChange(view);
  }
}

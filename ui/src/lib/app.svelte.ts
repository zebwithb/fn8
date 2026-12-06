// State that more than one screen reads: the recorder status, the config,
// the snackbar, the open Keys list and the theme.

import { backend } from "./backend";
import type { IconName } from "./icons";
import type { Config, Status, UpdateInfo } from "./types";
import { type CheckState, type DownloadState, UpdateChecker } from "./update_check";

/** How often the window asks for the status while the recorder does not run. */
const STATUS_POLL_MS = 3_000;
/** Lifetimes of a snackbar (design/v2/tokens.css). */
export const SNACKBAR_MS = 4_000;
export const UNDO_MS = 8_000;
/** The "Copied" state of a Copy button and the frame of a new card. */
export const CONFIRM_MS = 2_000;

/** One snackbar. A new one replaces the old one. */
export interface Snack {
  icon: IconName | null;
  text: string;
  /** Data after the text, for example the name of a game or `3 games`. */
  detail?: string;
  /** Keys after the text, for example ["Ctrl", "V"]. */
  keys?: string[];
  /** A size badge after the text. */
  badge?: { bytes: number; limit: number };
  action?: { label: string; hint?: string; primary?: boolean; run: () => void };
  /** 8 s instead of 4 s. */
  undo?: boolean;
}

export const app = $state({
  /** `undefined`: not known yet. `null`: the recorder is not running. */
  status: undefined as Status | null | undefined,
  config: null as Config | null,
  snack: null as Snack | null,
  /** The id of the open snackbar: a new snackbar gets a new id. */
  snackId: 0,
  keysOpen: false,
  /** A newer version (a local package or the release on GitHub), or `null`. */
  update: null as UpdateInfo | null,
  /** The state of the last update check, for the row `Version` of Settings > App. */
  updateCheck: { kind: "idle" } as CheckState,
  /** The running download of `Install`, or `null`. */
  download: null as DownloadState | null,
});

let snackTimer: number | undefined;
let snackLeft = 0;
let snackStarted = 0;

/** Show a snackbar for 4 s, or 8 s with Undo. Hover and focus stop the timer. */
export function showSnack(snack: Snack) {
  app.snack = snack;
  app.snackId += 1;
  snackLeft = snack.undo ? UNDO_MS : SNACKBAR_MS;
  resumeSnack();
}

export function closeSnack() {
  clearTimeout(snackTimer);
  app.snack = null;
}

export function pauseSnack() {
  clearTimeout(snackTimer);
  snackLeft = Math.max(0, snackLeft - (performance.now() - snackStarted));
}

export function resumeSnack() {
  clearTimeout(snackTimer);
  snackStarted = performance.now();
  snackTimer = window.setTimeout(closeSnack, snackLeft);
}

/** Read the status now. While the recorder does not run, read it again every 3 s. */
export async function refreshStatus() {
  try {
    app.status = await backend.status();
  } catch {
    app.status = null;
  }
}

let pollTimer: number | undefined;

/** Keep `app.status` current: events while the recorder runs, polls while it does not. */
export function watchStatus(): () => void {
  void refreshStatus();
  const stop = backend.onEvent((event) => {
    if (event.type === "status") app.status = event.status;
  });
  pollTimer = window.setInterval(() => {
    if (app.status === null) void refreshStatus();
  }, STATUS_POLL_MS);
  return () => {
    stop();
    clearInterval(pollTimer);
  };
}

const updateChecker = new UpdateChecker(
  (manual) => backend.checkUpdate(manual),
  (update, state) => {
    // A running download keeps its info bar.
    if (state.kind !== "checking" && app.download === null) app.update = update;
    app.updateCheck = state;
  },
);

/** A click on `Check`: look for a new version now (online), and restart the hourly check. */
export function checkUpdateNow(): Promise<void> {
  return updateChecker.checkNow();
}

/**
 * Keep `app.update` current while the window is open: at the start and once an hour, and
 * `app.download` during the download of `Install`.
 */
export function watchUpdates(): () => void {
  void updateChecker.start();
  const stop = backend.onEvent((event) => {
    if (event.type === "update_progress" && app.download !== null) {
      app.download = { doneBytes: event.done_bytes, totalBytes: event.total_bytes };
    }
  });
  return () => {
    stop();
    updateChecker.stop();
  };
}

/**
 * `Install` of `Update ready`: a release on GitHub downloads first (`app.download` shows the
 * progress), then the app exits and the updater starts the new version. Resolves `false`
 * when the user cancelled the download; throws when it failed. Nothing changes then.
 */
export async function installUpdate(update: UpdateInfo): Promise<boolean> {
  if (update.package === null) app.download = { doneBytes: 0, totalBytes: 0 };
  try {
    await backend.installUpdate(update);
    return true;
  } catch (err) {
    if (cancelRequested) return false;
    throw err;
  } finally {
    app.download = null;
    cancelRequested = false;
  }
}

let cancelRequested = false;

/** `Cancel` of the download: `installUpdate` then resolves `false`. */
export async function cancelUpdate(): Promise<void> {
  cancelRequested = true;
  await backend.cancelUpdate();
}

/** Read the config file into `app.config`. */
export async function loadConfig(): Promise<Config> {
  const config = await backend.readConfig();
  app.config = config;
  return config;
}

/** Write `config` and keep it in `app.config`. Throws when the file cannot be written. */
export async function saveConfig(config: Config): Promise<Config> {
  const saved = await backend.writeConfig(config);
  app.config = saved;
  return saved;
}

/** The text of an error from the backend. */
export function errorText(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

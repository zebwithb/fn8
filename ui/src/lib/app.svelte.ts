// State that more than one screen reads: the recorder status, the config,
// the snackbar, the open Keys list and the theme.

import { backend } from "./backend";
import type { IconName } from "./icons";
import type { Config, Status, UpdateInfo } from "./types";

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
  /** A complete newer package in the local update folder, or `null`. */
  update: null as UpdateInfo | null,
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

/** How often the open window looks in the local update folder. */
export const UPDATE_CHECK_MS = 600_000;

/** Look in the update folder now. A failed check shows no update. */
export async function refreshUpdate() {
  try {
    app.update = await backend.checkUpdate();
  } catch {
    app.update = null;
  }
}

/** Keep `app.update` current while the window is open: at the start and every 10 minutes. */
export function watchUpdates(): () => void {
  void refreshUpdate();
  const timer = window.setInterval(() => void refreshUpdate(), UPDATE_CHECK_MS);
  return () => clearInterval(timer);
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

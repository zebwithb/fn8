// State that more than one screen reads: the recorder status, the config,
// the snackbar, the open Keys list, the export queue and the theme.

import { backend } from "./backend";
import { exportFailure, fileStem, timeOfDay } from "./format";
import type { IconName } from "./icons";
import { defaultLibraryView } from "./navigation";
import type { ClipMeta, Config, ModelState, PcCheck, QueuedExport, Status, UpdateInfo } from "./types";
import { type CheckState, type DownloadState, UpdateChecker } from "./update_check";

/** How often the window asks for the status while the recorder does not run. */
const STATUS_POLL_MS = 3_000;
/**
 * After the recorder left with no `Exit` (the tray item `Restart`, the restart after an update),
 * the top bar shows `Restarting` this long, then `Not running` and `Start` (spec section 21.7 rule 8).
 */
const RESTART_WAIT_MS = 15_000;
/** The key of the section of Settings that was open last (spec section 21.8: `Settings` of the tray opens it). */
const SETTINGS_SECTION_KEY = "fn8.settings.section";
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
  /** The tag `New` after the text: the result of Save as new (design/v2/spec.md section 16.9). */
  tag?: string;
  /** A size badge after the text. `edited`: the file is the edited version of a clip (the pencil). */
  badge?: { bytes: number; limit: number | null; estimate?: boolean; edited?: boolean };
  /** `title`: what the button does, for example `Show the zip in Downloads`. */
  action?: { label: string; hint?: string; primary?: boolean; title?: string; run: () => void };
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
  /** The jobs of the export queue, oldest first (the event `exports`). */
  jobs: [] as QueuedExport[],
  /** The list of the export queue is open (design/v2/spec.md section 15.8). */
  queueOpen: false,
  /** The name of each clip of the queue by its path: the title, or the game and the time. */
  clipNames: {} as Record<string, string>,
  /**
   * The highest job ID of each clip at its last `Original`: a done Save row of that clip with
   * this ID or a lower one has no file any more, so the queue does not show it (spec section 16.10 rule 8).
   */
  revertedThrough: {} as Record<string, number>,
  /** A newer version (a local package or the release on GitHub), or `null`. */
  update: null as UpdateInfo | null,
  /** The state of the last update check, for the row `Version` of Settings > App. */
  updateCheck: { kind: "idle" } as CheckState,
  /** The running download of `Install`, or `null`. */
  download: null as DownloadState | null,
  /** The speech model of the subtitles (the event `subtitle_model`), or `null` until it is known. */
  model: null as ModelState | null,
  /** The voice model of the voice split (the event `voice_model`), or `null` until it is known. */
  voiceModel: null as ModelState | null,
  /** The time at which the recorder went to the error state, for the info bar `No video`, or `null`. */
  errorAt: null as number | null,
  /** The recorder left with no `Exit`: a new recorder starts (spec section 21.7 rule 8). */
  recorderRestarts: false,
  /** The PC check of Settings > `PC check` and of the first run (spec section 21). */
  pc: {
    /** The last result. `undefined`: not read yet; `null`: the first run after the start of the app is in progress. */
    check: undefined as PcCheck | null | undefined,
    /** A run that `Run` or `Retry` started is in progress. */
    running: false,
    /** The error text of the last run that failed, or `null`. */
    error: null as string | null,
  },
  /** Library list/filter state and Editor Prev/Next order that survive navigating between screens (spec section 24). */
  library: defaultLibraryView(),
});

/** Pending navigation intent so `syncEditorNav` knows when an editor route came from the Library or Prev/Next. */
let editorNavIntent: { path: string; order: string[]; index: number } | null = null;

/** Open `path` in the editor from the Library grid `order` (spec section 24). */
export function openClipFromList(path: string, order: string[]) {
  const index = order.indexOf(path);
  const copy = [...order];
  editorNavIntent = { path, order: copy, index };
  app.library.editorOrder = copy;
  app.library.editorIndex = index;
  app.library.returnPath = path;
  app.library.returnIndex = index;
  app.library.focusPath = path;
  location.hash = `#/editor/${encodeURIComponent(path)}`;
}

/** Open `app.library.editorOrder[nextIndex]` from the Editor's `Prev` or `Next` control. */
export function stepEditorClip(nextIndex: number) {
  const order = app.library.editorOrder;
  const nextPath = order[nextIndex];
  if (nextPath === undefined) return;
  editorNavIntent = { path: nextPath, order, index: nextIndex };
  app.library.editorIndex = nextIndex;
  app.library.returnPath = nextPath;
  app.library.returnIndex = nextIndex;
  app.library.focusPath = nextPath;
  location.hash = `#/editor/${encodeURIComponent(nextPath)}`;
}

/**
 * Sync the editor's list order on route changes: keep the list when opened from the Library or
 * stepped via Prev/Next, clear it when opened outside a list (typed hash, snackbar `Edit`, Queue).
 */
export function syncEditorNav(screen: string, path?: string) {
  if (screen === "editor" && path !== undefined) {
    if (editorNavIntent && editorNavIntent.path === path) {
      app.library.editorOrder = editorNavIntent.order;
      app.library.editorIndex = editorNavIntent.index;
      app.library.returnPath = path;
      app.library.returnIndex = editorNavIntent.index;
      editorNavIntent = null;
    } else {
      editorNavIntent = null;
      app.library.editorOrder = [];
      app.library.editorIndex = -1;
      app.library.returnPath = path;
      app.library.returnIndex = -1;
    }
  } else {
    editorNavIntent = null;
    app.library.editorOrder = [];
    app.library.editorIndex = -1;
  }
}

/** The section of Settings that was open last, as its address part (`clip` at first). */
export function lastSettingsSection(): string {
  return localStorage.getItem(SETTINGS_SECTION_KEY) ?? "clip";
}

/** Keeps `section` (its address part) as the section of Settings that was open last. */
export function keepSettingsSection(section: string) {
  localStorage.setItem(SETTINGS_SECTION_KEY, section);
}

/** `Run` and `Retry` of Settings > `PC check`, `Run` of the first run and `PC check` of the info bar `No video`: one run at a time. */
export async function runPcCheck(): Promise<void> {
  if (app.pc.running) return;
  app.pc.running = true;
  try {
    app.pc.check = await backend.pcCheck();
    app.pc.error = null;
  } catch (err) {
    app.pc.error = errorText(err);
  } finally {
    app.pc.running = false;
  }
}

/** Keep `app.pc.check` current: the last result at the start, then each event `pc_check` (also of a run that fn8 starts by itself). */
export function watchPcCheck(): () => void {
  const stop = backend.onEvent((event) => {
    if (event.type === "pc_check") app.pc.check = event.check;
  });
  void backend.lastPcCheck().then(
    (check) => {
      if (!app.pc.check) app.pc.check = check;
    },
    () => {
      if (app.pc.check === undefined) app.pc.check = null;
    },
  );
  return stop;
}

/** The name of a clip in the queue and in a snackbar: its title, or the game and the time. */
export function clipName(clip: ClipMeta): string {
  return clip.title ?? `${clip.game} ${timeOfDay(clip.created_unix_ms)}`;
}

/** The name of the clip of a job: from the library, else the file name. */
export function jobName(job: QueuedExport): string {
  return app.clipNames[job.clip_path] ?? fileStem(job.clip_path);
}

/** Jobs whose end a screen shows itself (the Fit of the library, Quick cut): no snackbar of the queue. */
const claimed = new Set<number>();

/** The screen that added job `id` shows its end; the queue shows no snackbar for it. */
export function claimJob(id: number) {
  claimed.add(id);
}

/** `Original` of the clip at `path` is done: the done Save rows of the clip leave the queue. */
export function markReverted(path: string) {
  app.revertedThrough[path] = Math.max(0, ...app.jobs.filter((job) => job.clip_path === path).map((job) => job.id));
}

/** The snackbar of a done job (spec section 16.9): `Copied` when the clipboard has the result, else `Saved` with `Copy`. */
export function doneSnack(job: QueuedExport) {
  const state = job.state;
  if (state.kind !== "done") return;
  const made = state.clip;
  const badge = { bytes: made.bytes, limit: made.limit_bytes, edited: made.edited !== null };
  if (state.copied) {
    showSnack({ icon: "check", text: "Copied", keys: ["Ctrl", "V"], badge, action: { label: "Folder", run: () => void backend.openFolder(made.edited?.path ?? made.path) } });
    return;
  }
  const copy = () =>
    void backend.copyToClipboard([made.path]).then(
      () => showSnack({ icon: "check", text: "Copied", keys: ["Ctrl", "V"] }),
      () => showSnack({ icon: "cross", text: "Failed" }),
    );
  showSnack({ icon: "check", text: "Saved", tag: job.output === "save" ? undefined : "New", badge, action: { label: "Copy", run: copy } });
}

/** Read the names of the clips of the queue again from the library. */
async function readClipNames(): Promise<void> {
  try {
    const clips = await backend.listClips({ game: null, favorites_only: false, query: null, sort: "newest" });
    app.clipNames = Object.fromEntries(clips.map((clip) => [clip.path, clipName(clip)]));
  } catch {
    // The names stay as they are; the queue shows the file name of an unknown clip.
  }
}

/**
 * The snackbar of a job that ended while the queue list is closed (spec sections 15.8 and
 * 16.9): the result of a done job, the title of the error for a failure.
 */
function snackForEnd(job: QueuedExport) {
  if (app.queueOpen || claimed.has(job.id)) return;
  const state = job.state;
  if (state.kind === "done") doneSnack(job);
  else if (state.kind === "transcribed") subtitlesSnack(job);
  else if (state.kind === "failed") {
    const id = job.id;
    const title = job.kind === "export" ? exportFailure(state.error).title : "Subtitles failed";
    showSnack({ icon: "cross", text: title, detail: jobName(job), action: { label: "Retry", run: () => void backend.retryExportJob(id) } });
  }
}

/** True while the editor shows the clip at `path`. */
export function editorShows(path: string): boolean {
  return location.hash === `#/editor/${encodeURIComponent(path)}`;
}

/**
 * `Subtitles ready` (spec section 18.5 rule 5): a subtitles job from the editor wrote its lines,
 * and the editor does not show that clip. An automatic job shows no snackbar (section 18.12 rule 7).
 */
function subtitlesSnack(job: QueuedExport) {
  if (job.kind !== "subtitles" || job.state.kind !== "transcribed" || !job.state.written || editorShows(job.clip_path)) return;
  const path = job.clip_path;
  showSnack({ icon: "check", text: "Subtitles ready", detail: jobName(job), action: { label: "Edit", run: () => (location.hash = `#/editor/${encodeURIComponent(path)}`) } });
}

/** Take a new list of the queue: names of new clips, and a snackbar for each job that just ended. */
function takeJobs(jobs: QueuedExport[]) {
  const before = new Map(app.jobs.map((job) => [job.id, job.state.kind]));
  app.jobs = jobs;
  if (jobs.some((job) => !(job.clip_path in app.clipNames))) void readClipNames();
  for (const job of jobs) {
    const was = before.get(job.id);
    if (was !== undefined && (was === "queued" || was === "running") && (job.state.kind === "done" || job.state.kind === "transcribed" || job.state.kind === "failed")) snackForEnd(job);
  }
}

/** Keep `app.jobs` current while the window is open. */
export function watchExports(): () => void {
  const stop = backend.onEvent((event) => {
    if (event.type === "exports") takeJobs(event.jobs);
  });
  void backend.exportJobs().then(
    (jobs) => takeJobs(jobs),
    () => undefined,
  );
  return stop;
}

/** Keep `app.model` and `app.voiceModel` current while the window is open: the editor and the settings show the same state (spec sections 18.10 rule 3 and 22.11). */
export function watchModel(): () => void {
  const stop = backend.onEvent((event) => {
    if (event.type === "subtitle_model") app.model = event.model;
    else if (event.type === "voice_model") app.voiceModel = event.model;
  });
  void backend.subtitleModel().then(
    (model) => {
      app.model = model;
    },
    (err) => console.warn(errorText(err)),
  );
  void backend.voiceModel().then(
    (model) => {
      app.voiceModel = model;
    },
    (err) => console.warn(errorText(err)),
  );
  return stop;
}

/** Open or close the list of the queue. The Keys list closes when the queue opens. */
export function toggleQueue(open = !app.queueOpen) {
  app.queueOpen = open;
  if (open) app.keysOpen = false;
}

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
    takeStatus(await backend.status());
  } catch {
    takeStatus(null);
  }
}

let pollTimer: number | undefined;
let restartTimer: number | undefined;

/**
 * Takes a new status: the time of a new error state, and `Restarting` while a recorder that left
 * with no `Exit` starts again. A status from the new recorder ends `Restarting`.
 */
function takeStatus(status: Status | null) {
  const before = app.status;
  if (status?.state === "error" && before?.state !== "error") app.errorAt = Date.now();
  if (status === null && before) {
    app.recorderRestarts = true;
    clearTimeout(restartTimer);
    restartTimer = window.setTimeout(() => (app.recorderRestarts = false), RESTART_WAIT_MS);
  }
  if (status !== null) app.recorderRestarts = false;
  app.status = status;
}

/** Keep `app.status` current: events while the recorder runs, polls while it does not. */
export function watchStatus(): () => void {
  void refreshStatus();
  const stop = backend.onEvent((event) => {
    if (event.type === "status") takeStatus(event.status);
  });
  pollTimer = window.setInterval(() => {
    if (app.status === null) void refreshStatus();
  }, STATUS_POLL_MS);
  return () => {
    stop();
    clearInterval(pollTimer);
    clearTimeout(restartTimer);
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

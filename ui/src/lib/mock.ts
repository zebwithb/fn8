// Browser mock backend for `bun run dev:mock`. Same rules as the Rust
// MockBackend (crates/fn8-ui/src/backend.rs). Its sample data are the
// fixtures that Rust writes, so both mocks show the same clips.
//
// A scenario in the address (`?mock=<name>`) gives the states of the design
// mockups that the sample data alone does not show. See `SCENARIOS`.

import type { Backend } from "./backend";
import { hasAv1, predictExport, profileEncoding } from "./budget";
import { outputMs, validateEdits } from "./edits";
import clipsFixture from "./fixtures/clips.json";
import configFixture from "./fixtures/config.json";
import gameFoldersFixture from "./fixtures/game_folders.json";
import gameProgramsFixture from "./fixtures/game_programs.json";
import gameScanFixture from "./fixtures/game_scan.json";
import inputDevicesFixture from "./fixtures/input_devices.json";
import programsFixture from "./fixtures/programs.json";
import statusFixture from "./fixtures/status.json";
import storageFixture from "./fixtures/storage.json";
import updateInfoFixture from "./fixtures/update_info.json";
import { codeToVk, fileStem, folderOf, vkLabel } from "./format";
import { entryFits, normalize, scanGameOf } from "./games";
import type { GameProgram, GameScan, GameSource, ScanGame } from "./types";
import type {
  AppInfo,
  ClipEdits,
  ClipFilter,
  ClipMeta,
  Config,
  DeletedClip,
  ExportPrediction,
  ExportPredictionRequest,
  ExportRequest,
  HotkeyTestResult,
  InputDevice,
  LevelColumn,
  QueuedExport,
  RunningProgram,
  Status,
  StorageUsage,
  TrackAudio,
  TrackId,
  UiEvent,
  UpdateInfo,
} from "./types";
import { levelsOf } from "./waveform";

/** The scenarios of `?mock=<name>`. */
export const SCENARIOS = [
  "default",
  "empty",
  "encoder-error",
  "no-frames",
  "save-failed",
  "over",
  "no-recorder",
  "first-run",
  "first-run-failed",
  "export-slow",
  "export-failed",
  "no-smooth",
  "mic-missing",
  "no-av1",
  "update",
  "updated",
  "update-none",
  "update-ready",
  "update-error",
  "update-dev",
  "update-slow",
  // Settings > Games (design/v2/screens/settings-games*.html).
  "no-game",
  "capture-tool",
  "games-many",
  "folder-missing",
  "no-games",
] as const;
export type Scenario = (typeof SCENARIOS)[number];

/** How long the mock hotkey test waits for the save key, like the recorder. */
const HOTKEY_TEST_MS = 10_000;
/** The mock export takes this long by default. */
const EXPORT_MS = 1_200;
/** The update checks of the `update-*` scenarios take this long, so `Checking` shows. */
const UPDATE_CHECK_DELAY_MS = 800;
/** The mock download of an online update takes this long and has this size. */
const DOWNLOAD_MS = 1_200;
const DOWNLOAD_BYTES = 31_800_000;
/** `update-slow` stops at this part of the download until Cancel. */
const SLOW_DOWNLOAD_STOP = 0.39;
/** `export-slow` stops at this part of the export until Cancel. */
const SLOW_EXPORT_STOP = 0.62;
const FORBIDDEN_NAME = /[<>:"/\\|?*\u0000-\u001f]/;

/** Side effects that the mock records instead of doing them. */
export interface MockAuditLog {
  copied: string[][];
  dragged: string[][];
  opened: string[];
  recycled: string[];
  restored: string[];
  sounds: number[];
  saveNowCount: number;
  /** Install clicks of the info bar `Update ready`. */
  updatesInstalled: number;
  /** Calls of `checkUpdate`. */
  updateChecks: number;
  /** Calls of `checkUpdate` that went online. */
  onlineChecks: number;
}

/** A job of the mock export queue, with the snapshot of the config of its add. */
interface MockJob {
  info: QueuedExport;
  request: ExportRequest;
  config: Config;
  /** Stops the running mock encode. */
  stop: (() => void) | null;
}

export class MockBackend implements Backend {
  readonly isMock = true;
  readonly scenario: Scenario;
  readonly audit: MockAuditLog = {
    copied: [],
    dragged: [],
    opened: [],
    recycled: [],
    restored: [],
    sounds: [],
    saveNowCount: 0,
    updatesInstalled: 0,
    updateChecks: 0,
    onlineChecks: 0,
  };
  private state: Status | null = structuredClone(statusFixture) as Status;
  private clips: ClipMeta[] = structuredClone(clipsFixture) as ClipMeta[];
  private deleted = new Map<string, ClipMeta>();
  private config: Config = structuredClone(configFixture) as Config;
  private firstRun = false;
  private handlers = new Set<(event: UiEvent) => void>();
  private scenarioSent = false;
  /** The jobs of the mock export queue, oldest first. */
  private jobs: MockJob[] = [];
  private nextJobId = 1;
  /** True while `runJobs` works through the queue. */
  private jobRunning = false;
  /** The length of one mock encode in milliseconds. The tests make it shorter. */
  exportMs = EXPORT_MS;
  private cancelDownloadRun: (() => void) | null = null;
  /** `updated`: the version that `takeUpdated` returns once. */
  private updatedVersion: string | null = null;
  /** The stored edits of each clip. */
  private edits = new Map<string, ClipEdits>();
  /** The games of the launchers (not of `games.folders`) that the mock scan finds. */
  private launcherGames: ScanGame[] = (gameScanFixture as GameScan).games.filter((game) => game.source !== "folder");
  /** The game folders in each library folder, by the normalized path of the library. */
  private folderGames: Record<string, string[]> = { "d:\\games": ["Celeste", "Hollow Knight"], "e:\\itch": ["A Short Hike", "Among Us", "Baba Is You"] };
  /** Normalized library folders whose drive is not connected. */
  private missingFolders = new Set<string>();
  /** The answers of the next folder and program pickers; empty: the default answer. */
  private folderPicks: (string | null)[] = [];
  private programPicks: (string | null)[] = [];

  /** `scenario`: a name of `SCENARIOS`. `theme`: the `ui.theme` of the mock config. */
  constructor(scenario: string | null = null, theme: string | null = null) {
    this.scenario = SCENARIOS.find((name) => name === scenario) ?? "default";
    if (theme === "dark" || theme === "light" || theme === "system") this.config.ui.theme = theme;
    switch (this.scenario) {
      case "empty":
        this.clips = [];
        this.state = { ...(this.state as Status), state: "off", game: null, game_path: null };
        this.config.storage.cap_bytes = null;
        break;
      case "encoder-error":
        this.state = { ...(this.state as Status), state: "error", error: "Encoder stopped" };
        break;
      case "no-frames":
        this.state = { ...(this.state as Status), state: "error", error: "No frames from the game window" };
        break;
      case "no-recorder":
        this.state = null;
        break;
      case "first-run":
        this.firstRun = true;
        break;
      case "first-run-failed":
        this.firstRun = true;
        this.state = { ...(this.state as Status), state: "error", error: "Cannot open the NVENC encoder" };
        break;
      case "mic-missing":
        // A saved microphone that is not active now (unplugged).
        this.config.audio.microphone_device = "{0.0.1.00000000}.{fn8-unplugged-mic}";
        break;
      case "no-av1":
        // A graphics card without an AV1 encoder: Fluid records H.264.
        this.state = { ...(this.state as Status), encoder: "h264_nvenc (no AV1) 1600x900 60 fps 4.94 Mbps" };
        break;
      case "updated":
        this.updatedVersion = updateInfoFixture.version;
        break;
      case "no-game":
        this.state = { ...(this.state as Status), state: "off", game: null, game_path: null };
        break;
      case "capture-tool":
        // A capture tool that fn8 records as a game: the case of `Ignore`.
        this.state = { ...(this.state as Status), game: "ShareX", game_path: "C:\\Program Files\\ShareX\\ShareX.exe" };
        break;
      case "games-many":
        this.launcherGames = manyLauncherGames();
        this.folderGames["d:\\games"] = ["Celeste", "Factorio", "Hollow Knight"];
        this.config.games.allow = ["osu!.exe", "RobloxPlayerBeta.exe"];
        break;
      case "folder-missing":
        this.config.games.folders = ["D:\\Games", "E:\\Itch"];
        this.missingFolders.add("e:\\itch");
        break;
      case "no-games":
        this.state = { ...(this.state as Status), state: "off", game: null, game_path: null };
        this.launcherGames = [];
        this.config.games = { ...this.config.games, allow: [], deny: [], folders: [] };
        break;
      default:
        break;
    }
  }

  private find(path: string): ClipMeta {
    const clip = this.clips.find((c) => c.path === path);
    if (!clip) throw new Error(`clip not found: ${path}`);
    return clip;
  }

  private emit(event: UiEvent) {
    for (const handler of this.handlers) handler(event);
  }

  private recorder(): Status {
    if (this.state === null) throw new Error("the recorder is not running");
    return this.state;
  }

  /** The events of the scenario, once, after the first subscriber. */
  private sendScenarioEvents() {
    if (this.scenarioSent) return;
    this.scenarioSent = true;
    if (this.scenario === "save-failed") {
      this.emit({ type: "recorder_error", message: `Disk full · ${this.clipFolder()}\\Valorant` });
    }
    if (this.scenario === "over") {
      const now = Date.now();
      const stamp = new Date(now);
      const pad = (n: number) => String(n).padStart(2, "0");
      const name = `Valorant ${stamp.getFullYear()}-${pad(stamp.getMonth() + 1)}-${pad(stamp.getDate())} ${pad(stamp.getHours())}-${pad(stamp.getMinutes())}-${pad(stamp.getSeconds())}.mp4`;
      const clip: ClipMeta = {
        ...structuredClone(this.clips[1]),
        path: `${this.clipFolder()}\\Valorant\\${name}`,
        created_unix_ms: now,
        bytes: 20_552_000,
        favorite: false,
        title: null,
      };
      this.clips.push(clip);
      this.emit({ type: "clip_saved", path: clip.path, bytes: clip.bytes });
    }
  }

  private clipFolder(): string {
    return this.config.storage.folder ?? storageFixture.clip_folder;
  }

  async status(): Promise<Status | null> {
    return structuredClone(this.state);
  }

  async setBuffer(on: boolean): Promise<Status> {
    this.state = { ...this.recorder(), state: on ? "buffering" : "off", error: null };
    this.emit({ type: "status", status: structuredClone(this.state) });
    return structuredClone(this.state);
  }

  async saveNow(): Promise<void> {
    this.recorder();
    this.audit.saveNowCount += 1;
  }

  /** Waits for the save key in this browser window, like the recorder waits for it in Windows. */
  async testHotkey(): Promise<HotkeyTestResult> {
    this.recorder();
    const vk = this.config.hotkey.save_vk;
    const result = (pressed: boolean): HotkeyTestResult => ({ pressed, vk, key_name: vkLabel(vk) });
    if (typeof window === "undefined") return result(false);
    const { promise, resolve } = Promise.withResolvers<HotkeyTestResult>();
    const onKey = (event: KeyboardEvent) => {
      if (codeToVk(event.code) !== vk) return;
      event.preventDefault();
      finish(true);
    };
    const timer = setTimeout(() => finish(false), HOTKEY_TEST_MS);
    const finish = (pressed: boolean) => {
      clearTimeout(timer);
      window.removeEventListener("keydown", onKey, true);
      resolve(result(pressed));
    };
    window.addEventListener("keydown", onKey, true);
    return promise;
  }

  async isFirstRun(): Promise<boolean> {
    return this.firstRun;
  }

  async completeFirstRun(limitBytes: number): Promise<Config> {
    if (limitBytes <= 0) throw new Error("invalid input: limit_bytes must be greater than zero");
    const config = await this.writeConfig({ ...this.config, clip: { ...this.config.clip, limit_bytes: limitBytes } });
    this.firstRun = false;
    return config;
  }

  async listClips(filter: ClipFilter): Promise<ClipMeta[]> {
    const game = filter.game?.trim().toLowerCase() || null;
    const query = filter.query?.trim().toLowerCase() || null;
    const newest = (a: ClipMeta, b: ClipMeta) => b.created_unix_ms - a.created_unix_ms || (b.path < a.path ? -1 : 1);
    const order: Record<ClipFilter["sort"], (a: ClipMeta, b: ClipMeta) => number> = {
      newest,
      oldest: (a, b) => newest(b, a),
      largest: (a, b) => b.bytes - a.bytes || newest(a, b),
      smallest: (a, b) => a.bytes - b.bytes || newest(a, b),
    };
    return structuredClone(
      this.clips
        .filter((c) => !filter.favorites_only || c.favorite)
        .filter((c) => game === null || c.game.toLowerCase() === game)
        .filter(
          (c) =>
            query === null ||
            [c.game, c.title ?? "", c.path.split(/[\\/]/).pop() ?? ""].some((s) => s.toLowerCase().includes(query)),
        )
        .sort(order[filter.sort]),
    );
  }

  async storageUsage(): Promise<StorageUsage> {
    return {
      used_bytes: this.clips.reduce((sum, c) => sum + c.bytes, 0),
      cap_bytes: this.config.storage.cap_bytes,
      clip_count: this.clips.length,
      clip_folder: this.clipFolder(),
    };
  }

  async setFavorite(path: string, favorite: boolean): Promise<ClipMeta> {
    const clip = this.find(path);
    clip.favorite = favorite;
    return structuredClone(clip);
  }

  async setTitle(path: string, title: string | null): Promise<ClipMeta> {
    const clip = this.find(path);
    clip.title = title?.trim() || null;
    return structuredClone(clip);
  }

  async renameClip(path: string, newStem: string): Promise<ClipMeta> {
    const stem = newStem.trim();
    if (stem === "") throw new Error("invalid input: clip name cannot be empty");
    if (FORBIDDEN_NAME.test(stem)) {
      throw new Error("invalid input: clip name contains characters forbidden in Windows file names");
    }
    const clip = this.find(path);
    const ext = path.slice(path.lastIndexOf(".") + 1) || "mp4";
    const newPath = `${folderOf(path)}\\${stem}.${ext}`;
    if (newPath !== path && this.clips.some((c) => c.path === newPath)) {
      throw new Error(`invalid input: a clip already exists at ${newPath}`);
    }
    clip.path = newPath;
    return structuredClone(clip);
  }

  async deleteClip(path: string): Promise<DeletedClip> {
    const clip = this.find(path);
    this.audit.recycled.push(path);
    this.clips = this.clips.filter((c) => c !== clip);
    this.deleted.set(path, clip);
    return { clip: structuredClone(clip), can_undo: true };
  }

  async undoDelete(path: string): Promise<ClipMeta> {
    const clip = this.deleted.get(path);
    if (!clip) throw new Error(`clip not found: ${path}`);
    this.deleted.delete(path);
    this.audit.restored.push(path);
    this.clips.push(clip);
    return structuredClone(clip);
  }

  async copyToClipboard(paths: string[]): Promise<void> {
    if (paths.length === 0) throw new Error("invalid input: no clip given");
    paths.forEach((path) => this.find(path));
    this.audit.copied.push([...paths]);
  }

  async startDrag(paths: string[]): Promise<void> {
    paths.forEach((path) => this.find(path));
    this.audit.dragged.push([...paths]);
  }

  async openFolder(path: string): Promise<void> {
    this.audit.opened.push(path);
  }

  async readConfig(): Promise<Config> {
    return structuredClone(this.config);
  }

  /** Writes the config. Like the recorder after a reload, an entry of `games.deny` that fits the program of the armed game stops its buffer. */
  async writeConfig(config: Config): Promise<Config> {
    this.config = structuredClone(config);
    if (this.state !== null) {
      this.state = { ...this.state, clip_seconds: config.clip.seconds, limit_bytes: config.clip.limit_bytes };
      const program = this.state.game_path;
      if (program !== null && config.games.deny.some((entry) => entryFits(entry, program))) {
        this.state = { ...this.state, state: "off", game: null, game_path: null };
        this.emit({ type: "status", status: structuredClone(this.state) });
      }
    }
    return this.readConfig();
  }

  async predictExport(request: ExportPredictionRequest): Promise<ExportPrediction> {
    return predictExport(request, profileEncoding(this.config.clip.profile, hasAv1(this.state)));
  }

  /** The export check of the Rust backend, then a job in the mock queue. */
  async queueExport(request: ExportRequest): Promise<number> {
    this.exportPrediction(request, this.config);
    const job: MockJob = {
      info: {
        id: this.nextJobId,
        clip_path: request.clip_path,
        target: structuredClone(request.target),
        keyframe_copy: request.keyframe_copy,
        state: { kind: "queued" },
        added_unix_ms: Date.now(),
      },
      request: structuredClone(request),
      config: structuredClone(this.config),
      stop: null,
    };
    this.nextJobId += 1;
    this.jobs.push(job);
    this.emitJobs();
    void this.runJobs();
    return job.info.id;
  }

  async exportJobs(): Promise<QueuedExport[]> {
    return structuredClone(this.jobs.map((job) => job.info));
  }

  async cancelExportJob(id: number): Promise<void> {
    const job = this.jobs.find((j) => j.info.id === id);
    if (job?.info.state.kind === "queued") {
      job.info.state = { kind: "cancelled" };
      this.emitJobs();
    } else if (job?.info.state.kind === "running") job.stop?.();
  }

  async clearFinishedExports(): Promise<void> {
    this.jobs = this.jobs.filter((job) => job.info.state.kind === "queued" || job.info.state.kind === "running");
    this.emitJobs();
  }

  private emitJobs() {
    this.emit({ type: "exports", jobs: structuredClone(this.jobs.map((job) => job.info)) });
  }

  /** The prediction of the export of `request` with `config`, or the error of the Rust check. */
  private exportPrediction(request: ExportRequest, config: Config): ExportPrediction {
    if (request.keyframe_copy && request.target.kind !== "original") {
      throw new Error("invalid input: a keyframe copy keeps the original quality; use the Original target");
    }
    const source = this.find(request.clip_path);
    return predictExport(
      {
        source_width: source.width,
        source_height: source.height,
        source_fps: source.fps,
        source_bytes: source.bytes,
        source_duration_ms: source.duration_ms,
        edits: request.edits,
        target: request.target,
        audio_bitrate: config.audio.bitrate,
        keyframe_copy: request.keyframe_copy,
      },
      profileEncoding(config.clip.profile, hasAv1(this.state)),
    );
  }

  /** The worker of the mock queue: one job at a time, oldest first. */
  private async runJobs() {
    if (this.jobRunning) return;
    this.jobRunning = true;
    let job: MockJob | undefined;
    while ((job = this.jobs.find((j) => j.info.state.kind === "queued")) !== undefined) {
      const totalMs = outputMs(job.request.edits);
      job.info.state = { kind: "running", done_ms: 0, total_ms: totalMs };
      this.emitJobs();
      try {
        job.info.state = { kind: "done", clip: await this.runExport(job, totalMs) };
      } catch (err) {
        const text = err instanceof Error ? err.message : String(err);
        job.info.state = text === "cancelled" ? { kind: "cancelled" } : { kind: "failed", error: text };
      }
      this.emitJobs();
    }
    this.jobRunning = false;
  }

  /** One export with the config of the moment the job joined the queue. */
  private async runExport(job: MockJob, totalMs: number): Promise<ClipMeta> {
    const { request } = job;
    const prediction = this.exportPrediction(request, job.config);
    const source = this.find(request.clip_path);
    if (request.edits.smooth && !(await this.smoothAvailable())) {
      throw new Error("Smooth is not available: rife-ncnn-vulkan.exe not found");
    }
    if (!request.keyframe_copy) await this.encode(job, totalMs);
    const suffix = request.keyframe_copy
      ? "trim"
      : request.target.kind === "original"
        ? "original"
        : request.target.kind === "custom"
          ? "custom"
          : `${(prediction.limit_bytes ?? 0) / 1_000_000} MB`;
    const stem = fileStem(source.path);
    const folder = folderOf(source.path);
    let path = `${folder}\\${stem} (${suffix}).mp4`;
    for (let n = 2; this.clips.some((c) => c.path === path); n += 1) path = `${folder}\\${stem} (${suffix} ${n}).mp4`;
    const exported: ClipMeta = {
      path,
      game: source.game,
      created_unix_ms: Date.now(),
      duration_ms: prediction.output_ms,
      bytes: prediction.predicted_bytes,
      limit_bytes: prediction.limit_bytes ?? source.limit_bytes,
      width: prediction.output.width,
      height: prediction.output.height,
      fps: prediction.output.fps,
      favorite: false,
      title: source.title,
      tracks: [],
    };
    if (request.copy_to_clipboard) this.audit.copied.push([path]);
    this.clips.push(exported);
    return structuredClone(exported);
  }

  /**
   * Progress over `exportMs`, one event for each whole percent like the Rust queue.
   * `export-slow` stops and waits for Cancel. `export-failed` fails at the end.
   */
  private encode(job: MockJob, totalMs: number): Promise<void> {
    const { promise, resolve, reject } = Promise.withResolvers<void>();
    const started = performance.now();
    const stopAt = this.scenario === "export-slow" ? SLOW_EXPORT_STOP : 1;
    let sentPercent = 0;
    const tick = () => {
      const part = Math.min((performance.now() - started) / this.exportMs, stopAt);
      const percent = Math.floor(part * 100);
      if (percent > sentPercent) {
        sentPercent = percent;
        job.info.state = { kind: "running", done_ms: Math.round(totalMs * part), total_ms: totalMs };
        this.emitJobs();
      }
      if (part >= 1) {
        clearInterval(timer);
        job.stop = null;
        if (this.scenario === "export-failed") reject(new Error("encoder error: the mock export failed"));
        else resolve();
      }
    };
    const timer = setInterval(tick, 16);
    job.stop = () => {
      clearInterval(timer);
      job.stop = null;
      reject(new Error("cancelled"));
    };
    tick();
    return promise;
  }

  /** `no-smooth`: the Smooth helper files are missing. */
  async smoothAvailable(): Promise<boolean> {
    return this.scenario !== "no-smooth";
  }

  async getClipEdits(path: string): Promise<ClipEdits | null> {
    this.find(path);
    return structuredClone(this.edits.get(path) ?? null);
  }

  async setClipEdits(path: string, edits: ClipEdits | null): Promise<void> {
    const clip = this.find(path);
    if (edits === null) {
      this.edits.delete(path);
      return;
    }
    const invalid = validateEdits(edits, clip.duration_ms);
    if (invalid !== null) throw new Error(`invalid input: ${invalid}`);
    this.edits.set(path, structuredClone(edits));
  }

  async trackLevels(path: string, track: TrackId, columns: number): Promise<LevelColumn[]> {
    const audio = await this.decodeTrack(path, track);
    return levelsOf(audio, this.find(path).duration_ms, columns);
  }

  /** The `Mix` lane of an old clip: the 3 sample tracks together. */
  async mixLevels(path: string, durationMs: number, columns: number): Promise<LevelColumn[]> {
    this.find(path);
    const parts = (["game", "discord", "mic"] as const).map((id) => mockTrackAudio(id, durationMs));
    const frames = Math.min(...parts.map((p) => p.samples.length / p.channels));
    const samples = new Float32Array(frames);
    for (const part of parts) for (let i = 0; i < frames; i += 1) samples[i] += part.samples[i * part.channels];
    return levelsOf({ sampleRate: MOCK_RATE, channels: 1, startMs: 0, gainDb: 0, samples }, durationMs, columns);
  }

  async decodeTrack(path: string, track: TrackId): Promise<TrackAudio> {
    const clip = this.find(path);
    if (!clip.tracks.some((t) => t.id === track)) throw new Error(`clip not found: ${path} has no ${track} track`);
    return mockTrackAudio(track, clip.duration_ms);
  }

  /** `updated`: the version of the package that the update installed. `update-dev`: a development build. */
  async appInfo(): Promise<AppInfo> {
    const installed = this.scenario === "updated" ? updateInfoFixture : { version: "0.1.412", sha: this.scenario === "update-dev" ? null : "fc74e60" };
    return { version: installed.version, sha: installed.sha, config_path: "%APPDATA%\\fn8\\config.toml" };
  }

  /**
   * `update`: a newer release waits on GitHub (online). The `update-*` scenarios wait
   * 800 ms. `update-none`: no update. `update-ready`: none at the first check, then one.
   * `update-slow`: as `update`, and its download stops at 39 % until Cancel.
   * `update-error`: the check fails. A check goes online on a click (`manual`) or with
   * `updates.check_online`; without it the mock offers nothing (no local package).
   */
  async checkUpdate(manual: boolean): Promise<UpdateInfo | null> {
    this.audit.updateChecks += 1;
    const online = manual || this.config.updates.check_online;
    if (online) this.audit.onlineChecks += 1;
    if (this.scenario.startsWith("update-")) {
      const { promise, resolve } = Promise.withResolvers<void>();
      setTimeout(resolve, UPDATE_CHECK_DELAY_MS);
      await promise;
    }
    if (this.scenario === "update-error") throw new Error("no internet connection (mock)");
    const offer =
      online &&
      (this.scenario === "update" || this.scenario === "update-slow" || (this.scenario === "update-ready" && this.audit.updateChecks > 1));
    return offer ? structuredClone(updateInfoFixture) : null;
  }

  /** A release on GitHub (`package` null) downloads first: progress events over 1.2 s. */
  async installUpdate(update: UpdateInfo): Promise<void> {
    if (update.package === null) await this.download();
    this.audit.updatesInstalled += 1;
  }

  private download(): Promise<void> {
    const { promise, resolve, reject } = Promise.withResolvers<void>();
    const started = performance.now();
    const stopAt = this.scenario === "update-slow" ? SLOW_DOWNLOAD_STOP : 1;
    const tick = () => {
      const part = Math.min((performance.now() - started) / DOWNLOAD_MS, stopAt);
      this.emit({ type: "update_progress", done_bytes: Math.round(DOWNLOAD_BYTES * part), total_bytes: DOWNLOAD_BYTES });
      if (part >= 1) {
        clearInterval(timer);
        this.cancelDownloadRun = null;
        resolve();
      }
    };
    const timer = setInterval(tick, 100);
    this.cancelDownloadRun = () => {
      clearInterval(timer);
      this.cancelDownloadRun = null;
      reject(new Error("cancelled"));
    };
    tick();
    return promise;
  }

  async cancelUpdate(): Promise<void> {
    this.cancelDownloadRun?.();
  }

  async takeUpdated(): Promise<string | null> {
    const version = this.updatedVersion;
    this.updatedVersion = null;
    return version;
  }

  async setFrameTheme(): Promise<void> {}

  async openConfig(): Promise<void> {
    this.audit.opened.push("config.toml");
  }

  async startRecorder(): Promise<void> {
    this.state = structuredClone(statusFixture) as Status;
    this.state.state = "off";
    this.state.game = null;
    this.state.game_path = null;
    this.emit({ type: "status", status: structuredClone(this.state) });
  }

  async playSaveSound(volume: number): Promise<void> {
    this.audit.sounds.push(volume);
  }

  async runningPrograms(): Promise<RunningProgram[]> {
    return structuredClone(programsFixture).concat([
      { exe: "Overwatch.exe", window: true },
      { exe: "Discord.exe", window: true },
    ]);
  }

  async listInputDevices(): Promise<InputDevice[]> {
    return structuredClone(inputDevicesFixture);
  }

  /** The scan: the launcher games, and one game for each folder in a library of `games.folders`. */
  async scanGames(): Promise<GameScan> {
    const games = [...this.launcherGames];
    const missing: string[] = [];
    for (const library of this.config.games.folders) {
      const key = normalize(library);
      if (!(await this.checkGameFolder(library))) continue;
      if (this.missingFolders.has(key)) {
        missing.push(library);
        continue;
      }
      const root = library.replace(/[\\/]+$/, "");
      for (const name of this.folderGames[key] ?? []) {
        games.push({ id: `folder:${key}\\${name.toLowerCase()}`, name, source: "folder", folder: `${root}\\${name}` });
      }
    }
    games.sort((a, b) => (a.name.toLowerCase() < b.name.toLowerCase() ? -1 : a.name.toLowerCase() > b.name.toLowerCase() ? 1 : 0));
    return { games, missing_folders: missing };
  }

  /** The programs of the mockup, without each program that fn8 records already. */
  async gamePrograms(): Promise<GameProgram[]> {
    const scan = await this.scanGames();
    const { allow, deny, auto_arm } = this.config.games;
    return (gameProgramsFixture as GameProgram[]).filter(({ path }) => {
      if (deny.some((entry) => entryFits(entry, path))) return true;
      return !allow.some((entry) => entryFits(entry, path)) && !(auto_arm && scanGameOf(scan, path) !== null);
    });
  }

  /** The answer of the folder rule from the fixture that Rust writes; another folder can be a library. */
  async checkGameFolder(path: string): Promise<boolean> {
    const known = (gameFoldersFixture.cases as [string, boolean][]).find(([folder]) => normalize(folder) === normalize(path));
    return known?.[1] ?? true;
  }

  /** The next answers of the pickers, as the user chooses them (`null`: Cancel). For the headless checks. */
  queuePicks(folders: (string | null)[], programs: (string | null)[] = []) {
    this.folderPicks.push(...folders);
    this.programPicks.push(...programs);
  }

  async pickFolder(): Promise<string | null> {
    return this.folderPicks.length > 0 ? (this.folderPicks.shift() ?? null) : "D:\\Clips";
  }

  async pickProgram(): Promise<string | null> {
    return this.programPicks.length > 0 ? (this.programPicks.shift() ?? null) : "C:\\Games\\Tetris\\Tetris.exe";
  }

  onEvent(handler: (event: UiEvent) => void): () => void {
    this.handlers.add(handler);
    setTimeout(() => this.sendScenarioEvents(), 0);
    return () => this.handlers.delete(handler);
  }

  /** Every mock clip plays the same short sample video (mock-public/sample.webm). */
  mediaUrl(): string {
    return `${import.meta.env.BASE_URL}sample.webm`;
  }
}

/** Where the mock scan finds the games of each source. */
const MOCK_ROOTS: Record<Exclude<GameSource, "folder">, string> = {
  steam: "D:\\SteamLibrary\\steamapps\\common",
  epic: "C:\\Program Files\\Epic Games",
  riot: "C:\\Riot Games",
  battle_net: "C:\\Program Files (x86)",
  ubisoft: "C:\\Program Files (x86)\\Ubisoft\\Ubisoft Game Launcher\\games",
  ea: "C:\\Program Files\\EA Games",
  gog: "C:\\GOG Games",
  xbox: "C:\\XboxGames",
};

/** The 39 launcher games of the mockup `settings-games-many.html` (design/v2/build.py `GAMES_MANY`). */
function manyLauncherGames(): ScanGame[] {
  const names: Record<Exclude<GameSource, "folder">, string[]> = {
    steam: [
      "Apex Legends",
      "Baldur's Gate 3",
      "Counter-Strike 2",
      "Cyberpunk 2077",
      "Dark Souls III",
      "Dead by Daylight",
      "Deep Rock Galactic",
      "Dota 2",
      "Elden Ring",
      "Hades II",
      "Helldivers 2",
      "Lethal Company",
      "Monster Hunter Wilds",
      "PUBG",
      "Rust",
      "Sea of Thieves",
      "Stardew Valley",
      "Team Fortress 2",
      "Terraria",
      "The Witcher 3",
    ],
    epic: ["Alan Wake 2", "Fall Guys", "Fortnite", "Rocket League"],
    riot: ["League of Legends", "Valorant"],
    battle_net: ["Diablo IV", "Hearthstone", "Overwatch 2", "World of Warcraft"],
    ubisoft: ["Assassin's Creed Mirage", "Rainbow Six Siege"],
    ea: ["Battlefield 2042", "It Takes Two"],
    gog: ["Disco Elysium", "Heroes of Might and Magic 3"],
    xbox: ["Forza Horizon 5", "Halo Infinite", "Minecraft"],
  };
  return (Object.entries(names) as [Exclude<GameSource, "folder">, string[]][]).flatMap(([source, list]) =>
    list.map((name) => ({ id: `${source}:${name.toLowerCase()}`, name, source, folder: `${MOCK_ROOTS[source]}\\${name}` })),
  );
}

/** The sample rate of the mock tracks. */
const MOCK_RATE = 8_000;
/** The moments of the mock clip as parts of its length (design/v2/build.py): (center, width, strength) of each fight. */
const GAME_FIGHTS = [
  [0.27, 0.06, 0.8],
  [0.5, 0.065, 0.9],
  [0.635, 0.04, 1.15],
  [0.87, 0.05, 0.45],
] as const;
/** (start, end, average level in dB) of each time that a person speaks. */
const SPEECH: Record<"discord" | "mic", [number, number, number][]> = {
  discord: [
    [0.05, 0.09, -20],
    [0.15, 0.17, -24],
    [0.3, 0.36, -17],
    [0.41, 0.435, -22],
    [0.65, 0.725, -13],
    [0.78, 0.82, -19],
    [0.92, 0.95, -22],
  ],
  mic: [
    [0.275, 0.29, -22],
    [0.625, 0.675, -11],
    [0.69, 0.71, -16],
    [0.83, 0.85, -24],
  ],
};
/** The tone of each mock track, so a test can hear which track plays. */
export const MOCK_TONE_HZ: Record<TrackId, number> = { game: 220, discord: 440, music: 660, mic: 880 };

/**
 * The sound of a mock track: the moments of the design mockups (fights in the game, speech
 * on Discord and the microphone, steady music) as a tone with noise, the same on each run.
 */
export function mockTrackAudio(id: TrackId, durationMs: number): TrackAudio {
  const channels = id === "mic" ? 1 : 2;
  const frames = Math.floor((durationMs * MOCK_RATE) / 1000);
  const samples = new Float32Array(frames * channels);
  let seed = { game: 11, discord: 23, music: 31, mic: 37 }[id];
  const random = () => {
    seed = (Math.imul(seed, 1_103_515_245) + 12_345) >>> 0;
    return seed / 4_294_967_296;
  };
  const blockFrames = MOCK_RATE / 8;
  let level = 0;
  for (let frame = 0; frame < frames; frame += 1) {
    if (frame % blockFrames === 0) {
      const at = frame / frames;
      let db: number | null;
      if (id === "game") {
        const fight = Math.max(...GAME_FIGHTS.map(([center, width, strength]) => strength * Math.exp(-(((at - center) / width) ** 2))));
        db = -40 + 23 * fight + 2 * Math.sin(frame * 0.0005) + (random() - 0.5) * 4;
      } else if (id === "music") {
        db = -30 + (random() - 0.5) * 3;
      } else {
        const speech = SPEECH[id].find(([start, end]) => at >= start && at < end);
        db = speech && random() >= 0.16 ? speech[2] - random() * 9 : null;
      }
      level = db === null ? 0 : 10 ** (db / 20);
    }
    const tone = Math.sin((2 * Math.PI * MOCK_TONE_HZ[id] * frame) / MOCK_RATE);
    const value = level * (0.8 * tone + 0.6 * (random() * 2 - 1));
    for (let c = 0; c < channels; c += 1) samples[frame * channels + c] = value;
  }
  return { sampleRate: MOCK_RATE, channels, startMs: 0, gainDb: 0, samples };
}

// Browser mock backend for `bun run dev:mock`. Same rules as the Rust
// MockBackend (crates/fn8-ui/src/backend.rs). Its sample data are the
// fixtures that Rust writes, so both mocks show the same clips.
//
// A scenario in the address (`?mock=<name>`) gives the states of the design
// mockups that the sample data alone does not show. See `SCENARIOS`.

import type { Backend } from "./backend";
import { hasAv1, predictExport, profileEncoding, snapSegments } from "./budget";
import clipsFixture from "./fixtures/clips.json";
import configFixture from "./fixtures/config.json";
import inputDevicesFixture from "./fixtures/input_devices.json";
import programsFixture from "./fixtures/programs.json";
import statusFixture from "./fixtures/status.json";
import storageFixture from "./fixtures/storage.json";
import updateInfoFixture from "./fixtures/update_info.json";
import { codeToVk, fileStem, folderOf, vkLabel } from "./format";
import type {
  AppInfo,
  ClipFilter,
  ClipMeta,
  Config,
  DeletedClip,
  ExportPrediction,
  ExportPredictionRequest,
  ExportRequest,
  HotkeyTestResult,
  InputDevice,
  RunningProgram,
  Status,
  StorageUsage,
  UiEvent,
  UpdateInfo,
} from "./types";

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
  "mic-missing",
  "no-av1",
  "update",
  "updated",
  "update-none",
  "update-ready",
  "update-error",
  "update-dev",
] as const;
export type Scenario = (typeof SCENARIOS)[number];

/** How long the mock hotkey test waits for the save key, like the recorder. */
const HOTKEY_TEST_MS = 10_000;
/** The mock export takes this long. */
const EXPORT_MS = 1_200;
/** The update checks of the `update-*` scenarios take this long, so `Checking` shows. */
const UPDATE_CHECK_DELAY_MS = 800;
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
  };
  private state: Status | null = structuredClone(statusFixture) as Status;
  private clips: ClipMeta[] = structuredClone(clipsFixture) as ClipMeta[];
  private deleted = new Map<string, ClipMeta>();
  private config: Config = structuredClone(configFixture) as Config;
  private firstRun = false;
  private handlers = new Set<(event: UiEvent) => void>();
  private scenarioSent = false;
  private cancelExportRun: (() => void) | null = null;
  /** `updated`: the version that `takeUpdated` returns once. */
  private updatedVersion: string | null = null;

  /** `scenario`: a name of `SCENARIOS`. `theme`: the `ui.theme` of the mock config. */
  constructor(scenario: string | null = null, theme: string | null = null) {
    this.scenario = SCENARIOS.find((name) => name === scenario) ?? "default";
    if (theme === "dark" || theme === "light" || theme === "system") this.config.ui.theme = theme;
    switch (this.scenario) {
      case "empty":
        this.clips = [];
        this.state = { ...(this.state as Status), state: "off", game: null };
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

  async writeConfig(config: Config): Promise<Config> {
    this.config = structuredClone(config);
    if (this.state !== null) {
      this.state = { ...this.state, clip_seconds: config.clip.seconds, limit_bytes: config.clip.limit_bytes };
    }
    return this.readConfig();
  }

  async predictExport(request: ExportPredictionRequest): Promise<ExportPrediction> {
    return predictExport(request, profileEncoding(this.config.clip.profile, hasAv1(this.state)));
  }

  async exportClip(request: ExportRequest): Promise<ClipMeta> {
    if (request.keyframe_copy && request.target.kind !== "original") {
      throw new Error("invalid input: a keyframe copy keeps the original quality; use the Original target");
    }
    const source = this.find(request.clip_path);
    const segments = request.keyframe_copy ? snapSegments(request.segments, source.duration_ms) : request.segments;
    const prediction = predictExport(
      {
        source_width: source.width,
        source_height: source.height,
        source_fps: source.fps,
        source_bytes: source.bytes,
        source_duration_ms: source.duration_ms,
        segments,
        target: request.target,
        audio_bitrate: this.config.audio.bitrate,
      },
      profileEncoding(this.config.clip.profile, hasAv1(this.state)),
    );
    if (!request.keyframe_copy) await this.encode(prediction.duration_ms);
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
      duration_ms: prediction.duration_ms,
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

  /** Progress events over `EXPORT_MS`. `export-slow` stops and waits for Cancel. */
  private encode(totalMs: number): Promise<void> {
    const { promise, resolve, reject } = Promise.withResolvers<void>();
    const started = performance.now();
    const stopAt = this.scenario === "export-slow" ? SLOW_EXPORT_STOP : 1;
    const tick = () => {
      const part = Math.min((performance.now() - started) / EXPORT_MS, stopAt);
      this.emit({ type: "export_progress", done_ms: Math.round(totalMs * part), total_ms: totalMs });
      if (part >= 1) {
        clearInterval(timer);
        this.cancelExportRun = null;
        if (this.scenario === "export-failed") reject(new Error("encoder error: the mock export failed"));
        else resolve();
      }
    };
    const timer = setInterval(tick, 100);
    this.cancelExportRun = () => {
      clearInterval(timer);
      this.cancelExportRun = null;
      reject(new Error("cancelled"));
    };
    tick();
    return promise;
  }

  async cancelExport(): Promise<void> {
    this.cancelExportRun?.();
  }

  /** `updated`: the version of the package that the update installed. `update-dev`: a development build. */
  async appInfo(): Promise<AppInfo> {
    const installed = this.scenario === "updated" ? updateInfoFixture : { version: "0.1.412", sha: this.scenario === "update-dev" ? null : "fc74e60" };
    return { version: installed.version, sha: installed.sha, config_path: "%APPDATA%\\fn8\\config.toml" };
  }

  /**
   * `update`: a newer complete package waits in the update folder. The `update-*`
   * scenarios wait 800 ms. `update-none`: no package. `update-ready`: no package at
   * the first check, then a package. `update-error`: the check fails.
   */
  async checkUpdate(): Promise<UpdateInfo | null> {
    this.audit.updateChecks += 1;
    if (this.scenario.startsWith("update-")) {
      const { promise, resolve } = Promise.withResolvers<void>();
      setTimeout(resolve, UPDATE_CHECK_DELAY_MS);
      await promise;
    }
    if (this.scenario === "update-error") throw new Error("Cannot read the update folder");
    const offer = this.scenario === "update" || (this.scenario === "update-ready" && this.audit.updateChecks > 1);
    return offer ? structuredClone(updateInfoFixture) : null;
  }

  async installUpdate(): Promise<void> {
    this.audit.updatesInstalled += 1;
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

  async pickFolder(): Promise<string | null> {
    return "D:\\Clips";
  }

  async pickProgram(): Promise<string | null> {
    return "game.exe";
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

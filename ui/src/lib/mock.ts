// Browser mock backend for `bun run dev:mock`. Same rules as the Rust
// MockBackend (crates/fn8-ui/src/backend.rs). Its sample data are the
// fixtures that Rust writes, so both mocks show the same clips.

import type { Backend } from "./backend";
import { predictExport, snapToSeconds } from "./budget";
import clipsFixture from "./fixtures/clips.json";
import configFixture from "./fixtures/config.json";
import statusFixture from "./fixtures/status.json";
import storageFixture from "./fixtures/storage.json";
import { codeToVk, fileStem, vkLabel } from "./format";
import type {
  ClipFilter,
  ClipMeta,
  Config,
  DeletedClip,
  ExportPrediction,
  ExportPredictionRequest,
  ExportRequest,
  HotkeyTestResult,
  Status,
} from "./types";

/** How long the mock hotkey test waits for the save key. */
const HOTKEY_TEST_MS = 30_000;
const FORBIDDEN_NAME = /[<>:"/\\|?*\u0000-\u001f]/;

/** Side effects that the mock records instead of doing them. */
export interface MockAuditLog {
  copied: string[];
  dragged: string[];
  opened: string[];
  recycled: string[];
  saveNowCount: number;
}

export class MockBackend implements Backend {
  readonly isMock = true;
  readonly audit: MockAuditLog = { copied: [], dragged: [], opened: [], recycled: [], saveNowCount: 0 };
  private state: Status = structuredClone(statusFixture) as Status;
  private clips: ClipMeta[] = structuredClone(clipsFixture);
  private deleted = new Map<string, ClipMeta>();
  private config: Config = structuredClone(configFixture) as Config;
  private firstRun = false;

  private find(path: string): ClipMeta {
    const clip = this.clips.find((c) => c.path === path);
    if (!clip) throw new Error(`clip not found: ${path}`);
    return clip;
  }

  async status(): Promise<Status> {
    return structuredClone(this.state);
  }

  async setBuffer(on: boolean): Promise<Status> {
    this.state = { ...this.state, state: on ? "buffering" : "off", error: null };
    return this.status();
  }

  async saveNow(): Promise<void> {
    this.audit.saveNowCount += 1;
  }

  /** Waits for the save key in this browser window, like the recorder waits for it in Windows. */
  async testHotkey(): Promise<HotkeyTestResult> {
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
      window.removeEventListener("keydown", onKey);
      resolve(result(pressed));
    };
    window.addEventListener("keydown", onKey);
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
    return structuredClone(
      this.clips
        .filter((c) => !filter.favorites_only || c.favorite)
        .filter((c) => game === null || c.game.toLowerCase() === game)
        .filter(
          (c) =>
            query === null ||
            [c.game, c.title ?? "", c.path.split(/[\\/]/).pop() ?? ""].some((s) => s.toLowerCase().includes(query)),
        )
        .sort((a, b) => b.created_unix_ms - a.created_unix_ms),
    );
  }

  async storageUsage() {
    return {
      used_bytes: this.clips.reduce((sum, c) => sum + c.bytes, 0),
      cap_bytes: this.config.storage.cap_bytes,
      clip_count: this.clips.length,
      clip_folder: this.config.storage.folder ?? storageFixture.clip_folder,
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
    const slash = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
    const ext = path.slice(path.lastIndexOf(".") + 1) || "mp4";
    const newPath = `${path.slice(0, slash + 1)}${stem}.${ext}`;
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
    this.clips.push(clip);
    return structuredClone(clip);
  }

  async copyToClipboard(path: string): Promise<void> {
    this.find(path);
    this.audit.copied.push(path);
  }

  async startDrag(path: string): Promise<void> {
    this.find(path);
    this.audit.dragged.push(path);
  }

  async openFolder(path: string): Promise<void> {
    this.audit.opened.push(path);
  }

  async readConfig(): Promise<Config> {
    return structuredClone(this.config);
  }

  async writeConfig(config: Config): Promise<Config> {
    this.config = structuredClone(config);
    this.state = { ...this.state, clip_seconds: config.clip.seconds, limit_bytes: config.clip.limit_bytes };
    return this.readConfig();
  }

  async predictExport(request: ExportPredictionRequest): Promise<ExportPrediction> {
    return predictExport(request);
  }

  async exportClip(request: ExportRequest): Promise<ClipMeta> {
    if (request.keyframe_copy && request.target.kind !== "original") {
      throw new Error("invalid input: a keyframe copy keeps the original quality; use the Original target");
    }
    const source = this.find(request.clip_path);
    const [start, end] = request.keyframe_copy
      ? snapToSeconds(request.start_ms, request.end_ms, source.duration_ms)
      : [request.start_ms, request.end_ms];
    const prediction = predictExport({
      source_width: source.width,
      source_height: source.height,
      source_fps: source.fps,
      source_bytes: source.bytes,
      source_duration_ms: source.duration_ms,
      start_ms: start,
      end_ms: end,
      target: request.target,
      audio_bitrate: this.config.audio.bitrate,
    });
    const suffix = request.keyframe_copy ? "copy" : "export";
    const stem = fileStem(source.path);
    const folder = source.path.slice(0, Math.max(source.path.lastIndexOf("\\"), source.path.lastIndexOf("/")) + 1);
    let path = `${folder}${stem} (${suffix}).mp4`;
    for (let n = 2; this.clips.some((c) => c.path === path); n += 1) path = `${folder}${stem} (${suffix} ${n}).mp4`;
    const exported: ClipMeta = {
      path,
      game: source.game,
      created_unix_ms: source.created_unix_ms + 1_000,
      duration_ms: prediction.duration_ms,
      bytes: prediction.predicted_bytes,
      limit_bytes: prediction.limit_bytes,
      width: prediction.output.width,
      height: prediction.output.height,
      fps: prediction.output.fps,
      favorite: false,
      title: `${source.title ?? stem} (${suffix})`,
    };
    if (request.copy_to_clipboard) this.audit.copied.push(path);
    this.clips.push(exported);
    return structuredClone(exported);
  }

  /** Every mock clip plays the same short sample video (mock-public/sample.webm). */
  mediaUrl(): string {
    return `${import.meta.env.BASE_URL}sample.webm`;
  }
}

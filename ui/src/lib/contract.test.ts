// Contract test: the JSON that Rust writes (crates/fn8-ui/tests/contract.rs)
// must parse with the TypeScript types in types.ts. Each shape below lists
// every key of its type (the `satisfies Shape<T>` check makes a missing or
// extra key a type error), and the test rejects JSON with other keys.

import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";

import { parseTrackAudio } from "./audio";
import { DEFAULT_SETTINGS, exportSettings, hasAv1, predictExport, profileEncoding } from "./budget";
import { newEdits, validateEdits } from "./edits";
import appInfo from "./fixtures/app_info.json";
import clips from "./fixtures/clips.json";
import config from "./fixtures/config.json";
import deleted from "./fixtures/deleted.json";
import editsFixture from "./fixtures/edits.json";
import events from "./fixtures/events.json";
import exportErrors from "./fixtures/export_errors.json";
import exportJobs from "./fixtures/export_jobs.json";
import filter from "./fixtures/filter.json";
import gpus from "./fixtures/gpus.json";
import gamePrograms from "./fixtures/game_programs.json";
import gameScan from "./fixtures/game_scan.json";
import hotkey from "./fixtures/hotkey.json";
import predictions from "./fixtures/predictions.json";
import programs from "./fixtures/programs.json";
import statusFixture from "./fixtures/status.json";
import storage from "./fixtures/storage.json";
import updateInfo from "./fixtures/update_info.json";
import { COPY_NEEDS_REENCODE, exportFailure } from "./format";
import type {
  AppInfo,
  AdvancedConfig,
  AudioConfig,
  CaptureConfig,
  ClipConfig,
  ClipEdits,
  ClipFilter,
  ClipMeta,
  Config,
  ConfirmConfig,
  DeletedClip,
  EncodeProfile,
  ExportPrediction,
  ExportPredictionRequest,
  ExportState,
  ExportTarget,
  GameProgram,
  GpuInfo,
  Resolution,
  GameScan,
  GamesConfig,
  HotkeyConfig,
  HotkeyTestResult,
  OutputFormat,
  Part,
  QueuedExport,
  RunningProgram,
  Status,
  StorageConfig,
  StorageUsage,
  ScanGame,
  TextItem,
  TrackInfo,
  TrackMix,
  UiConfig,
  UpdatesConfig,
  UiEvent,
  UpdateInfo,
} from "./types";

/** Throws with a JSON path when the value does not match. */
type Check = (value: unknown, at: string) => void;
type Shape<T> = { [K in keyof T]-?: Check };
/** The settings of a case of predictions.json that differ from the default config. */
type CaseSettings = { resolution: Resolution; max_fps: number; audio_bitrate: number; advanced: AdvancedConfig };
/** One case of predictions.json: the request, the profile, AV1 support, the settings and the Rust answer. */
type PredictionCase = { request: ExportPredictionRequest; profile: EncodeProfile; av1: boolean; settings: CaseSettings | null; prediction: ExportPrediction };

/** The export settings of a case: the default config with the settings of the case. */
function caseSettings(settings: CaseSettings | null) {
  if (settings === null) return DEFAULT_SETTINGS;
  return exportSettings({
    ...(config as Config),
    clip: { ...(config as Config).clip, resolution: settings.resolution },
    capture: { ...(config as Config).capture, max_fps: settings.max_fps },
    audio: { ...(config as Config).audio, bitrate: settings.audio_bitrate },
    advanced: settings.advanced,
  });
}

const fail = (at: string, want: string, value: unknown): never => {
  throw new Error(`${at}: expected ${want}, got ${JSON.stringify(value)}`);
};
const str: Check = (v, at) => void (typeof v === "string" || fail(at, "string", v));
const bool: Check = (v, at) => void (typeof v === "boolean" || fail(at, "boolean", v));
const uint: Check = (v, at) =>
  void ((Number.isSafeInteger(v) && (v as number) >= 0) || fail(at, "unsigned safe integer", v));
const int: Check = (v, at) => void (Number.isSafeInteger(v) || fail(at, "safe integer", v));
const num: Check = (v, at) => void ((typeof v === "number" && Number.isFinite(v)) || fail(at, "finite number", v));
const nullable =
  (check: Check): Check =>
  (v, at) =>
    v === null || check(v, at);
const oneOf =
  (...values: string[]): Check =>
  (v, at) =>
    void (values.includes(v as string) || fail(at, values.join(" | "), v));
const array =
  (check: Check): Check =>
  (v, at) => {
    if (!Array.isArray(v)) fail(at, "array", v);
    (v as unknown[]).forEach((item, i) => check(item, `${at}[${i}]`));
  };
const object =
  <T>(shape: Shape<T>): Check =>
  (v, at) => {
    if (typeof v !== "object" || v === null || Array.isArray(v)) fail(at, "object", v);
    const record = v as Record<string, unknown>;
    const want = Object.keys(shape).sort().join(", ");
    if (Object.keys(record).sort().join(", ") !== want) fail(`${at} keys`, want, Object.keys(record).sort());
    for (const [key, check] of Object.entries(shape) as [string, Check][]) check(record[key], `${at}.${key}`);
  };

const clipEdits = object<ClipEdits>({
  start_ms: uint,
  end_ms: uint,
  parts: array(object<Part>({ start_ms: uint, end_ms: uint, removed: bool, speed: oneOf("0.5x", "1x", "2x", "4x") })),
  crop_9x16: nullable(num),
  texts: array(object<TextItem>({ start_ms: uint, end_ms: uint, text: str, x: num, y: num, size: oneOf("s", "m", "l") })),
  tracks: array(object<TrackMix>({ id: oneOf("game", "discord", "music", "mic"), gain_db: int, muted: bool })),
  mix_gain_db: int,
  mix_muted: bool,
  smooth: bool,
});

const exportTarget: Check = (v, at) => {
  const kind = (v as { kind?: unknown } | null)?.kind;
  if (kind === "custom") {
    object<Extract<ExportTarget, { kind: "custom" }>>({ kind: str, limit_bytes: uint, max_height: nullable(uint), max_fps: nullable(uint) })(v, at);
  } else if (kind === "bitrate") {
    object<Extract<ExportTarget, { kind: "bitrate" }>>({ kind: str, video_bitrate: uint, max_height: nullable(uint), max_fps: nullable(uint) })(v, at);
  } else if (kind === "quality") {
    object<Extract<ExportTarget, { kind: "quality" }>>({ kind: str, quality: uint, max_height: nullable(uint), max_fps: nullable(uint) })(v, at);
  } else object<{ kind: string }>({ kind: oneOf("original", "fit_20mb", "fit_50mb") })(v, at);
};

const advancedConfig = object<AdvancedConfig>({
  enabled: bool,
  size_mode: oneOf("limit", "bitrate", "quality"),
  video_bitrate: uint,
  quality: uint,
  min_bits_per_pixel: nullable(num),
  encoder_speed: oneOf("fast", "balanced", "slow"),
  gpu: nullable(str),
});
const resolution = oneOf("auto", "720p", "1080p", "1440p", "2160p");

const status = object<Status>({
  state: oneOf("off", "buffering", "saving", "error"),
  game: nullable(str),
  game_path: nullable(str),
  watching: bool,
  clip_seconds: uint,
  limit_bytes: uint,
  encoder: str,
  error: nullable(str),
});

const uiEvent: Check = (v, at) => {
  const type = (v as { type?: unknown } | null)?.type;
  const shapes: Record<UiEvent["type"], Check> = {
    status: object<Extract<UiEvent, { type: "status" }>>({ type: str, status: nullable(status) }),
    clip_saved: object<Extract<UiEvent, { type: "clip_saved" }>>({ type: str, path: str, bytes: uint }),
    recorder_error: object<Extract<UiEvent, { type: "recorder_error" }>>({ type: str, message: str }),
    exports: object<Extract<UiEvent, { type: "exports" }>>({ type: str, jobs: array(queuedExport) }),
    update_progress: object<Extract<UiEvent, { type: "update_progress" }>>({ type: str, done_bytes: uint, total_bytes: uint }),
  };
  const check = shapes[type as UiEvent["type"]];
  if (!check) fail(`${at}.type`, Object.keys(shapes).join(" | "), type);
  check(v, at);
};

const clipMeta = object<ClipMeta>({
  path: str,
  game: str,
  created_unix_ms: uint,
  duration_ms: uint,
  bytes: uint,
  limit_bytes: nullable(uint),
  width: uint,
  height: uint,
  fps: uint,
  favorite: bool,
  title: nullable(str),
  tracks: array(
    object<TrackInfo>({ id: oneOf("game", "discord", "music", "mic"), title: oneOf("Game", "Discord", "Music", "Mic"), channels: uint }),
  ),
});

const exportState: Check = (v, at) => {
  const kind = (v as { kind?: unknown } | null)?.kind;
  const shapes: Record<ExportState["kind"], Check> = {
    queued: object<Extract<ExportState, { kind: "queued" }>>({ kind: str }),
    running: object<Extract<ExportState, { kind: "running" }>>({ kind: str, done_ms: uint, total_ms: uint }),
    done: object<Extract<ExportState, { kind: "done" }>>({ kind: str, clip: clipMeta, copied: bool }),
    failed: object<Extract<ExportState, { kind: "failed" }>>({ kind: str, error: str }),
    cancelled: object<Extract<ExportState, { kind: "cancelled" }>>({ kind: str }),
  };
  const check = shapes[kind as ExportState["kind"]];
  if (!check) fail(`${at}.kind`, Object.keys(shapes).join(" | "), kind);
  check(v, at);
};

const queuedExport = object<QueuedExport>({
  id: uint,
  clip_path: str,
  target: exportTarget,
  keyframe_copy: bool,
  state: exportState,
  added_unix_ms: uint,
  run_now: bool,
});

const checks = {
  status,
  clips: array(clipMeta),
  config: object<Config>({
    clip: object<ClipConfig>({ seconds: uint, limit_bytes: uint, profile: oneOf("fluid", "sharp", "classic"), copy_to_clipboard: bool, resolution: oneOf("auto", "720p", "1080p", "1440p", "2160p") }),
    capture: object<CaptureConfig>({ mode: oneOf("monitor", "window"), max_fps: uint, cursor: bool, auto_buffer: bool, desktop: bool }),
    audio: object<AudioConfig>({ source: oneOf("game_only", "system", "off"), microphone: bool, microphone_device: nullable(str), discord_voice: bool, music: bool, bitrate: uint, normalize: bool }),
    hotkey: object<HotkeyConfig>({ save_vk: uint }),
    confirm: object<ConfirmConfig>({ sound: bool, volume: uint }),
    storage: object<StorageConfig>({ folder: nullable(str), cap_bytes: nullable(uint) }),
    games: object<GamesConfig>({ auto_arm: bool, allow: array(str), deny: array(str), folders: array(str) }),
    ui: object<UiConfig>({ theme: oneOf("dark", "light", "system"), wait_for_game: bool }),
    updates: object<UpdatesConfig>({ check_online: bool }),
    advanced: advancedConfig,
    start_with_windows: bool,
  }),
  storage: object<StorageUsage>({ used_bytes: uint, cap_bytes: nullable(uint), clip_count: uint, clip_folder: str }),
  hotkey: object<HotkeyTestResult>({ pressed: bool, vk: uint, key_name: str }),
  deleted: object<DeletedClip>({ clip: clipMeta, can_undo: bool }),
  predictions: array(
    object<PredictionCase>({
      request: object<ExportPredictionRequest>({
        source_width: uint,
        source_height: uint,
        source_fps: uint,
        source_bytes: uint,
        source_duration_ms: uint,
        edits: clipEdits,
        target: exportTarget,
        audio_bitrate: uint,
        keyframe_copy: bool,
      }),
      profile: oneOf("fluid", "sharp", "classic"),
      av1: bool,
      settings: nullable(object<CaseSettings>({ resolution, max_fps: uint, audio_bitrate: uint, advanced: advancedConfig })),
      prediction: object<ExportPrediction>({
        target: exportTarget,
        output_ms: uint,
        limit_bytes: nullable(uint),
        predicted_bytes: uint,
        video_bitrate: nullable(uint),
        audio_bitrate: uint,
        output: object<OutputFormat>({ width: uint, height: uint, fps: uint, below_quality_floor: bool }),
        fits_limit: bool,
        estimated_ms: uint,
      }),
    }),
  ),
  filter: object<ClipFilter>({
    game: nullable(str),
    favorites_only: bool,
    query: nullable(str),
    sort: oneOf("newest", "oldest", "largest", "smallest"),
  }),
  events: array(uiEvent),
  app_info: object<AppInfo>({ version: str, sha: nullable(str), config_path: nullable(str) }),
  update_info: object<UpdateInfo>({ version: str, sha: str, built_at: str, notes: array(str), package: nullable(str) }),
  programs: array(object<RunningProgram>({ exe: str, window: bool })),
  game_scan: object<GameScan>({
    games: array(object<ScanGame>({ id: str, name: str, source: oneOf("steam", "epic", "riot", "battle_net", "ubisoft", "ea", "gog", "xbox", "folder"), folder: str })),
    missing_folders: array(str),
  }),
  game_programs: array(object<GameProgram>({ exe: str, path: str })),
  edits: clipEdits,
  export_errors: array(str),
  export_jobs: array(queuedExport),
  gpus: array(object<GpuInfo>({ name: str, h264: bool, av1: bool })),
};

const fixtures: Record<keyof typeof checks, unknown> = {
  status: statusFixture,
  clips,
  config,
  storage,
  hotkey,
  deleted,
  predictions,
  filter,
  events,
  app_info: appInfo,
  update_info: updateInfo,
  programs,
  game_scan: gameScan,
  game_programs: gamePrograms,
  edits: editsFixture,
  export_errors: exportErrors,
  export_jobs: exportJobs,
  gpus,
};

describe("Rust fixtures parse with the TypeScript types", () => {
  for (const [name, check] of Object.entries(checks) as [keyof typeof checks, Check][]) {
    test(name, () => check(fixtures[name], name));
  }

  test("the checker rejects a wrong value", () => {
    expect(() => checks.status({ ...statusFixture, state: "paused" }, "status")).toThrow("status.state");
    expect(() => checks.status({ ...statusFixture, extra: 1 }, "status")).toThrow();
    expect(() => checks.events([{ type: "status", status: null, extra: 1 }], "events")).toThrow();
    expect(() => checks.events([{ type: "new_thing" }], "events")).toThrow("events[0].type");
    expect(() => checks.export_jobs([{ ...exportJobs[2], state: { kind: "paused" } }], "export_jobs")).toThrow("export_jobs[0].state.kind");
    // The fixture has a job in each state.
    expect(new Set(exportJobs.map((job) => job.state.kind)).size).toBe(5);
  });

  test("the edits follow the rules of ClipEdits::validate in TypeScript too", () => {
    expect(validateEdits(editsFixture as ClipEdits, 30_000)).toBeNull();
    expect(validateEdits({ ...(editsFixture as ClipEdits), crop_9x16: 1.5 }, 30_000)).toBe("the crop position is outside 0.0 to 1.0");
  });

  test("the bytes of decode_track read back to the track", () => {
    const bytes = readFileSync(new URL("./fixtures/track_audio.bin", import.meta.url));
    const audio = parseTrackAudio(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength));
    expect(audio).toEqual({ sampleRate: 48_000, channels: 2, startMs: 12.5, gainDb: -3.25, samples: new Float32Array([0.5, -0.25, 1, 0]) });
  });
});

describe("TypeScript budget port", () => {
  test("gives the Rust prediction for every fixture case", () => {
    const cases = predictions as PredictionCase[];
    expect(cases.length).toBeGreaterThan(20);
    const withinOnePercent = (actual: number, expected: number) => Math.abs(actual - expected) <= expected * 0.01;
    for (const { request, profile, av1, settings, prediction } of cases) {
      const port = predictExport(request, profileEncoding(profile, av1), caseSettings(settings));
      const at = JSON.stringify({ edits: request.edits, target: request.target, keyframe_copy: request.keyframe_copy });
      // Same picture, frame rate and export length; bytes and time within 1%.
      expect({ output: port.output, output_ms: port.output_ms, limit: port.limit_bytes, fits: port.fits_limit, video: port.video_bitrate === null, at }).toEqual({
        output: prediction.output,
        output_ms: prediction.output_ms,
        limit: prediction.limit_bytes,
        fits: prediction.fits_limit,
        video: prediction.video_bitrate === null,
        at,
      });
      expect({ bytes: withinOnePercent(port.predicted_bytes, prediction.predicted_bytes), at }).toEqual({ bytes: true, at });
      expect({ time: withinOnePercent(port.estimated_ms, prediction.estimated_ms), at }).toEqual({ time: true, at });
    }
  });

  test("the cases have speed, cuts, the crop, text, Smooth and Save copy", () => {
    const cases = predictions as PredictionCase[];
    const edits = cases.map((c) => c.request.edits);
    expect(edits.some((e) => e.parts.some((p) => p.speed !== "1x" && !p.removed))).toBe(true);
    expect(edits.some((e) => e.parts.some((p) => p.removed))).toBe(true);
    expect(edits.some((e) => e.crop_9x16 !== null)).toBe(true);
    expect(edits.some((e) => e.texts.length > 0)).toBe(true);
    expect(cases.some((c) => c.request.edits.smooth && c.prediction.estimated_ms > 60_000)).toBe(true);
    expect(cases.some((c) => c.request.keyframe_copy)).toBe(true);
  });

  test("covers every target, every profile with and without AV1, and the too-small limit", () => {
    const cases = predictions as PredictionCase[];
    const kinds = new Set(cases.map((c) => c.prediction.target.kind));
    expect([...kinds].sort()).toEqual(["bitrate", "custom", "fit_20mb", "fit_50mb", "original", "quality"]);
    const profiles = new Set(cases.map((c) => `${c.profile} ${c.av1}`));
    expect([...profiles].sort()).toEqual(["classic false", "classic true", "fluid false", "fluid true", "sharp false", "sharp true"]);
    expect(cases.some((c) => c.prediction.video_bitrate === null)).toBe(true);
  });

  test("covers a fixed resolution, Advanced on and off, each encoder speed and the large-limit cap", () => {
    const cases = predictions as PredictionCase[];
    const settings = cases.map((c) => c.settings).filter((s) => s !== null);
    expect(new Set(settings.map((s) => s.resolution)).size).toBeGreaterThan(2);
    expect(settings.some((s) => s.advanced.enabled)).toBe(true);
    expect(settings.some((s) => !s.advanced.enabled && s.advanced.min_bits_per_pixel !== null)).toBe(true);
    const speeds = new Set(settings.map((s) => s.advanced.encoder_speed));
    expect(speeds.has("fast") && speeds.has("slow")).toBe(true);
    // A Fit above 50 MB stops at 0.2 bits per pixel.
    expect(
      cases.some((c) => {
        const { output, video_bitrate, limit_bytes } = c.prediction;
        return (limit_bytes ?? 0) > 50_000_000 && video_bitrate === Math.floor(0.2 * output.width * output.height * output.fps);
      }),
    ).toBe(true);
  });

  test("the profiles pick the WP-E1 formats for a 1440p source", () => {
    const request = (seconds: number): ExportPredictionRequest => ({
      source_width: 2560,
      source_height: 1440,
      source_fps: 60,
      source_bytes: 1_000_000_000,
      source_duration_ms: seconds * 1000,
      edits: newEdits(seconds * 1000),
      target: { kind: "fit_20mb" },
      audio_bitrate: 128_000,
      keyframe_copy: false,
    });
    const format = (seconds: number, profile: EncodeProfile) => {
      const { width, height, fps } = predictExport(request(seconds), profileEncoding(profile, true)).output;
      return [width, height, fps];
    };
    expect(format(30, "fluid")).toEqual([1920, 1080, 60]);
    expect(format(30, "sharp")).toEqual([2560, 1440, 30]);
    expect(format(30, "classic")).toEqual([1600, 900, 60]);
    expect(format(60, "fluid")).toEqual([1280, 720, 60]);
    expect(format(60, "sharp")).toEqual([1920, 1080, 30]);
    expect(format(60, "classic")).toEqual([1600, 900, 30]);
  });

  test("an encoder line with the no-AV1 mark means H.264", () => {
    const status = { ...statusFixture, encoder: "h264_nvenc (no AV1) 1600x900 60 fps 4.94 Mbps" } as Status;
    expect(hasAv1(status)).toBe(false);
    expect(hasAv1(statusFixture as Status)).toBe(true);
    expect(hasAv1(null)).toBe(true);
    expect(profileEncoding("fluid", false)).toEqual({ codec: "h264", order: "frame_rate" });
    expect(profileEncoding("sharp", false)).toEqual({ codec: "h264", order: "size" });
  });
});

describe("export errors", () => {
  test("each Rust error text that the editor names gets its own info bar", () => {
    const [copy, missing, smooth, text, other] = exportErrors as string[];
    expect(copy).toBe(COPY_NEEDS_REENCODE);
    expect([copy, missing, smooth, text, other].map((e) => exportFailure(e).title)).toEqual(["Needs Export", "Smooth missing", "Smooth failed", "Text failed", "Export failed"]);
    expect(exportFailure(missing).retry).toBe(false);
    expect(exportFailure(other).retry).toBe(true);
  });
});

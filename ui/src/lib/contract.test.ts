// Contract test: the JSON that Rust writes (crates/fn8-ui/tests/contract.rs)
// must parse with the TypeScript types in types.ts. Each shape below lists
// every key of its type (the `satisfies Shape<T>` check makes a missing or
// extra key a type error), and the test rejects JSON with other keys.

import { describe, expect, test } from "bun:test";

import { predictExport } from "./budget";
import clips from "./fixtures/clips.json";
import config from "./fixtures/config.json";
import deleted from "./fixtures/deleted.json";
import hotkey from "./fixtures/hotkey.json";
import predictions from "./fixtures/predictions.json";
import status from "./fixtures/status.json";
import storage from "./fixtures/storage.json";
import type {
  AudioConfig,
  CaptureConfig,
  ClipConfig,
  ClipMeta,
  Config,
  ConfirmConfig,
  DeletedClip,
  ExportPrediction,
  ExportPredictionRequest,
  GamesConfig,
  HotkeyConfig,
  HotkeyTestResult,
  OutputFormat,
  Status,
  StorageConfig,
  StorageUsage,
  UiConfig,
} from "./types";

/** Throws with a JSON path when the value does not match. */
type Check = (value: unknown, at: string) => void;
type Shape<T> = { [K in keyof T]-?: Check };

const fail = (at: string, want: string, value: unknown): never => {
  throw new Error(`${at}: expected ${want}, got ${JSON.stringify(value)}`);
};
const str: Check = (v, at) => void (typeof v === "string" || fail(at, "string", v));
const bool: Check = (v, at) => void (typeof v === "boolean" || fail(at, "boolean", v));
const uint: Check = (v, at) =>
  void ((Number.isSafeInteger(v) && (v as number) >= 0) || fail(at, "unsigned safe integer", v));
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

const exportTarget: Check = (v, at) => {
  const kind = (v as { kind?: unknown } | null)?.kind;
  if (kind === "custom") object<{ kind: string; limit_bytes: number }>({ kind: str, limit_bytes: uint })(v, at);
  else object<{ kind: string }>({ kind: oneOf("original", "fit_20mb", "fit_50mb") })(v, at);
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
});

const checks = {
  status: object<Status>({
    state: oneOf("off", "buffering", "saving", "error"),
    game: nullable(str),
    clip_seconds: uint,
    limit_bytes: uint,
    encoder: str,
    error: nullable(str),
  }),
  clips: array(clipMeta),
  config: object<Config>({
    clip: object<ClipConfig>({ seconds: uint, limit_bytes: uint, codec: oneOf("h264", "av1"), copy_to_clipboard: bool }),
    capture: object<CaptureConfig>({ mode: oneOf("monitor", "window"), max_fps: uint, cursor: bool }),
    audio: object<AudioConfig>({ source: oneOf("game_only", "system", "off"), microphone: bool, discord_voice: bool, bitrate: uint, normalize: bool }),
    hotkey: object<HotkeyConfig>({ save_vk: uint }),
    confirm: object<ConfirmConfig>({ sound: bool, volume: uint }),
    storage: object<StorageConfig>({ folder: nullable(str), cap_bytes: nullable(uint) }),
    games: object<GamesConfig>({ auto_arm: bool, allow: array(str), deny: array(str) }),
    ui: object<UiConfig>({ theme: oneOf("dark", "light", "system") }),
    start_with_windows: bool,
  }),
  storage: object<StorageUsage>({ used_bytes: uint, cap_bytes: nullable(uint), clip_count: uint, clip_folder: str }),
  hotkey: object<HotkeyTestResult>({ pressed: bool, vk: uint, key_name: str }),
  deleted: object<DeletedClip>({ clip: clipMeta, can_undo: bool }),
  predictions: array(
    object<{ request: ExportPredictionRequest; prediction: ExportPrediction }>({
      request: object<ExportPredictionRequest>({
        source_width: uint,
        source_height: uint,
        source_fps: uint,
        source_bytes: uint,
        source_duration_ms: uint,
        start_ms: uint,
        end_ms: uint,
        target: exportTarget,
        audio_bitrate: uint,
      }),
      prediction: object<ExportPrediction>({
        target: exportTarget,
        duration_ms: uint,
        limit_bytes: nullable(uint),
        predicted_bytes: uint,
        video_bitrate: nullable(uint),
        audio_bitrate: uint,
        output: object<OutputFormat>({ width: uint, height: uint, fps: uint, below_quality_floor: bool }),
        fits_limit: bool,
        keyframe_copy_only: bool,
      }),
    }),
  ),
};

const fixtures: Record<keyof typeof checks, unknown> = {
  status,
  clips,
  config,
  storage,
  hotkey,
  deleted,
  predictions,
};

describe("Rust fixtures parse with the TypeScript types", () => {
  for (const [name, check] of Object.entries(checks) as [keyof typeof checks, Check][]) {
    test(name, () => check(fixtures[name], name));
  }

  test("the checker rejects a wrong value", () => {
    expect(() => checks.status({ ...status, state: "paused" }, "status")).toThrow("status.state");
    expect(() => checks.status({ ...status, extra: 1 }, "status")).toThrow();
  });
});

describe("TypeScript budget port", () => {
  test("gives the Rust prediction for every fixture case", () => {
    const cases = predictions as { request: ExportPredictionRequest; prediction: ExportPrediction }[];
    expect(cases.length).toBeGreaterThan(20);
    for (const { request, prediction } of cases) {
      expect(predictExport(request)).toEqual(prediction);
    }
  });

  test("covers every target and the too-small limit", () => {
    const cases = predictions as { prediction: ExportPrediction }[];
    const kinds = new Set(cases.map((c) => c.prediction.target.kind));
    expect([...kinds].sort()).toEqual(["custom", "fit_20mb", "fit_50mb", "original"]);
    expect(cases.some((c) => c.prediction.video_bitrate === null)).toBe(true);
  });
});

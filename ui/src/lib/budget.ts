// TypeScript port of fn8_types::budget and fn8_ui::predict_export_budget.
// Only the browser mock backend uses it: the Tauri app asks Rust. The
// contract test checks it against predictions that Rust wrote.

import type { ExportPrediction, ExportPredictionRequest, ExportTarget, OutputFormat } from "./types";

/** Discord free upload limit. 1 MB = 1,000,000 bytes. */
export const DISCORD_FREE_LIMIT_BYTES = 20_000_000;
/** Discord Nitro Basic upload limit. */
export const DISCORD_NITRO_BASIC_LIMIT_BYTES = 50_000_000;
const SIZE_MARGIN = 0.95;
const MIN_BITS_PER_PIXEL = 0.05;
const HEIGHT_LADDER = [2160, 1440, 1080, 900, 720];
const U32_MAX = 4_294_967_295;

/** Byte limit of a target. `null` for Original. */
export function targetLimit(target: ExportTarget): number | null {
  switch (target.kind) {
    case "original":
      return null;
    case "fit_20mb":
      return DISCORD_FREE_LIMIT_BYTES;
    case "fit_50mb":
      return DISCORD_NITRO_BASIC_LIMIT_BYTES;
    case "custom":
      return target.limit_bytes;
  }
}

function videoBitrate(limitBytes: number, clipSeconds: number, audioBitrate: number): number | null {
  if (clipSeconds === 0) return null;
  const video = (limitBytes * 8 * SIZE_MARGIN) / clipSeconds - audioBitrate;
  return video < 1 ? null : Math.floor(Math.min(video, U32_MAX));
}

function scaledWidth(sourceWidth: number, sourceHeight: number, height: number): number {
  const exact = (sourceWidth * height) / sourceHeight;
  return Math.max(Math.round(exact / 2) * 2, 2);
}

function pickOutput(sourceWidth: number, sourceHeight: number, bitrate: number, maxFps: number): OutputFormat {
  const heights = HEIGHT_LADDER.filter((h) => h <= sourceHeight);
  if (heights.length === 0 || sourceHeight > heights[0]) heights.unshift(sourceHeight);
  const rates = maxFps > 30 ? [maxFps, 30] : [maxFps];
  for (const fps of rates) {
    for (const height of heights) {
      const width = scaledWidth(sourceWidth, sourceHeight, height);
      if (bitrate / (width * height * fps) >= MIN_BITS_PER_PIXEL) {
        return { width, height, fps, below_quality_floor: false };
      }
    }
  }
  const height = heights[heights.length - 1];
  return {
    width: scaledWidth(sourceWidth, sourceHeight, height),
    height,
    fps: rates[rates.length - 1],
    below_quality_floor: true,
  };
}

/** The source format that a target permits: Custom can lower the height and the frame rate. */
export function cappedSource(target: ExportTarget, width: number, height: number, fps: number): [number, number, number] {
  if (target.kind !== "custom") return [width, height, fps];
  const cappedFps = target.max_fps === null ? fps : Math.min(fps, Math.max(target.max_fps, 1));
  if (target.max_height !== null && target.max_height > 0 && target.max_height < height) {
    return [scaledWidth(width, height, target.max_height), target.max_height, cappedFps];
  }
  return [width, height, cappedFps];
}

/** Predicted size and output format of an export. Throws on invalid input. */
export function predictExport(req: ExportPredictionRequest): ExportPrediction {
  if (req.source_width === 0 || req.source_height === 0 || req.source_fps === 0) {
    throw new Error("invalid input: source dimensions and fps must be greater than zero");
  }
  if (req.source_duration_ms === 0) throw new Error("invalid input: source duration must be greater than zero");
  if (req.end_ms <= req.start_ms) throw new Error("invalid input: trim end must be after trim start");
  if (req.end_ms > req.source_duration_ms) throw new Error("invalid input: trim end cannot exceed the clip length");
  const limit = targetLimit(req.target);
  if (limit === 0) throw new Error("invalid input: size limit must be greater than zero");

  const durationMs = req.end_ms - req.start_ms;
  const seconds = durationMs / 1000;
  const [width, height, fps] = cappedSource(req.target, req.source_width, req.source_height, req.source_fps);
  const sourceTotalBps = (req.source_bytes * 8 * 1000) / req.source_duration_ms;
  const sourceVideoBps = Math.trunc(Math.min(Math.max(sourceTotalBps - req.audio_bitrate, 0), U32_MAX));
  const sourceOutput: OutputFormat = { width, height, fps, below_quality_floor: false };
  const base = { target: req.target, duration_ms: durationMs, audio_bitrate: req.audio_bitrate };

  if (limit === null) {
    return {
      ...base,
      limit_bytes: null,
      predicted_bytes: Math.max(Math.round(req.source_bytes * (durationMs / req.source_duration_ms)), 1),
      video_bitrate: sourceVideoBps,
      output: sourceOutput,
      fits_limit: true,
      keyframe_copy_only: true,
    };
  }

  const budget = videoBitrate(limit, Math.ceil(durationMs / 1000), req.audio_bitrate);
  if (budget === null) {
    return {
      ...base,
      limit_bytes: limit,
      predicted_bytes: Math.round((req.audio_bitrate * seconds) / 8),
      video_bitrate: null,
      output: pickOutput(width, height, 1, fps),
      fits_limit: false,
      keyframe_copy_only: false,
    };
  }
  const videoBps = sourceVideoBps > 0 ? Math.min(budget, sourceVideoBps) : budget;
  const output =
    videoBps < budget ? sourceOutput : pickOutput(width, height, videoBps, fps);
  const streamBytes = ((videoBps + req.audio_bitrate) * seconds) / 8;
  const predicted = Math.round(streamBytes + seconds * 1000);
  return {
    ...base,
    limit_bytes: limit,
    predicted_bytes: predicted,
    video_bitrate: videoBps,
    output,
    fits_limit: predicted <= limit,
    keyframe_copy_only: false,
  };
}

/** Cut points of a keyframe copy: start down, end up to whole seconds, end inside the clip. */
export function snapToSeconds(startMs: number, endMs: number, durationMs: number): [number, number] {
  return [Math.floor(startMs / 1000) * 1000, Math.min(Math.ceil(endMs / 1000) * 1000, durationMs)];
}
